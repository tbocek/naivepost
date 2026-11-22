//! §F3.9 / §F3.10 / §F3.11 — the ✐ Captions, ⏩ Speeds and ✨ Decorations passes that run AFTER the cut, and
//! the policy switch each one reads before it is asked. Split out of `window.rs`, which is past its size budget;
//! its doors are re-exported through `window`. None of them has a control: F3.9-F3.11 are jobs of the run after
//! the cut (`cut_suggest_land` → `cut_suggest_passes::run_after_cut`), not buttons on the run bar.

use crate::cut_play;
use crate::hand_edit;
use crate::policy;

use adw::prelude::*;

use crate::ui::window as ui;
use crate::ui::window::refresh_effects_lane;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// F3.9 S4's second door: what the model answered for one batch.
pub struct CaptionBatch {
    /// `(clip number, length)` for the clips this batch was about, in clip order.
    pub clips: Vec<(u32, f64)>,
    /// What came back: the `add_caption` calls, before any validation.
    pub calls: Vec<crate::cut_captions::Call>,
}

/// F3.10's wording — the name the job is called by in the log.
#[allow(dead_code)]
pub const SPEEDS_PASS_LABEL: &str = "\u{23e9} Speeds";

/// What the three passes read off the window before they run, so their walks need nothing else from it and can
/// run on a worker (§03-shell §1, "The window thread never waits"): the policy whose switches gate them, the User
/// Context their briefs carry, the project folder they ask from, and the sources the captions' words come from.
#[derive(Debug, Clone)]
pub struct PassInputs {
    pub policy: crate::project::Policy,
    pub context: String,
    pub tree: Option<crate::layout::Tree>,
    pub sources: Vec<String>,
    /// The recording on each camera row (index = row), read on the window thread: what the decorations brief names a
    /// clip's camera by.
    pub cameras: Vec<String>,
    /// The cameras whose own sound is off, for the sync check (05 F2.16): each one's file, clock and row.
    pub sync_cameras: Vec<crate::sync_check::Camera>,
}

/// Read [`PassInputs`] off the window, on the window thread.
pub fn pass_inputs() -> PassInputs {
    PassInputs {
        policy: crate::ui::window_policy::live_session_policy(),
        context: ui::user_context(),
        tree: ui::narrate_session_tree(),
        // The talk's recordings: a clip from elsewhere has no words to caption.
        sources: ui::session_handle().borrow().talk_paths(),
        cameras: camera_names(),
        sync_cameras: sync_cameras(),
    }
}

/// 05 F2.16: every footage recording whose own sound is off — its picture plays against another recording's sound,
/// which is where the two can run out of step — with its file, the session second its file starts at (less the hand
/// shift that slides it) and the camera row it is shown from. Read on the window thread.
fn sync_cameras() -> Vec<crate::sync_check::Camera> {
    let Some((root, dir)) = crate::ui::cut_session::open_roots() else {
        return Vec::new();
    };
    let project = crate::ui::window_narrate::live_project();
    let recordings = crate::ui::cut_folds::page_recordings();
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let rows = crate::timeline::rows_for(&recordings, &cut_);
    project
        .sources
        .iter()
        .filter(|source| source.footage && source.sound_off)
        .filter_map(|source| {
            let stem = crate::audio_task::source_lane(&source.path);
            let (recording, row) = recordings
                .iter()
                .zip(&rows)
                .find(|(recording, _)| recording.base == stem)?;
            Some(crate::sync_check::Camera {
                file: crate::layout::resolve(&root, &dir, &source.path),
                start: recording.start - crate::timeline::shift_of(&cut_, &recording.base),
                row: *row as i32,
                stem,
            })
        })
        .collect()
}

/// 05 F2.16: the sync check over `cut_`, on a worker: each camera measured, and an audio shift placed only where its
/// picture is off its sound. One line per camera to the log; the status says how many were shifted.
pub fn walk_sync(inputs: &PassInputs, cut_: &crate::cut::Cut) -> PassOut {
    let Some(tree) = inputs.tree.as_ref() else {
        return PassOut {
            said: String::new(),
            cut: None,
        };
    };
    let people = crate::who::read(tree)
        .map(|who| who.people)
        .unwrap_or_default();
    let said = crate::textfmt::read_session(&tree.session_tsv()).unwrap_or_default();
    let ffmpeg = crate::produce_upload_media::ffmpeg_program();
    let (checked, lines) = crate::sync_check::check(
        tree,
        cut_,
        &inputs.sync_cameras,
        &people,
        &said,
        &ffmpeg,
        &crate::cancel_leg::cancel_check_now(),
    );
    for line in &lines {
        ui::log_line(line);
    }
    let shifted = lines
        .iter()
        .filter(|line| line.contains(" — shifted "))
        .count();
    PassOut {
        said: crate::sync_check::summary(inputs.sync_cameras.len(), shifted),
        cut: (checked != *cut_).then_some(checked),
    }
}

/// The recording each camera row shows (row = index), by the page's own row rule; a row with none is "".
fn camera_names() -> Vec<String> {
    let recordings = crate::ui::cut_folds::page_recordings();
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let rows = crate::timeline::rows_for(&recordings, &cut_);
    let count = rows.iter().max().map_or(0, |row| row + 1);
    (0..count)
        .map(|row| {
            recordings
                .iter()
                .zip(&rows)
                .find(|(_, on)| **on == row)
                .map(|(recording, _)| recording.base.clone())
                .unwrap_or_default()
        })
        .collect()
}

/// Where a pass's walk ended: the sentence for the status line, and the cut to write when it placed something.
#[derive(Debug, Clone)]
pub struct PassOut {
    pub said: String,
    pub cut: Option<crate::cut::Cut>,
}

/// Land one pass's walk on the window: what it did to `over`, the cut it was asked over, put onto the cut on screen
/// (`cut_suggest_passes::onto`, 05 F2.14), written and recorded as its own undo step (one ↶ takes the whole pass back),
/// the effects lane redrawn, the sentence on the status line. A pass whose work would overwrite a hand edit is not
/// placed: its sentence goes on the status line and once in the log, and is returned.
pub fn land_pass(
    window: &adw::ApplicationWindow,
    over: &crate::cut::Cut,
    out: &PassOut,
) -> Option<String> {
    let mut said = out.said.clone();
    let mut refused = None;
    if let Some(left) = &out.cut {
        match crate::cut_suggest_passes::onto(&ui::newest_review_cut(), over, left) {
            Ok(cut_) => {
                ui::save_insert_cut(&cut_);
                ui::record_edit(window, &cut_);
                refresh_effects_lane(window);
            }
            Err(why) => {
                ui::log_line(&format!(">>> {why}"));
                said = why.clone();
                refused = Some(why);
            }
        }
    }
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(&said);
    }
    refused
}

/// F3.9 S1–S6: run the captions pass over this window's newest cut and say what happened.
pub fn run_captions_pass(window: &adw::ApplicationWindow) -> String {
    let inputs = pass_inputs();
    let over = ui::newest_review_cut();
    let out = walk_captions(&inputs, &over);
    land_pass(window, &over, &out);
    out.said
}

/// The captions pass over `cut_`, asking for real, with nothing read off the window: what a worker runs.
pub fn walk_captions(inputs: &PassInputs, cut_: &crate::cut::Cut) -> PassOut {
    if !policy::pass_runs(&inputs.policy, policy::Pass::Captions) {
        return PassOut {
            said: "captions are off \u{2014} the context ruled them out".to_string(),
            cut: None,
        };
    }
    // The clips the pass asks about are the KEPT runs of the cut, numbered from 1 in play order: the model is
    // shown one clip at a time and cannot know where it sits in the session, which is why it answers in offsets
    // and this module turns those into seconds (`spec/00-principles.md`).
    let runs = cut_play::kept_runs(&cut_.segs);
    if runs.is_empty() {
        return PassOut {
            said: "nothing kept to caption".to_string(),
            cut: None,
        };
    }
    let ranges = crate::cut_captions::batches(runs.len());
    let mut placed_total = 0usize;
    let mut skipped_ranges: Vec<String> = Vec::new();
    let mut cut_ = cut_.clone();
    for (first, last) in ranges {
        let count = (last - first + 1) as usize;
        let clips: Vec<(u32, f64)> = runs
            .iter()
            .skip((first - 1) as usize)
            .take(count)
            .map(|(start, end)| ((first..=last).next().unwrap_or(first), *end - *start))
            .enumerate()
            .map(|(i, (_, length))| (first + i as u32, length))
            .collect();
        let numbers: Vec<u32> = clips.iter().map(|(n, _)| *n).collect();
        let placed_clips = crate::cut_captions::clips_on_the_session(&runs, &numbers);
        let mut accepted: Option<Vec<crate::cut::Fx>> = None;
        for runs_so_far in 1..=2u32 {
            let reply = ask_captions(inputs, &clips, &runs, runs_so_far);
            match crate::cut_captions::place(&placed_clips, &reply) {
                crate::cut_captions::Reply::Accepted(fx) => {
                    accepted = Some(fx);
                    break;
                }
                crate::cut_captions::Reply::Rejected(problem) => {
                    ui::log_line(&format!(">>> captions: {problem}"));
                    // `retries(runs)` says whether another round is owed: true after ONE rejection only.
                    if !crate::cut_captions::retries(runs_so_far) {
                        break;
                    }
                }
            }
        }
        match accepted {
            Some(fx) => {
                placed_total += fx.len();
                cut_.fx.extend(fx);
            }
            None => skipped_ranges.push(format!("{first}\u{2013}{last}")),
        }
    }
    let changed = placed_total > 0 || !skipped_ranges.is_empty();
    let mut said = format!("{} caption(s) placed", placed_total);
    for range in skipped_ranges {
        // §F3.9's own sentence, verbatim, once per batch that would not answer.
        let (a, b) = range.split_once('\u{2013}').unwrap_or(("0", "0"));
        let line = crate::cut_captions::skipped(a.parse().unwrap_or(0), b.parse().unwrap_or(0));
        ui::log_line(&line);
        said.push_str(" \u{2014} ");
        said.push_str(&line);
    }
    PassOut {
        said,
        cut: changed.then_some(cut_),
    }
}

/// F3.9 S2/S3: ask one batch of clips of the model, over HTTP at the address the settings hold
/// (re-read per call).
fn ask_captions(
    inputs: &PassInputs,
    clips: &[(u32, f64)],
    runs: &[(f64, f64)],
    attempt: u32,
) -> Vec<crate::cut_captions::Call> {
    let Some(tree) = inputs.tree.as_ref() else {
        ui::log_line("!!! captions: no project folder to read words from -- nothing asked");
        return Vec::new();
    };
    let (words, times) = hand_edit::session_words(tree, &inputs.sources);
    let offsets = crate::captions_ask::offsets_in_clips(runs, &words, &times);
    let asked = crate::captions_ask::ask(
        tree,
        &inputs.context,
        clips,
        &offsets,
        attempt,
        &crate::cancel_leg::cancel_check_now(),
    );
    if asked.failed {
        ui::log_line(&format!("!!! captions: {reason}", reason = asked.reason));
    }
    asked.calls
}
/// F3.9 S4/S5/S6 with a scripted reply: the same route the pass takes, minus the telephone.
pub fn run_captions_pass_with_reply(
    window: &adw::ApplicationWindow,
    batches: &[CaptionBatch],
) -> String {
    if !policy::pass_runs(
        &crate::ui::window_policy::live_session_policy(),
        policy::Pass::Captions,
    ) {
        return "captions are off \u{2014} the context ruled them out".to_string();
    }
    let mut placed_total = 0usize;
    let mut skipped_ranges: Vec<(u32, u32)> = Vec::new();
    let mut cut_ = ui::newest_review_cut();
    for batch in batches {
        let (first, last) = (
            batch.clips.first().map(|(n, _)| *n).unwrap_or(0),
            batch.clips.last().map(|(n, _)| *n).unwrap_or(0),
        );
        // The batch names its clips by number and length; where they are is the cut's own kept runs, as the live pass reads them.
        let numbers: Vec<u32> = batch.clips.iter().map(|(n, _)| *n).collect();
        let placed_clips = crate::cut_captions::clips_on_the_session(
            &crate::cut_play::kept_runs(&cut_.segs),
            &numbers,
        );
        let mut accepted: Option<Vec<crate::cut::Fx>> = None;
        for runs_so_far in 1..=2u32 {
            match crate::cut_captions::place(&placed_clips, &batch.calls) {
                crate::cut_captions::Reply::Accepted(fx) => {
                    accepted = Some(fx);
                    break;
                }
                crate::cut_captions::Reply::Rejected(problem) => {
                    ui::log_line(&format!(">>> captions: {problem}"));
                    if !crate::cut_captions::retries(runs_so_far) {
                        break;
                    }
                }
            }
        }
        match accepted {
            Some(fx) => {
                placed_total += fx.len();
                cut_.fx.extend(fx);
            }
            None => skipped_ranges.push((first, last)),
        }
    }
    if placed_total > 0 || !skipped_ranges.is_empty() {
        ui::save_insert_cut(&cut_);
        ui::record_edit(window, &cut_);
        refresh_effects_lane(window);
    }
    let mut said = format!("{} caption(s) placed", placed_total);
    for (a, b) in skipped_ranges {
        let line = crate::cut_captions::skipped(a, b);
        ui::log_line(&line);
        said.push_str(" \u{2014} ");
        said.push_str(&line);
    }
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(&said);
    }
    said
}
/// F3.9: set this session's captions gate directly, the same way `set_marking_pass` sets its switch.
pub fn set_captions_pass_for_test(on: bool) {
    if let Some(session) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    {
        session.borrow_mut().policy.captions_pass.value = on;
    }
}
/// F3.10: move this session's speeds gate directly, the way [`set_captions_pass_for_test`] moves its own.
pub fn set_speeds_pass_for_test(on: bool) {
    if let Some(session) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    {
        session.borrow_mut().policy.speed_pass.value = on;
    }
}
/// F3.11: move this session's decorations gate directly, the way [`set_captions_pass_for_test`] moves its own.
pub fn set_decorations_pass_for_test(on: bool) {
    if let Some(session) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    {
        session.borrow_mut().policy.decorations_pass.value = on;
    }
}
