//! §05-cut#1-screen — the effects lane's rows and the preview panel redrawn from them. Every number comes from
//! `fx_lane`'s view-model; the UI only pushes state into named widgets.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut_screen;
use crate::fx_aspect;
use crate::fx_band;
use crate::fx_lane;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window as ui;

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

/// Resolved through the window's own content: GTK does not destroy a closed window, so a search could walk into it.
pub(crate) fn preview_widget(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    let content = window.content()?;
    ui::find_widget_by_name(&content, name)
}

/// Build once, then update properties (F2.10): children are appended only when their count changed; adding and
/// removing widgets mid-refresh trips `gtk_box_append`'s parent assertion.
pub fn refresh_effects_lane(window: &adw::ApplicationWindow) {
    // Sized to the cut first (a row per camera, cut lane and effect row): a `DrawingArea` clips to its allocation.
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
    let mut held_index = crate::ui::cut_hand::held_effect().and_then(|held| {
        cut_.fx
            .iter()
            .position(|effect| effect.kind == held.kind && effect.t == held.t)
    });
    let mut scene = fx_lane::paused_scene(&cut_.fx, t, held_index, false);
    // F3.8 S2: hold drops when the line walks > 1/24 s (one frame) off the band; the slack keeps a band whose edge
    // crosses the line by a frame from vanishing mid-drag.
    if let Some(index) = held_index {
        if let Some(effect) = cut_.fx.get(index) {
            if fx_band::hold_drops(effect.t, effect.dur, t) {
                ui::set_held_effect(None);
                held_index = None;
            }
        }
    }
    // `paused_scene` leaves the record in hand out of `overlays`, so it is added back here at full alpha, outlined.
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
        // F3.1 S1: while a zoom is armed the camera layer goes down so the whole source shows.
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
        set_class(&panel, "zoom-camera-down", ui::zoom_armed());
        // Before layout GTK reports 0 width, so the natural size stands in (else the plate would hide headless).
        let (minimum, natural) = panel.preferred_size();
        let asked = natural.width().max(minimum.width());
        let room = fx_lane::room_px(panel.width() as f64, asked.max(0) as f64);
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

/// F3.8 S1/S2: in pixels, since the grip thresholds are pixels (§A.9): a reach for the hand, not a length of film.
pub fn cut_bar_width_px(dur: f64) -> f64 {
    dur * ui::SELECT_SURFACE_PPS
}

pub(crate) fn set_class<W: AsRef<gtk::Widget>>(widget: &W, class: &str, on: bool) {
    let widget = widget.as_ref();
    if on {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}

/// Direct children only: a tree-wide search can land on a closed window's copy.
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

/// §1's "Form column", §A's "Idle rows": one row per reading, each value named off `cut_screen::readout_widget`.
pub(crate) fn cut_form_column() -> gtk::Grid {
    let form = gtk::Grid::new();
    form.set_widget_name("cut-form");
    form.set_row_spacing(2);
    // Filled, so a value has a right edge to sit against.
    form.set_halign(gtk::Align::Fill);
    form.set_hexpand(true);
    form.set_column_homogeneous(false);
    form.set_column_spacing(8);
    let cut_ = crate::cut::Cut::default();
    let rows = cut_screen::idle_readouts(cut_screen::ASPECT_DEFAULT, 0.0, None, &cut_, 0.0);
    for (index, row) in rows.iter().enumerate() {
        let name = cut_screen::readout_widget(row.label);
        let key = gtk::Label::new(Some(&format!("{}:", row.label)));
        key.set_xalign(0.0);
        key.add_css_class("dim-label");
        key.set_widget_name(&format!("{name}-key"));
        // The value reads at the right end (§1). GtkGrid has no per-column expand, so the value cells carry it.
        let value = gtk::Label::new(Some(&row.value));
        value.set_xalign(1.0);
        value.set_hexpand(true);
        value.set_widget_name(&name);
        form.attach(&key, 0, index as i32, 1, 1);
        form.attach(&value, 1, index as i32, 1, 1);
    }
    // F3.2: the Aspect ratio dropdown lists `fx_aspect::ASPECTS` and reads the live cut (unset = source, index 0). It
    // goes beside the readout, which `refresh_aspect_readout` repaints on every Undo/Revert/Clear.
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
