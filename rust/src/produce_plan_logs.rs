//! §08-produce#6 bullet 1: the clip-planning log lines said by the render; wordings in [`crate::produce_details`].
//! Walks the same sped segment list [`crate::produce_render::plan_clips`] gets, so "clip 7" is the same clip.

use crate::cut::Seg;
use crate::effect_overlap;
use crate::narration::Entry;
use crate::produce_details as details;
use crate::produce_read_head;
use crate::produce_render as render;

pub struct Doors<'a> {
    /// Filmed spans; empty means no tape anywhere.
    pub runs: &'a [(f64, f64)],
    /// The footage row's name for footage and `copy:`, the asset's own for an insert.
    pub base_of: &'a dyn Fn(&Seg) -> String,
    /// A line with no wav is §6's "no synthesis for a line".
    pub wav_of: &'a dyn Fn(&Entry) -> Option<std::path::PathBuf>,
    /// Asked with the cut's own spelling.
    pub exists: &'a dyn Fn(&str) -> bool,
}

/// The seconds kept when the clip's filmed run ends before the clip does; a clip in no run is not "shortened".
fn kept_length(seg: &Seg, runs: &[(f64, f64)]) -> Option<f64> {
    let (_, end) = runs
        .iter()
        .find(|(start, end)| *start <= seg.s + 1e-6 && seg.s < *end)?;
    (seg.e > end + 1e-6).then(|| end - seg.s)
}

/// In clip-number order; `segs` is the sped list `plan_clips` saw, `entries` the lines in playing order.
pub fn refusals(
    segs: &[Seg],
    fx_for: impl Fn(&Seg) -> Vec<crate::cut::Fx>,
    entries: &[Entry],
    doors: &Doors,
) -> Vec<String> {
    let mut logs: Vec<String> = Vec::new();
    for (index, seg) in segs.iter().enumerate() {
        let no = index + 1;
        let fx = effect_overlap::drawn_on_scene(&fx_for(seg), seg);
        let on_screen = crate::narrate_pass::on_screen(seg);
        // Skip the drops plan_clips already named: one failure, one line, same clip number.
        let missing_asset =
            !seg.ins.is_empty() && !seg.ins.starts_with("copy:") && !(doors.exists)(&seg.ins);
        if missing_asset || on_screen < crate::tools::cutpass::MIN_CLIP_SECONDS {
            continue;
        }
        // A pasted stretch is read from the seconds it was copied from, not where it was pasted.
        let read = seg.copy_seconds().map_or_else(
            || seg.clone(),
            |from| crate::cut::Seg {
                s: from,
                e: from + on_screen,
                ..seg.clone()
            },
        );
        let seg = &read;
        let on_tape = produce_read_head::on_recording(seg, doors.runs);
        let base = (doors.base_of)(seg);
        let copied = seg.ins.starts_with("copy:");
        let shortened = kept_length(seg, doors.runs);

        // Session seconds with no file behind them decode to nothing.
        if copied && !on_tape {
            logs.push(details::copy_in_no_recording_log(no, seg.s));
            continue;
        }
        if copied && shortened.is_some() {
            logs.push(details::copy_past_end_log(
                no,
                &base,
                shortened.unwrap_or(0.0),
            ));
        }
        if !copied && seg.ins.is_empty() && !on_tape {
            logs.push(details::sound_in_no_recording_log(no, seg.s));
        }
        if !copied && seg.ins.is_empty() && shortened.is_some() {
            logs.push(details::sound_past_end_log(
                no,
                &base,
                shortened.unwrap_or(0.0),
            ));
        }
        // An insert keeps the sound that ran beneath it; with no tape there is nothing to keep.
        if !seg.ins.is_empty() && !copied && crate::cut_hear::footage_sound_heard(seg) && !on_tape {
            logs.push(details::insert_plays_silent_log(no));
        }
        // A freeze needs one real frame.
        for stop in fx.iter().filter(|e| crate::fx_record::is_stop(e)) {
            if !instant_on_tape(stop.t, doors.runs) {
                logs.push(details::stop_in_no_recording_log(stop.t));
            }
        }
        // A card or held frame has no session span, so its line is matched by exact bounds (§6).
        if !seg.ins.is_empty() && !entries.iter().any(|line| line_matches(line, seg)) {
            logs.push(details::no_entry_keeps_own_audio_log(no, seg.s));
        }
        if entries
            .iter()
            .filter(|line| line_matches(line, seg))
            .any(|line| !has_take(doors, line))
        {
            logs.push(details::captioned_only_log(no));
        }
        if camera_moves(&fx, seg, on_screen) {
            logs.push(details::fixed_rate_log(
                &format!("clip {no}"),
                details::fixed_rate(),
            ));
        }
    }
    logs
}

/// The half-overlap rule for a line with a session span; exact bounds for a card or held frame (§6).
fn line_matches(line: &Entry, seg: &Seg) -> bool {
    render::matches(line, seg) || details::bounds_match(line.s, line.e, seg.s, seg.e)
}

/// An empty line was silenced on purpose, so it is not §6's "no synthesis for a line".
fn has_take(doors: &Doors, line: &Entry) -> bool {
    if line.text.trim().is_empty() {
        return false;
    }
    (doors.wav_of)(line).is_some_and(|wav| wav.is_file())
}

/// A run that contains the instant, not one that grazes its edge.
fn instant_on_tape(at: f64, runs: &[(f64, f64)]) -> bool {
    runs.iter().any(|(start, end)| *start <= at && at < *end)
}

/// `zoompan` samples a fixed grid: the clip carries a zoom whose rectangle differs from the settled frame.
fn camera_moves(fx: &[crate::cut::Fx], _seg: &Seg, _on_screen: f64) -> bool {
    fx.iter()
        .filter(|e| e.effect_kind() == Some(crate::cut::EffectKind::Zoom))
        .any(|zoom| zoom.cx.is_some() || zoom.cy.is_some() || zoom.hf.is_some())
}
