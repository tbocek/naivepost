//! F3.8 S5: the drawer every effect form on the Cut page is drawn in. Each kind (`label`, `volume`, …) has one
//! holder per window, one form held between answers and one window that owns it; those and the doors they share
//! are here, so a form's own module spells only its fields and its rule.

use std::cell::RefCell;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::shell::Page;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::{cut_form_buttons, cut_form_frame, cut_form_live, widgets};

/// Every kind of effect form, in the order their holders stand under the Insert form's.
pub(crate) const KINDS: [&str; 7] = [
    "zoom",
    "speed",
    "text",
    "svg",
    "volume",
    "label",
    "audioshift",
];

/// What the Cut page holds for one kind of form between presses.
pub(crate) struct Slot<F> {
    form: RefCell<Option<F>>,
    /// The window whose form was last shown, so a stale window cannot answer for a live one.
    window: RefCell<Option<adw::ApplicationWindow>>,
}

impl<F> Slot<F> {
    pub(crate) const fn new() -> Self {
        Slot {
            form: RefCell::new(None),
            window: RefCell::new(None),
        }
    }
}

pub(crate) struct Drawer<F: 'static> {
    /// As the widgets are named and as [`cut_form_live`] knows the form (`volume`, `audioshift`, …).
    pub(crate) kind: &'static str,
    slot: fn(&CutPage) -> &Slot<F>,
}

impl<F: Clone + 'static> Drawer<F> {
    pub(crate) const fn new(kind: &'static str, slot: fn(&CutPage) -> &Slot<F>) -> Self {
        Drawer { kind, slot }
    }

    fn with<R>(&self, read: impl FnOnce(&Slot<F>) -> R) -> R {
        CUT_PAGE.with(|page| read((self.slot)(page)))
    }

    /// The form as last answered; `None` while none of this kind is on screen.
    pub(crate) fn open(&self) -> Option<F> {
        self.with(|slot| slot.form.borrow().clone())
    }

    pub(crate) fn set(&self, form: Option<F>) {
        self.with(|slot| *slot.form.borrow_mut() = form);
    }

    /// Two windows both holding one would put an answer's write into whichever tree the reader reached first.
    pub(crate) fn owned_by(&self, window: &adw::ApplicationWindow) -> bool {
        self.with(|slot| cut_form_buttons::owns_form(&slot.window.borrow(), window))
    }

    fn claim(&self, window: &adw::ApplicationWindow) {
        self.with(|slot| *slot.window.borrow_mut() = Some(window.clone()));
    }

    /// A named widget of the window that owns the form.
    pub(crate) fn find<W: IsA<gtk::Widget>>(&self, name: &str) -> Option<W> {
        self.with(|slot| slot.window.borrow().clone())
            .and_then(|window| widgets::find(&window, name))
    }

    /// A typed number; an entry that does not parse keeps what the form held, so a half-typed "1." moves nothing.
    pub(crate) fn number(&self, name: &str, keep: f64) -> f64 {
        self.find::<gtk::Entry>(name)
            .and_then(|entry| entry.text().trim().parse::<f64>().ok())
            .unwrap_or(keep)
    }

    /// Only the Cut tab's holder (`page_box` runs once per tab, so an unscoped name exists four times), and through
    /// THIS window's content, so a closed window's surviving tree cannot answer for a live one.
    pub(crate) fn holder(&self, window: &adw::ApplicationWindow) -> Option<gtk::Box> {
        let content = window.content()?;
        widgets::find(
            &content,
            &format!("{}-form-{}", self.kind, Page::Cut.label()),
        )
    }

    /// The holder ready to be drawn into, the window now owning the form. Hidden FIRST, so the clear removes
    /// exactly what this holder owns.
    pub(crate) fn emptied(&self, window: &adw::ApplicationWindow) -> Option<gtk::Box> {
        let holder = self.holder(window)?;
        holder.set_visible(false);
        widgets::clear(&holder);
        self.claim(window);
        Some(holder)
    }

    pub(crate) fn heading(&self, title: &str) -> gtk::Label {
        let heading = gtk::Label::new(Some(title));
        heading.set_xalign(0.0);
        heading.add_css_class("title-4");
        heading.set_widget_name(&format!("{}-heading", self.kind));
        heading
    }

    /// One curve today, so it is shown rather than asked; the form's rule reads it through
    /// `fx_zoom::curve_stored`, as zoom's does.
    pub(crate) fn fixed_curve(&self, key: &str) -> gtk::Box {
        let value = gtk::Label::new(Some(crate::fx_zoom::CURVE_CHOICES[0]));
        value.set_widget_name(&format!("{}-field-curve", self.kind));
        value.set_tooltip_text(Some(crate::fx_zoom::CURVE_HELP));
        widgets::keyed(key, &value)
    }

    /// No Apply and no Cancel (F3.8 S5): every answer lands as given, and ↶ Undo is the way back.
    pub(crate) fn note(&self) -> gtk::Label {
        cut_form_buttons::form_note(self.kind)
    }

    /// The drawn form goes live. Stored only once the widgets exist in this window, so [`Drawer::open`] always
    /// means a form on screen; typed fields then land through `land` after their pause.
    pub(crate) fn shown(
        &self,
        window: &adw::ApplicationWindow,
        holder: &gtk::Box,
        form: F,
        land: fn(&adw::ApplicationWindow) -> String,
    ) {
        holder.set_visible(true);
        self.set(Some(form));
        cut_form_live::begin(window, self.kind);
        cut_form_buttons::wire_live_fields(window, self.kind, move |win| {
            let _ = land(win);
        });
    }

    /// The record stays as last written. Also the refusal path's, so no form lingers beside a refusal.
    pub(crate) fn close(&self, window: &adw::ApplicationWindow) {
        cut_form_live::end(self.kind);
        self.set(None);
        if let Some(holder) = self.holder(window) {
            holder.set_visible(false);
        }
        cut_form_frame::set_pinned(window, cut_form_frame::open_form_title().as_deref());
    }

    /// Esc closes the form this window drew; `None` when it holds none, so the key travels on.
    pub(crate) fn esc(&self, window: &adw::ApplicationWindow) -> Option<String> {
        if self.open().is_none() || !self.owned_by(window) {
            return None;
        }
        let said = cut_form_live::closed_words(self.kind);
        self.close(window);
        Some(said)
    }

    /// The form an answer starts from, or the sentence that says why there is none to answer.
    pub(crate) fn answering(
        &self,
        window: &adw::ApplicationWindow,
        not_here: &str,
        not_open: &str,
    ) -> Result<F, String> {
        if !self.owned_by(window) {
            return Err(not_here.to_string());
        }
        self.open().ok_or_else(|| not_open.to_string())
    }

    /// One answer's end: the effect lands in place (or as the new record) under the sentence `said` gives it, or
    /// the refusal shows inside the form and nothing is written.
    pub(crate) fn answer(
        &self,
        window: &adw::ApplicationWindow,
        applied: Result<cut::Fx, String>,
        said: impl FnOnce(&cut::Fx) -> String,
    ) -> String {
        match applied {
            Ok(effect) => {
                let said = said(&effect);
                cut_form_live::land(window, self.kind, effect, &said);
                said
            }
            Err(reason) => {
                cut_form_live::refuse(window, self.kind, &reason);
                reason
            }
        }
    }
}
