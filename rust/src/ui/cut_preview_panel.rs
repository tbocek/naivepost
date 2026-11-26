//! §06-effects#2 — the Cut page's preview frame, assembled in one call. No rule lives here: everything comes from
//! [`crate::fx_lane`]'s view-model, pushed in by `window::refresh_effects_lane`.

use gtk::prelude::*;
use gtk4 as gtk;

use crate::fx_lane;
use crate::ui::cut_lane_rows::find_in_holder;
use crate::ui::cut_lane_rows::set_class;
use crate::ui::{cut_picture, cut_preview_frame};

pub fn install(page_box: &gtk::Box, previous: &gtk::Widget) -> gtk::Widget {
    // One `Overlay` over the picture, every mark on top; the boxes keep their names because tests read them.
    // The height is pinned (135 = 240 x 9/16) and every overlay is measured: a filling child stretches the panel
    // below the picture, and a `DrawingArea` clips its draw func to its allocation.
    let preview = gtk::Overlay::new();
    preview.set_widget_name("preview-panel");
    preview.set_size_request(
        crate::ui::window::PREVIEW_PANEL_W as i32,
        crate::ui::window::PREVIEW_PANEL_H as i32,
    );
    preview.set_halign(gtk::Align::Start);
    preview.set_tooltip_text(Some(
        "paused: everything outside the camera rect dimmed \u{00b7} playing: only the mask and the titles",
    ));

    let rect = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rect.set_widget_name("preview-camera-rect");
    rect.set_hexpand(true);
    rect.set_vexpand(true);
    rect.set_size_request(
        crate::ui::window::PREVIEW_PANEL_W as i32,
        crate::ui::window::PREVIEW_PANEL_H as i32,
    );
    rect.append(&cut_picture::build());
    preview.set_child(Some(&rect));

    // The dim is painted by `cut_preview_frame::paint_paused`, not a CSS box: one over the panel would cover the crop.

    // One child per effect drawing while paused, named `preview-overlay-<i>`; visible with no size of its own, since
    // the surface above paints the same records' words.
    let overlays = gtk::Box::new(gtk::Orientation::Vertical, 0);
    overlays.set_widget_name("preview-overlays");
    preview.add_overlay(&overlays);

    let plate = gtk::Label::new(None);
    plate.set_widget_name("preview-plate");
    plate.set_valign(gtk::Align::Center);
    plate.set_halign(gtk::Align::Center);
    preview.add_overlay(&plate);
    preview.set_measure_overlay(&plate, true);
    preview.set_clip_overlay(&plate, true);

    let frame = cut_preview_frame::build();
    frame.set_size_request(
        crate::ui::window::PREVIEW_PANEL_W as i32,
        crate::ui::window::PREVIEW_PANEL_H as i32,
    );
    preview.add_overlay(&frame);
    preview.set_measure_overlay(&frame, true);
    preview.set_clip_overlay(&frame, true);

    page_box.insert_child_after(&preview, Some(previous));
    preview.upcast()
}

/// Raise the panel's floor so the picture fills the upper pane (§A: "min height 160").
pub fn grow_to(preview: &gtk::Widget, width: f64, height: f64) {
    // A pane smaller than PREVIEW_PANEL_W/H must not be forced up, or GTK clips the picture at its right edge.
    let wide = width.max(crate::ui::window::PREVIEW_PANEL_W);
    let tall = height
        .max(crate::ui::cut_page_layout::PREVIEW_FLOOR_H)
        .max(crate::ui::window::PREVIEW_PANEL_H);
    preview.set_size_request(wide as i32, tall as i32);
    if let Some(rect) = preview
        .downcast_ref::<gtk::Overlay>()
        .and_then(|panel| panel.child())
    {
        rect.set_size_request(wide as i32, tall as i32);
    }
    // A measured overlay: its own 135 px request would drag the panel's minimum back down.
    if let Some(frame) = preview
        .downcast_ref::<gtk::Overlay>()
        .map(|panel| panel.upcast_ref::<gtk::Widget>().clone())
        .as_ref()
        .and_then(|panel| overlay_child_named(panel, crate::ui::cut_preview_frame::FRAME_NAME))
    {
        frame.set_size_request(wide as i32, tall as i32);
    }
}

fn overlay_child_named(panel: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    let mut node = panel.first_child();
    while let Some(child) = node {
        if child.widget_name() == name {
            return Some(child);
        }
        node = child.next_sibling();
    }
    None
}

pub(crate) fn sync_overlay_stack(
    stack: &gtk::Box,
    scene: &fx_lane::PausedScene,
    held_index: Option<usize>,
) {
    let wanted: Vec<String> = scene
        .overlays
        .iter()
        .map(|(index, _, _)| format!("preview-overlay-{index}"))
        .collect();
    let mut node = stack.first_child();
    while let Some(child) = node {
        let next = child.next_sibling();
        if !wanted.contains(&child.widget_name().to_string()) {
            stack.remove(&child);
        }
        node = next;
    }
    for (index, _kind, alpha) in &scene.overlays {
        let name = format!("preview-overlay-{index}");
        let overlay = ensure_named_child(stack, &name, |_| {
            let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
            box_.set_vexpand(true);
            box_
        });
        // §2: "the held one full"; every other keeps its glide's alpha.
        let shown = if Some(*index) == held_index && scene.held_full {
            1.0
        } else {
            *alpha
        };
        overlay.set_opacity(shown);
        // Removed by state too: an outline left on would claim the effect is still in hand.
        set_class(
            &overlay,
            "held-effect",
            Some(*index) == held_index && scene.held_outline_dashed,
        );
    }
}

/// Direct only: a tree-wide search can land on another window's copy (a closed GTK window is not destroyed).
fn ensure_named_child<F: FnOnce(i32) -> gtk::Box>(
    holder: &gtk::Box,
    name: &str,
    make: F,
) -> gtk::Box {
    if let Some(found) = find_in_holder(holder.as_ref(), name) {
        return found;
    }
    let made = make(holder.height().max(1));
    made.set_widget_name(name);
    holder.append(&made);
    made
}
