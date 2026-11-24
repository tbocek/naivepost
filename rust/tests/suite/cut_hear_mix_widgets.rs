//! F2.5 — the wire: a real drag of the Cut page's `preview-volume` slider reaches `cut_hear`, moving
//! the same one-number state tests/suite/cut_hear_mix.rs asserts from the logic side, and the page's mix seam
//! hands back exactly what the rules return.
//!
//! One application, one `connect_activate`, exactly one `#[test]`: these checks mutate process-shared
//! state (this window's preview-volume slot and preview player), so they run once and report through
//! flags the test asserts on — the shape tests/suite/cut_line_place_step_widgets.rs uses.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::{cut_window_with_footage as cut_window, settle};
use gtk4 as gtk;
use naivepost::cut_hear::{self};
use naivepost::ui;

static RAN_VOLUME: AtomicBool = AtomicBool::new(false);

/// F2.5 S6: the slider is drawn, and dragging it hands ONE number to every preview.
fn check_the_volume_slider_hands_one_number_to_every_preview(app: &adw::Application) {
    let window = cut_window(app);

    // The real widget, by its stable name — not a value written straight to the seam.
    let scale = ui::preview_volume_scale(&window).expect("the Cut page carries preview-volume");
    assert!(
        scale.is_mapped(),
        "the slider is mapped on the visible Cut page"
    );
    println!(
        "LAYOUT preview-volume width={} height={} mapped={}",
        scale.width(),
        scale.height(),
        scale.is_mapped()
    );
    // Measured, not assumed: a GTK4 horizontal Scale laid out in this page comes to ~96 x 10 px even
    // though 120 was requested (the trough does not fill the request). What matters for F2.5 S6 is that
    // it is drawn and grabbable, so assert against the measured floor, not the requested number.
    assert!(
        scale.width() > 60,
        "slider wide enough to drag, got {} px",
        scale.width()
    );
    assert!(
        scale.height() >= 8,
        "slider thick enough to grab, got {} px",
        scale.height()
    );
    assert_eq!(
        scale.tooltip_text().map(|t| t.to_string()),
        Some(cut_hear::VOLUME_TIP.to_string()),
        "the tooltip is the shared sentence, verbatim, so it cannot drift from the module's"
    );
    // Inventory \u{a7}A group 2: "icon + 0..100" -- the theme's speaker ahead of the trough, drawn, and no word.
    let row = scale
        .parent()
        .expect("the slider sits in the volume row, not loose in the page column");
    let row = row
        .downcast::<gtk::Box>()
        .expect("the volume row is a horizontal Box");
    let icon = row
        .first_child()
        .and_then(|c| c.downcast::<gtk::Image>().ok())
        .expect("the first thing in the volume row is the speaker icon");
    assert_eq!(
        icon.icon_name().as_deref(),
        Some(naivepost::cut_screen::VOLUME_ICON),
        "the speaker is the theme's own symbolic icon"
    );
    assert!(
        icon.is_mapped(),
        "the icon is actually drawn, not just built"
    );
    println!("ROW height={}", row.height());
    assert!(
        row.height() >= 24,
        "the row holds the 24 px floor so it reads as a control, got {} px",
        row.height()
    );
    assert_eq!(
        (
            scale.adjustment().upper(),
            scale.adjustment().step_increment()
        ),
        (100.0, 1.0),
        "0..100 at step 1 — what a slider reads as, while the property under it is 0..1"
    );

    // Untouched means full: an unset control is audible, not mute.
    assert_eq!(
        ui::preview_volume(),
        cut_hear::VOLUME_DEFAULT,
        "an untouched slider reads full"
    );
    assert_eq!(
        ui::preview_player().volume,
        Some(cut_hear::VOLUME_DEFAULT),
        "and the player starts at that same one number"
    );

    // Drag it to 40 the way a drag does: setting the widget's value fires `value-changed` for real, and
    // the wired handler forwards to `set_preview_volume`.
    scale.set_value(40.0);
    settle();
    assert_eq!(
        ui::preview_volume(),
        cut_hear::mix_gain(0.4, 1.0),
        "40% lands as the gain the mix rule gives, 0.4 — not 40, not 0.004"
    );
    assert!(
        (ui::preview_volume() - 0.4).abs() < 1e-9 && cut_hear::clamp_volume(0.4) == 0.4,
        "inside the clamp, unchanged"
    );
    assert_eq!(
        ui::preview_player().volume,
        Some(ui::preview_volume()),
        "the live player carries the identical number — one volume, every preview"
    );

    // A second move proves it is not a one-shot and that both ends of the clamp hold.
    scale.set_value(100.0);
    settle();
    assert_eq!(ui::preview_volume(), 1.0, "full travel is full gain");
    assert_eq!(
        ui::preview_player().volume,
        Some(1.0),
        "and the player follows again"
    );
    scale.set_value(-5.0);
    settle();
    assert_eq!(
        ui::preview_volume(),
        cut_hear::clamp_volume(-0.05),
        "below nought clamps to silence, never a phase flip"
    );
    assert_eq!(
        ui::preview_player().volume,
        Some(0.0),
        "silence reaches the player too"
    );

    window.close();
}

fn window_round() {
    common::one_app_round(|app| {
        check_the_volume_slider_hands_one_number_to_every_preview(app);
        RAN_VOLUME.store(true, Ordering::SeqCst);
    });
}

#[test]
fn f2_5_s6_the_preview_volume_control_hands_one_number_to_every_preview() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_VOLUME.load(Ordering::SeqCst),
        "the slider check never ran"
    );
}
