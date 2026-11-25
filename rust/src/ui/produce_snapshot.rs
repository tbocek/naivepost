//! F5.1 S3 — the run's snapshot, gathered once on the GUI thread: a render walks for minutes, and a leg that
//! re-read the page would describe whatever the person moved by then.

use crate::cut::Cut;
use crate::layout::Tree;
use crate::narration::Entry;
use crate::project::{Project, Publish};
use crate::ui::produce_page::ProduceState;
use crate::word_list::Word;

pub struct Snapshot {
    pub tree: Tree,
    pub cut: Cut,
    pub lines: Vec<Entry>,
    pub sources: Vec<crate::project::Source>,
    pub session_words: Vec<Word>,
    /// Excluded from a clip's speech by §F5.4: the narration replaced their words.
    pub narrator_sources: Vec<String>,
    pub src_shape: (i32, i32),
    pub on_recording: bool,
    pub filmed_runs: Vec<(f64, f64)>,
    pub recordings: Vec<crate::timeline::Recording>,
    /// `None` = nothing was ever written (S4).
    pub publish: Option<Publish>,
    pub session_language: String,
}

impl Snapshot {
    /// Seconds of footage still there past the end of `seg` (F4.3: grow the clip, ≤ 4 s, never past the footage).
    pub fn footage_left(&self, seg: &crate::cut::Seg) -> f64 {
        let covering = self
            .filmed_runs
            .iter()
            .filter(|(start, _end)| *start <= seg.s)
            .map(|(_start, end)| end)
            .copied()
            .max_by(f64::total_cmp);
        match covering {
            Some(run_end) => (run_end - seg.e).max(0.0),
            None => crate::produce_render::unknown_footage(seg),
        }
    }
}

pub fn gather(
    tree: &Tree,
    cut: &Cut,
    project: &Project,
    recordings: &[crate::timeline::Recording],
    page_publish: Publish,
) -> Snapshot {
    Snapshot {
        tree: tree.clone(),
        cut: cut.clone(),
        lines: crate::narration::load(tree)
            .map(|n| n.entries)
            .unwrap_or_default(),
        sources: project.sources.clone(),
        session_words: crate::word_list::load(tree)
            .ok()
            .flatten()
            .unwrap_or_default(),
        narrator_sources: project
            .sources
            .iter()
            .filter(|src| src.narrator != 0)
            .map(|src| src.path.clone())
            .collect(),
        src_shape: first_footage_shape(tree, recordings),
        on_recording: !recordings.is_empty(),
        filmed_runs: crate::timeline::filmed_runs(recordings),
        recordings: recordings.to_vec(),
        publish: Some(page_publish),
        session_language: project.policy.language.value.clone(),
    }
}

/// S3's publish state from what the page holds; `publish.json` would describe an earlier run, not the screen.
/// `crop` has no page row and comes from the record in the merge.
pub fn publish_of_state(s: &ProduceState) -> Publish {
    Publish {
        frames: s.frames.clone(),
        images_cleared: s.images_cleared,
        own: s.own,
        texts: s.texts.clone(),
        title: s.title.clone(),
        thumb_title: s.thumb_title.clone(),
        title_seeded: s.title_seeded,
        title_box: s.title_box,
        prompt: s.instruction.clone(),
        negative: s.negative.clone(),
        description: s.description.clone(),
        ..Default::default()
    }
}

/// The page's rows merged over what `publish.json` records (crop, title box, earlier `frames`), which rows alone
/// would drop. A run without any publish state falls back to the file.
pub fn publish_of(snap: &Snapshot) -> Publish {
    let on_disk = crate::publish::load(&snap.tree).unwrap_or_default();
    merge_publish(snap.publish.clone(), &on_disk)
}

pub fn merge_publish(held: Option<Publish>, on_disk: &Publish) -> Publish {
    match held {
        Some(mut held) => {
            if held.frames.is_empty() && !held.images_cleared {
                held.frames = on_disk.frames.clone();
            }
            if held.crop == crate::project::Crop::default() {
                held.crop = on_disk.crop;
            }
            if held.title_box.is_none() {
                held.title_box = on_disk.title_box;
            }
            held
        }
        None => on_disk.clone(),
    }
}

/// The recording on camera row `cam` holding `at` ([`crate::timeline::recording_on_row`]), and the second inside
/// it to seek to (plus the cut's hand shift for it).
fn footage_file(snap: &Snapshot, at: f64, cam: i32) -> Option<(String, f64)> {
    let resolve = |stored: &str| {
        crate::layout::resolve(snap.tree.dir(), snap.tree.dir(), stored)
            .to_string_lossy()
            .to_string()
    };
    let recording =
        crate::timeline::recording_on_row(&snap.recordings, &snap.cut, cam.max(0) as usize, at);
    if let Some(rec) = recording {
        if let Some(source) = snap
            .sources
            .iter()
            .filter(|src| src.footage)
            .find(|src| crate::audio_task::source_lane(&src.path) == rec.base)
        {
            let seek = at - rec.start + crate::timeline::shift_of(&snap.cut, &rec.base);
            return Some((resolve(&source.path), seek.max(0.0)));
        }
    }
    snap.sources
        .iter()
        .find(|src| src.footage)
        .map(|src| (resolve(&src.path), at.max(0.0)))
}

/// F5.2's half of the run: every lookup is answered from `snap` alone, as §S3 says the press owns its inputs.
pub fn render_half(
    run: &crate::produce_flow::Run,
    snap: &Snapshot,
) -> crate::produce_flow::Rendered {
    let root = std::env::current_dir().unwrap_or_default();
    let render = crate::produce_exec::run_render(
        run,
        &snap.tree,
        &crate::produce_exec::Materials {
            exists: &|file| {
                crate::cut::Seg {
                    ins: file.to_string(),
                    ..Default::default()
                }
                .insert_asset(&root, snap.tree.dir())
                .is_some_and(|path| path.exists())
            },
            // The cut's whole list: `plan_clips` filters per scene; an empty one would drop every effect.
            fx_for: &|_| snap.cut.fx.clone(),
            // §9: the first footage clip's frame is the whole video's; §10's resolution can only shrink it.
            src_shape: snap.src_shape,
            wav_of: &|entry| {
                crate::produce_stamp::wav_of(&snap.tree, entry, Some(&run.voice), entry.roll)
            },
            cues: crate::produce_exec::Cues {
                languages: run.settings.translate.clone(),
                session_language: snap.session_language.clone(),
                ..Default::default()
            },
            // S1 (§F5.4): the narrator's recordings are excluded because the narration replaced their words.
            words: &|clip| {
                crate::produce_clip_cues::words_for(
                    clip,
                    &snap.session_words,
                    &snap.narrator_sources,
                )
            },
            translate: &crate::ui::produce_page_rows::translate_leg(),
            probe: &crate::produce_probe::size_of,
            sources: &|| snap.sources.clone(),
            on_recording: snap.on_recording,
            footage_left: &|seg: &crate::cut::Seg| snap.footage_left(seg),
            wav_seconds: &|entry| {
                crate::produce_stamp::wav_of(&snap.tree, entry, Some(&run.voice), entry.roll)
                    .as_ref()
                    .and_then(|wav| crate::voice_ref::wav_seconds(std::path::Path::new(wav)))
            },
            // S5: an insert reads its own asset; footage and a `copy:` stretch the recording on the scene's row.
            source_file: &|clip| {
                if clip.source.is_empty() || clip.source.starts_with("copy:") {
                    let from = clip
                        .source
                        .strip_prefix("copy:")
                        .and_then(|second| second.parse().ok())
                        .unwrap_or(clip.seg_s);
                    return footage_file(snap, from, clip.cam);
                }
                Some(
                    crate::cut::Seg {
                        ins: clip.source.clone(),
                        ..Default::default()
                    }
                    .insert_asset(&root, snap.tree.dir())
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| clip.source.clone()),
                )
                .map(|path| (path, clip.ss))
            },
            // §6 bullet 1: a clip's base is the footage row's name for footage and `copy:`, the asset's for an insert.
            filmed_runs: &snap.filmed_runs,
            base_of: &|seg: &crate::cut::Seg| {
                let path = if seg.ins.is_empty() || seg.ins.starts_with("copy:") {
                    footage_file(snap, seg.s, seg.cam)
                        .map(|(path, _)| path)
                        .unwrap_or_default()
                } else {
                    seg.insert_asset(&root, snap.tree.dir())
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| seg.ins.clone())
                };
                crate::cut_insert::base_name(&path)
            },
        },
        crate::ui::window::log_line,
        move |line| crate::ui::produce_page_rows::speak_a_line(line, &run.voice),
        crate::ui::produce_page_rows::render_checkpoint,
        crate::ui::produce_languages::spawn,
    );
    render
}

/// Measured through the frames Prepare extracted, as the Cut page measures its plate; with none, the encoder's
/// 1080p default. §F5.3's stamp weighs it before the snapshot is gathered, so both must hash one answer.
pub fn first_footage_shape(tree: &Tree, recordings: &[crate::timeline::Recording]) -> (i32, i32) {
    const NO_TAPE: (i32, i32) = (1920, 1080);
    let Some(first) = recordings.first() else {
        return NO_TAPE;
    };
    let path = crate::ui::cut_tracks::frame_paths(tree, &first.base)
        .first()
        .cloned();
    let Some(path) = path else { return NO_TAPE };
    let Some((_, w, h)) = gtk4::gdk_pixbuf::Pixbuf::file_info(&path) else {
        return NO_TAPE;
    };
    if w > 0 && h > 0 {
        (w, h)
    } else {
        NO_TAPE
    }
}
