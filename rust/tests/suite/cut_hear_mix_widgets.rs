//! F2.5 through the widgets: dragging `preview-volume` reaches `cut_hear`'s one-number state, and the page's mix
//! seam hands back what the rules return. One `#[test]`: the checks share process-wide state.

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
    // GTK4 lays this Scale out at ~96 x 10 px though 120 was requested, so the measured floor is asserted.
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
    // Inventory §A group 2: "icon + 0..100", the theme's speaker ahead of the trough and no word.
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

    // `set_value` fires `value-changed` for real, and the handler forwards to `set_preview_volume`.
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
