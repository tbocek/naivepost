//! §05-cut#1-screen — the effects lane's rows and the preview panel redrawn from them. Every number comes
//! from `fx_lane`'s view-model (`lane_layout`, `paused_scene`, `playing_scene`, `plate_for`); the UI only
//! pushes state into named widgets.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut_screen;
use crate::fx_aspect;
use crate::fx_band;
use crate::fx_lane;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window as ui;

/// The lane's CSS, built from `fx_lane::bar_colour`: one class per kind plus the staying zoom's own and the
/// two outline classes the held overlay and a box under the hand wear.
fn install_lane_css_once() {
    if CUT_PAGE.with(
        |CutPage {
             lane_css_loaded: cell,
             ..
         }| cell.get(),
    ) {
        return;
    }
    let mut css = String::new();
    let violet = fx_lane::HELD_OUTLINE;
    css.push_str(&format!(
        ".held-effect {{ border: 2px dashed rgba({}, {}, {}, 1.0); }}\n",
        (violet[0] * 255.0).round() as i32,
        (violet[1] * 255.0).round() as i32,
        (violet[2] * 255.0).round() as i32
    ));
    css.push_str(".drawing-box { border: 1px dashed #ffffff; }\n");
    css.push_str(&super::cut_preview_frame::css());

    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().expect("a display to style"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    CUT_PAGE.with(
        |CutPage {
             lane_css_loaded: cell,
             ..
         }| cell.set(true),
    );
}

/// One of this window's preview widgets, resolved through its own content: GTK does not destroy a window on
/// `close()`, so a search from the window object can walk into a closed window's tree.
pub(crate) fn preview_widget(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    let content = window.content()?;
    ui::find_widget_by_name(&content, name)
}

/// Redraw the effects lane and the preview panel from this window's cut, held effect and red line.
///
/// Build-once-then-update-properties (F2.10): children are appended only when their count changed and
/// removed FROM THEIR HOLDER. Invisible overlays are hidden by opacity; adding and removing widgets
/// mid-refresh trips `gtk_box_append`'s parent assertion.
pub fn refresh_effects_lane(window: &adw::ApplicationWindow) {
    // The band costs a row per camera AND per cut lane, and an effect adds a row to the lane, so the surfaces
    // are sized to the cut first: a `DrawingArea` clips its draw callback to its allocation.
    crate::ui::cut_tracks::fit_band_height_for_window(
        window,
        &crate::ui::cut_view::band_scene_for(),
    );
    if CUT_PAGE.with(
        |CutPage {
             lane_refresh: cell, ..
         }| cell.get(),
    ) {
        return;
    }
    CUT_PAGE.with(
        |CutPage {
             lane_refresh: cell, ..
         }| cell.set(true),
    );
    install_lane_css_once();

    let cut_ = crate::ui::window_preview::newest_review_cut();
    let t = crate::ui::cut_paste_line::paste_line();
    // The held effect is identified by its index in the cut's list; one not on this cut holds no overlay.
    let mut held_index = crate::ui::cut_hand::held_effect().and_then(|held| {
        cut_.fx
            .iter()
            .position(|effect| effect.kind == held.kind && effect.t == held.t)
    });
    let mut scene = fx_lane::paused_scene(&cut_.fx, t, held_index, false);
    // F3.8 S2 (`Hold drops when the line walks > 1/24 s off the band`): refresh is where the page learns the
    // line moved. 1/24 s is one frame at 24 fps; the slack is because the clock keeps running while something
    // is in hand, so a band whose edge crosses the line by a frame must not vanish mid-drag.
    if let Some(index) = held_index {
        if let Some(effect) = cut_.fx.get(index) {
            if fx_band::hold_drops(effect.t, effect.dur, t) {
                ui::set_held_effect(None);
                held_index = None;
            }
        }
    }
    // `paused_scene` leaves the record in hand OUT of `overlays`, so it is added back here as the full-alpha
    // outlined one (index from `held_index`).
    if let Some(index) = held_index {
        if let Some(effect) = cut_.fx.get(index) {
            if effect.effect_kind().is_some_and(fx_lane::drawn_paused) {
                scene
                    .overlays
                    .push((index, effect.effect_kind().expect("filtered above"), 1.0));
            }
        }
    }

    if let Some(rect) = preview_widget(window, "preview-camera-rect") {
        // F3.1 S1: while a zoom is armed the camera layer goes DOWN so the whole source shows; opacity is added
        // AND removed off `armed`.
        let armed = ui::zoom_armed();
        rect.set_opacity(if armed || scene.rect_stroke_px <= 0.0 {
            0.0
        } else {
            1.0
        });
    }
    crate::ui::cut_preview_frame::repaint(window);
    if let Some(stack) =
        preview_widget(window, "preview-overlays").and_then(|w| w.downcast::<gtk::Box>().ok())
    {
        crate::ui::cut_preview_panel::sync_overlay_stack(&stack, &scene, held_index);
    }
    if let Some(panel) = preview_widget(window, "preview-panel") {
        // F3.1 S1: the arm's own mark on the panel, as `set_camera_layer_down` applies; a refresh must paint it too.
        set_class(&panel, "zoom-camera-down", ui::zoom_armed());
        // The room is the panel's own width once laid out. Before layout GTK reports 0 ("not measured yet"), so
        // the natural size stands in; reading 0 as no room would hide the plate from headless checks (`fx_lane::room_px`).
        let (minimum, natural) = panel.preferred_size();
        let asked = natural.width().max(minimum.width());
        let room = fx_lane::room_px(panel.width() as f64, asked.max(0) as f64);
        // The plate says the debt of the record under the red line.
        let said = fx_lane::plate_for(fx_lane::plate_debt_at(&cut_.fx, t), room);
        if let Some(plate) =
            preview_widget(window, "preview-plate").and_then(|w| w.downcast::<gtk::Label>().ok())
        {
            match said {
                Some(text) => {
                    plate.set_text(&text);
                    plate.set_visible(true);
                }
                None => plate.set_visible(false),
            }
        }
    }

    CUT_PAGE.with(
        |CutPage {
             lane_refresh: cell, ..
         }| cell.set(false),
    );
}

/// F3.8 S1/S2: how wide a bar on this lane is, in pixels, for a record of `dur` seconds: its length times
/// the page's pixels-per-second. The thresholds ([`fx_band::grab_at`], [`fx_band::kill_open`]) are in pixels
/// (§A.9): a grip is a reach for the hand, not a length of film.
pub fn cut_bar_width_px(dur: f64) -> f64 {
    dur * ui::SELECT_SURFACE_PPS
}

/// Add or remove a CSS class by state, so an outlined widget is always today's answer.
pub(crate) fn set_class<W: AsRef<gtk::Widget>>(widget: &W, class: &str, on: bool) {
    let widget = widget.as_ref();
    if on {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}

/// Find a direct child of `holder` by name. Direct only: a tree-wide search can land on a closed window's copy.
pub(crate) fn find_in_holder(holder: &gtk::Widget, name: &str) -> Option<gtk::Box> {
    let mut child = holder.first_child();
    while let Some(node) = child {
        if node.widget_name() == name {
            return node.downcast::<gtk::Box>().ok();
        }
        child = node.next_sibling();
    }
    None
}

/// The form column as the page sits idle (§1's "Form column", §A's "Idle rows"). A Grid named `cut-form`,
/// one row per reading, each value named off `cut_screen::readout_widget` so a test reads the same seven rows.
///
/// Aspect ratio carries the F3.2 dropdown (`aspect-choice`, from `fx_aspect::ASPECTS`), which writes through
/// `press_aspect` and repaints its row, so the readout never drifts from the control. The thumbnail size is the
/// grip at the bottom of the picture rows (§1 badge 2, `cut_band_trim`).
pub(crate) fn cut_form_column() -> gtk::Grid {
    let form = gtk::Grid::new();
    form.set_widget_name("cut-form");
    form.set_row_spacing(2);
    // The grid fills its pane: pinned to `Start` there was no right edge for a value to sit against.
    form.set_halign(gtk::Align::Fill);
    form.set_hexpand(true);
    form.set_column_homogeneous(false);
    form.set_column_spacing(8);
    // A page with no cut yet shows zeros so no row is blank.
    let cut_ = crate::cut::Cut::default();
    let rows = cut_screen::idle_readouts(cut_screen::ASPECT_DEFAULT, 0.0, None, &cut_, 0.0);
    for (index, row) in rows.iter().enumerate() {
        let name = cut_screen::readout_widget(row.label);
        let key = gtk::Label::new(Some(&format!("{}:", row.label)));
        key.set_xalign(0.0);
        key.add_css_class("dim-label");
        key.set_widget_name(&format!("{name}-key"));
        // The value reads at the RIGHT end (§1). GtkGrid has no per-column expand flag: a column grows when its
        // widgets expand, so the value cells carry it.
        let value = gtk::Label::new(Some(&row.value));
        value.set_xalign(1.0);
        value.set_hexpand(true);
        value.set_widget_name(&name);
        form.attach(&key, 0, index as i32, 1, 1);
        form.attach(&value, 1, index as i32, 1, 1);
    }
    // F3.2: the Aspect ratio dropdown lists `fx_aspect::ASPECTS` (§B's five shapes, source first), not a local
    // list. Its tooltip is §B's `DROPDOWN_HELP`. The selection reads the LIVE cut; an unset aspect is source (index 0).
    //
    // It goes BESIDE the readout in a third column: `refresh_aspect_readout` (`cut_text_hand.rs`) repaints that
    // label on every Undo/Revert/Clear and `tests/suite/aspect_choice_widgets.rs` reads it, so the control
    // must not replace the label. Every plain value expands to the pane's right edge (§1); this cell is readout + dropdown.
    if let Some(aspect_row) = cut_screen::IDLE_FORM_ROWS
        .iter()
        .position(|l| *l == "Aspect ratio")
        .map(|row| row as i32)
    {
        let choice = gtk::DropDown::from_strings(&fx_aspect::ASPECTS);
        choice.set_widget_name("aspect-choice");
        choice.set_tooltip_text(Some(fx_aspect::DROPDOWN_HELP));
        let start = fx_aspect::ASPECTS
            .iter()
            .position(|s| *s == cut_.aspect)
            .unwrap_or(0);
        choice.set_selected(start as u32);
        // The readout and its control become ONE value cell; the label keeps its name so the repaint and tests find it.
        let aspect_name = cut_screen::readout_widget("Aspect ratio");
        let held = form
            .observe_children()
            .iter::<glib::Object>()
            .filter_map(Result::ok)
            .filter_map(|child| child.downcast::<gtk::Widget>().ok())
            .find(|widget| widget.widget_name() == aspect_name);
        if let Some(label) = held {
            form.remove(&label);
            let cell = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            cell.set_hexpand(true);
            cell.set_halign(gtk::Align::End);
            cell.append(&label);
            cell.append(&choice);
            form.attach(&cell, 1, aspect_row, 1, 1);
        } else {
            form.attach(&choice, 1, aspect_row, 1, 1);
        }
    }
    form
}
