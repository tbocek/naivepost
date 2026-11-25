//! §03-shell §1 "The window thread never waits": the one door for blocking work. [`run`] runs `work` on a thread
//! and hands `done` its answer on the window thread; [`run_with_notes`] also carries notes as it goes.

use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::Mutex;
use std::time::Duration;

/// Often enough that the log and progress move while watched, rarely enough to cost nothing.
pub const POLL: Duration = Duration::from_millis(50);

/// One list for lines and window-thread calls, so the two keep the order they were said in.
enum Held {
    Line(String),
    Call(Box<dyn FnOnce() + Send>),
}

static WORKER_LOGS: Mutex<Vec<Held>> = Mutex::new(Vec::new());

/// Workers whose answer the window thread has not taken yet.
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

/// A worker died unanswered: the run is closed once no worker is left in flight ([`close_an_orphaned_run`]).
static ORPHANED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn close_an_orphaned_run() {
    if IN_FLIGHT.load(Ordering::SeqCst) == 0
        && ORPHANED.swap(false, Ordering::SeqCst)
        && crate::ui::run_close::run_open()
    {
        crate::ui::run_close::close_window_run();
    }
}

thread_local! {
    /// Set on a thread [`run`] started: its log lines go to [`WORKER_LOGS`].
    static ON_WORKER: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn on_worker() -> bool {
    ON_WORKER.with(Cell::get)
}

pub(crate) fn hold_line(line: &str) {
    if let Ok(mut held) = WORKER_LOGS.lock() {
        held.push(Held::Line(line.to_string()));
    }
}

pub(crate) fn on_window_thread(call: impl FnOnce() + Send + 'static) {
    if !on_worker() {
        call();
        return;
    }
    if let Ok(mut held) = WORKER_LOGS.lock() {
        held.push(Held::Call(Box::new(call)));
    }
}

fn take_lines() -> Vec<Held> {
    WORKER_LOGS
        .lock()
        .map(|mut held| std::mem::take(&mut *held))
        .unwrap_or_default()
}

fn say(lines: Vec<Held>) {
    for held in lines {
        match held {
            Held::Line(line) => crate::ui::window::log_line(&line),
            Held::Call(call) => call(),
        }
    }
}

/// Lines said since the last message travel with each note, so the log gets them BEFORE the note is applied.
enum Message<T, N> {
    Note(Vec<Held>, N),
    Answer(Vec<Held>, T),
}

pub fn run<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    run_with_notes(name, move |_: &dyn Fn(())| work(), |_| {}, done);
}

pub fn run_with_notes<T: Send + 'static, N: Send + 'static>(
    name: &str,
    work: impl FnOnce(&dyn Fn(N)) -> T + Send + 'static,
    mut on_note: impl FnMut(N) + 'static,
    done: impl FnOnce(T) + 'static,
) {
    let (tell, told) = mpsc::channel::<Message<T, N>>();
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    let named = format!("naivepost:{name}");
    let spawned = std::thread::Builder::new().name(named).spawn(move || {
        ON_WORKER.with(|flag| flag.set(true));
        let note_tell = tell.clone();
        let note = move |note: N| {
            let _ = note_tell.send(Message::Note(take_lines(), note));
        };
        let answer = work(&note);
        let _ = tell.send(Message::Answer(take_lines(), answer));
    });
    let what = name.to_string();
    if let Err(why) = spawned {
        IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
        crate::ui::window::log_line(&format!(
            "!!! {what}: could not start a worker thread -- {why}"
        ));
        return;
    }
    let mut done = Some(done);
    glib::timeout_add_local(POLL, move || loop {
        match told.try_recv() {
            Ok(Message::Note(lines, note)) => {
                say(lines);
                on_note(note);
                crate::ui::run_close::paint_live();
            }
            Ok(Message::Answer(lines, answer)) => {
                say(lines);
                IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
                if let Some(done) = done.take() {
                    done(answer);
                }
                close_an_orphaned_run();
                return glib::ControlFlow::Break;
            }
            Err(TryRecvError::Empty) => {
                let lines = take_lines();
                if !lines.is_empty() {
                    say(lines);
                    crate::ui::run_close::paint_live();
                }
                return glib::ControlFlow::Continue;
            }
            Err(TryRecvError::Disconnected) => {
                say(take_lines());
                IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
                crate::ui::window::log_line(&format!(
                    "!!! {what}: the worker ended without an answer (it panicked) -- see the terminal"
                ));
                ORPHANED.store(true, Ordering::SeqCst);
                close_an_orphaned_run();
                crate::ui::run_close::paint_live();
                return glib::ControlFlow::Break;
            }
        }
    });
}

pub fn settle_for_test(limit: Duration) -> bool {
    let until = std::time::Instant::now() + limit;
    let context = glib::MainContext::default();
    while IN_FLIGHT.load(Ordering::SeqCst) > 0 {
        if std::time::Instant::now() > until {
            return false;
        }
        if !context.iteration(false) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    while context.iteration(false) {}
    true
}
