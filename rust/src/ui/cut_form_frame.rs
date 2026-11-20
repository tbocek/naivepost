//! §05-cut#1-screen — the form column's PINNED parts. `spec/inventory/cut.md` §A spells the column as
//! three things, not one: "pinned heading (title + ✕ \"close this form — nothing is lost that was not
//! already saved\"), a scroller holding either the idle rows or a form body, pinned footer for buttons".

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui;
use crate::ui::window::find_widget_by_name;

/// §A's tooltip for the heading's ✕, spelled once here because it is this widget's sentence.
pub const CLOSE_TIP: &str = "close this form \u{2014} nothing is lost that was not already saved";

/// The cross's label. §A names it ✕ and §1's badge list reuses the same glyph for the other closes.
pub const CLOSE_LABEL: &str = "\u{2715}";

pub const NOTHING_OPEN: &str = "nothing is open \u{2014} the timeline shows the idle readings";

/// The box inside `cut-form-scroller` that holds the idle rows and every form holder.
pub const BODY_NAME: &str = "cut-form-body";

pub fn frame(body: &gtk::Widget) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 4);
    column.set_widget_name("cut-form-frame");
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    heading.set_widget_name("cut-form-heading");
    // §A's own pinned footer, inside the column so GTK keeps it at the column's bottom edge under the
    // scrolling body. No form puts buttons in it any more (F3.8 S5, F2.12 S4: every form is live and ends with its
    // note); it stays hidden while it holds nothing. (2026-11-19: the Insert form had a footer box of its own,
    // below the band, and its "Insert it" was never seen.)
    let idle_footer = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    idle_footer.set_widget_name("cut-form-footer");
    idle_footer.set_visible(false);
    let title = gtk::Label::new(None);
    title.set_widget_name("cut-form-title");
    title.set_xalign(0.0);
    title.add_css_class("heading");
    // Ellipsised rather than wrapped: the heading is one line by §A, and a two-line heading would move the
    // scroller's top edge between forms.
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_hexpand(true);
    let close = gtk::Button::with_label(CLOSE_LABEL);
    close.set_widget_name("cut-form-close");
    close.set_tooltip_text(Some(CLOSE_TIP));
    close.set_valign(gtk::Align::Center);
    heading.append(&title);
    heading.append(&close);
    heading.set_visible(false);

    let scroller = gtk::ScrolledWindow::new();
    scroller.set_widget_name("cut-form-scroller");
    // Vertical only, and `External` horizontally so a wide form cannot widen the column (§A's scroller holds
    // either the idle rows or a form body, and the column's width is the page's, not the form's).
    scroller.set_policy(gtk::PolicyType::External, gtk::PolicyType::Automatic);
    scroller.set_vexpand(true);
    let scrolled = gtk::Box::new(gtk::Orientation::Vertical, 4);
    scrolled.set_widget_name(BODY_NAME);
    scrolled.append(body);
    scroller.set_child(Some(&scrolled));
    scroller.connect_child_notify({
        let scroller = scroller.clone();
        move |_pspec| {
            scroll_to_top_of(&scroller);
        }
    });
    let heading_for_adjust = heading.clone();
    let correcting = std::rc::Rc::new(std::cell::Cell::new(false));
    let hold = correcting;
    scroller.vadjustment().connect_value_changed(move |adjust| {
        if heading_for_adjust.is_visible() || hold.get() || adjust.value() <= adjust.lower() {
            return;
        }
        hold.set(true);
        adjust.set_value(adjust.lower());
        hold.set(false);
    });

    column.append(&heading);
    column.append(&scroller);
    column.append(&idle_footer);
    column
}

pub fn scroll_to_top_of(scroller: &gtk::ScrolledWindow) {
    let adjust = scroller.vadjustment();
    adjust.set_value(adjust.lower());
}

pub fn scroll_to_top(window: &adw::ApplicationWindow) -> bool {
    let Some(scroller) = named(window, "cut-form-scroller") else {
        return false;
    };
    let Some(scroller) = scroller.downcast::<gtk::ScrolledWindow>().ok() else {
        return false;
    };
    scroll_to_top_of(&scroller);
    true
}

/// The frame's widgets, newest window winning like every other per-window reader here.
fn named(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    let content = window.content()?;
    find_widget_by_name(content.upcast_ref(), name)
}

/// Empty a holder: what it owns comes out, never by a tree-wide name search (a closed window's widgets stay parented
/// somewhere).
pub(crate) fn clear_children(holder: &gtk::Box) {
    let stale: Vec<gtk::Widget> = holder
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .collect();
    for old in stale {
        holder.remove(&old);
    }
}

pub fn set_readings(window: &adw::ApplicationWindow, show: bool) -> bool {
    let Some(grid) = named(window, "cut-form") else {
        return false;
    };
    grid.set_visible(show);
    true
}

/// The column's OWN pinned footer (§A's), inside the frame under its scroller.
fn column_footer(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    named(window, "cut-form-footer")?
        .downcast::<gtk::Box>()
        .ok()
}

pub fn set_pinned(window: &adw::ApplicationWindow, heading: Option<&str>) -> bool {
    let (Some(title), Some(head)) = (
        named(window, "cut-form-title").and_then(|w| w.downcast::<gtk::Label>().ok()),
        named(window, "cut-form-heading"),
    ) else {
        return false;
    };
    if named(window, "cut-form-footer").is_none() {
        return false;
    }
    match heading {
        Some(words) => {
            title.set_text(words);
            head.set_visible(true);
            // §A's scroller holds EITHER the idle rows OR a form body. The form holders sit in this column
            // under the readings, so a form opened with the eight rows still showing stacked both, the
            // column outgrew its pane and the heading with its ✕ was painted above the window's top edge.
            set_readings(window, false);
            if let Some(footer) = column_footer(window) {
                // Only show a footer that actually holds something: a form that puts no buttons here (every live
                // form, the ✕ path) would otherwise paint a bare 4 px box.
                footer.set_visible(footer.observe_children().iter::<glib::Object>().count() > 0);
            }
        }
        None => {
            title.set_text("");
            head.set_visible(false);
            // A closed form leaves no buttons behind: an empty footer would still paint its 4 px box.
            if let Some(footer) = column_footer(window) {
                clear_children(&footer);
                footer.set_visible(false);
            }
            set_readings(window, true);
        }
    }
    true
}

pub fn open_form_title() -> Option<String> {
    if ui::insert_open().is_some() {
        // F2.12 S4 (2026-11-19): the form stands on the insert it placed, as an effect form on its record ("edit
        // Image"); "new" only while no answer of it has landed (a refused first placement).
        let placed = ui::cut_form_live::target().is_some_and(|target| {
            target.kind == ui::cut_form_live::INSERT && target.placed.is_some()
        });
        return Some(format!("{} Insert", if placed { "edit" } else { "new" }));
    }
    if ui::zoom_form_open().is_some() {
        return Some("place the zoom".to_string());
    }
    if ui::cut_hand::held_effect().is_some() {
        return Some("edit the effect".to_string());
    }
    if ui::cut_hand::held_clip_or_edge().is_some() || ui::cut_hand::held_edge().is_some() {
        return Some("picked up clip".to_string());
    }
    None
}

pub fn press_close(window: &adw::ApplicationWindow) -> String {
    // F2.12 S4 (2026-11-19): the Insert form closes like every live form, with its record as last written.
    if ui::insert_open().is_some() {
        let said = ui::close_insert_form(window);
        set_pinned(window, None);
        scroll_to_top(window);
        return said;
    }
    // F3.8 S5: an effect form closes with the record as its last answer wrote it; ↶ Undo is the way back.
    if let Some(target) = ui::cut_form_live::target() {
        let said = ui::cut_form_live::closed_words(&target.kind);
        ui::window_selection::close_any_effect_form(window);
        // The arm a caption or drawing box left up goes with its form, as Esc takes it (F3.4/F3.5).
        ui::cut_text_hand::release_text_arm_only();
        ui::release_svg_arm_only();
        // A record still in hand goes down with its form, as a ✕ on the hold alone would put it.
        let _ = ui::press_band_esc(window);
        set_pinned(window, None);
        scroll_to_top(window);
        return said;
    }
    if ui::zoom_form_open().is_some() {
        ui::close_zoom_form(window);
        set_pinned(window, None);
        return "zoom form closed \u{2014} nothing placed".to_string();
    }
    if let Some(said) = ui::press_band_esc(window) {
        set_pinned(window, None);
        // Back to the readings, from their first line (§1).
        scroll_to_top(window);
        return said;
    }
    set_pinned(window, None);
    scroll_to_top(window);
    NOTHING_OPEN.to_string()
}

/// Attach the cross's click. Called from `build_window` after `set_content`, like every other control, so
/// the button is inside the realized tree and a test's `emit_by_name("clicked")` reaches it.
pub fn wire_close(window: &adw::ApplicationWindow) {
    let Some(button) =
        named(window, "cut-form-close").and_then(|w| w.downcast::<gtk::Button>().ok())
    else {
        return;
    };
    let win = window.clone();
    button.connect_clicked(move |_| {
        let said = press_close(&win);
        if let Some(status) = ui::find_status(win.upcast_ref()) {
            status.set_text(&said);
        }
    });
}
