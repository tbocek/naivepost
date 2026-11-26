//! F0.1's two timers and the status row's run line (§03-shell F0.1/§2): the 400 ms narration autosave, the
//! bar's idle pulse, and [`status_from_queue`], the one place that writes both tracks' lines to the status.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4 as gtk;

use crate::runqueue::{self, Queue};
use crate::shell::NARRATION_AUTOSAVE;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};
use crate::ui::{narrate_page, narrate_text, window};

fn live_shell() -> Option<Rc<RefCell<crate::shell::Shell>>> {
    WINDOW_PAGE.with(
        |WindowPage {
             window_shells: shells,
             ..
         }| shells.borrow().last().cloned(),
    )
}

/// The UI clock, as the absolute [`Duration`] the shell's `Pending` speaks in.
pub(crate) fn elapsed() -> Duration {
    let base = WINDOW_PAGE.with(|WindowPage { clock, .. }| {
        let instant = *clock.get_or_init(Instant::now);
        instant
    });
    base.elapsed() + WINDOW_PAGE.with(|WindowPage { shift, .. }| shift.get())
}

pub fn advance_clock_for_test(extra: Duration) {
    WINDOW_PAGE.with(|WindowPage { clock, .. }| {
        clock.get_or_init(Instant::now);
    });
    WINDOW_PAGE.with(|WindowPage { shift, .. }| shift.set(shift.get() + extra));
}

pub fn narration_due_for_test() -> bool {
    live_shell().is_some_and(|shell| shell.borrow().narration_pending.writable(elapsed()))
}

pub fn needs_timer(owed: bool, due: Option<Duration>) -> bool {
    owed && due.is_some()
}

/// Stand the narration autosave if a write is owed and no timer is up; the deadline lives on the shell.
pub fn arm_autosave(window: &adw::ApplicationWindow) {
    let Some(shell) = live_shell() else {
        return;
    };
    let owed = shell.borrow().narration_pending.due_at();
    if !needs_timer(shell.borrow().narration_pending.owe(), owed) {
        return;
    }
    if WINDOW_PAGE.with(
        |WindowPage {
             autosave_standing: standing,
             ..
         }| standing.replace(true),
    ) {
        return;
    }
    let held = window.clone();
    glib::timeout_add_local(NARRATION_AUTOSAVE, move || {
        let Some(shell) = live_shell() else {
            WINDOW_PAGE.with(
                |WindowPage {
                     autosave_standing: standing,
                     ..
                 }| standing.set(false),
            );
            return glib::ControlFlow::Break;
        };
        if !shell.borrow().narration_pending.owe() {
            WINDOW_PAGE.with(
                |WindowPage {
                     autosave_standing: standing,
                     ..
                 }| standing.set(false),
            );
            return glib::ControlFlow::Break;
        }
        if !shell.borrow().narration_pending.writable(elapsed()) {
            return glib::ControlFlow::Continue;
        }
        flush_now(&held);
        WINDOW_PAGE.with(
            |WindowPage {
                 autosave_standing: standing,
                 ..
             }| standing.set(false),
        );
        glib::ControlFlow::Break
    });
}

fn flush_now(window: &adw::ApplicationWindow) {
    let before = narrate_page::read_state().entries;
    let said = narrate_text::flush_owed(window);
    // Rebuild the rows only when the beat changed a line (a typed `@N`), or the box under the cursor is replaced.
    if narrate_page::read_state().entries != before {
        narrate_page::refresh(window);
    }
    if let Some(said) = said {
        // The status line, not the log: a write that worked is no news there, and a failed one is logged by the writer.
        if let Some(status) = window::find_status(glib::object::Cast::upcast_ref(window)) {
            status.set_text(&said);
        }
    }
}

pub fn run_bar(_window: &adw::ApplicationWindow) -> Option<Rc<RefCell<crate::run::RunBar>>> {
    WINDOW_PAGE.with(
        |WindowPage {
             window_bar: bars, ..
         }| bars.borrow().last().cloned(),
    )
}

pub struct StatusLine<'a> {
    pub status: &'a gtk::Label,
    pub owned: bool,
}

/// Put the queue's track line on the status row (§2: the bar draws no text); an unowned line is left alone.
pub fn status_from_queue(status: &gtk::Label, queue: &Queue, owned: bool) -> bool {
    if !owned {
        return false;
    }
    let line = queue.text();
    if line.is_empty() {
        return false;
    }
    status.set_text(&line);
    true
}

pub fn should_pulse(running: bool, fraction: f64) -> bool {
    running && fraction == 0.0
}

/// Stand the pulse timer for a started run; it ends itself when the run is over or a fraction arrives.
pub fn arm_pulse(
    progress: &gtk::ProgressBar,
    bar: &Rc<RefCell<crate::run::RunBar>>,
    queue: &Rc<RefCell<Queue>>,
) {
    let (progress, bar, queue) = (progress.clone(), bar.clone(), queue.clone());
    let id = glib::timeout_add_local(runqueue::PROGRESS_PULSE, move || {
        let running = bar.borrow().running.is_some();
        let fraction = queue.borrow().fraction();
        if !should_pulse(running, fraction) {
            WINDOW_PAGE.with(|WindowPage { pulse: held, .. }| held.replace(None));
            return glib::ControlFlow::Break;
        }
        progress.pulse();
        glib::ControlFlow::Continue
    });
    WINDOW_PAGE.with(|WindowPage { pulse: held, .. }| held.replace(Some(id)));
}

pub fn stop_pulse() -> bool {
    match WINDOW_PAGE.with(|WindowPage { pulse: held, .. }| held.take()) {
        Some(id) => {
            id.remove();
            true
        }
        None => false,
    }
}

pub fn pulse_standing_for_test() -> bool {
    stop_pulse()
}
