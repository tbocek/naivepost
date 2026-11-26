//! Rests a Cut-page snapshot's dividers at §A's `paned 660/380`: headless, nothing drags the handle.

use adw::prelude::*;
use gtk4 as gtk;

/// Asked from a drain after the window took §1's size: headless `notify::height` never fires once allocated.
pub fn rest_page_splits(window: &adw::ApplicationWindow) {
    if let Some(divider) = crate::ui::find_source_widget(window, "main-divider")
        .and_then(|w| w.downcast::<gtk::Paned>().ok())
    {
        crate::ui::window_divider::rest_split(&divider);
    }
    let Some(vsplit) = crate::ui::find_source_widget(window, "cut-page-split")
        .and_then(|w| w.downcast::<gtk::Paned>().ok())
    else {
        return;
    };
    vsplit.set_position(
        vsplit
            .height()
            .max(crate::ui::cut_page_layout::SELF_SPLIT_TOP_PX),
    );
    if let Some(hsplit) = crate::ui::find_source_widget(window, "cut-top")
        .and_then(|w| w.downcast::<gtk::Paned>().ok())
    {
        hsplit.set_position(crate::ui::cut_page_layout::SELF_SPLIT_PREVIEW_PX);
    }
    crate::snapshot_face::pump_context(16);
    report_form_column(window);
}

/// Print the form column's allocation at the shot size, to explain a render opening on another reading.
pub fn report_form_column(window: &adw::ApplicationWindow) {
    let Some(scroller) = crate::ui::find_source_widget(window, "cut-form-scroller")
        .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
    else {
        return;
    };
    let target = window.clone().upcast::<gtk::Widget>();
    let body = crate::ui::find_source_widget(window, "cut-form");
    let row = crate::ui::find_source_widget(window, "cut-readout-aspect-ratio-key");
    let adjust = scroller.vadjustment();
    println!(
        "snapshot: 05-cut form column | viewport {} px tall at y={}, body {} px, adjustment page={} value={}, \n         'Aspect ratio:' at y={}",
        scroller.height(),
        scroller
            .compute_bounds(&target)
            .map(|r| r.y() as i32)
            .unwrap_or(-1),
        body.map(|b| b.height()).unwrap_or(-1),
        adjust.page_size(),
        adjust.value(),
        row.and_then(|r| r.compute_bounds(&target))
            .map(|r| r.y() as i32)
            .unwrap_or(-1),
    );
}

/// §1's transport state (badges 5-9 greyed until a preview plays), handed back with ⏹ so time does not matter.
pub fn stage_cut_transport(window: &adw::ApplicationWindow) {
    use crate::{cut, cut_line, ui};
    ui::seed_review_cut(&cut::Cut {
        segs: vec![
            cut::Seg {
                s: 10.0,
                e: 30.0,
                cam: 0,
                ..Default::default()
            },
            cut::Seg {
                s: 40.0,
                e: 60.0,
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    ui::set_line_position(window, cut_line::LinePos { t: 15.0 });
    ui::set_playhead(window, 15.0);
    if let Some(play) = ui::play_recording_button(window) {
        play.emit_by_name::<()>("clicked", &[]);
    }
    if let Some(stop) = ui::play_button(window) {
        stop.emit_by_name::<()>("clicked", &[]);
    }
}
