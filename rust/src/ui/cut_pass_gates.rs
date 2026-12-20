//! §F3.9 / §F3.10 / §F3.11 — the Captions, Speeds and Decorations passes that run after the cut, and the policy
//! switch each reads. No controls: they are jobs of the run after the cut, not run-bar buttons.

use crate::cut_play;
use crate::hand_edit;
use crate::policy;

use crate::ui::clip_pass;
use crate::ui::window as ui;
use crate::ui::window::refresh_effects_lane;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub struct CaptionBatch {
    /// `(clip number, length)`, in clip order.
    pub clips: Vec<(u32, f64)>,
    pub calls: Vec<crate::cut_captions::Call>,
}

/// Read off the window so the walks can run on a worker (§03-shell §1, "The window thread never waits").
#[derive(Debug, Clone)]
pub struct PassInputs {
    pub policy: crate::project::Policy,
    pub context: String,
    pub tree: Option<crate::layout::Tree>,
    pub sources: Vec<String>,
    /// Index = row, read on the window thread: what the decorations brief names a clip's camera by.
    pub cameras: Vec<String>,
    pub sync_cameras: Vec<crate::sync_check::Camera>,
}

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

/// 05 F2.16: footage whose picture plays against another recording's sound. Read on the window thread.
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
        .enumerate()
        .filter(|(index, source)| {
            source.footage && !crate::sources::heard_by(&project, *index).is_empty()
        })
        .filter_map(|(_, source)| {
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

/// 05 F2.16: an audio shift is placed only where a camera's picture is off its sound; one log line per camera.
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

#[derive(Debug, Clone)]
pub struct PassOut {
    pub said: String,
    pub cut: Option<crate::cut::Cut>,
}

/// Put onto the cut on screen (`cut_suggest_passes::onto`, 05 F2.14) as its own undo step. A pass whose work would
/// overwrite a hand edit is not placed: its sentence goes on the status line and once in the log.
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
    crate::ui::widgets::say(window, &said);
    refused
}

pub fn run_captions_pass(window: &adw::ApplicationWindow) -> String {
    clip_pass::run(window, walk_captions)
}

pub fn walk_captions(inputs: &PassInputs, cut_: &crate::cut::Cut) -> PassOut {
    if let Some(off) = clip_pass::ruled_out(&inputs.policy, policy::Pass::Captions) {
        return clip_pass::unchanged(off);
    }
    // The kept runs, numbered from 1 in play order: the model sees one clip at a time, so it answers in offsets that
    // this module turns into seconds.
    let runs = cut_play::kept_runs(&cut_.segs);
    if runs.is_empty() {
        return clip_pass::unchanged("nothing kept to caption".to_string());
    }
    let mut placed = Placed::default();
    let mut cut_ = cut_.clone();
    for (first, last) in crate::cut_captions::batches(runs.len()) {
        let clips: Vec<(u32, f64)> = runs
            .iter()
            .skip((first - 1) as usize)
            .take((last - first + 1) as usize)
            .enumerate()
            .map(|(i, (start, end))| (first + i as u32, end - start))
            .collect();
        let accepted = caption_rounds(&runs, &clips, &|attempt| {
            ask_captions(inputs, &clips, &runs, attempt)
        });
        placed.take(&mut cut_, accepted, (first, last));
    }
    PassOut {
        said: placed.said(),
        cut: placed.changed().then_some(cut_),
    }
}

/// What the batches of one captions pass came to: the captions put on the cut and the clip ranges left without.
#[derive(Default)]
struct Placed {
    captions: usize,
    skipped: Vec<(u32, u32)>,
}

impl Placed {
    fn take(
        &mut self,
        cut_: &mut crate::cut::Cut,
        accepted: Option<Vec<crate::cut::Fx>>,
        range: (u32, u32),
    ) {
        match accepted {
            Some(fx) => {
                self.captions += fx.len();
                cut_.fx.extend(fx);
            }
            None => self.skipped.push(range),
        }
    }

    /// A skipped range is a step too: its sentence is the pass's news.
    fn changed(&self) -> bool {
        self.captions > 0 || !self.skipped.is_empty()
    }

    /// Each skipped range is said in the sentence and once in the log.
    fn said(&self) -> String {
        let mut said = format!("{} caption(s) placed", self.captions);
        for (first, last) in &self.skipped {
            let line = crate::cut_captions::skipped(*first, *last);
            ui::log_line(&line);
            said.push_str(" \u{2014} ");
            said.push_str(&line);
        }
        said
    }
}

/// Two rounds at most (F3.9): a rejected reply is logged and asked once more; `None` when neither was taken.
fn caption_rounds(
    runs: &[(f64, f64)],
    clips: &[(u32, f64)],
    reply: &dyn Fn(u32) -> Vec<crate::cut_captions::Call>,
) -> Option<Vec<crate::cut::Fx>> {
    let numbers: Vec<u32> = clips.iter().map(|(n, _)| *n).collect();
    let placed_clips = crate::cut_captions::clips_on_the_session(runs, &numbers);
    for attempt in 1..=2u32 {
        match crate::cut_captions::place(&placed_clips, &reply(attempt)) {
            crate::cut_captions::Reply::Accepted(fx) => return Some(fx),
            crate::cut_captions::Reply::Rejected(problem) => {
                ui::log_line(&format!(">>> captions: {problem}"));
                if !crate::cut_captions::retries(attempt) {
                    break;
                }
            }
        }
    }
    None
}

/// F3.9 S2/S3: over HTTP at the address the settings hold (re-read per call).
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
    if let Some(off) = clip_pass::ruled_out(
        &crate::ui::window_policy::live_session_policy(),
        policy::Pass::Captions,
    ) {
        return off;
    }
    let mut placed = Placed::default();
    let mut cut_ = ui::newest_review_cut();
    for batch in batches {
        let range = (
            batch.clips.first().map(|(n, _)| *n).unwrap_or(0),
            batch.clips.last().map(|(n, _)| *n).unwrap_or(0),
        );
        let runs = cut_play::kept_runs(&cut_.segs);
        let accepted = caption_rounds(&runs, &batch.clips, &|_| batch.calls.clone());
        placed.take(&mut cut_, accepted, range);
    }
    if placed.changed() {
        ui::save_insert_cut(&cut_);
        ui::record_edit(window, &cut_);
        refresh_effects_lane(window);
    }
    let said = placed.said();
    crate::ui::widgets::say(window, &said);
    said
}

fn set_pass_for_test(
    on: bool,
    pass: fn(&mut crate::project::Policy) -> &mut crate::project::Field<bool>,
) {
    if let Some(session) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    {
        pass(&mut session.borrow_mut().policy).value = on;
    }
}
pub fn set_captions_pass_for_test(on: bool) {
    set_pass_for_test(on, |policy| &mut policy.captions_pass);
}
pub fn set_speeds_pass_for_test(on: bool) {
    set_pass_for_test(on, |policy| &mut policy.speed_pass);
}
pub fn set_decorations_pass_for_test(on: bool) {
    set_pass_for_test(on, |policy| &mut policy.decorations_pass);
}
