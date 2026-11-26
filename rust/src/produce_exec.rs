//! F5.2 The render's running side: [`crate::produce_render`] decides S1–S10 and spawns nothing; [`plan`] answers
//! every step before anything runs, and [`walk`] drains them with the checkpoints between. The spawner is injected.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::cut::{Fx, Seg};
use crate::layout::Tree;
use crate::narration::Entry;
use crate::produce_details as details;
use crate::produce_flow::Run;
use crate::produce_render as render;
use crate::produce_stamp;
use crate::produce_subtitles as subs;
use crate::project::{Container, Produce};

/// What the run had already written when a checkpoint halted it (S10's five points, in three kinds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    BeforeTools,
    BeforeJoin,
    BeforeModelAndMux,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub step: &'static str,
    pub log: String,
    pub argv: Vec<String>,
}

impl Command {
    pub fn program(&self) -> &str {
        &self.argv[0]
    }

    pub fn args(&self) -> &[String] {
        &self.argv[1..]
    }
}

fn command(step: &'static str, argv: Vec<String>) -> Command {
    // The program goes first exactly once: the render builders already start their argv with it.
    let mut argv: Vec<String> = if argv.first().map(String::as_str) == Some(FFMPEG) {
        argv
    } else {
        std::iter::once(FFMPEG.to_string()).chain(argv).collect()
    };
    // `-y` right after the program: with no terminal, ffmpeg's overwrite question is answered no.
    if argv.get(1).map(String::as_str) != Some("-y") {
        argv.insert(1, "-y".to_string());
    }
    Command {
        step,
        log: format!(">>> {step}: {}", argv.join(" ")),
        argv,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToSpeak {
    pub index: usize,
    pub text: String,
    pub wav: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cues {
    pub all: Vec<subs::Cue>,
    pub languages: Vec<String>,
    /// The bare-stem track's language; `plan` drops it from [`Self::languages`] if an older project ticks it.
    pub session_language: String,
    /// S1 (§F5.4): cues per clip on that clip's own seconds, since `tidy` must not fold across a clip boundary.
    pub per_clip: Vec<Vec<subs::Cue>>,
    pub counts: crate::produce_subtitles_run::CueCounts,
}

pub struct Materials<'a> {
    pub exists: &'a dyn Fn(&str) -> bool,
    pub fx_for: &'a dyn Fn(&Seg) -> Vec<Fx>,
    pub src_shape: (i32, i32),
    pub wav_of: &'a dyn Fn(&Entry) -> Option<PathBuf>,
    pub wav_seconds: &'a dyn Fn(&Entry) -> Option<f64>,
    /// F4.3 step 1: footage seconds left past this segment; `0.0` means unknown, so only the ceiling applies.
    pub footage_left: &'a dyn Fn(&Seg) -> f64,
    /// S5: the file and second a clip's picture is read from (its camera row, or the asset); `None` skips the encode.
    pub source_file: &'a dyn Fn(&render::Clip) -> Option<(String, f64)>,
    pub on_recording: bool,
    pub cues: Cues,
    pub sources: &'a dyn Fn() -> Vec<crate::project::Source>,
    pub words: &'a dyn Fn(&render::Clip) -> Vec<subs::Word>,
    pub translate: &'a crate::produce_translate::Ask,
    /// S5: a clip's encoded frame size off the file (a copy join cannot mix sizes); `None` claims nothing.
    pub probe: &'a dyn Fn(&Path) -> Option<(i32, i32)>,
    /// §6 bullet 1: the filmed spans (`copy:` stretches and stops are placed on seconds); empty means no tape.
    pub filmed_runs: &'a [(f64, f64)],
    pub base_of: &'a dyn Fn(&Seg) -> String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipEncode {
    pub stem: String,
    pub file: PathBuf,
    pub command: Command,
    pub seconds: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sidecar {
    /// `None` for the session's own language, which takes the bare stem (§1).
    pub language: Option<String>,
    pub srt: PathBuf,
    pub vtt: PathBuf,
    pub cues: Vec<subs::Cue>,
    pub log: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub scratch_files: Vec<(PathBuf, String)>,
    pub speaking: bool,
    pub captions_warning: Option<&'static str>,
    pub speech: Vec<ToSpeak>,
    pub clips: Vec<render::Clip>,
    pub plan_logs: Vec<String>,
    pub cues: Cues,
    pub burns: Vec<Option<PathBuf>>,
    pub encodes: Vec<ClipEncode>,
    pub join: Option<Command>,
    pub mux: Command,
    pub translated: Vec<String>,
    pub sidecars: Vec<Sidecar>,
    pub webm_without_track: bool,
    pub stamp: String,
    pub video: PathBuf,
    pub scratch: PathBuf,
    pub commands: Vec<Command>,
}

impl Plan {}

/// `final.muxing.<ext>`: the same ending, so ffmpeg picks the same container.
pub fn muxing_beside(video: &std::path::Path) -> std::path::PathBuf {
    let ending = video
        .extension()
        .map(|ext| ext.to_string_lossy().to_string())
        .unwrap_or_default();
    video.with_extension(format!("muxing.{ending}"))
}

/// In the scratch folder: the sidecars beside the video are written after the mux, too late for ffmpeg.
fn track_sheet(scratch: &Path, code: &str) -> PathBuf {
    scratch.join(format!("final.{code}.srt"))
}

fn is_track_code(code: &str) -> bool {
    // Alphabetic only: `final..srt` is a file no run writes or should delete.
    !code.is_empty() && code.bytes().all(|byte| byte.is_ascii_alphabetic())
}

/// The ticked stems this run overwrites, so the stale ones to clear. Never the session's own: its `.vtt` may be
/// an earlier render's when a stamp skipped the encode (§F5.3), and F5.5's page lists it as the default.
fn sidecar_stems(ticked: &[String]) -> Vec<String> {
    let stem = render::final_srt_name()
        .trim_end_matches(".srt")
        .to_string();
    let mut stems: Vec<String> = Vec::new();
    stems.extend(
        crate::produce_subtitles::track_languages("", ticked)
            .into_iter()
            .filter(|code| is_track_code(code.trim()))
            .map(|code| format!("{stem}.{code}")),
    );
    stems
}

pub fn video_stem() -> &'static str {
    "final"
}

pub fn container_ext(settings: &Produce) -> &'static str {
    match settings.container {
        Container::Mp4 => "mp4",
        Container::Mkv => "mkv",
        Container::Webm => "webm",
    }
}

fn is_card_source(source: &str) -> bool {
    crate::cut_insert::kind(source) == crate::cut_insert::Kind::Svg
}

pub fn speech_plan(run: &Run, tree: &Tree, mats: &Materials, speaking: bool) -> Vec<ToSpeak> {
    if !speaking {
        return Vec::new();
    }
    let speakable = crate::narration::lines_to_speak(&run.lines);
    match render::speak_job(false, &speakable, |entry| {
        (mats.wav_of)(entry).is_some_and(|wav| wav.is_file())
    }) {
        render::Speak::Nothing => Vec::new(),
        // `index` is in the seam's list, so a silent row doesn't renumber survivors and equal lines keep their takes.
        render::Speak::Missing(_) => speakable
            .iter()
            .enumerate()
            .filter(|(_, entry)| !(mats.wav_of)(entry).is_some_and(|wav| wav.is_file()))
            .map(|(index, entry)| ToSpeak {
                index,
                text: entry.text.clone(),
                wav: (mats.wav_of)(entry)
                    .or_else(|| produce_stamp::wav_of(tree, entry, Some(&run.voice), entry.roll))
                    .unwrap_or_else(|| tree.tts_wav("pending")),
            })
            .collect(),
    }
}

/// S5: each placed line's speech length is the wav's own duration (§F4.3); a missing wav takes no room.
pub fn fill_speech(
    clips: &mut [render::Clip],
    entries: &[Entry],
    seconds_of: &dyn Fn(&Entry) -> Option<f64>,
) {
    for clip in clips.iter_mut() {
        for line in clip.lines.iter_mut() {
            let Some(entry) = entries.get(line.entry_index) else {
                continue;
            };
            line.speech = seconds_of(entry).unwrap_or(0.0).max(0.0);
        }
    }
}

pub fn fit_spoken(clips: &mut [render::Clip], footage_left: &dyn Fn(&Seg) -> f64) -> Vec<String> {
    let mut logs = Vec::new();
    for clip in clips.iter_mut().filter(|clip| !clip.lines.is_empty()) {
        let lines: Vec<(usize, f64, f64)> = clip
            .lines
            .iter()
            .map(|line| (line.entry_index, line.at, line.speech))
            .collect();
        let seg = Seg {
            s: clip.seg_s,
            e: clip.seg_s + clip.on_screen * clip.rate,
            ..Default::default()
        };
        let (fitted, said) = render::fit_in(&lines, clip.on_screen, clip.no, footage_left(&seg));
        logs.extend(said);
        let grown = fitted.iter().map(|line| line.extend).fold(0.0, f64::max);
        clip.on_screen += grown;
        clip.lines = fitted
            .into_iter()
            .zip(clip.lines.iter())
            .map(|(line, was)| render::Placed {
                text: was.text.clone(),
                ..line
            })
            .collect();
    }
    logs
}

pub fn plan(run: &Run, tree: &Tree, mats: &Materials) -> Plan {
    let scratch = tree.clips_dir();
    let settings = &run.settings;
    let _ = std::fs::create_dir_all(&scratch);

    let voice_is_captions = run.voice == crate::narrate_screen::CAPTIONS;
    let speaking = !voice_is_captions;
    let captions_warning = if speaking {
        None
    } else {
        render::captions_only_warning(settings.subtitles)
    };
    let speech: Vec<ToSpeak> = speech_plan(run, tree, mats, speaking);

    // S3: clips after `cut_speed_split::sped_segs`, else every clip is ×1; clip numbers follow this list.
    let opened = crate::cut::Cut {
        segs: crate::cut::spliced(run.cut.segs.clone()),
        ..run.cut.clone()
    };
    // F3.13: a clip reads its picture at one lead, so a picture shift cuts the list where it starts or ends.
    let sped = crate::fx_audio_shift::split_at_leads(
        &opened.segs,
        &opened.fx,
        crate::cut_speed_split::sped_cut(&opened),
    );
    let (clips, plan_logs) = render::plan_clips(
        &sped,
        mats.fx_for,
        &run.aspect,
        mats.exists,
        &run.lines,
        mats.src_shape,
        mats.on_recording,
        mats.footage_left,
    );

    let refusal_logs = crate::produce_plan_logs::refusals(
        &sped,
        mats.fx_for,
        &run.lines,
        &crate::produce_plan_logs::Doors {
            runs: mats.filmed_runs,
            base_of: mats.base_of,
            wav_of: mats.wav_of,
            exists: mats.exists,
        },
    );

    let mut clips = clips;
    for clip in clips.iter_mut() {
        if let Some(piece) = sped.get(clip.no.wrapping_sub(1)) {
            clip.audio_shift =
                crate::fx_audio_shift::steps_for_piece(&opened.segs, &opened.fx, piece);
            clip.picture_lead =
                crate::fx_audio_shift::lead_for_piece(&opened.segs, &opened.fx, piece);
        }
    }
    fill_speech(&mut clips, &run.lines, mats.wav_seconds);
    let mut plan_logs = plan_logs;
    plan_logs.extend(fit_spoken(&mut clips, mats.footage_left));
    for clip in clips.iter_mut() {
        clip.scratch = scratch.clone();
        clip.on_recording = mats.on_recording;
    }
    let grid = match settings.frame_rate {
        crate::project::FrameRate::F60 => 60.0,
        crate::project::FrameRate::F30 => 30.0,
        crate::project::FrameRate::F24 => 24.0,
        crate::project::FrameRate::Source => clips
            .iter()
            .find(|clip| clip.source.is_empty())
            .and_then(|clip| (mats.source_file)(clip))
            .and_then(|(path, _)| crate::produce_probe::frame_rate_of(Path::new(&path)))
            .unwrap_or(0.0),
    };
    render::frame_grid(&mut clips, grid);

    // S4: cues go onto the video's clock, then are tidied once across clips. Stale sidecars go before any of this
    // run's writes, hence here and not in `walk`; a language nobody ticked keeps its file.
    let sheet_will_have_cues = clips.iter().any(|clip| {
        !crate::produce_clip_cues::build(clip, &clip.lines, &run.lines, &(mats.words)(clip))
            .is_empty()
    });
    // The bare-stem pair is swept only when there are cues to rewrite it with (§5: never an empty cue).
    let bare_stem: &[String] = if sheet_will_have_cues {
        &[render::final_srt_name()
            .trim_end_matches(".srt")
            .to_string()]
    } else {
        &[]
    };
    let sheet_sides = sidecar_stems(&mats.cues.languages)
        .into_iter()
        .chain(bare_stem.iter().cloned())
        .collect::<Vec<String>>();
    // From here the old stamp no longer vouches for the outputs; written again only when this run finishes (S10).
    let _ = std::fs::remove_file(tree.final_stamp());
    crate::produce_subtitles_run::clear_stale_sidecars(
        &tree.final_video(container_ext(settings)),
        &scratch,
        &sheet_sides,
    );
    crate::produce_subtitles_run::clear_unticked_sidecars(
        &tree.final_video(container_ext(settings)),
        &crate::roles::known_languages()
            .into_iter()
            .map(|language| language.code)
            .collect::<Vec<String>>(),
        &crate::produce_subtitles::track_languages(
            &mats.cues.session_language,
            &mats.cues.languages,
        ),
    );

    let mut cues = Cues {
        all: Vec::new(),
        languages: crate::produce_subtitles::track_languages(
            &mats.cues.session_language,
            &mats.cues.languages,
        )
        .into_iter()
        .filter(|code| is_track_code(code.trim()))
        .collect(),
        session_language: mats.cues.session_language.clone(),
        ..Default::default()
    };
    for (clip, (start, _len)) in clips.iter().zip(render::produced_clocks(&clips).iter()) {
        let mine =
            crate::produce_clip_cues::build(clip, &clip.lines, &run.lines, &(mats.words)(clip));
        if mine.is_empty() {
            // One entry a clip, an empty one too: the burned sheets are numbered by clip, as the encodes are.
            cues.per_clip.push(Vec::new());
            continue;
        }
        let mut mine = mine;
        subs::extend_previous(&mut mine);
        crate::produce_subtitles_run::count_cue_source(&mut cues.counts, &mine, clip.lines.len());
        cues.all.extend(
            mine.iter()
                .map(|c| subs::cue_on_clock(c, *start, clip.rate)),
        );
        cues.per_clip.push(mine);
    }
    cues.all = subs::tidy(&cues.all);

    // S10: computed BEFORE the encodes because the clip stems carry the stamp (§B's `c%03d_<stamp>`).
    let sources_now = (mats.sources)();
    let stamp_input = produce_stamp::Input {
        settings,
        segs: &run.cut.segs,
        lines: &run.lines,
        sources: &sources_now,
        aspect: &run.aspect,
        voice: &run.voice,
        fx: &run.cut.fx,
        shape: mats.src_shape,
        rows: &run.cut.rows,
        shift: &run.cut.shift,
        placed: &run.cut.placed,
    };
    let stamp = stamp_input.stamp_rolled(tree, Some(&run.voice));

    // Written by the walk after S1 has emptied the folder; burned sheets too, one per clip on its own seconds.
    let mut scratch_files: Vec<(PathBuf, String)> = Vec::new();
    let burns = crate::produce_subtitles_run::planned_burns(&cues.per_clip, settings, &scratch);
    scratch_files.extend(burns.iter().flatten().cloned());
    let mut effect_logs: Vec<String> = Vec::new();
    let encodes: Vec<ClipEncode> = clips
        .iter()
        .enumerate()
        .map(|(index, clip)| {
            let stem = render::clip_stem(index, &stamp);
            let file = scratch.join(format!("{stem}.{}", render::CLIP_EXT));
            let mut clip = clip.clone();
            clip.voice_files = clip
                .lines
                .iter()
                .filter(|line| line.speech > 0.0)
                .map_while(|line| {
                    run.lines
                        .get(line.entry_index)
                        .and_then(|entry| (mats.wav_of)(entry))
                        .map(|wav| wav.display().to_string())
                })
                .collect();
            let source = (mats.source_file)(&clip);
            let insert = !clip.source.is_empty() && !clip.source.starts_with("copy:");
            let sound_file = (insert
                && crate::cut_insert::kind(&clip.source) == crate::cut_insert::Kind::Audio)
                .then(|| source.as_ref().map(|(path, _)| path.clone()))
                .flatten();
            let source = if sound_file.is_some() {
                let footage = render::Clip {
                    source: String::new(),
                    ..clip.clone()
                };
                (mats.source_file)(&footage)
            } else {
                source
            };
            // F2.12 S5: a still over the footage keeps the camera's sound, read from the footage under the clip.
            let under = (insert && clip.under_sound && sound_file.is_none())
                .then(|| {
                    (mats.source_file)(&render::Clip {
                        source: String::new(),
                        ..clip.clone()
                    })
                })
                .flatten();
            let picture_kind = if insert {
                match crate::cut_insert::kind(&clip.source) {
                    crate::cut_insert::Kind::Still => "image",
                    _ => "video",
                }
            } else {
                "video"
            };
            // A card or picture brings no sound and a video insert may not, but the graph needs one.
            let silent = insert
                && sound_file.is_none()
                && under.is_none()
                && source.as_ref().is_some_and(|(path, _)| {
                    picture_kind == "image"
                        || is_card_source(&clip.source)
                        || !crate::produce_probe::has_sound(std::path::Path::new(path))
                });
            clip.sound_input = usize::from(silent || sound_file.is_some() || under.is_some());
            if let Some((_, seek)) = &under {
                clip.ss = *seek;
            }
            // F3.13: a picture shift reads `picture_lead` on; out of the file the first or last frame is held.
            let read = source.as_ref().map_or(clip.seg_s, |(_, seek)| *seek) + clip.picture_lead;
            clip.picture_head = (-read).max(0.0);
            let clip = &clip;
            let seek = read.max(0.0);
            let mut inputs: Vec<(&str, Option<&str>)> = match source.as_ref() {
                Some((path, _)) => vec![(picture_kind, Some(path.as_str()))],
                None => Vec::new(),
            };
            let mut loops_card = false;
            // Beside `inputs`: the card's paths are invented here and must outlive the block that made them.
            let mut card_paths: Vec<(&str, String)> = Vec::new();
            let built = crate::produce_fx_chain::for_clip(clip, &clip.fx, clip.src, &clip.scratch);
            scratch_files.extend(built.title_files.iter().cloned());
            if let Some(mut card_input) =
                crate::produce_cards::stage(clip, source.as_ref().map(|(path, _)| path.as_str()))
            {
                effect_logs.extend(card_input.logs.iter().cloned());
                scratch_files.extend(card_input.files.iter().cloned());
                for (kind, path) in std::mem::take(&mut card_input.inputs) {
                    let kind: &'static str = if kind == "card" { "card" } else { "svg" };
                    card_paths.push((kind, path));
                }
                loops_card = card_input.loops && card_paths.iter().any(|(kind, _)| *kind == "card");
            }
            if let Some((kind, path)) = card_paths.first() {
                inputs = vec![(*kind, Some(path.as_str()))];
            }
            if silent {
                inputs.push(("sound", None));
            }
            if let Some(file) = sound_file.as_deref() {
                inputs.push(("soundfile", Some(file)));
            }
            if let Some((file, _)) = under.as_ref() {
                inputs.push(("soundfile", Some(file.as_str())));
            }
            // Last: `video_graph` counts the overlays' inputs back from here.
            for (kind, path) in built.inputs.iter() {
                inputs.push((kind.as_str(), path.as_deref()));
            }
            effect_logs.extend(built.logs.iter().cloned());
            // The burned sheet by its whole path, escaped: ffmpeg runs in no folder of the project.
            let burn = burns
                .get(index)
                .and_then(|sheet| sheet.as_ref())
                .map(|(path, _)| crate::produce_subtitles_run::filter_path(path));
            let argv = render::encode_command_with(
                clip,
                settings,
                &inputs,
                burn.as_deref(),
                &file,
                loops_card,
                seek,
            );
            ClipEncode {
                stem,
                file,
                command: command("clip", argv),
                seconds: clip.on_screen,
            }
        })
        .collect();
    let plan_logs: Vec<String> = plan_logs
        .into_iter()
        .chain(refusal_logs)
        .chain(effect_logs)
        .collect();
    let join = if encodes.is_empty() {
        None
    } else {
        let list = scratch.join("concat.txt");
        Some(command(
            render::JOINING,
            render::join_command(&list, &scratch.join(details::joined(render::CLIP_EXT))),
        ))
    };

    // S8/§6: every track is its own `-i`, and one whose file this run never writes would fail: no cues, no tracks.
    let (_, carried) = crate::produce_screen::apply_container_rules(
        settings.container,
        settings.codec,
        settings.subtitles,
    );
    let sheet_path = scratch.join(render::final_srt_name());
    let mut tracks: Vec<(String, PathBuf)> = Vec::new();
    if carried == crate::project::Subtitles::TrackInFile && !cues.all.is_empty() {
        tracks.push((cues.session_language.clone(), sheet_path));
        for code in cues
            .languages
            .iter()
            .filter(|code| is_track_code(code.trim()))
        {
            tracks.push((code.clone(), track_sheet(&scratch, code)));
        }
    }
    let track_refs: Vec<(&str, &Path)> = tracks
        .iter()
        .map(|(code, path)| (code.as_str(), path.as_path()))
        .collect();
    // Read here to keep `mux_command` pure; with no settings file a track falls back to `und` (§6).
    let known_languages = crate::roles::languages_or_built_in(
        &crate::settings::from_environment()
            .and_then(|paths| crate::settings::read(&paths).ok())
            .map(|conf| conf.subtitle_languages)
            .unwrap_or_default(),
    );
    let joined = scratch.join(details::joined(render::CLIP_EXT));
    let mux = command(
        "muxing",
        render::mux_command(
            &joined,
            &joined,
            &track_refs,
            settings,
            &muxing_beside(&tree.final_video(container_ext(settings))),
            &known_languages,
        ),
    );

    let mut sidecars: Vec<Sidecar> = Vec::new();
    if !cues.all.is_empty() {
        sidecars.push(Sidecar {
            language: None,
            srt: tree.final_srt(None),
            vtt: tree.final_vtt(None),
            cues: cues.all.clone(),
            log: render::sidecar_log(video_stem(), None),
        });
        for code in cues
            .languages
            .iter()
            .filter(|code| is_track_code(code.trim()))
        {
            sidecars.push(Sidecar {
                language: Some(code.clone()),
                srt: tree.final_srt(Some(code)),
                vtt: tree.final_vtt(Some(code)),
                cues: Vec::new(),
                log: render::sidecar_log(video_stem(), Some(code)),
            });
        }
    }

    let commands: Vec<Command> = encodes
        .iter()
        .map(|e| e.command.clone())
        .chain(join.clone())
        .chain(std::iter::once(mux.clone()))
        .collect();

    Plan {
        scratch_files,
        speaking,
        captions_warning,
        speech,
        clips,
        plan_logs,
        cues: cues.clone(),
        burns: burns
            .iter()
            .map(|sheet| sheet.as_ref().map(|(path, _)| path.clone()))
            .collect(),
        encodes,
        join,
        mux,
        translated: cues.languages.clone(),
        sidecars,
        // §6: the webm note belongs to a run that HAD cues.
        webm_without_track: settings.container == Container::Webm && !cues.all.is_empty(),
        stamp,
        video: tree.final_video(container_ext(settings)),
        scratch,
        commands,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ran {
    pub cleared: usize,
    pub spoken: usize,
    pub speech_failed: usize,
    pub logs: Vec<String>,
    pub encoded: Vec<String>,
    pub joined: bool,
    pub muxed: bool,
    pub sidecars: Vec<String>,
    pub stopped_at: Option<&'static str>,
    pub failed: Option<String>,
}

impl Ran {
    pub fn clean(&self) -> bool {
        self.muxed && self.stopped_at.is_none() && self.failed.is_none()
    }
}

/// Drain the plan in order; `ask` answers false once stopped, and the walk halts there, never mid-subprocess.
/// A line that will not synthesise is logged and skipped, not fatal.
pub fn walk<FLog, FSpeak, FAsk, FSpawn>(
    plan: &Plan,
    mats: &Materials,
    mut log: FLog,
    mut speak: FSpeak,
    mut ask: FAsk,
    mut spawn: FSpawn,
) -> Ran
where
    FLog: FnMut(&str),
    FSpeak: FnMut(&ToSpeak) -> Result<(), String>,
    FAsk: FnMut(At, &'static str) -> bool,
    FSpawn: FnMut(&Command) -> Result<(), String>,
{
    let mut ran = Ran::default();

    // S1: the scratch folder, before anything can write into it.
    match render::clear_scratch(&plan.scratch) {
        Ok(gone) => {
            ran.cleared = gone;
            log(&crate::produce_data::scratch_clear_log(
                crate::produce_data::scratch_groups(),
                gone,
            ));
        }
        Err(why) => {
            ran.failed = Some(why);
            return ran;
        }
    }
    for (path, text) in &plan.scratch_files {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if let Err(why) = std::fs::write(path, text) {
            ran.failed = Some(format!("{}: {why}", path.display()));
            return ran;
        }
    }

    if let Some(warning) = plan.captions_warning {
        log(warning);
    }
    for line in &plan.speech {
        if !ask(At::BeforeTools, "after each line spoken") {
            ran.stopped_at = Some("after each line spoken");
            return ran;
        }
        match speak(line) {
            Ok(()) => {
                ran.spoken += 1;
                log(&render::speaking_job_line(ran.spoken, plan.speech.len()));
            }
            Err(why) => {
                log(&render::synthesis_failure_log(ran.spoken as f64, &why));
                ran.speech_failed += 1;
            }
        }
    }

    for line in &plan.plan_logs {
        log(line);
    }
    ran.logs = plan.plan_logs.clone();
    if plan.clips.is_empty() {
        log(render::no_clip_log());
        ran.failed = Some(render::no_clip_log().to_string());
        return ran;
    }

    let sheet = plan.scratch.join(render::final_srt_name());
    if plan.cues.all.is_empty() {
        log(render::no_subtitle_cue_log());
    } else {
        log(&crate::produce_subtitles_run::cue_count_log(
            plan.cues.all.len(),
            &plan.cues.counts,
        ));
        if let Err(why) = std::fs::write(&sheet, subs::srt_text(&plan.cues.all)) {
            ran.failed = Some(format!("{sheet}: {why}", sheet = sheet.display()));
            return ran;
        }
    }

    // S5: each command is logged before it runs; a clip's share of the bar is its seconds on screen.
    let clips = plan.encodes.len();
    let total: f64 = plan.encodes.iter().map(|e| e.seconds.max(0.0)).sum();
    let mut done = 0.0;
    for (index, encode) in plan.encodes.iter().enumerate() {
        let (from, share) = if total > 0.0 {
            (done / total, encode.seconds.max(0.0) / total)
        } else {
            (index as f64 / clips as f64, 1.0 / clips as f64)
        };
        crate::run_stages::encoding(
            &format!("encoding clip {} of {clips}", index + 1),
            from,
            share,
            encode.seconds,
        );
        done += encode.seconds.max(0.0);
        if !ask(At::BeforeTools, "between clips") {
            crate::run_stages::encoding_done();
            ran.stopped_at = Some("between clips");
            return ran;
        }
        log(&encode.command.log);
        let spawned = spawn(&encode.command);
        match spawned {
            Ok(()) => ran.encoded.push(encode.stem.clone()),
            Err(why) => {
                crate::run_stages::encoding_done();
                ended_early(
                    &mut ran,
                    &mut ask,
                    "while encoding",
                    format!("clip {}: {why}", encode.stem),
                );
                return ran;
            }
        }
    }
    crate::run_stages::encoding_done();

    crate::run_stages::report_progress("joining the clips", Some(1.0));
    if !ask(At::BeforeJoin, render::JOINING) {
        ran.stopped_at = Some(render::JOINING);
        return ran;
    }
    if let Some(join) = &plan.join {
        let list = plan.scratch.join("concat.txt");
        let body = render::concat_list(
            &plan
                .encodes
                .iter()
                .map(|e| e.file.display().to_string())
                .collect::<Vec<String>>(),
        );
        if let Err(why) = std::fs::write(&list, format!("{body}\n")) {
            ran.failed = Some(format!("{}: {why}", list.display()));
            return ran;
        }
        log(&join.log);
        if let Err(why) = spawn(join) {
            ended_early(
                &mut ran,
                &mut ask,
                render::JOINING,
                format!("{}: {why}", render::JOINING),
            );
            return ran;
        }
        ran.joined = true;
        // S5: measured after the encodes, since a copy join cannot mix frame sizes; no ffprobe means no claim.
        let sizes: Vec<Option<(i32, i32)>> = plan
            .encodes
            .iter()
            .map(|encode| (mats.probe)(&encode.file))
            .collect();
        if let Some(base) = sizes.iter().flatten().next().copied() {
            for (encode, size) in plan.encodes.iter().zip(sizes.iter()).skip(1) {
                if size.is_some() && *size != Some(base) {
                    log(&format!("{}: {}", encode.stem, render::JOIN_MISMATCH));
                }
            }
        }
    }

    // S7 + S8: the translation is the slow part; before the mux so the encoder does not idle behind it.
    crate::run_stages::report_progress("writing subtitles and the finished file", Some(1.0));
    if !ask(At::BeforeModelAndMux, "before translate and mux") {
        ran.stopped_at = Some("before translate and mux");
        return ran;
    }
    let lengths: Vec<f64> = plan
        .encodes
        .iter()
        .filter_map(|encode| crate::produce_probe::seconds_of(&encode.file))
        .collect();
    let timed = subs::onto_measured(
        &plan.cues.all,
        &render::produced_clocks(&plan.clips),
        &lengths,
    );
    if !timed.is_empty() {
        if let Err(why) = std::fs::write(&sheet, subs::srt_text(&timed)) {
            ran.failed = Some(format!("{sheet}: {why}", sheet = sheet.display()));
            return ran;
        }
    }
    if let Ok(tree) = Tree::new(crate::startup::open_dir()) {
        crate::produce_translate_ask::warm(
            &tree,
            &crate::produce_translate::first_asks(
                &timed,
                &plan.cues.session_language,
                &plan.translated,
            ),
            &mut |line| log(line),
        );
    }
    let tracked = crate::produce_translate::track(
        &timed,
        &plan.cues.session_language,
        &plan.translated,
        mats.translate,
        |line| log(line),
    );
    for code in &plan.translated {
        log(&render::translate_log(
            plan.cues.all.len(),
            &crate::roles::language_name(code),
        ));
    }
    for t in tracked.iter().filter(|t| t.warning.is_some()) {
        log(t.warning.as_deref().unwrap_or_default());
    }
    // An unreachable language returns the original cues and a warning, so its sheet is never empty.
    let by_code: BTreeMap<String, Vec<subs::Cue>> = tracked
        .into_iter()
        .map(|t| (t.language.clone(), t.cues))
        .collect();
    let translated_or_original = |code: &str| -> Vec<subs::Cue> {
        match by_code.get(code) {
            Some(cues) if !cues.is_empty() => cues.clone(),
            _ => timed.clone(),
        }
    };
    if plan.mux.argv.iter().any(|arg| arg == "-c:s") {
        for code in &plan.translated {
            let sheet = track_sheet(&plan.scratch, code);
            if let Err(why) = std::fs::write(&sheet, subs::srt_text(&translated_or_original(code)))
            {
                ran.failed = Some(format!("{}: {why}", sheet.display()));
                return ran;
            }
        }
    }
    log(&plan.mux.log);
    // The mux writes a sibling moved over `final.<ext>` only when finished: a cut-short mux breaks nothing.
    let muxing = muxing_beside(&plan.video);
    match spawn(&plan.mux) {
        Ok(()) => match std::fs::rename(&muxing, &plan.video) {
            Ok(()) => ran.muxed = true,
            // A spawn a test stands in for writes no file: the mux is what it answered.
            Err(_) if !muxing.exists() => ran.muxed = true,
            Err(why) => {
                ran.failed = Some(format!("{}: {why}", plan.video.display()));
                return ran;
            }
        },
        Err(why) => {
            let _ = std::fs::remove_file(&muxing);
            ended_early(&mut ran, &mut ask, "while muxing", format!("mux: {why}"));
            return ran;
        }
    }
    if plan.webm_without_track {
        log(crate::produce_details::WEBM_SRT_LOG);
    }

    for sidecar in &plan.sidecars {
        let out = match &sidecar.language {
            None => Sidecar {
                cues: timed.clone(),
                ..sidecar.clone()
            },
            Some(code) => Sidecar {
                cues: translated_or_original(code),
                ..sidecar.clone()
            },
        };
        if let Err(why) = write_sidecar(&out) {
            ran.failed = Some(why);
            return ran;
        }
        log(&out.log);
        ran.sidecars.push(out.srt.display().to_string());
    }

    ran
}

fn write_sidecar(sidecar: &Sidecar) -> Result<(), String> {
    for (path, text) in [
        (&sidecar.srt, subs::srt_text(&sidecar.cues)),
        (&sidecar.vtt, subs::vtt_text(&sidecar.cues)),
    ] {
        std::fs::write(path, text).map_err(|why| format!("{}: {why}", path.display()))?;
    }
    Ok(())
}

pub fn write_stamp(plan: &Plan, tree: &Tree, ran: &Ran, mut log: impl FnMut(&str)) -> bool {
    // S10: only a clean, finished run may stamp; a partial encode would hide a stale render from the next press.
    if !ran.clean() || !render::stamp_written(!ran.encoded.is_empty(), ran.failed.is_some()) {
        return false;
    }
    // §6: an unwritable stamp is SAID, never fails the run (the video is finished); the next ▶ encodes again.
    match produce_stamp::write_stamp(tree, &plan.stamp) {
        Ok(()) => {
            log(&produce_stamp::wrote_stamp_log(&plan.stamp));
            true
        }
        Err(why) => {
            log(&details::stamp_unwritable_log(&why));
            false
        }
    }
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn human_size(bytes: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    if bytes == 0 {
        return "0 B".to_string();
    }
    if bytes < MIB {
        return format!("{} KB", bytes.div_ceil(1024));
    }
    format!("{} MB", (bytes + MIB / 2) / MIB)
}

/// F5.2 S6: a ⏹ during a tool step is a stop ("production stopped"), not the tool's failure; else it fails `why`.
fn ended_early<FAsk>(ran: &mut Ran, ask: &mut FAsk, during: &'static str, why: String)
where
    FAsk: FnMut(At, &'static str) -> bool,
{
    if ask(At::BeforeTools, during) {
        ran.failed = Some(why);
    } else {
        ran.stopped_at = Some(during);
    }
}

pub const FFMPEG: &str = "ffmpeg";

pub fn spawn_tool(command: &Command) -> Result<(), String> {
    let args: Vec<&str> = command.args().iter().map(|a| a.as_str()).collect();
    crate::subprocess::run_listed_timed(
        command.program(),
        &args,
        crate::ui::window::log_line,
        crate::run_stages::encoded_to,
    )
    .map(|_| ())
}

/// Plan, walk, stamp, report. `tag_ok` feeds only the stamp: the tag page is never the verdict (F5.1 S5).
pub fn run_render<FLog, FSpeak, FAsk, FSpawn>(
    run: &Run,
    tree: &Tree,
    mats: &Materials,
    mut log: FLog,
    speak: FSpeak,
    ask: FAsk,
    spawn: FSpawn,
) -> crate::produce_flow::Rendered
where
    FLog: FnMut(&str),
    FSpeak: FnMut(&ToSpeak) -> Result<(), String>,
    FAsk: FnMut(At, &'static str) -> bool,
    FSpawn: FnMut(&Command) -> Result<(), String>,
{
    let started = std::time::Instant::now();
    let plan = plan(run, tree, mats);
    let ran = walk(&plan, mats, &mut log, speak, ask, spawn);
    let stamp_ok = write_stamp(&plan, tree, &ran, &mut log);
    if let Some(why) = &ran.failed {
        log(&format!("produce FAILED: {why}"));
    }
    let seconds = started.elapsed().as_secs_f64();
    let size = human_size(file_size(&plan.video));
    crate::produce_flow::Rendered {
        ok: ran.clean(),
        tag_ok: stamp_ok,
        stopped: ran.stopped_at.is_some(),
        seconds,
        size,
    }
}
