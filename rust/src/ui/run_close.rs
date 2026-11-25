//! F0.5 S4 — the one door a run closes through, for every way a run ends.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;

use crate::run::{self, RunBar};
use crate::runqueue::{self, Queue};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};
use crate::ui::{shell_beats, window};

// This window's open run, kept here because `end_run` clears `running` (§S4).
thread_local! {
    static LAST_RUN: std::cell::RefCell<Option<run::Run>> = const { std::cell::RefCell::new(None) };
}

/// Called right after `start_run` and at every hand-over.
pub fn note_started_run(bar: &Rc<RefCell<RunBar>>) {
    LAST_RUN.with(|held| *held.borrow_mut() = bar.borrow().running.clone());
}

pub fn last_snapshot_for_test() -> Option<run::Snapshot> {
    LAST_RUN.with(|held| held.borrow().as_ref().map(|run| run.sources.clone()))
}

pub fn last_run_step_for_test() -> Option<run::Step> {
    LAST_RUN.with(|held| held.borrow().as_ref().map(|run| run.step))
}

/// Narrate's and Produce's runs end on their worker's answer (§03-shell §1), long after ▶ returned.
pub fn paint_live() {
    let Some(main) = window::built_window() else {
        return;
    };
    let (Some(bar), Some(queue), Some((status, progress, log, view))) = (
        WINDOW_PAGE.with(
            |WindowPage {
                 window_bar: bars, ..
             }| bars.borrow().last().cloned(),
        ),
        WINDOW_PAGE.with(
            |WindowPage {
                 window_queue: slots,
                 ..
             }| slots.borrow().last().cloned(),
        ),
        live_widgets(&main),
    ) else {
        return;
    };
    // After ⏹ the line keeps "stopping…" until the run has unwound (F0.3 S3).
    let running = bar.borrow().running.is_some() && !bar.borrow().stop_flag;
    crate::ui::window_bench::paint_progress(
        &progress,
        &log,
        &view,
        &queue.borrow(),
        crate::ui::shell_beats::StatusLine {
            status: &status,
            owned: running,
        },
        log.is_expanded(),
    );
}

type LiveWidgets = (gtk::Label, gtk::ProgressBar, gtk::Expander, gtk::TextView);

thread_local! {
    static LIVE: RefCell<Option<(glib::WeakRef<adw::ApplicationWindow>, LiveWidgets)>> =
        const { RefCell::new(None) };
    static LIVE_SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn live_searches_for_test() -> usize {
    LIVE_SEARCHES.with(std::cell::Cell::get)
}

fn live_widgets(main: &adw::ApplicationWindow) -> Option<LiveWidgets> {
    let held = LIVE.with(|slot| {
        slot.borrow().as_ref().and_then(|(window, widgets)| {
            // Still this window's: a rebuilt bottom band leaves the kept widgets detached.
            let rooted = |widget: &gtk::Widget| {
                widget
                    .root()
                    .and_then(|root| root.downcast::<adw::ApplicationWindow>().ok())
                    .as_ref()
                    == Some(main)
            };
            (window.upgrade().as_ref() == Some(main)
                && rooted(widgets.0.upcast_ref())
                && rooted(widgets.1.upcast_ref())
                && rooted(widgets.2.upcast_ref()))
            .then(|| widgets.clone())
        })
    });
    if held.is_some() {
        return held;
    }
    LIVE_SEARCHES.with(|count| count.set(count.get() + 1));
    let found = (
        window::find_status(main.upcast_ref())?,
        window::progress_bar(main)?,
        window::log_expander(main)?,
        window::find_widget_by_name(main.upcast_ref(), "log-view")?
            .downcast::<gtk::TextView>()
            .ok()?,
    );
    LIVE.with(|slot| *slot.borrow_mut() = Some((main.downgrade(), found.clone())));
    Some(found)
}

pub fn run_open() -> bool {
    WINDOW_PAGE
        .with(
            |WindowPage {
                 window_bar: bars, ..
             }| bars.borrow().last().cloned(),
        )
        .is_some_and(|bar| bar.borrow().running.is_some())
}

pub fn close_window_run() {
    let Some(bar) = WINDOW_PAGE.with(
        |WindowPage {
             window_bar: bars, ..
         }| bars.borrow().last().cloned(),
    ) else {
        return;
    };
    let main = window::main_window();
    let (Some(queue), Some(status)) = (
        WINDOW_PAGE.with(
            |WindowPage {
                 window_queue: slots,
                 ..
             }| slots.borrow().last().cloned(),
        ),
        window::find_status(main.upcast_ref()),
    ) else {
        runqueue::end_run(&mut bar.borrow_mut());
        return;
    };
    let (Some(progress), Some(log), Some(view)) = (
        window::progress_bar(&main),
        window::log_expander(&main),
        window::find_widget_by_name(main.upcast_ref(), "log-view")
            .and_then(|widget| widget.downcast::<gtk::TextView>().ok()),
    ) else {
        // No log widgets to repaint: the run still ends, or the bar would stay open.
        runqueue::end_run(&mut bar.borrow_mut());
        return;
    };
    close_step_run(&bar, &queue, &status, &progress, &log, &view);
}

/// Close the bookkeeping of the run this window's ▶ opened (§S4).
pub fn close_step_run(
    bar: &Rc<RefCell<RunBar>>,
    queue: &Rc<RefCell<Queue>>,
    status: &gtk::Label,
    progress: &gtk::ProgressBar,
    log: &gtk::Expander,
    log_view: &gtk::TextView,
) {
    // The shell's own handles, one call; a struct would be a second `Handles`.
    #![allow(clippy::too_many_arguments)]
    let said = queue.borrow().text();
    // The bar is the queue's again: the closed run's walk must not hold it full.
    crate::run_stages::forget_shown();
    // §10: one line per service, said before anything is unwound so it belongs to this run.
    crate::request_run::log_closing_line();
    let ended = runqueue::end_run(&mut bar.borrow_mut());
    // §1/§S4: every run ends with `unload_all_models`, quietly and off-thread.
    crate::settings_probe::fire_unload(ended.audio_unload);
    // The pulse belongs to the run (§2).
    shell_beats::stop_pulse();
    paint_closed(bar, queue, status, progress, log, log_view);
    if !said.is_empty() && bar.borrow().running.is_none() {
        status.set_text(&said);
    }
    queue.borrow_mut().reset();
}

fn paint_closed(
    bar: &Rc<RefCell<RunBar>>,
    queue: &Rc<RefCell<Queue>>,
    status: &gtk::Label,
    progress: &gtk::ProgressBar,
    log: &gtk::Expander,
    log_view: &gtk::TextView,
) {
    let kept = log.is_expanded();
    let main = window::main_window();
    let (Some(play), Some(stop_)) = (window::play_button(&main), window::stop_button(&main)) else {
        return;
    };
    // `run::controls` picks the idle face; the player's real transport keeps ⏸ up for a started preview.
    let transport = window::preview_player().transport;
    window::paint_run_bar(
        &play,
        &stop_,
        &bar.borrow(),
        window::state(&main).page,
        transport,
    );
    if kept {
        // The newest line while they follow it, where they were otherwise.
        super::log_paint::repaint_lines(log_view, &crate::log_shown::shown(&window::window_logs()));
    }
    window::paint_progress(
        progress,
        log,
        log_view,
        &queue.borrow(),
        shell_beats::StatusLine {
            status,
            owned: false,
        },
        bar.borrow()
            .running
            .as_ref()
            .map_or(kept, |run| run.log_expanded),
    );
}
