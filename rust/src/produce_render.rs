//! F5.2 The render (`spec/08-produce.md` §F5.2): each step's decision, log line and ffmpeg argv as plain data
//! (S1–S10); the caller runs them in order ([`crate::produce_exec`]).

use crate::cut::{Fx, Seg};
use crate::narrate_preview;
use crate::narrate_screen;
use crate::narration::{self, Entry};
use crate::project::{self, Produce, Subtitles};
use crate::render_fx;
use crate::tools::cutpass::MIN_CLIP_SECONDS;
use crate::tools::mm_ss;

pub const SCRATCH: &str = "produce/clips/";

/// S1: empty the files, never the folder (a stale `c007_….mp4` would be joined by name); none there is `Ok(0)`.
pub fn clear_scratch(dir: &std::path::Path) -> Result<usize, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(format!("{dir:?}: {err}")),
    };
    let mut gone = 0;
    for entry in entries {
        let path = entry.map_err(|err| format!("{dir:?}: {err}"))?.path();
        if path.is_file() {
            std::fs::remove_file(&path).map_err(|err| format!("{path:?}: {err}"))?;
            gone += 1;
        }
    }
    Ok(gone)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Speak {
    Nothing,
    Missing(Vec<String>),
}

/// S2: every line with no wav, unless the voice is captions only; a blank line is a deliberate silence.
pub fn speak_job(
    voice_is_captions: bool,
    entries: &[Entry],
    wav_exists: impl Fn(&Entry) -> bool,
) -> Speak {
    if voice_is_captions {
        return Speak::Nothing;
    }
    let missing = entries
        .iter()
        .filter(|entry| !entry.text.trim().is_empty() && !wav_exists(entry))
        .map(|entry| entry.text.clone())
        .collect();
    Speak::Missing(missing)
}

pub fn speaking_job_line(done: usize, total: usize) -> String {
    format!("speaking {done}/{total}")
}

/// S2: the seconds already spent tell a stalled server from a refusal.
pub fn synthesis_failure_log(seconds: f64, reason: &str) -> String {
    format!("synthesis for {seconds:.1}s: {reason}")
}

pub fn captions_only_warning(subtitles: Subtitles) -> Option<&'static str> {
    match subtitles {
        Subtitles::None => {
            Some(">>> captions only and nothing in the video — the lines are in the .srt beside it")
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clip {
    pub no: usize,
    pub seg_s: f64,
    pub on_screen: f64,
    pub rate: f64,
    pub source: String,
    pub frame: (i32, i32),
    pub lines: Vec<Placed>,
    pub cues: usize,
    pub camera_depth: f64,
    pub fx: Vec<Fx>,
    /// §8 bullet 4: the planned 1× read head in clip seconds, `None` when it does not open.
    pub read_head: Option<(f64, f64)>,
    pub on_recording: bool,
    pub src: (i32, i32),
    pub scratch: std::path::PathBuf,
    pub ss: f64,
    pub sound_input: usize,
    pub voice_files: Vec<String>,
    /// §5: frames this clip's picture holds ([`frame_grid`]); 0 when no grid is known and the clip is cut by seconds.
    pub frames: usize,
    pub fps: f64,
    /// F3.13: `(clip second, delay)` steps moving the camera sound against the picture; empty leaves it as filmed.
    pub audio_shift: Vec<(f64, f64)>,
    /// F3.13: seconds the picture is read ahead of the session clock; [`Self::audio_shift`] brings its sound back.
    pub picture_lead: f64,
    /// F3.13: the seconds of that read before the file's first second, held on its first frame.
    pub picture_head: f64,
    /// F2.12 S5: a still laid over the footage replaces the picture only; the sound is the footage's under it.
    pub under_sound: bool,
    pub cam: i32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Placed {
    pub entry_index: usize,
    pub at: f64,
    pub tempo: f64,
    pub extend: f64,
    pub text: String,
    pub speech: f64,
}

/// S3: overlap ≥ half the shorter span, so a line grazing a long clip's last frame stays out of it.
pub fn matches(entry: &Entry, seg: &Seg) -> bool {
    let line = entry.e - entry.s;
    let clip = seg.e - seg.s;
    if line <= 0.0 || clip <= 0.0 {
        return false;
    }
    let overlap = entry.e.min(seg.e) - entry.s.max(seg.s);
    overlap >= line.min(clip) / 2.0
}

fn holding_clip(entry: &Entry, segs: &[Seg]) -> Option<usize> {
    let second = entry.s + entry.at;
    let matching = || {
        segs.iter()
            .enumerate()
            .filter(|(_, seg)| matches(entry, seg))
    };
    matching()
        .find(|(_, seg)| seg.s <= second && second < seg.e)
        .or_else(|| matching().next())
        .map(|(index, _)| index)
}

/// `0.0` lets [`fit_in`] keep §10's ceiling: not knowing is not having no tape left.
pub fn unknown_footage(_: &Seg) -> f64 {
    0.0
}

#[allow(clippy::too_many_arguments)] // the plan reads the session through these doors by design
pub fn plan_clips(
    segs: &[Seg],
    fx_for: impl Fn(&Seg) -> Vec<Fx>,
    aspect: &str,
    exists: impl Fn(&str) -> bool,
    entries: &[Entry],
    src_shape: (i32, i32),
    on_recording: bool,
    footage_left: impl Fn(&Seg) -> f64,
) -> (Vec<Clip>, Vec<String>) {
    let frame = render_fx::frame_box(aspect, src_shape.0, src_shape.1);
    let mut clips: Vec<Clip> = Vec::new();
    let mut logs: Vec<String> = Vec::new();
    for (index, seg) in segs.iter().enumerate() {
        let no = index + 1;
        if !seg.ins.is_empty() && !seg.ins.starts_with("copy:") && !exists(&seg.ins) {
            logs.push(missing_insert_log(no, &seg.ins));
            continue;
        }
        // A rate of nought is a stop: footage runs on at 1× and the still rides over it (§4).
        let fx = crate::effect_overlap::drawn_on_scene(&fx_for(seg), seg);
        let rate = if seg.rate > 0.0 { seg.rate } else { 1.0 };
        let on_screen = crate::narrate_pass::on_screen(seg);
        if on_screen < MIN_CLIP_SECONDS {
            logs.push(too_short_log(
                no,
                seg.s,
                on_screen,
                lost_lines(entries, seg),
            ));
            continue;
        }
        // Every volume is the whole bed's, and reaches whatever the scene hears, a card's own sound included.
        let cues = render_fx::all_gain_cues(&fx, seg.s, rate, on_screen).len();
        let mine: Vec<(usize, f64, f64)> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| holding_clip(entry, segs) == Some(index))
            .map(|(entry_index, entry)| {
                let into_clip = (entry.s + entry.at - seg.s).max(0.0);
                (entry_index, narration::output_seconds(into_clip, rate), 0.0)
            })
            .collect();
        let (lines, fit_logs) = fit_in(&mine, on_screen, no, footage_left(seg));
        logs.extend(fit_logs);
        // §8 bullet 4: the debt is the footage's seconds less what the picture shows (as the Cut page's debt tail).
        let head = read_head_plan(seg, &fx).filter(|_| {
            crate::produce_read_head::opens(
                seg.e - seg.s,
                on_screen,
                crate::produce_read_head::source_is_footage(seg),
                on_recording,
            )
        });
        clips.push(Clip {
            no,
            seg_s: seg.s,
            ss: seg.ss,
            sound_input: 0,
            on_screen,
            rate,
            source: seg.ins.clone(),
            frame,
            lines,
            cues,
            camera_depth: 1.0,
            fx,
            read_head: head,
            on_recording: false,
            src: src_shape,
            scratch: std::path::PathBuf::new(),
            voice_files: Vec::new(),
            frames: 0,
            fps: 0.0,
            audio_shift: Vec::new(),
            picture_lead: 0.0,
            picture_head: 0.0,
            under_sound: picture_over_footage(seg),
            cam: seg.cam,
        });
    }
    (clips, logs)
}

pub fn picture_over_footage(seg: &Seg) -> bool {
    seg.is_overwrite_insert()
        && !seg.mute
        && crate::cut_insert::kind(&seg.ins) == crate::cut_insert::Kind::Still
}

/// Every touching line counts: a clip under [`MIN_CLIP_SECONDS`] has no room for any.
fn lost_lines(entries: &[Entry], seg: &Seg) -> usize {
    entries
        .iter()
        .filter(|entry| entry.e > seg.s && entry.s < seg.e)
        .count()
}

pub fn missing_insert_log(no: usize, file: &str) -> String {
    format!("clip {no}: {file} is not there any more \u{2014} skipped")
}

pub fn too_short_log(no: usize, at: f64, length: f64, lost_lines: usize) -> String {
    let mut log = format!(
        "clip {no} at {} is {length:.1} s \u{2014} too short to render, dropped",
        mm_ss(at)
    );
    if lost_lines > 0 {
        log.push_str(" \u{2014} the narration line(s) written on it are dropped with it");
    }
    log
}

pub fn no_clip_log() -> &'static str {
    "no clip could be placed on a recording"
}

/// P.eng.narrationLeadSeconds (§10: 0.3); deliberately not in [`crate::params`] yet.
pub const LEAD_SECONDS: f64 = 0.3;

/// P.eng.narrationGapSeconds (§10: 0.3): the shortest silence between two lines of one clip.
pub const GAP_SECONDS: f64 = 0.3;

/// P.eng.narrationTailSeconds (§10: 0.2): the breath after a line.
pub const TAIL_SECONDS: f64 = narrate_screen::SPEECH_TAIL_SECONDS;

pub const MAX_EXTEND_SECONDS: f64 = narrate_preview::MAX_EXTEND_SECONDS;

/// P.eng.narrationMaxTempo (§10: 1.25): past this a line is placed as it is and runs over.
pub const MAX_TEMPO: f64 = 1.25;

/// S3 / F4.3: pack, else grow up to [`MAX_EXTEND_SECONDS`], else slide to the lead, else speed up to [`MAX_TEMPO`].
/// `lines` are `(entry_index, at, speech)`; a `speech` of 0.0 takes no room, so a missing wav never moves later lines.
pub fn fit(lines: &[(usize, f64, f64)], room: f64) -> (Vec<Placed>, Vec<String>) {
    fit_in(lines, room, entry_no(lines), MAX_EXTEND_SECONDS)
}

/// [`fit`] with the clip number and the footage left past its end (§F4.3: "never past the footage"); 0 is unknown.
pub fn fit_in(
    lines: &[(usize, f64, f64)],
    room: f64,
    clip_no: usize,
    footage_left: f64,
) -> (Vec<Placed>, Vec<String>) {
    let mut logs: Vec<String> = Vec::new();
    if lines.is_empty() {
        return (Vec::new(), logs);
    }
    let no = clip_no;
    let grow = if footage_left > 0.0 {
        MAX_EXTEND_SECONDS.min(footage_left)
    } else {
        MAX_EXTEND_SECONDS
    };

    let placed = pack(lines, 1.0, 0.0);
    if fits(&placed, room) {
        return (placed, logs);
    }

    // 1 · grow the clip, silently; only stopping at the ceiling is worth a mention.
    let extend = (run_end(&placed) + TAIL_SECONDS - room).clamp(0.0, grow);
    if fits_at(&placed, room, extend) {
        return (with_extend(placed, extend), logs);
    }

    let room = room + extend;
    let slide = (run_end(&placed) + TAIL_SECONDS - room).clamp(0.0, slide_of(lines));
    let slid = pack(lines, 1.0, -slide);
    if fits_at(&slid, room, 0.0) {
        logs.push(moved_log(no, slide));
        return (with_extend(slid, extend), logs);
    }

    let tempo = needed_tempo(lines, room).min(MAX_TEMPO);
    let final_slide =
        (run_end(&pack(lines, tempo, 0.0)) + TAIL_SECONDS - room).clamp(0.0, slide_of(lines));
    let sped = pack(lines, tempo, -final_slide);
    if (tempo - 1.0).abs() > f64::EPSILON {
        logs.push(moved_log(no, final_slide));
        logs.push(sped_up_log(no, run_seconds(lines), room, tempo));
    }
    (with_extend(sped, extend), logs)
}

fn pack(lines: &[(usize, f64, f64)], tempo: f64, shift: f64) -> Vec<Placed> {
    let mut placed: Vec<Placed> = Vec::new();
    let mut previous_end: Option<f64> = None;
    for (index, at, speech) in lines {
        let wanted = (*at + shift).max(LEAD_SECONDS);
        let start = match previous_end {
            Some(end) => wanted.max(end + GAP_SECONDS + TAIL_SECONDS),
            None => wanted,
        };
        placed.push(Placed {
            entry_index: *index,
            at: start,
            tempo,
            extend: 0.0,
            text: String::new(),
            speech: *speech,
        });
        previous_end = Some(start + speech / tempo.max(1.0));
    }
    placed
}

pub fn packed(lines: &[(usize, f64, f64)]) -> Vec<Placed> {
    pack(lines, 1.0, 0.0)
}

pub fn run_end(placed: &[Placed]) -> f64 {
    placed
        .iter()
        .map(|line| line.at + line.speech / line.tempo.max(1.0))
        .fold(0.0_f64, f64::max)
}

fn fits(placed: &[Placed], room: f64) -> bool {
    fits_at(placed, room, 0.0)
}

fn fits_at(placed: &[Placed], room: f64, extend: f64) -> bool {
    run_end(placed) + TAIL_SECONDS <= room + extend + 1e-9
}

fn with_extend(mut placed: Vec<Placed>, extend: f64) -> Vec<Placed> {
    for line in placed.iter_mut() {
        line.extend = extend;
    }
    placed
}

fn run_seconds(lines: &[(usize, f64, f64)]) -> f64 {
    run_end(&pack(lines, 1.0, 0.0))
}

fn slide_of(lines: &[(usize, f64, f64)]) -> f64 {
    lines
        .iter()
        .map(|(_, at, _)| *at)
        .fold(f64::MAX, f64::min)
        .max(LEAD_SECONDS)
        - LEAD_SECONDS
}

fn needed_tempo(lines: &[(usize, f64, f64)], room: f64) -> f64 {
    let speaking: f64 = lines.iter().map(|(_, _, speech)| speech).sum::<f64>();
    let gaps = GAP_SECONDS + TAIL_SECONDS;
    let room = (room - LEAD_SECONDS - gaps * (lines.len().saturating_sub(1) as f64)).max(0.1);
    let tempo = speaking / room;
    if tempo <= 1.0 {
        1.0
    } else {
        tempo
    }
}

fn entry_no(lines: &[(usize, f64, f64)]) -> usize {
    lines.first().map(|(index, _, _)| *index + 1).unwrap_or(1)
}

pub fn moved_log(no: usize, seconds: f64) -> String {
    format!("clip {no}: the narration does not fit where it was placed \u{2014} moved {seconds:.1} s earlier")
}

pub fn sped_up_log(no: usize, speech: f64, room: f64, tempo: f64) -> String {
    format!(
        "clip {no}: narration {speech:.1} s does not fit {room:.1} s \u{2014} sped up {tempo:.2}x"
    )
}

/// S3: a speed effect whose sound stayed at 1× is read on its own clock; pitched or muted sound has no run.
pub fn read_head_plan(seg: &Seg, fx: &[Fx]) -> Option<(f64, f64)> {
    let own = fx.iter().any(|effect| {
        effect.effect_kind() == Some(crate::cut::EffectKind::Speed)
            && matches!(effect.snd.as_str(), "own" | "scene")
    });
    own.then_some((seg.s, seg.e))
}

pub fn produced_clocks(clips: &[Clip]) -> Vec<(f64, f64)> {
    let mut at = 0.0;
    let mut clocks = Vec::with_capacity(clips.len());
    for clip in clips {
        clocks.push((at, clip.on_screen));
        at += clip.on_screen;
    }
    clocks
}

/// §5: each clip gets the frames between the running clock's rounded start and end, so rounding never accumulates.
pub fn frame_grid(clips: &mut [Clip], fps: f64) {
    if fps <= 0.0 {
        return;
    }
    let clocks = produced_clocks(clips);
    for (clip, (start, len)) in clips.iter_mut().zip(clocks) {
        let first = (start * fps).round() as i64;
        let last = ((start + len) * fps).round() as i64;
        clip.frames = (last - first).max(1) as usize;
        clip.fps = fps;
    }
}

/// §5: Matroska, so the sound stays uncompressed until the mux (an AAC track per clip primed every join).
pub const CLIP_EXT: &str = "mkv";

pub const CLIP_AUDIO_CODEC: &str = "pcm_s16le";

/// Read past a frame-exact clip's end so the picture has its last frame; `-frames:v` sets the length.
pub const FRAME_MARGIN: f64 = 0.1;

pub fn clip_samples(clip: &Clip) -> u64 {
    (clip.frames as f64 / clip.fps * 48_000.0).round() as u64
}

pub fn final_srt_name() -> &'static str {
    "final.srt"
}

/// S4: by exact name, never a glob, which would delete a translation of something else in the folder.
pub fn stale_sidecars(stem: &str, languages: &[&str]) -> Vec<String> {
    let mut names = vec![format!("{stem}.srt"), format!("{stem}.vtt")];
    for code in languages {
        names.push(format!("{stem}.{code}.srt"));
        names.push(format!("{stem}.{code}.vtt"));
    }
    names
}

/// S5's "limiter −1 dBFS" (`P.eng.clipLimiter`); the catalogue reads it off this string.
pub const LIMITER: &str = "alimiter=limit=0.891:level=disabled";

/// §4's frame-edge blur as a fraction of the frame's height (`P.eng.blurSigma`, "0.02·height, min 4").
pub const BLUR_SIGMA_FRACTION: f64 = 0.02;

/// Below 200 px of frame height the smear stops hiding the edge seam.
pub const BLUR_SIGMA_MIN: f64 = 4.0;

pub fn blur_sigma(frame_height: i32) -> i32 {
    (f64::from(frame_height) * BLUR_SIGMA_FRACTION)
        .max(BLUR_SIGMA_MIN)
        .ceil() as i32
}

/// S5: the stamp is in the name, since the concat list is rebuilt from the folder and an old clip would join.
pub fn clip_stem(no: usize, stamp: &str) -> String {
    format!("c{:03}_{}", no, stamp)
}

/// S5: `source` adds nothing; any other rate is the graph's `fps` filter, so the output is constant.
pub fn frame_rate_args(frame_rate: &str) -> Vec<String> {
    if frame_rate == "source" {
        return Vec::new();
    }
    vec!["-fps_mode".into(), "cfr".into()]
}

pub fn preset_name(preset: project::Preset) -> &'static str {
    use crate::project::Preset::*;
    match preset {
        Ultrafast => "ultrafast",
        Veryfast => "veryfast",
        Fast => "fast",
        Medium => "medium",
        Slow => "slow",
        VerySlow => "veryslow",
    }
}

pub fn frame_rate_name(frame_rate: project::FrameRate) -> &'static str {
    use crate::project::FrameRate::*;
    match frame_rate {
        Source => "source",
        F60 => "60",
        F30 => "30",
        F24 => "24",
    }
}

/// S5's video chain in inventory §B's order: speed first so later filters work in on-screen seconds.
pub fn video_chain(clip: &Clip, settings: &Produce, burned: Option<&str>) -> Vec<String> {
    let built = crate::produce_fx_chain::for_clip(clip, &clip.fx, clip.src, &clip.scratch);
    let mut chain = Vec::new();
    if let Some(pad) = lead_pad(clip) {
        chain.push(pad);
    }
    if (clip.rate - 1.0).abs() > f64::EPSILON {
        if let Some(filter) = render_fx::setpts(clip.rate) {
            chain.push(filter);
        }
    }
    if settings.frame_rate == project::FrameRate::Source && clip.fps > 0.0 {
        chain.push(format!("fps=fps={}", clip.fps));
    } else {
        chain.extend(frame_rate_filter(frame_rate_name(settings.frame_rate)));
    }
    if settings.blurred_edges {
        let (wide, high) = clip.frame;
        chain.push("split=2[bdb][bdf]".into());
        chain.push(format!(
            "[bdb]scale={wide}:{high}:force_original_aspect_ratio=increase,crop={wide}:{high},gblur=sigma={},setsar=1[bdb]",
            blur_sigma(high)
        ));
        chain.push(format!(
            "[bdf]scale={wide}:{high}:force_original_aspect_ratio=decrease[bdf]"
        ));
        chain.push("[bdb][bdf]overlay=(W-w)/2:(H-h)/2".into());
    }
    chain.push(format!(
        "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2:black,setsar=1",
        clip.frame.0, clip.frame.1, clip.frame.0, clip.frame.1
    ));
    chain.extend(built.video);
    // On the framed picture: before the camera, a zoom magnified the cues and a close-up cropped them away (§4).
    if let Some(cues) = burned {
        chain.push(format!("subtitles={cues}"));
    }
    chain
}
/// F3.13: a moved picture holds its file's edge frame and is cut back to [`file_seconds`]; `None` when not moved.
pub fn lead_pad(clip: &Clip) -> Option<String> {
    let mut pads = Vec::new();
    if clip.picture_head > 1e-6 {
        pads.push(format!(
            "start_mode=clone:start_duration={:.3}",
            clip.picture_head
        ));
    }
    if clip.picture_lead > 1e-6 {
        pads.push(format!(
            "stop_mode=clone:stop_duration={:.3}",
            clip.picture_lead
        ));
    }
    (!pads.is_empty()).then(|| {
        format!(
            "tpad={},trim=duration={:.3},setpts=PTS-STARTPTS",
            pads.join(":"),
            file_seconds(clip)
        )
    })
}

fn frame_rate_filter(frame_rate: &str) -> Vec<String> {
    if frame_rate == "source" {
        return Vec::new();
    }
    vec![format!("fps=fps={frame_rate}")]
}

fn spoken_lines(clip: &Clip) -> Vec<&Placed> {
    clip.lines.iter().filter(|line| line.speech > 0.0).collect()
}

struct AudioParts {
    head: Vec<String>,
    middle: Vec<String>,
    voice_mix: Option<(String, String)>,
    tail: Vec<String>,
}

fn audio_parts(clip: &Clip, settings: &Produce, voices: usize) -> AudioParts {
    let mut head = Vec::new();
    // Frame-exact clips (§5): the sound starts on the picture's first frame, silence filling a later first sample.
    if clip.frames > 0 {
        head.push("aresample=async=1:first_pts=0".to_string());
    }
    if (clip.rate - 1.0).abs() > f64::EPSILON && clip.read_head.is_none() {
        head.push(render_fx::atempo_chain(clip.rate));
    }
    let built = crate::produce_fx_chain::for_clip(clip, &clip.fx, clip.src, &clip.scratch);
    let middle: Vec<String> = built.audio.to_vec();
    // P.policy.gameVolume is the bed's level: the narration rides at full level over it.
    let voice_mix = (voices > 0).then(|| {
        (
            format!("volume={:.2}", settings.game_volume),
            mix(voices + 1),
        )
    });
    let layout = if settings.mono { "mono" } else { "stereo" };
    let mut tail = vec![
        LIMITER.to_string(),
        format!("aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts={layout}"),
    ];
    if clip.frames > 0 && clip.fps > 0.0 {
        tail.push(format!("apad,atrim=end_sample={}", clip_samples(clip)));
    }
    AudioParts {
        head,
        middle,
        voice_mix,
        tail,
    }
}

/// The input's `-t`: what the clip's own sound is cut back to after an audio shift.
pub fn file_seconds(clip: &Clip) -> f64 {
    let margin = if clip.frames > 0 { FRAME_MARGIN } else { 0.0 };
    (clip.on_screen + margin) * clip.rate.max(0.0)
}

/// F3.13: one stretch of camera sound, heard at file second x from the file's x − d; silence past the file's ends.
#[derive(Debug, Clone, PartialEq)]
pub struct ShiftPiece {
    pub read_from: f64,
    pub head: f64,
    pub length: f64,
}

/// F3.13: one piece per [`Clip::audio_shift`] step on the file's clock; empty with no shift or not own footage.
pub fn shift_pieces(clip: &Clip, seek: f64) -> Vec<ShiftPiece> {
    let footage = clip.source.is_empty() || clip.source.starts_with("copy:");
    if clip.audio_shift.is_empty() || clip.sound_input != 0 || !footage {
        return Vec::new();
    }
    let total = file_seconds(clip);
    let seek = seek - clip.picture_head;
    let mut out = Vec::new();
    for (k, (at, delay)) in clip.audio_shift.iter().enumerate() {
        let from = at.max(0.0);
        let to = clip
            .audio_shift
            .get(k + 1)
            .map_or(total, |(next, _)| next.min(total));
        if to - from < 1e-6 {
            continue;
        }
        let wanted = seek + from - delay;
        out.push(ShiftPiece {
            read_from: wanted.max(0.0),
            head: (-wanted).max(0.0).min(to - from),
            length: to - from,
        });
    }
    out
}

fn shift_inputs(pieces: &[ShiftPiece], file: &str) -> Vec<String> {
    let mut argv = Vec::new();
    for piece in pieces {
        argv.extend([
            SEEK_FLAG.into(),
            format!("{:.3}", piece.read_from),
            "-t".into(),
            format!("{:.3}", (piece.length - piece.head).max(0.001)),
            "-vn".into(),
            "-i".into(),
            file.to_string(),
        ]);
    }
    argv
}

pub fn shift_graph(pieces: &[ShiftPiece], base: usize) -> String {
    let mut graph = String::new();
    let mut joined = String::new();
    for (k, piece) in pieces.iter().enumerate() {
        let mut chain = vec!["asetpts=PTS-STARTPTS".to_string()];
        let head = (piece.head * 1000.0).round() as i64;
        if head > 0 {
            chain.push(format!("adelay=delays={head}:all=1"));
        }
        chain.push("apad".into());
        chain.push(format!("atrim=end={:.3}", piece.length));
        graph.push_str(&format!("[{}:a]{}[sh{k}];", base + k, chain.join(",")));
        joined.push_str(&format!("[sh{k}]"));
    }
    if pieces.len() == 1 {
        graph.push_str("[sh0]anull[cam];");
    } else {
        graph.push_str(&format!("{joined}concat=n={}:v=0:a=1[cam];", pieces.len()));
    }
    graph
}

fn mix(inputs: usize) -> String {
    format!("amix=inputs={inputs}:duration=first:normalize=0")
}

/// Tempo (atempo takes no less than 0.5), 48 kHz, panned across the layout, delayed in whole milliseconds.
pub fn voice_chain(line: &Placed, settings: &Produce) -> Vec<String> {
    let ms = (line.at * 1000.0).round() as i64;
    vec![
        format!("atempo={:.3}", line.tempo.max(0.5)),
        "aresample=48000".to_string(),
        if settings.mono {
            "pan=mono|c0=c0".to_string()
        } else {
            "pan=stereo|c0=c0|c1=c0".to_string()
        },
        format!("adelay={ms}ms|{ms}ms"),
    ]
}

fn audio_graph(
    clip: &Clip,
    settings: &Produce,
    voice_base: usize,
    shift_base: usize,
    pieces: &[ShiftPiece],
) -> String {
    let voices: Vec<&Placed> = spoken_lines(clip)
        .into_iter()
        .take(clip.voice_files.len())
        .collect();
    let parts = audio_parts(clip, settings, voices.len());
    let mut graph = String::new();
    let mut current = format!("{}:a", clip.sound_input);
    if !pieces.is_empty() {
        graph.push_str(&shift_graph(pieces, shift_base));
        current = "cam".to_string();
    }
    let step = |graph: &mut String, current: &mut String, filters: &[String], to: &str| {
        if !filters.is_empty() {
            graph.push_str(&format!("[{current}]{}[{to}];", filters.join(",")));
            *current = to.to_string();
        }
    };
    step(&mut graph, &mut current, &parts.head, "own");
    step(&mut graph, &mut current, &parts.middle, "mid");
    let tail = parts.tail.join(",");
    match &parts.voice_mix {
        Some((volume, mix)) => {
            let mut joined = String::new();
            for (k, line) in voices.iter().enumerate() {
                graph.push_str(&format!(
                    "[{}:a]{}[nr{k}];",
                    voice_base + k,
                    voice_chain(line, settings).join(",")
                ));
                joined.push_str(&format!("[nr{k}]"));
            }
            graph.push_str(&format!(
                "[{current}]{volume}[bg];[bg]{joined}{mix},{tail}[a]"
            ));
        }
        None => graph.push_str(&format!("[{current}]{tail}[a]")),
    }
    graph
}

/// S5's codec arguments (`tool:ffmpeg.encode`); vp9 takes `-b:v 0` and `-cpu-used` from the preset row.
pub fn codec_args(settings: &Produce) -> Vec<String> {
    let preset = preset_name(settings.preset).to_string();
    match settings.codec {
        project::Codec::H264 => vec![
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            preset,
            "-crf".into(),
            settings.crf.to_string(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-refs".into(),
            "4".into(),
        ],
        project::Codec::H265 => vec![
            "-c:v".into(),
            "libx265".into(),
            "-tag:v".into(),
            "hvc1".into(),
            "-preset".into(),
            preset,
            "-crf".into(),
            settings.crf.to_string(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ],
        project::Codec::Vp9 => vec![
            "-c:v".into(),
            "libvpx-vp9".into(),
            "-crf".into(),
            settings.crf.to_string(),
            "-b:v".into(),
            "0".into(),
            "-row-mt".into(),
            "1".into(),
            "-cpu-used".into(),
            cpu_used(&preset).to_string(),
        ],
    }
}

/// vp9 has no preset ladder: the one setting is walked to `-cpu-used` (0 = slowest and smallest, 5 = fastest).
fn cpu_used(preset: &str) -> u32 {
    match preset {
        "ultrafast" => 5,
        "veryfast" => 4,
        "fast" => 3,
        "medium" => 2,
        "slow" => 1,
        _ => 0,
    }
}

pub fn audio_codec(container: project::Container) -> &'static str {
    match container {
        project::Container::Webm => "libopus",
        _ => "aac",
    }
}

/// §5: the output's `-t` for inserts, sounds and rated clips; plain 1× footage is `None` (it would trim a frame).
pub fn output_limit(clip: &Clip) -> Option<String> {
    let rated = (clip.rate - 1.0).abs() > f64::EPSILON;
    (!clip.source.is_empty() || rated).then(|| format!("{:.3}", clip.on_screen))
}

/// `loops_card`: a baked card with no own length loops (`-stream_loop -1`) and `-t` trims it.
pub fn encode_command_with(
    clip: &Clip,
    settings: &Produce,
    inputs: &[(&str, Option<&str>)],
    burned: Option<&str>,
    out: &std::path::Path,
    loops_card: bool,
    seek: f64,
) -> Vec<String> {
    #![allow(clippy::too_many_arguments)]
    let mut argv = vec!["ffmpeg".into()];
    // The picture's seek precedes its -i (inventory §B); `seek` is the second inside the file.
    if seek > 0.0 {
        argv.push(SEEK_FLAG.into());
        argv.push(format!("{seek:.3}"));
    }
    let footage = clip.source.is_empty() || clip.source.starts_with("copy:");
    if footage && clip.rate > 0.0 {
        let margin = if clip.frames > 0 { FRAME_MARGIN } else { 0.0 };
        argv.push("-t".into());
        argv.push(format!("{:.3}", (clip.on_screen + margin) * clip.rate));
    }
    let mut filter_inputs = 0;
    if loops_card {
        argv.extend(["-stream_loop".into(), "-1".into()]);
    }
    for (kind, path) in inputs {
        match (*kind, path) {
            ("sound", None) => {
                argv.extend([
                    "-f".into(),
                    "lavfi".into(),
                    "-i".into(),
                    "anullsrc=r=48000:cl=stereo".into(),
                ]);
            }
            (_, Some(path)) => {
                if *kind == "still" {
                    let moment: f64 = path.parse().unwrap_or(clip.seg_s);
                    argv.extend([
                        SEEK_FLAG.into(),
                        format!("{:.3}", (seek + moment - clip.seg_s).max(0.0)),
                        "-i".into(),
                        inputs
                            .first()
                            .and_then(|(_, p)| *p)
                            .unwrap_or_default()
                            .into(),
                    ]);
                    filter_inputs += 1;
                    continue;
                }
                if *kind == "soundfile" && clip.ss > 0.0 {
                    argv.extend([SEEK_FLAG.into(), format!("{:.3}", clip.ss)]);
                }
                // A raster still goes through image2, which loops any of them; the gif reader has no `-loop`.
                if matches!(*kind, "svg" | "image") && crate::still_image::is_raster(path) {
                    argv.extend(["-f".into(), "image2".into()]);
                }
                if matches!(*kind, "text" | "svg" | "image") {
                    argv.extend([
                        "-loop".into(),
                        "1".into(),
                        "-framerate".into(),
                        render_fx::OVERLAY_FPS.to_string(),
                    ]);
                }
                if *kind == "card" {
                    argv.extend(["-framerate".into(), crate::produce_cards::bake_fps_arg()]);
                }
                argv.push("-i".into());
                argv.push(path.to_string());
            }
            (_, None) => {}
        }
        filter_inputs += 1;
    }
    // Spoken lines go after everything the picture reads, so indices only append (§5).
    let voice_base = argv.iter().filter(|arg| *arg == "-i").count();
    for take in &clip.voice_files {
        argv.extend(["-i".into(), take.clone()]);
    }
    let shift_base = voice_base + clip.voice_files.len();
    let own_file = inputs
        .first()
        .and_then(|(_, path)| *path)
        .unwrap_or_default();
    let pieces = if own_file.is_empty() {
        Vec::new()
    } else {
        shift_pieces(clip, seek)
    };
    argv.extend(shift_inputs(&pieces, own_file));
    let video = video_graph(clip, settings, burned, voice_base);
    let audio = audio_graph(clip, settings, voice_base, shift_base, &pieces);
    argv.extend([
        "-filter_complex".into(),
        format!("{video};{audio}"),
        // The graph's labelled outputs ARE the clip: ffmpeg maps only unlabelled outputs by itself.
        "-map".into(),
        "[v]".into(),
        "-map".into(),
        "[a]".into(),
    ]);
    argv.extend(codec_args(settings));
    if clip.frames > 0 {
        argv.extend(["-fps_mode".into(), "cfr".into()]);
        argv.extend([
            "-c:a".into(),
            CLIP_AUDIO_CODEC.into(),
            "-ac".into(),
            if settings.mono { "1" } else { "2" }.into(),
            "-frames:v".into(),
            clip.frames.to_string(),
        ]);
        argv.push(out.display().to_string());
        let _ = filter_inputs;
        return argv;
    }
    argv.extend(frame_rate_args(frame_rate_name(settings.frame_rate)));
    argv.extend([
        "-c:a".into(),
        audio_codec(settings.container).into(),
        "-b:a".into(),
        format!("{}k", settings.audio_kbps),
        "-ac".into(),
        if settings.mono { "1" } else { "2" }.into(),
    ]);
    // §5: the length goes on the output; before `-i` it would trim what the filters were built from.
    if let Some(limit) = output_limit(clip) {
        argv.extend(["-t".into(), limit]);
    }
    argv.push(out.display().to_string());
    let _ = filter_inputs;
    argv
}

fn video_graph(
    clip: &Clip,
    settings: &Produce,
    burned: Option<&str>,
    first_after: usize,
) -> String {
    let chain = video_chain(clip, settings, burned).join(",");
    let overlays =
        crate::produce_fx_chain::for_clip(clip, &clip.fx, clip.src, &clip.scratch).overlays;
    if overlays.is_empty() {
        return format!("[0:v]{chain}[v]");
    }
    let mut graph = format!("[0:v]{chain}[b0]");
    let first = first_after - overlays.len();
    let last = overlays.len() - 1;
    for (index, overlay) in overlays.iter().enumerate() {
        let out = if index == last {
            "v".to_string()
        } else {
            format!("b{}", index + 1)
        };
        graph.push_str(&format!(
            ";[{input}:v]{prep}[o{index}];[b{index}][o{index}]{place}[{out}]",
            input = first + index,
            prep = overlay.prep.join(","),
            place = overlay.place,
        ));
    }
    graph
}

pub const JOIN_MISMATCH: &str =
    "!!! the join is a stream copy and cannot mix sizes, so the video breaks \
at this clip";

pub fn concat_list(stems: &[String]) -> String {
    stems
        .iter()
        .map(|stem| crate::subprocess::concat_entry(stem))
        .collect::<Vec<String>>()
        .join("\n")
}

/// S6: `-c copy`, since re-encoding the joined file would add a second generation of loss.
pub fn join_command(list: &std::path::Path, out: &std::path::Path) -> Vec<String> {
    vec![
        "ffmpeg".into(),
        "-f".into(),
        "concat".into(),
        "-safe".into(),
        "0".into(),
        "-i".into(),
        list.display().to_string(),
        "-c".into(),
        "copy".into(),
        out.display().to_string(),
    ]
}

pub const JOINING: &str = "joining";

/// S7: late, so the encoder never idles behind the LLM gate.
pub fn translate_log(lines: usize, language: &str) -> String {
    format!(">>> subtitles: translating {lines} lines into {language}")
}

/// S8: resample first so `loudnorm`'s two passes see a constant rate.
pub const LOUDNORM: &str = "aresample=async=1:first_pts=0,loudnorm=I=-14:TP=-1.5:LRA=11";

pub const AAC_PRIMING_SAMPLES: u32 = 1024;

/// S8: an MP4 has no edit list ([`MP4_START_FLAGS`]), so its AAC priming is trimmed; Matroska and WebM record it.
pub fn mux_audio_filter(container: project::Container) -> String {
    match container {
        project::Container::Mp4 => format!(
            "{LOUDNORM},aresample=48000,atrim=start_sample={AAC_PRIMING_SAMPLES},asetpts=PTS-STARTPTS"
        ),
        _ => LOUDNORM.to_string(),
    }
}

pub const MP4_STREAM_FLAGS: [&str; 2] = ["-movflags", "+faststart+negative_cts_offsets"];

// No edit list, so players cannot read the start offset two ways (browsers and VLC disagree).
pub const MP4_START_FLAGS: [&str; 2] = ["-use_editlist", "0"];

pub const SEEK_FLAG: &str = "-ss";

pub fn mux_command(
    video: &std::path::Path,
    audio: &std::path::Path,
    srt_tracks: &[(&str, &std::path::Path)],
    settings: &Produce,
    out: &std::path::Path,
    languages: &[crate::roles::Language],
) -> Vec<String> {
    let (_, subtitles) = crate::produce_screen::apply_container_rules(
        settings.container,
        settings.codec,
        settings.subtitles,
    );
    let mut argv = vec!["ffmpeg".into(), "-i".into(), video.display().to_string()];
    let audio_input = if audio == video {
        0
    } else {
        argv.extend(["-i".into(), audio.display().to_string()]);
        1
    };
    let tracks: &[(&str, &std::path::Path)] = if subtitles == Subtitles::TrackInFile {
        srt_tracks
    } else {
        &[]
    };
    let first_track = audio_input + 1;
    for (_, path) in tracks {
        argv.extend(["-i".into(), path.display().to_string()]);
    }
    argv.extend([
        "-map".into(),
        "0:v".into(),
        "-map".into(),
        format!("{audio_input}:a"),
        "-c:v".into(),
        "copy".into(),
        "-af".into(),
        mux_audio_filter(settings.container),
        "-ar".into(),
        "48000".into(),
        "-c:a".into(),
        audio_codec(settings.container).into(),
        "-b:a".into(),
        format!("{}k", settings.audio_kbps),
        "-ac".into(),
        if settings.mono { "1" } else { "2" }.into(),
    ]);
    for (index, (code, _)) in tracks.iter().enumerate() {
        let (tag, name) = crate::produce_details::language_tag(code, languages);
        argv.extend([
            "-map".into(),
            format!("{}:0", first_track + index),
            "-c:s".into(),
            subtitle_codec(settings.container).into(),
            format!("-metadata:s:s:{index}"),
            format!("language={tag}"),
            format!("-metadata:s:s:{index}"),
            format!("title={name}"),
        ]);
    }
    if settings.container == project::Container::Mp4 {
        argv.extend(MP4_STREAM_FLAGS.iter().map(|flag| flag.to_string()));
        argv.extend(MP4_START_FLAGS.iter().map(|flag| flag.to_string()));
    }
    argv.push(out.display().to_string());
    argv
}

/// 08 F5.3 S2b: the finished video with its subtitle tracks set again; picture and sound copied, nothing encoded.
pub fn retrack_command(
    video: &std::path::Path,
    tracks: &[(&str, &std::path::Path)],
    settings: &Produce,
    out: &std::path::Path,
    languages: &[crate::roles::Language],
) -> Vec<String> {
    let mut argv = vec!["ffmpeg".into(), "-i".into(), video.display().to_string()];
    for (_, path) in tracks {
        argv.extend(["-i".into(), path.display().to_string()]);
    }
    argv.extend([
        "-map".into(),
        "0:v".into(),
        "-map".into(),
        "0:a".into(),
        "-c:v".into(),
        "copy".into(),
    ]);
    argv.extend(["-c:a".into(), "copy".into()]);
    for (index, (code, _)) in tracks.iter().enumerate() {
        let (tag, name) = crate::produce_details::language_tag(code, languages);
        argv.extend([
            "-map".into(),
            format!("{}:0", index + 1),
            "-c:s".into(),
            subtitle_codec(settings.container).into(),
            format!("-metadata:s:s:{index}"),
            format!("language={tag}"),
            format!("-metadata:s:s:{index}"),
            format!("title={name}"),
        ]);
    }
    if settings.container == project::Container::Mp4 {
        argv.extend(MP4_STREAM_FLAGS.iter().map(|flag| flag.to_string()));
        argv.extend(MP4_START_FLAGS.iter().map(|flag| flag.to_string()));
    }
    argv.push(out.display().to_string());
    argv
}

pub fn subtitle_codec(container: project::Container) -> &'static str {
    match container {
        project::Container::Mp4 => "mov_text",
        _ => "srt",
    }
}

pub fn no_subtitle_cue_log() -> &'static str {
    "!!! nothing to put in a subtitle: no narration, and no speech in the clips"
}

/// S9: the two files beside the video for one language; the session's own language carries no code.
pub fn sidecar_names(stem: &str, language: Option<&str>) -> [String; 2] {
    let stem = match language {
        Some(code) => format!("{stem}.{code}"),
        None => stem.to_string(),
    };
    [format!("{stem}.srt"), format!("{stem}.vtt")]
}

pub fn sidecar_log(stem: &str, language: Option<&str>) -> String {
    let [srt, _] = sidecar_names(stem, language);
    format!(">>> subtitles: {srt} and .vtt")
}

/// S10: only the run that made the file writes the stamp; a ▶ that encoded nothing would hide a stale render.
pub fn stamp_written(encoded: bool, failed: bool) -> bool {
    encoded && !failed
}

pub const STAGE_DONE: &str = "done";

pub fn finished_log(file: &str, seconds: f64, size: &str) -> String {
    format!(">>> {file}  ({size}, took {seconds:.1} s)")
}

pub fn failure_log() -> &'static str {
    "production failed \u{2014} see log"
}

pub fn stopped_log() -> &'static str {
    "production stopped"
}
