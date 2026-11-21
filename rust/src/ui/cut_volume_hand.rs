//! F3.6 🔊 Volume by hand — the page half of the flow: the press, the form drawer, the live answers.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::fx_volume;
use crate::fx_zoom;
use crate::shell::Page;
use crate::ui::cut_form_live;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{find_widget_by_name, selection, trim_seconds, zoom_field_row};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// This window's volume-form holder name. Only the Cut tab's instance is ever drawn into or read from —
/// `page_box` runs once per tab, so an unscoped name exists four times per window and every lookup lands on
/// whichever box the walk reaches first (the `fold-badges` / `camera-rows` / `zoom-form` / `speed-form` rule).
fn cut_volume_form_name() -> String {
    format!("volume-form-{}", Page::Cut.label())
}

/// Resolve THIS window's volume-form holder through its own content, so a closed window's surviving tree cannot
/// answer for a live one.
fn volume_form_box_raw(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    find_widget_by_name(&content, &cut_volume_form_name())?
        .downcast::<gtk::Box>()
        .ok()
}

/// F3.6 S1: what pressing 🔊 Volume did — as the sentence for the status line, with the form opened when there
/// is something to settle. NOTHING is recorded on this press: the record is created by the form's first answer
/// ([`land_volume_form`]), because until someone gives the percent there is no loudness to place.
pub fn press_volume_item(window: &adw::ApplicationWindow) -> String {
    let band = selection()
        .filter(|band| band.length() > 0.0)
        .map(|band| (band.start, band.end));
    let known = WINDOW_PAGE.with(
        |WindowPage {
             window_insert_place_known: cell,
             ..
         }| *cell.borrow(),
    ) == Some(true);
    let line = known.then(crate::ui::cut_lane::paste_line);
    match fx_volume::press(band, line) {
        fx_volume::Pressed::Refused => {
            close_volume_form(window);
            fx_volume::NO_SECONDS.to_string()
        }
        pressed => {
            let fx = match (pressed, line) {
                (fx_volume::Pressed::LoudAtLine, Some(at)) => fx_volume::initial_at_line(at),
                (pressed, _) => fx_volume::initial(pressed).unwrap_or_default(),
            };
            // A NEW volume over one lane's seconds is that lane's; one over the footage, or over two lanes, is the bed's.
            let fx = cut::Fx {
                lane: fx_volume::lane_for_press(
                    &crate::ui::window_preview::newest_review_cut().lanes,
                    fx.t,
                    fx.dur,
                ),
                ..fx
            };
            let title = fx_volume::form_title(fx.t, fx.dur);
            show_volume_form(window, &fx);
            format!("{title} \u{2014} say the percent; it lands as you type")
        }
    }
}

/// Hide and empty the volume form. Used by the refusal path too, so a form left open from an earlier press cannot
/// sit on screen while the page says there is nothing to work on.
pub(crate) fn close_volume_form(window: &adw::ApplicationWindow) {
    cut_form_live::end("volume");
    set_volume_form(None);
    if let Some(holder) = volume_form_box_raw(window) {
        holder.set_visible(false);
    }
    // The form is gone, so the pinned heading goes with it and the readings come back (as the zoom's does).
    crate::ui::cut_form_frame::set_pinned(
        window,
        crate::ui::cut_form_frame::open_form_title().as_deref(),
    );
}

/// F3.6 S3: draw the form "Volume a – b" — the five fields in [`fx_volume::FORM_FIELDS`]'s order across two
/// rows as `spec/img/06-volume.png` lays them out, and the note under them. Built into locals and appended LAST in
/// one pass: a widget that already has a parent cannot be appended again and GTK asserts it, so nothing here may
/// travel between calls.
pub(crate) fn show_volume_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    // Hidden FIRST, before anything is touched: while invisible its children cannot read as "already parented
    // here" to a later pass, and the clear below then removes exactly what this holder owns.
    let Some(holder) = volume_form_box_raw(window) else {
        return;
    };
    holder.set_visible(false);
    let stale: Vec<gtk::Widget> = holder
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .collect();
    for old in stale {
        holder.remove(&old);
    }
    CUT_PAGE.with(
        |CutPage {
             last_volume_window: cell,
             ..
         }| *cell.borrow_mut() = Some(window.clone()),
    );
    // The record's own answer: a placed volume on the whole bed stays the bed's when its form opens, even inside a
    // lane's seconds (first rewrite: the form re-derived the lane from the seconds, so the first answer made a
    // whole-bed volume lane-only). A lane that is gone from the cut leaves the bed's.
    let fx = &cut::Fx {
        lane: crate::fx_volume::lane_answer(
            &crate::ui::window_preview::newest_review_cut().lanes,
            &fx.lane,
        ),
        ..fx.clone()
    };

    let heading = gtk::Label::new(Some(&fx_volume::form_title(fx.t, fx.dur)));
    heading.set_xalign(0.0);
    heading.add_css_class("title-4");
    heading.set_widget_name("volume-heading");

    // Row 1: Volume % then Length (s), the order §A.6 reads them and the order the spec's picture shows.
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let percent_key = gtk::Label::new(Some(fx_volume::FORM_FIELDS[0]));
    percent_key.set_xalign(0.0);
    let percent = gtk::Entry::new();
    percent.set_widget_name("volume-field-percent");
    percent.set_text(&format!("{:.0}", fx_volume::percent_of(fx.gain)));
    percent.set_tooltip_text(Some(fx_volume::VOLUME_HELP_FULL));
    percent.set_width_chars(6);
    top.append(&percent_key);
    top.append(&percent);
    top.append(&zoom_field_row(
        fx_volume::FORM_FIELDS[1],
        &format!(
            "how long the change lasts, in the video's own seconds; {} s is the shortest this form takes",
            fx_volume::MIN_SECONDS
        ),
        "volume-field-length",
        &trim_seconds(fx.dur),
    ));

    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    bottom.append(&zoom_field_row(
        fx_volume::FORM_FIELDS[2],
        fx_volume::FADE_IN_HELP,
        "volume-field-fade-in",
        &trim_seconds(fx.trans),
    ));
    bottom.append(&zoom_field_row(
        fx_volume::FORM_FIELDS[3],
        fx_volume::FADE_OUT_HELP,
        "volume-field-fade-out",
        &trim_seconds(fx.tout),
    ));
    let curve_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let curve_key = gtk::Label::new(Some(fx_volume::FORM_FIELDS[4]));
    curve_key.set_xalign(0.0);
    let curve_choice = gtk::DropDown::from_strings(&fx_zoom::CURVE_CHOICES);
    curve_choice.set_widget_name("volume-field-curve");
    curve_choice.set_tooltip_text(Some(fx_zoom::CURVE_HELP));
    curve_row.append(&curve_key);
    curve_row.append(&curve_choice);
    bottom.append(&curve_row);

    // No Apply and no Cancel (F3.8 S5): every answer lands as it is given, and ↶ Undo is the way back.
    let footer = super::cut_form_buttons::form_note("volume");

    holder.append(&heading);
    holder.append(&top);
    holder.append(&bottom);
    holder.append(&footer);
    holder.set_visible(true);
    // Stored only now that the widgets exist and belong to THIS window: `volume_form_open()` then always means
    // "there is a form on screen behind it", never "a value was parked somewhere".
    set_volume_form(Some(volume_form_of(fx)));
    cut_form_live::begin(window, "volume");
    wire_volume_fields(window, &curve_choice);
}

fn volume_form_of(fx: &cut::Fx) -> fx_volume::Form {
    fx_volume::Form {
        t: fx.t,
        percent: fx_volume::percent_of(fx.gain),
        dur: fx.dur,
        trans: fx.trans,
        tout: fx.tout,
        curve: fx_zoom::CURVE_CHOICES[0].to_string(),
        lane: fx.lane.clone(),
    }
}

/// F3.6 S2/S3: the form open on the page, as its latest answer left it. What a widget test reads to assert the same state
/// the logic test asserts ([`fx_volume::Form`]) rather than a painted field.
pub fn volume_form_open() -> Option<fx_volume::Form> {
    CUT_PAGE.with(
        |CutPage {
             volume_form: cell, ..
         }| cell.borrow().clone(),
    )
}

fn set_volume_form(form: Option<fx_volume::Form>) {
    CUT_PAGE.with(
        |CutPage {
             volume_form: cell, ..
         }| *cell.borrow_mut() = form,
    );
}

fn volume_form_owner(window: &adw::ApplicationWindow) -> bool {
    CUT_PAGE.with(
        |CutPage {
             last_volume_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .map(|w: &adw::ApplicationWindow| w.as_ptr() == window.as_ptr())
                .unwrap_or(false)
        },
    )
}

/// One of this window's volume-field entries, by name, looked up through the window that owns the form.
fn volume_entry(name: &str) -> Option<gtk::Entry> {
    CUT_PAGE.with(
        |CutPage {
             last_volume_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
        },
    )
}

/// This window's Curve dropdown.
fn volume_dropdown(name: &str) -> Option<gtk::DropDown> {
    CUT_PAGE.with(
        |CutPage {
             last_volume_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::DropDown>().ok())
        },
    )
}

/// F3.6 S3/S4: one answer. Reads the five fields back, hands them to [`fx_volume::apply`] (which clamps the
/// percent to the ceiling, shares the fades by §A.2 and decides what `ease` key the curve writes), and lands the
/// result through [`cut_form_live::land`]: the record the form was opened on changes in place, a new one is
/// created by the first valid answer. A refusal writes nothing and shows inside the form.
pub fn land_volume_form(window: &adw::ApplicationWindow) -> String {
    if !volume_form_owner(window) {
        return "no volume form on this page \u{2014} mark a stretch or put the line down first"
            .to_string();
    }
    let Some(stored) = volume_form_open() else {
        return "no volume form open \u{2014} press \u{1f50a} Volume first".to_string();
    };
    // A field that does not parse keeps what the form held rather than becoming 0: a half-typed "20" must not
    // silence a passage. Same rule as the speed form's reader.
    let read = |name: &str, keep: f64| -> f64 {
        volume_entry(name)
            .map(|entry| entry.text().trim().to_string())
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(keep)
    };
    let curve = volume_dropdown("volume-field-curve")
        .and_then(|drop| {
            drop.selected_item()
                .and_downcast::<gtk::StringObject>()
                .map(|item| item.string().to_string())
        })
        .unwrap_or_else(|| stored.curve.clone());
    let form = fx_volume::Form {
        t: stored.t,
        percent: read("volume-field-percent", stored.percent),
        dur: read("volume-field-length", stored.dur),
        trans: read("volume-field-fade-in", stored.trans),
        tout: read("volume-field-fade-out", stored.tout),
        curve,
        // §1's `lane`: not a field, so nothing re-derives it here — [`show_volume_form`] settled it against this
        // window's lanes when the form opened (the press's own seconds, or the edited record's answer), and no
        // field the user can type moves who owns those seconds.
        lane: stored.lane,
    };
    set_volume_form(Some(form.clone()));
    match fx_volume::apply(&form) {
        Ok(effect) => {
            let said = fx_volume::placed_status(&effect);
            cut_form_live::land(window, "volume", effect, &said);
            said
        }
        Err(reason) => {
            // The reason prints verbatim and the form STAYS OPEN, so the number can be corrected where it was typed.
            cut_form_live::refuse(window, "volume", &reason);
            reason
        }
    }
}

/// F3.6: Esc closes an open volume form, and claims no other key; the record stays as last written. Returns
/// `None` when nothing was open, or when this window is not the one holding it, so the key travels on.
pub fn press_volume_esc(window: &adw::ApplicationWindow) -> Option<String> {
    if volume_form_open().is_none() || !volume_form_owner(window) {
        return None;
    }
    let said = cut_form_live::closed_words("volume");
    close_volume_form(window);
    Some(said)
}

/// F3.8 S5: the four entries land after their pause, the curve at once.
fn wire_volume_fields(window: &adw::ApplicationWindow, curve: &gtk::DropDown) {
    super::cut_form_buttons::wire_live_fields(window, "volume", |win| {
        let _ = land_volume_form(win);
    });
    cut_form_live::on_pick(window, curve, land_volume_form);
}

/// Esc releases an open volume form, wired after `set_content` like every other control. Claims Escape only when
/// this window owns a form; otherwise the key travels on to whatever else is listening.
pub(crate) fn wire_volume_esc(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_buttons::wire_esc(window, press_volume_esc);
}

pub fn paused_preview_gain(t: f64) -> f64 {
    fx_volume::heard_while_paused(&crate::ui::window_preview::newest_review_cut().fx, t)
}
