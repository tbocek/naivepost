//! Setup steps a window owes until their widget has a size; the snapshot waits for the first frame where no
//! step of a shown widget is owed (GTK has no "everything is laid out" event).

use gtk4 as gtk;
use gtk4::prelude::*;
use std::cell::RefCell;

struct Step {
    id: u64,
    what: &'static str,
    widget: glib::WeakRef<gtk::Widget>,
}

thread_local! {
    static OWED: RefCell<Vec<Step>> = const { RefCell::new(Vec::new()) };
    static DONE: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A setup step still owed; dropping it marks the step done.
pub struct Owed(u64);

impl Drop for Owed {
    fn drop(&mut self) {
        // `try_with`: a step held when its thread ends drops after this list has gone.
        let what = OWED
            .try_with(|owed| {
                let mut owed = owed.borrow_mut();
                let at = owed.iter().position(|step| step.id == self.0)?;
                Some(owed.remove(at).what)
            })
            .ok()
            .flatten();
        if let Some(what) = what {
            let _ = DONE.try_with(|done| done.borrow_mut().push(what));
        }
    }
}

pub fn owe(what: &'static str, widget: &impl IsA<gtk::Widget>) -> Owed {
    let id = NEXT.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    OWED.with(|owed| {
        owed.borrow_mut().push(Step {
            id,
            what,
            widget: widget.upcast_ref::<gtk::Widget>().downgrade(),
        })
    });
    Owed(id)
}

pub fn owed_shown() -> Vec<&'static str> {
    OWED.with(|owed| {
        owed.borrow()
            .iter()
            .filter(|step| {
                step.widget
                    .upgrade()
                    .is_some_and(|widget| widget.is_mapped())
            })
            .map(|step| step.what)
            .collect()
    })
}

pub fn done() -> Vec<&'static str> {
    DONE.with(|done| done.borrow().clone())
}

pub fn when<W: IsA<gtk::Widget>>(
    what: &'static str,
    widget: &W,
    ready: impl Fn(&W) -> bool + 'static,
    step: impl FnOnce(&W) + 'static,
) {
    let owed = RefCell::new(Some(owe(what, widget)));
    let step = RefCell::new(Some(step));
    widget.add_tick_callback(move |widget, _| {
        if !ready(widget) {
            return glib::ControlFlow::Continue;
        }
        if let Some(step) = step.borrow_mut().take() {
            step(widget);
        }
        owed.borrow_mut().take();
        glib::ControlFlow::Break
    });
}

/// Runs `step` once, at the first frame where `widget` has a height (an idle that found it unsized would give up).
pub fn once_sized<W: IsA<gtk::Widget>>(
    what: &'static str,
    widget: &W,
    step: impl FnOnce(&W) + 'static,
) {
    when(what, widget, |widget| widget.height() > 1, step);
}
