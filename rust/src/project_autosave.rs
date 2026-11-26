//! The working copy's timer and the close flush (spec/01-project-and-files.md §2 S5–S6).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use glib;

use crate::project::{self, Project};

pub const SAVED_STATUS: &str = "saved \u{2014} autosave";

pub type Session = Rc<RefCell<Project>>;

#[derive(Default)]
pub struct Ticker {
    session: Option<Session>,
    dir: PathBuf,
    autosave: project::Autosave,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tick {
    Nothing,
    Unchanged,
    Wrote,
    Failed(String),
}

thread_local! {
    static SLOTS: RefCell<Vec<Rc<RefCell<Ticker>>>> = const { RefCell::new(Vec::new()) };
    /// Folders whose file could not be read: the empty session there is never autosaved over it (Save still writes).
    static HELD: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// Until an explicit Save: the file could not be read.
pub fn hold(dir: &Path) {
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        if !held.iter().any(|known| known == dir) {
            held.push(dir.to_path_buf());
        }
    });
}

pub fn release(dir: &Path) {
    HELD.with(|held| held.borrow_mut().retain(|known| known != dir));
}

pub fn held(dir: &Path) -> bool {
    HELD.with(|held| held.borrow().iter().any(|known| known == dir))
}

pub fn newest_slot() -> Rc<RefCell<Ticker>> {
    SLOTS.with(|slots| {
        let mut slots = slots.borrow_mut();
        if let Some(slot) = slots.last() {
            return Rc::clone(slot);
        }
        let slot = Rc::new(RefCell::new(Ticker::default()));
        slots.push(Rc::clone(&slot));
        slot
    })
}

pub fn slot_for_test(session: &Rc<RefCell<Project>>, dir: &Path) -> Rc<RefCell<Ticker>> {
    Rc::new(RefCell::new(Ticker {
        session: Some(Rc::clone(session)),
        dir: dir.to_path_buf(),
        autosave: project::Autosave::new(),
    }))
}

pub fn write_session_now(project: &Project, dir: &Path) -> bool {
    if held(dir) {
        return false;
    }
    let slot = newest_slot();
    let mut slot = slot.borrow_mut();
    if slot.dir.as_os_str().is_empty() {
        slot.dir = dir.to_path_buf();
    }
    match slot.autosave.save_if_changed(project, dir) {
        Ok(wrote) => wrote,
        Err(err) => {
            crate::ui::window::log_line(&format!(
                "!!! could not write the pruned source list -- {err}"
            ));
            false
        }
    }
}

/// Once per window, after its pages exist, so the first tick lands `interval` after the window came up.
pub fn start() {
    glib::timeout_add_local(project::AUTOSAVE_INTERVAL, || {
        tick(&newest_slot());
        glib::ControlFlow::Continue
    });
}

pub fn tick(slot: &Rc<RefCell<Ticker>>) -> Tick {
    let mut slot = slot.borrow_mut();
    let Some(session) = slot.session.clone() else {
        return Tick::Nothing;
    };
    if slot.dir.as_os_str().is_empty() {
        return Tick::Nothing;
    }
    // Re-read every tick: an Open swaps the session inside the same `Rc`.
    let held = session.borrow();
    // Cloned out first: `slot` is already borrowed mutably for `autosave`.
    let dir = slot.dir.clone();
    if self::held(&dir) {
        return Tick::Nothing;
    }
    let said = match slot.autosave.save_if_changed(&held, &dir) {
        Ok(true) => Some(SAVED_STATUS),
        Ok(false) => None,
        Err(err) => Some(&format!("autosave failed: {err}")[..]),
    };
    let outcome = match &said {
        Some(text) if *text == SAVED_STATUS => Tick::Wrote,
        Some(text) => Tick::Failed(text.to_string()),
        None => Tick::Unchanged,
    };
    // Only a failure is said: while a project is set up every beat has a change.
    if let Tick::Failed(line) = &outcome {
        crate::ui::window::log_line(line);
    }
    outcome
}

pub fn flush_on_close(project: &Project, dir: &Path) -> bool {
    if dir.as_os_str().is_empty() || held(dir) {
        return false;
    }
    match project::save(project, dir) {
        Ok(()) => true,
        Err(err) => {
            crate::ui::window::log_line(&format!("autosave on close failed: {err}"));
            false
        }
    }
}

pub fn install(session: Session, dir: PathBuf) {
    let slot = newest_slot();
    let mut slot = slot.borrow_mut();
    slot.session = Some(session);
    slot.dir = dir;
    slot.autosave = project::Autosave::new();
}
