//! §05-cut §1 Screen, the bar itself: every control §1 numbers 5-22 sits on the single toolbar row at the
//! window's default size, not scrolled out of sight inside its group; §A group 1's transport is glyphs.

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, hold_last_window, release_last_window, settle};
use gtk4 as gtk;
use std::sync::atomic::{AtomicBool, Ordering};

static RAN_FITS: AtomicBool = AtomicBool::new(false);
static RAN_GLYPHS: AtomicBool = AtomicBool::new(false);
static RAN_VOLUME_ICON: AtomicBool = AtomicBool::new(false);
static RAN_POPOVER: AtomicBool = AtomicBool::new(false);

/// A Cut page over a session with footage, sized before `present()` as `just snapshot 05-cut` sizes it.
fn cut_page(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let root = std::env::temp_dir().join(format!("cut-bar-w-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned away from rust/");
    let session = naivepost::startup::session_dir(&root);
    let mut seed = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    seed.sources
        .iter_mut()
        .for_each(|source| source.footage = true);
    std::fs::create_dir_all(&session).expect("session folder");
    naivepost::project::save(&seed, &session).expect("the session is a real project on disk");

    let window = naivepost::ui::build_window(app, &seed, "Prepare");
    hold_last_window(window.clone());
    // §1's minimum size, the narrowest the toolbar is ever given.
    window.set_default_size(1240, 900);
    window.present();
    naivepost::ui::tab_button(&window, naivepost::shell::Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    naivepost::ui::set_session_recordings(&[naivepost::timeline::Recording {
        base: "lecture".into(),
        start: 0.0,
        end: 120.0,
    }]);
    let seeded = naivepost::cut::Cut {
        segs: vec![naivepost::cut::Seg {
            s: 0.0,
            e: 60.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    naivepost::ui::seed_review_cut(&seeded);
    naivepost::ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 10.0 });
    settle();
    window
}

/// §1 items 5-22 (16, ⇲ Lane, is gone), by the names every flow's tests use.
const BAR_CONTROLS: [(&str, &str); 17] = [
    ("play-recording-button", "5 \u{25b6} the recording"),
    ("play-cut-button", "6 \u{25b6}\u{2702} the cut"),
    (
        "review-cuts-button",
        "7 \u{25b6}\u{2702}\u{2702} review every cut",
    ),
    ("line-step-back-five", "8 frame steps"),
    ("preview-volume", "9 preview volume"),
    ("add-button", "10 Add"),
    ("split-button", "11 Split"),
    ("remove-button", "12 Remove"),
    ("copy-button", "13 Copy"),
    ("paste-button", "14 Paste"),
    ("insert-button", "15 Insert"),
    ("effect-button", "17 Effect \u{25be}"),
    ("undo-button", "18 Undo"),
    ("redo-button", "19 Redo"),
    ("revert-button", "20 Revert"),
    ("clear-cut-button", "21 Clear"),
    ("zoom-in-button", "22 zoom +"),
];

/// Every control is realized, mapped, and ends inside the bar's right edge; printed as numbers.
fn check_every_control_sits_on_the_bar(app: &adw::Application) {
    let window = cut_page(app);
    let bar = common::find_named(&window, "cut-toolbar").expect("\u{a7}A's toolbar is on the page");
    let bar_bounds = bar
        .compute_bounds(window.upcast_ref::<gtk::Widget>())
        .expect("the toolbar has bounds");
    let bar_right = bar_bounds.x() + bar_bounds.width();
    println!(
        "BAR w={} x={:.0} right={:.0}",
        bar.width(),
        bar_bounds.x(),
        bar_right
    );
    let mut natural_by_group: std::collections::BTreeMap<String, i32> =
        std::collections::BTreeMap::new();
    let mut clipped: Vec<String> = Vec::new();
    // `compute_bounds` answers in native coordinates; a widget's own x/y getters answer against its parent.
    for (name, what) in BAR_CONTROLS {
        let widget = common::find_named(&window, name)
            .unwrap_or_else(|| panic!("\u{a7}1 item {what} is missing from the page: `{name}`"));
        let bounds = widget
            .compute_bounds(window.upcast_ref::<gtk::Widget>())
            .unwrap_or_else(|| panic!("`{name}` ({what}) has no bounds -- never laid out"));
        let right = bounds.x() + bounds.width();
        // A control inside the bar can still paint clipped: each group is a ScrolledWindow narrower than its row.
        let mut owner: Option<gtk::Widget> = Some(widget.clone().upcast());
        let mut group_name = String::from("-");
        let mut group_left = f64::NAN;
        let mut group_right = f64::NAN;
        let mut row_width = 0;
        let mut natural = 0;
        while let Some(node) = owner {
            let gname = node.widget_name().to_string();
            if gname.starts_with("group-") && !gname.ends_with("-row") {
                // The viewport is the scroller inside the named box: its width is the hole the buttons show through.
                let scroll = node
                    .downcast_ref::<gtk::Box>()
                    .and_then(|b| b.first_child())
                    .unwrap_or_else(|| node.clone());
                let sb = scroll
                    .compute_bounds(window.upcast_ref::<gtk::Widget>())
                    .unwrap_or(bounds);
                group_name = gname;
                group_left = f64::from(sb.x());
                group_right = f64::from(sb.x() + sb.width());
                row_width = scroll
                    .downcast_ref::<gtk::ScrolledWindow>()
                    .and_then(|s| s.child())
                    .map(|c| c.width())
                    .unwrap_or(0);
                natural = scroll.measure(gtk::Orientation::Horizontal, -1).1;
                break;
            }
            owner = node.parent();
        }
        println!("GROUP {name} -> {group_name} viewport={group_left:.0}..{group_right:.0} row={row_width} natural={natural}");
        natural_by_group.insert(group_name.clone(), natural);
        println!(
            "CTRL {name}: x={:.0} right={:.0} w={} mapped={} visible={}",
            bounds.x(),
            right,
            widget.width(),
            widget.is_mapped(),
            widget.is_visible()
        );
        if !widget.is_visible() {
            clipped.push(format!("{name} ({what}) is not visible"));
        } else if right > bar_right + 1.0 {
            clipped.push(format!(
                "{name} ({what}) ends at {:.0}, past the bar's right edge {:.0}",
                right, bar_right
            ));
        } else if f64::from(right) > group_right + 1.0 {
            clipped.push(format!(
                "{name} ({what}) ends at {right:.0}, past {group_name}'s viewport {group_left:.0}..{group_right:.0}",
            ));
        }
    }
    let sum: i32 = natural_by_group.values().sum();
    // The bar's own arithmetic at §1's floor: five 4 px gaps between the six groups.
    let needed = sum + 5 * 4;
    println!(
        "SUM natural={sum} + spacing={} = {} against bar {}",
        5 * 4,
        needed,
        bar.width()
    );
    assert!(
        needed <= bar.width(),
        "\u{a7}A's one row needs {needed} px (six groups' natural widths + their gaps) but the bar is {} px \
wide at \u{a7}1's floor: some group scrolls and hides its controls — {natural_by_group:?}",
        bar.width()
    );
    assert!(
        clipped.is_empty(),
        "{} of {} \u{a7}1 controls are NOT on the visible toolbar row: {}",
        clipped.len(),
        BAR_CONTROLS.len(),
        clipped.join("; ")
    );
    RAN_FITS.store(true, Ordering::SeqCst);
    window.close();
}

/// §A group 1 spells the transport as glyphs with the sentence in the tooltip, which keeps the row to one line.
fn check_the_transport_is_glyphs_with_the_sentence_in_the_tip(app: &adw::Application) {
    let transport = &naivepost::cut_screen::TRANSPORT_BUTTONS;
    assert_eq!(
        transport[0].label, "\u{25b6}",
        "\u{a7}1 item 5 wears the glyph \u{a7}A gives it, not a sentence"
    );
    assert_eq!(transport[1].label, "\u{25b6}\u{2702}", "\u{a7}1 item 6");
    assert_eq!(
        transport[2].label, "\u{25b6}\u{2702}\u{2702}",
        "\u{a7}1 item 7"
    );
    assert!(
        transport[0].tip.contains("cuts and all"),
        "the tooltip carries F2.1's sentence: {:?}",
        transport[0].tip
    );
    assert!(
        transport[1]
            .tip
            .contains("the removed stretches are skipped"),
        "the tooltip carries F2.2's sentence: {:?}",
        transport[1].tip
    );
    assert!(
        transport[2].tip.contains("one join after the other"),
        "the tooltip carries F2.3's sentence: {:?}",
        transport[2].tip
    );

    let window = cut_page(app);
    let button = common::find_named(&window, "play-recording-button")
        .expect("\u{a7}1 item 5 is on the page");
    let downcast = button.downcast::<gtk::Button>().expect("it is a button");
    assert_eq!(
        downcast.label().as_deref(),
        Some("\u{25b6}"),
        "the button on the page wears the table's glyph"
    );
    assert!(
        downcast
            .tooltip_text()
            .is_some_and(|tip| tip.contains("cuts and all")),
        "and its tooltip says what it plays"
    );
    // The four frame steps too: §A group 1 spells them ‹‹f, ‹f, f›, f›› (the sentence is `FRAME_TIP`).
    for (name, glyph) in [
        ("line-step-back-five", "\u{2039}\u{2039}f"),
        ("line-step-back", "\u{2039}f"),
        ("line-step-forward", "f\u{203a}"),
        ("line-step-forward-five", "f\u{203a}\u{203a}"),
    ] {
        let step = &naivepost::cut_screen::TRANSPORT_BUTTONS
            .iter()
            .find(|tool| tool.name == name)
            .unwrap_or_else(|| panic!("\u{a7}1 item 8 names `{name}`"));
        assert_eq!(step.label, glyph, "`{name}` wears the face \u{a7}A spells");
        assert!(
            step.tip.contains("frame"),
            "`{name}` leaves which way and how far to the tooltip: {:?}",
            step.tip
        );
    }
    RAN_GLYPHS.store(true, Ordering::SeqCst);
    window.close();
}

/// §A group 2: "volume control (icon + 0..100, 120 px, shared tooltip)"; the app's own glyph gets real pixels.
fn check_the_volume_group_wears_its_icon(app: &adw::Application) {
    let window = cut_page(app);
    // The page's own door for the slider, so this check and F2.5's read the same widget.
    let scale =
        naivepost::ui::preview_volume_scale(&window).expect("\u{a7}1 item 9 preview-volume");
    let row = scale.parent().expect("the slider sits in the volume row");
    let icon = common::find_named(&window, "preview-volume-icon")
        .expect("\u{a7}A group 2 asks for an icon beside the slider");
    assert!(
        icon.parent()
            .is_some_and(|p| p.upcast_ref::<gtk::Widget>() == row.upcast_ref::<gtk::Widget>()),
        "the icon belongs to the volume group, not somewhere else on the page"
    );
    let image = icon
        .downcast_ref::<gtk::Image>()
        .expect("the icon is the theme's speaker image");
    assert_eq!(
        image.icon_name().as_deref(),
        Some(naivepost::cut_screen::VOLUME_ICON),
        "the icon is the prototype's `audio-volume-high-symbolic`"
    );
    let order: Vec<String> = row
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|c| c.downcast::<gtk::Widget>().ok())
        .map(|w| w.widget_name().to_string())
        .collect();
    println!("VOLUME ROW children {order:?}");
    assert_eq!(
        order,
        vec![
            "preview-volume-icon".to_string(),
            "preview-volume".to_string()
        ],
        "icon, then slider: {order:?}"
    );
    assert_eq!(
        scale.width_request(),
        120,
        "\u{a7}A group 2's slider is 120 px wide"
    );
    assert_eq!(
        icon.tooltip_text().as_deref(),
        Some(naivepost::cut_hear::VOLUME_TIP),
        "one shared tooltip for one control"
    );
    naivepost::ui::cut_preview_frame::repaint(&window);
    crate::common::wait_until(
        "the volume icon is laid out (it gets its own pixels)",
        || icon.width() > 0 && icon.height() > 0,
    );
    println!("VOLUME ICON {}x{} px", icon.width(), icon.height());
    RAN_VOLUME_ICON.store(true, Ordering::SeqCst);
    window.close();
}

/// §1 item 17, "✚ Effect ▾": the MenuButton owns a real Popover with the six effects in order. Headless cannot
/// pop it, so the widget contract the toolkit drives is what is asserted.
fn check_the_effects_button_opens_a_real_popover(app: &adw::Application) {
    let window = cut_page(app);
    let button =
        common::find_named(&window, "effect-button").expect("\u{a7}1 item 17 effect-button");
    let menu = button
        .downcast_ref::<gtk::MenuButton>()
        .expect("\u{a7}1 item 17 is a dropdown, so a MenuButton");
    let popover = menu
        .popover()
        .expect("the dropdown owns a real gtk::Popover");
    let downcast = popover
        .downcast_ref::<gtk::Popover>()
        .expect("the popup is a gtk::Popover, not a flat box");
    let mut names: Vec<String> = Vec::new();
    fn walk(node: &gtk::Widget, names: &mut Vec<String>) {
        if !node.widget_name().is_empty() {
            names.push(node.widget_name().to_string());
        }
        for child in node.observe_children().iter::<glib::Object>().flatten() {
            if let Ok(widget) = child.downcast::<gtk::Widget>() {
                walk(&widget, names);
            }
        }
    }
    if let Some(child) = downcast.child() {
        walk(&child, &mut names);
    }
    let wanted: Vec<&str> = naivepost::cut_screen::EFFECT_ITEMS
        .iter()
        .map(|i| i.name)
        .collect();
    let held: Vec<&str> = wanted
        .iter()
        .copied()
        .filter(|n| names.contains(&n.to_string()))
        .collect();
    println!("POPOVER rows {held:?} of {wanted:?}");
    assert_eq!(
        held, wanted,
        "the popover holds \u{a7}1's six effects, in \u{a7}1's order"
    );
    button.emit_by_name::<()>("activate", &[]);
    settle();
    println!("POPOVER active after activate = {}", menu.is_active());
    RAN_POPOVER.store(true, Ordering::SeqCst);
    window.close();
}

fn round() {
    common::one_app_round(|app| {
        println!("CHECK 1 every \u{a7}1 control 5-22 is on the visible bar");
        check_every_control_sits_on_the_bar(app);
        println!("CHECK 2 the transport wears \u{a7}A's glyphs with the sentence in the tooltip");
        check_the_transport_is_glyphs_with_the_sentence_in_the_tip(app);
        println!("CHECK 3 the volume group wears its icon (\u{a7}A group 2)");
        check_the_volume_group_wears_its_icon(app);
        println!("CHECK 4 the effects button owns a real popover (\u{a7}1 item 17)");
        check_the_effects_button_opens_a_real_popover(app);
    });
}

#[test]
fn sec_05_cut_1_screen_toolbar_fits_every_numbered_control_on_one_row() {
    common::pin_private_cwd();
    round();
    assert!(RAN_FITS.load(Ordering::SeqCst), "check 1 did not run");
}

#[test]
fn sec_05_cut_1_screen_toolbar_fits_the_transport_wears_glyps_and_keeps_its_words_in_the_tip() {
    common::pin_private_cwd();
    round();
    assert!(RAN_GLYPHS.load(Ordering::SeqCst), "check 2 did not run");
}

#[test]
fn sec_05_cut_1_screen_s9_the_volume_group_wears_its_icon() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_VOLUME_ICON.load(Ordering::SeqCst),
        "check 3 did not run"
    );
}

#[test]
fn sec_05_cut_1_screen_s17_the_effects_button_opens_a_real_popover() {
    common::pin_private_cwd();
    round();
    assert!(RAN_POPOVER.load(Ordering::SeqCst), "check 4 did not run");
}
