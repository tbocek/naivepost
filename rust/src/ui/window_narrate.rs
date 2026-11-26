//! F4.1 ▶ Write and speak — the window seam of one narration run; decisions and sentences are `narrate_run`'s.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::layout;
use crate::narrate_data;
use crate::narrate_details;
use crate::narrate_run::{
    self, JOBS, JOB_NARRATION, JOB_SPEAKING, SPEAKING_STATUS, STAGE_THINKING,
};
use crate::narration::{self, Narration};
use crate::project::Project;
use crate::run;
use crate::runqueue;
use crate::ui::narrate_run_speak as narrate_speak;
use crate::ui::window as ui;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// S1: whether this press of ▶ is refused, and with which sentence ([`narrate_run::refuse`] owns the order).
pub fn refuse_narrate_run() -> Option<String> {
    refuse_narrate_run_with_busy(narrate_bar_busy())
}

/// With `busy` handed in: the shell's ▶ forwards here after `start_run` put this press's own run in the bar.
pub fn refuse_narrate_run_with_busy(busy: bool) -> Option<String> {
    let tree = narrate_session_tree();
    let has_cut = tree
        .as_ref()
        .and_then(|tree| cut::load(tree).ok())
        .is_some_and(|cut_| !cut_.segs.is_empty());
    let has_timeline = tree
        .as_ref()
        .is_some_and(|tree| tree.session_tsv().is_file());
    narrate_run::refuse(busy, has_cut, has_timeline)
}

pub(crate) fn narrate_bar_busy() -> bool {
    WINDOW_PAGE
        .with(|WindowPage { run_bars: bars, .. }| bars.borrow().last().cloned())
        .is_some_and(|bar| {
            let bar = bar.borrow();
            run::controls(&bar.running, None).icon == run::PAUSE_ICON
        })
}

pub fn narrate_session_tree() -> Option<layout::Tree> {
    // This window's own folder first: `session_tree()` resolves from the cwd the last window pinned.
    if let Some(Some(tree)) = crate::ui::window_line_step::last_session_tree() {
        return Some(tree);
    }
    crate::narrate_preview_media::session_tree()
}

/// F4.1 S1–S7 (§F4.2: three attempts at most); returns a refusal's sentence, or empty when the run goes on.
pub fn press_narrate_run(window: &adw::ApplicationWindow) -> String {
    let project = live_project();
    // A bar already holding a run means this press opened it (shell's ▶ forwards after `start_run`): not "busy".
    let opened_by_this_press = bar_is_running();
    let reason = if opened_by_this_press {
        refuse_narrate_run_with_busy(false)
    } else {
        refuse_narrate_run()
    };
    if let Some(reason) = reason {
        if opened_by_this_press {
            crate::ui::run_close::close_window_run();
            repaint_play_button(window);
        }
        say_on_status(window, &reason);
        return reason;
    }
    // Nothing headless streams to close a run `RunBar::press` opened: close it here, repainting after the press.
    let held = window.clone();
    run_narrate_with(window, &project, move |said: String| {
        if opened_by_this_press {
            crate::ui::run_close::close_window_run();
        }
        set_status_line(&held, &said);
        if opened_by_this_press {
            repaint_play_button(&held);
        }
    })
}

pub(crate) fn repaint_play_button(window: &adw::ApplicationWindow) {
    let Some(bar) =
        WINDOW_PAGE.with(|WindowPage { run_bars: bars, .. }| bars.borrow().last().cloned())
    else {
        return;
    };
    let drawn = run::controls(&bar.borrow().running, None);
    if let Some(play) = ui::play_button(window) {
        play.set_icon_name(drawn.icon);
        play.set_tooltip_text(Some(drawn.tooltip));
    }
    if let Some(stop_) = ui::stop_button(window) {
        stop_.set_sensitive(drawn.stop_sensitive);
    }
}

pub(crate) fn bar_is_running() -> bool {
    WINDOW_PAGE
        .with(|WindowPage { run_bars: bars, .. }| bars.borrow().last().cloned())
        .is_some_and(|bar| bar.borrow().running.is_some())
}

/// Write one sentence on this window's status line without logging it (the run already logged it).
pub fn set_status_line(window: &adw::ApplicationWindow, said: &str) {
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(said);
    }
}

pub(crate) fn live_project() -> Project {
    WINDOW_PAGE
        .with(
            |WindowPage {
                 play_session: slots,
                 ..
             }| slots.borrow().last().cloned(),
        )
        .map(|held| held.borrow().clone())
        .unwrap_or_default()
}

enum NarrateNote {
    Streaming(u32, usize),
    Written(Narration, usize, usize),
    Speaking(usize),
}

/// How the worker's part ended: the status sentence, and whether the speaking job still has to close.
struct NarrateEnd {
    said: String,
    close_speaking: bool,
}

impl NarrateEnd {
    fn said(said: String) -> Self {
        NarrateEnd {
            said,
            close_speaking: false,
        }
    }
}

/// The shared body of both doors, in §F4.1's order: S1–S3 on the window thread; the call, save and speaking
/// pass on a worker, reporting through [`NarrateNote`].
pub(crate) fn run_narrate_with(
    window: &adw::ApplicationWindow,
    project: &Project,
    finish: impl FnOnce(String) + 'static,
) -> String {
    let Some(tree) = narrate_session_tree() else {
        let said = narrate_run::failed_status("narration");
        say_on_status(window, &said);
        finish(said.clone());
        return said;
    };
    let cut_ = cut::load(&tree).unwrap_or_default();
    let existing = match narrate_data::load_or_previous(&tree) {
        Ok((record, false)) => record,
        // The current file is unreadable: this run starts from the kept generation, and says so.
        Ok((record, true)) => {
            ui::log_line(&narrate_details::previous_fallback_log(
                &tree.narration_prev_json(),
            ));
            record
        }
        Err(why) => {
            ui::log_line(&format!("!!! narrate: {why}"));
            let said = narrate_run::failed_status("narration");
            say_on_status(window, &said);
            finish(said.clone());
            return said;
        }
    };
    let voice = narrate_data::read_voice(&tree);
    let rewrite = project.policy.narration_rewrite.value;
    // Visible segments in play order, not `cut_play::kept_runs` (it merges touching ones and shifts clip numbers).
    let mut clips: Vec<(f64, f64)> = cut_
        .segs
        .iter()
        .filter(|seg| seg.e > seg.s)
        .map(|seg| (seg.s, seg.e))
        .collect();
    clips.sort_by(|a, b| a.0.total_cmp(&b.0));
    let plan = narrate_run::plan_run(rewrite, &clips, &existing, &voice);

    // S2: pull half-typed rows in; the previous generation is copied only once a valid reply is in hand.
    let record = pull_half_typed(window, &existing);
    // S3: save the project, open the two jobs, and log the reason BEFORE the call goes out.
    if let Err(error) = crate::project::save(project, tree.dir()) {
        ui::log_line(&format!("!!! could not save the project -- {error}"));
        let said = narrate_run::failed_status("narration");
        say_on_status(window, &said);
        finish(said.clone());
        return said;
    }
    ui::log_line(&plan.log);
    WINDOW_PAGE.with(|page| page.narrate_wrote.set(false));
    // The shell's ▶ stood a pulse; the thinking stage overwrites that face, so stop it.
    crate::ui::shell_beats::stop_pulse();
    // The window's queue is the bar's number from here on; `NARRATE_QUEUE` is the fallback with no shell.
    let stage_queue = live_stage_queue(window);
    stage_queue.borrow_mut().reset();
    stage_queue.borrow_mut().phase(0.0, 0.5);
    stage_queue.borrow_mut().job(0, JOB_NARRATION, 1, JOBS);
    stage_queue
        .borrow_mut()
        .push(0, plan.clips.len().max(1), "clip");
    stage_queue.borrow_mut().prog(0, 0.0, STAGE_THINKING);
    stage_queue.borrow_mut().job(1, JOB_SPEAKING, 2, JOBS);
    WINDOW_PAGE.with(
        |WindowPage {
             narrate_queue: queue,
             ..
         }| *queue.borrow_mut() = stage_queue.borrow().clone(),
    );
    // S3: the bar opens at "thinking about it" and pulses (the queue reads 0.0 until a clip closes).
    set_narrate_stage(window, STAGE_THINKING, true);

    let clips = plan.clips.clone();
    let captions_only = plan.captions_only;
    let on_note = {
        let window = window.clone();
        let asked = clips.clone();
        move |note: NarrateNote| match note {
            NarrateNote::Streaming(written, of) => show_narrate_progress(&window, written, of),
            NarrateNote::Written(record, written, of) => {
                WINDOW_PAGE.with(|page| page.narrate_wrote.set(written > 0));
                // Only the clips asked for are written; every other clip keeps what the page holds now (typing).
                let record = narrate_run::landed_over(
                    &record,
                    &crate::ui::narrate_page::read_state().entries,
                    &asked,
                );
                if let Some(tree) = narrate_session_tree() {
                    if let Err(error) = narration::save(&record, &tree) {
                        ui::log_line(&format!("!!! could not write narration.json -- {error}"));
                    }
                }
                crate::ui::narrate_page::publish_lines(record.entries.clone());
                if let Some(held) = WINDOW_PAGE.with(
                    |WindowPage {
                         held_narration: held,
                         ..
                     }| held.borrow().last().cloned(),
                ) {
                    *held.borrow_mut() = record;
                }
                crate::ui::narrate_page::refresh(&window);
                set_narrate_stage(&window, &narrate_run::writing(written, of), false);
                let stage_queue = live_stage_queue(&window);
                stage_queue.borrow_mut().done(0, 1.0);
                WINDOW_PAGE.with(
                    |WindowPage {
                         narrate_queue: queue,
                         ..
                     }| *queue.borrow_mut() = stage_queue.borrow().clone(),
                );
            }
            NarrateNote::Speaking(lines) => {
                say_on_status(&window, SPEAKING_STATUS);
                live_stage_queue(&window)
                    .borrow_mut()
                    .push(1, lines.max(1), "line");
            }
        }
    };
    let done = {
        let window = window.clone();
        move |end: NarrateEnd| {
            if end.close_speaking {
                let stage_queue = live_stage_queue(&window);
                stage_queue.borrow_mut().done(1, 1.0);
                WINDOW_PAGE.with(
                    |WindowPage {
                         narrate_queue: queue,
                         ..
                     }| *queue.borrow_mut() = stage_queue.borrow().clone(),
                );
            }
            say_on_status(&window, &end.said);
            finish(end.said);
        }
    };
    let project = project.clone();
    crate::ui::background::run_with_notes(
        "narrate",
        move |note: &dyn Fn(NarrateNote)| {
            // The run's `llm/` page is this thread's (§7 keeps one per thread).
            crate::exchange_leg::note_run_started();
            let end =
                narrate_on_worker(&tree, &project, record, &clips, captions_only, &voice, note);
            crate::exchange_leg::note_run_ended();
            end
        },
        on_note,
        done,
    );
    String::new()
}

/// S4 to S7 on the run's worker: inputs arrive as values, what the window shows leaves as [`NarrateNote`]s.
fn narrate_on_worker(
    tree: &layout::Tree,
    project: &Project,
    record: Narration,
    clips: &[(f64, f64)],
    captions_only: bool,
    voice: &str,
    note: &dyn Fn(NarrateNote),
) -> NarrateEnd {
    // Nothing left to write: no call, the lines there are spoken (12 §3.24).
    if clips.is_empty() {
        note(NarrateNote::Written(record.clone(), 0, 0));
        return speak_record(tree, &record, &[], captions_only, voice, note);
    }
    let written = match crate::narrate_ask::run(tree, project, clips, &mut |written, of| {
        note(NarrateNote::Streaming(written, of as usize))
    }) {
        Ok(lines) => lines,
        Err(error) => {
            // ⏹ caught the call in flight: the ending names the stage (§S7), and a stop is not logged as a failed call.
            if crate::cancel_leg::cancelled() || crate::llm_retry::stopped_call(&error) {
                return NarrateEnd::said(narrate_run::stopped_status(JOB_NARRATION));
            }
            ui::log_line(&crate::tool_loop::failed_log("narrate", &error));
            return NarrateEnd::said(narrate_run::failed_status("narration"));
        }
    };
    // ⏹ landed while the model was answering: nothing saved or spoken (§S7).
    if crate::cancel_leg::cancelled() {
        return NarrateEnd::said(narrate_run::stopped_status(JOB_NARRATION));
    }
    if written.is_empty() {
        return NarrateEnd::said(narrate_run::Outcome::NothingWritten.status());
    }

    let record = narrate_run::fold_written(&record, &written);
    // Copy the previous generation only now that a valid reply is in hand (§07-narrate#3-data).
    if let Err(why) = narrate_data::keep_previous(tree) {
        ui::log_line(&format!(
            "!!! could not keep the previous narration -- {why}"
        ));
        return NarrateEnd::said(narrate_run::failed_status("narration"));
    }
    if tree.narration_prev_json().is_file() {
        ui::log_line(&narrate_details::previous_kept_log(
            &tree.narration_prev_json().display().to_string(),
        ));
    }
    if let Err(error) = narration::save(&record, tree) {
        ui::log_line(&format!("!!! could not write narration.json -- {error}"));
        return NarrateEnd::said(narrate_run::failed_status("narration"));
    }
    ui::log_line(&narrate_run::written_log(written.len()));
    note(NarrateNote::Written(
        record.clone(),
        written.len(),
        clips.len(),
    ));

    speak_record(tree, &record, &written, captions_only, voice, note)
}

/// S5 to S7: a captions-only voice ends here, else the record's lines are spoken.
fn speak_record(
    tree: &layout::Tree,
    record: &Narration,
    written: &[narrate_run::Written],
    captions_only: bool,
    voice: &str,
    note: &dyn Fn(NarrateNote),
) -> NarrateEnd {
    let written = written.len();
    // S5: a captions-only voice stops here, but the speaking job (opened with the run) is still closed (§6).
    if captions_only {
        return NarrateEnd {
            said: narrate_run::captions_only_done(written),
            close_speaking: true,
        };
    }

    let to_speak = crate::narration::lines_to_speak(&record.entries);
    note(NarrateNote::Speaking(to_speak.len()));
    let language = crate::project::load(tree.dir())
        .map(|opened| opened.policy.language.value)
        .unwrap_or_default();
    let run = narrate_speak::speak_lines(
        &to_speak,
        |entry| {
            let key = narration::key_for(entry, Some(voice));
            tree.tts_wav(&narration::tts_file(&key)).is_file()
        },
        |entry| narrate_speak::dial_line(tree, voice, &language, entry),
    );
    for line in run
        .lines
        .iter()
        .filter_map(|line| narrate_speak::refused(line))
    {
        ui::log_line(&format!("!!! narrate: {line}"));
    }
    if run.not_asked > 0 {
        ui::log_line(&match run.halted {
            Some(narrate_speak::Halt::VoiceChanged) => {
                narrate_speak::voice_changed_log(run.not_asked)
            }
            _ => narrate_speak::not_asked_log(run.not_asked),
        });
    }
    if run.stopped {
        ui::log_line(&narrate_speak::stopped_speaking_log(&run));
        return NarrateEnd {
            said: narrate_run::stopped_status(JOB_SPEAKING),
            close_speaking: true,
        };
    }
    ui::log_line(&narrate_run::spoken_log(run.spoken, run.cached));
    NarrateEnd {
        said: narrate_run::Outcome::Spoken {
            written,
            spoken: run.spoken,
        }
        .status(),
        close_speaking: true,
    }
}

/// S2: read the row boxes back into the record; empty boxes are left as they were (clearing is not deleting).
pub fn pull_half_typed(window: &adw::ApplicationWindow, existing: &Narration) -> Narration {
    let mut record = existing.clone();
    for index in 0..record.entries.len() {
        let Some(found) =
            ui::find_widget_by_name(window.upcast_ref(), &format!("line-text-{index}"))
        else {
            continue;
        };
        let Ok(entry_box) = found.downcast::<gtk::TextView>() else {
            continue;
        };
        let typed = crate::ui::narrate_row::box_text(&entry_box);
        if typed.trim().is_empty() {
            continue;
        }
        // The one parse typing goes through (`narrate_text::apply_quietly`), so ▶ reads a box as the autosave did.
        let entry = &mut record.entries[index];
        let parsed = crate::narrate_edit::parsed_text(&typed, &entry.emotion);
        entry.text = parsed.words;
        entry.emotion = parsed.emotion;
        entry.pos = parsed.pos;
    }
    record.sort();
    record
}

/// Paint the narration stage on the bar; `pulse` stands the idle pulse, as while thinking the queue reads 0.0.
pub(crate) fn set_narrate_stage(window: &adw::ApplicationWindow, stage: &str, pulse: bool) {
    WINDOW_PAGE.with(
        |WindowPage {
             narrate_stage: cell,
             ..
         }| cell.replace(stage.to_string()),
    );
    let stage_queue = live_stage_queue(window);
    let fraction = stage_queue.borrow().fraction();
    let tip = stage_queue.borrow().text_and_tip().1;
    if let Some(bar) = ui::find_widget_by_name(window.upcast_ref(), "run-progress")
        .and_then(|w| w.downcast::<gtk::ProgressBar>().ok())
    {
        match (pulse, live_run_handles()) {
            (true, Some((run_bar, _))) => {
                // A run that painted a stage owns the needle: stop any pulse the ▶ handler left.
                crate::ui::shell_beats::stop_pulse();
                // `arm_pulse` must watch the same fraction: the window's queue.
                let queue = live_stage_queue(window);
                crate::ui::shell_beats::arm_pulse(&bar, &run_bar, &queue);
            }
            (true, None) => {
                crate::ui::shell_beats::stop_pulse();
                bar.set_fraction(fraction.clamp(0.0, 1.0));
            }
            (false, _) => {
                crate::ui::shell_beats::stop_pulse();
                bar.set_fraction(fraction.clamp(0.0, 1.0));
            }
        }
        bar.set_text(Some(stage));
        bar.set_show_text(true);
        if !tip.is_empty() {
            bar.set_tooltip_text(Some(&tip));
        }
    }
}

/// The call's live reading on the bar while "thinking about it" is the stage; a worker's goes to the window thread.
pub fn live_reading(reading: crate::llm_live::Reading) {
    if crate::ui::background::on_worker() {
        crate::ui::background::on_window_thread(move || live_reading(reading));
        return;
    }
    let Some(window) = crate::ui::window::built_window() else {
        return;
    };
    let thinking = WINDOW_PAGE.with(
        |WindowPage {
             narrate_stage: cell,
             ..
         }| *cell.borrow() == STAGE_THINKING,
    );
    if !thinking {
        return;
    }
    if let Some(bar) = ui::find_widget_by_name(window.upcast_ref(), "run-progress")
        .and_then(|w| w.downcast::<gtk::ProgressBar>().ok())
    {
        bar.set_text(Some(&crate::llm_live::line(STAGE_THINKING, &reading)));
    }
}

fn live_stage_queue(window: &adw::ApplicationWindow) -> Rc<RefCell<runqueue::Queue>> {
    ui::run_queue(window).unwrap_or_else(|| {
        Rc::new(RefCell::new(WINDOW_PAGE.with(
            |WindowPage {
                 narrate_queue: queue,
                 ..
             }| queue.borrow().clone(),
        )))
    })
}

type RunHandles = (Rc<RefCell<run::RunBar>>, Rc<RefCell<runqueue::Queue>>);

fn live_run_handles() -> Option<RunHandles> {
    let bar =
        WINDOW_PAGE.with(|WindowPage { run_bars: bars, .. }| bars.borrow().last().cloned())?;
    let queue = WINDOW_PAGE.with(
        |WindowPage {
             window_queue: queues,
             ..
         }| queues.borrow().last().cloned(),
    )?;
    Some((bar, queue))
}

pub fn narrate_stage() -> String {
    WINDOW_PAGE.with(
        |WindowPage {
             narrate_stage: cell,
             ..
         }| cell.borrow().clone(),
    )
}

pub fn narrate_wrote() -> bool {
    WINDOW_PAGE.with(|page| page.narrate_wrote.get())
}

/// One step of the writing job: advances the queue the run opened (rebuilding it would drop the speaking job).
pub fn show_narrate_progress(window: &adw::ApplicationWindow, written: u32, of: usize) {
    let stage = narrate_run::writing(written as usize, of);
    let stage_queue = live_stage_queue(window);
    stage_queue
        .borrow_mut()
        .prog(0, written as f64 / of.max(1) as f64, &stage);
    WINDOW_PAGE.with(
        |WindowPage {
             narrate_queue: queue,
             ..
         }| *queue.borrow_mut() = stage_queue.borrow().clone(),
    );
    set_narrate_stage(window, &stage, false);
}

pub(crate) fn say_on_status(window: &adw::ApplicationWindow, said: &str) {
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(said);
    }
    ui::log_line(said);
}
