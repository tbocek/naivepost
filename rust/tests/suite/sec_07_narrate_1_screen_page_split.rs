// §07-narrate#1-screen, the **Page** bullet, measured on a real window: a left/right divider opened at 560 px with
// extra width going right, and a top/bottom divider in the left column opened at 420 px.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;

use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle, wait_until};

static RAN_SPLIT: AtomicBool = AtomicBool::new(false);
static RAN_TRANSPORT: AtomicBool = AtomicBool::new(false);
static RAN_GROWTH: AtomicBool = AtomicBool::new(false);

/// A paned position is a request GTK answers within its children's minimums.
const OPEN_TOLERANCE_PX: f32 = 8.0;
/// The column's own margin inside the 560 px the divider gives it.
const COLUMN_MARGIN_PX: f32 = 12.0;

fn scratch_root(tag: &str) -> std::path::PathBuf {
    // The root holds `session.naivepost`; pinning cwd to that folder itself would nest a second project in it.
    let root = std::env::temp_dir().join(format!("np-sec07-wire-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to this root");
    root
}

fn base_state() -> ui::NarrateState {
    ui::NarrateState {
        segs: vec![
            naivepost::cut::Seg {
                s: 0.0,
                e: 30.0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: 30.0,
                e: 60.0,
                ..Default::default()
            },
        ],
        voice: "narrator1".into(),
        session: 5.0,
        cut_at: 5.0,
        length: 60.0,
        clips: 2,
        has_cut: true,
        has_timeline: true,
        narrators: 1,
        recording_covers_clip: true,
        ..Default::default()
    }
}

/// Sized before `present()` so the paneds lay out both columns.
fn narrate_page(app: &adw::Application, width: i32) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.set_default_size(width, 900);
    window.present();
    ui::tab_button(&window, Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    ui::set_state(base_state());
    ui::refresh(&window);
    // The page lays out on an idle: wait for an allocation, or every bound below reads 0 px and passes.
    let probe = found(&window, "narrate-lines");
    wait_until(
        "the Narrate page laid its two columns out (`narrate-lines` still 0 px wide)",
        || {
            probe
                .compute_bounds(window.upcast_ref::<gtk::Widget>())
                .map(|b| b.width() > 0.0)
                .unwrap_or(false)
        },
    );
    window
}

fn found(window: &adw::ApplicationWindow, name: &str) -> gtk::Widget {
    ui::find_source_widget(window, name)
        .unwrap_or_else(|| panic!("the Narrate page drew no `{name}`"))
}

fn bounds(window: &adw::ApplicationWindow, name: &str) -> gtk::graphene::Rect {
    found(window, name)
        .compute_bounds(window.upcast_ref::<gtk::Widget>())
        .unwrap_or_else(|| panic!("`{name}` answers no bounds on a presented window"))
}

fn inside(window: &adw::ApplicationWindow, ancestor: &str, leaf: &str) -> bool {
    let stop = found(window, ancestor);
    let mut node = found(window, leaf).parent();
    while let Some(current) = node {
        if current == stop {
            return true;
        }
        node = current.parent();
    }
    false
}

/// §A.1's second divider: a vertical paned in the left column opened at 420 px, the voice picker below it.
fn check_the_second_divider(app: &adw::Application) {
    let window = narrate_page(app, 1280);
    let split = found(&window, "narrate-left-split");
    let paned = split
        .clone()
        .downcast::<gtk::Paned>()
        .expect("`narrate-left-split` is a GtkPaned");
    // Being a vertical `gtk::Paned` is what makes it the draggable top/bottom divider.
    assert_eq!(
        paned.orientation(),
        gtk::Orientation::Vertical,
        "§A.1: the LEFT column is split TOP AND BOTTOM by this divider"
    );
    assert!(
        !paned.is_wide_handle(),
        "the thin handle, like every other divider here"
    );
    let start = paned
        .start_child()
        .expect("the second divider has an upper half");
    let end = paned
        .end_child()
        .expect("the second divider has a lower half");
    assert_eq!(
        start.widget_name(),
        "narrate-upper",
        "the UPPER half is the paned's start child"
    );
    assert_eq!(
        end.widget_name(),
        "narrate-lower",
        "the LOWER half is the paned's end child"
    );
    // The page builds the opening from the rows it must clear rather than typing 420 (a headless window never has
    // 420 px of room), so this reads it off the widget.
    let upper = bounds(&window, "narrate-upper");
    println!(
        "left-split position={}, upper half measured {:.1} px tall (§A.1 opens it at 420)",
        paned.position(),
        upper.height()
    );
    assert!(
        (paned.position() as f32 - ui::margins::DIVIDER_GAP_PX as f32 - upper.height()).abs() <= OPEN_TOLERANCE_PX,
        "the divider handle sits at the bottom of the upper half: position {} vs measured height {:.1}",
        paned.position(),
        upper.height()
    );
    assert!(
        upper.height() > 300.0,
        "the upper half holds more than the preview alone"
    );
    for name in ["narrate-game-row", "narrate-preview", "narrate-transport"] {
        assert!(
            inside(&window, "narrate-upper", name),
            "`{name}` belongs ABOVE the second divider (§A.1)"
        );
    }
    let top = bounds(&window, "narrate-game-row");
    let frame = bounds(&window, "narrate-preview");
    let transport = bounds(&window, "narrate-transport");
    println!(
        "above: game audio y={:.1} frame y={:.1} transport y={:.1}",
        top.y(),
        frame.y(),
        transport.y()
    );
    assert!(
        top.y() < frame.y() && frame.y() < transport.y(),
        "§A.1's order above the divider is game audio, preview, transport: {top:?} {frame:?} {transport:?}"
    );
    for name in [
        "voice-picker",
        "take-band",
        "sample-sentence",
        "pitch-slider",
    ] {
        assert!(
            inside(&window, "narrate-lower", name),
            "`{name}` belongs BELOW the second divider (§A.1)"
        );
    }
    // Measured, not just parented: a wrong append order breaks this.
    let picker = bounds(&window, "voice-picker");
    println!(
        "divider at y={:.1}; transport bottom {:.1}; picker top {:.1}",
        upper.y() + upper.height(),
        transport.y() + transport.height(),
        picker.y()
    );
    assert!(
        picker.y() >= transport.y() + transport.height() - 1.0,
        "the voice picker starts BELOW the transport row: picker top {:.1} vs transport bottom {:.1}",
        picker.y(),
        transport.y() + transport.height()
    );
    let divider = upper.y() + upper.height() + ui::margins::DIVIDER_GAP_PX as f32;
    assert!(
        divider - (transport.y() + transport.height()) >= 6.0 && picker.y() - divider >= 6.0,
        "the transport and the voice row stand clear of the divider: transport bottom {:.1}, divider {divider:.1}, \
         picker top {:.1}",
        transport.y() + transport.height(),
        picker.y()
    );
    RAN_SPLIT.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// §A.1's Preview bullet: the transport is one row under the preview, in §A.1's left-to-right order.
fn check_the_transport_is_one_row(app: &adw::Application) {
    let window = narrate_page(app, 1280);
    let names = [
        "narrate-back-3s",
        "narrate-play",
        "narrate-forward-3s",
        "narrate-add-line",
        "narrate-slider",
        "narrate-clock",
        "narrate-volume",
    ];
    let mut rows: Vec<(f32, f32)> = Vec::new();
    let mut left_to_right: Vec<f32> = Vec::new();
    for name in names {
        let parent = found(&window, name)
            .parent()
            .unwrap_or_else(|| panic!("`{name}` has no parent"));
        assert_eq!(
            parent.widget_name(),
            "narrate-transport",
            "`{name}` must sit ON the transport row, not in a row of its own"
        );
        let b = bounds(&window, name);
        assert!(b.width() > 0.0, "`{name}` has an allocation on the row");
        rows.push((b.y(), b.y() + b.height()));
        left_to_right.push(b.x());
        println!("{name}: x={:.1} y={:.1} w={:.1}", b.x(), b.y(), b.width());
    }
    // ONE row: every widget's y-range overlaps the first widget's.
    let (top, bottom) = rows[0];
    for (index, (y, y_end)) in rows.iter().enumerate() {
        assert!(
            *y < bottom && *y_end > top,
            "{} shares the transport row's band ({top:.1}..{bottom:.1}): {:.1}..{:.1}",
            names[index],
            y,
            y_end
        );
    }
    for index in 1..left_to_right.len() {
        assert!(
            left_to_right[index] > left_to_right[index - 1],
            "{} comes after {} on the row (§A.1's order): {:.1} vs {:.1}",
            names[index],
            names[index - 1],
            left_to_right[index],
            left_to_right[index - 1]
        );
    }
    let tip = found(&window, "narrate-slider")
        .tooltip_text()
        .unwrap_or_default()
        .to_string();
    assert!(
        tip.contains("what the edit removed is not on this bar"),
        "the transport's slider carries §A.4's tooltip: {tip:?}"
    );
    let clock = found(&window, "narrate-clock")
        .downcast::<gtk::Label>()
        .expect("the clock is a label")
        .text()
        .to_string();
    assert_eq!(
        (clock.matches('\u{b7}').count(), clock.matches('/').count()),
        (1, 1),
        "the transport's clock is \"session \u{b7} cut/length\": {clock:?}"
    );
    RAN_TRANSPORT.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// §A.1's first clause: the left column keeps its 560 px and every extra pixel goes right. Windows are sized
/// before `present()`: after it a headless window never resizes.
fn check_extra_width_goes_right(app: &adw::Application) {
    let narrow = narrate_page(app, 1600);
    let narrow_left = bounds(&narrow, "narrate-upper").width();
    let narrow_lines = bounds(&narrow, "narrate-lines").width();
    println!("at 1600: left column {narrow_left:.1} px, lines column {narrow_lines:.1} px");
    assert!(
        (narrow_left + COLUMN_MARGIN_PX - 560.0).abs() <= OPEN_TOLERANCE_PX,
        "§A.1 opens the left column 560 px wide: measured {narrow_left:.1}"
    );
    narrow.close();
    settle();

    // 1240 is §1's minimum width, so nothing is spare: `shrink_start_child(false)` with `resize_start_child(false)`
    // must still keep the left column's opening.
    let tight = narrate_page(app, 1240);
    let tight_left = bounds(&tight, "narrate-upper").width();
    let tight_lines = bounds(&tight, "narrate-lines").width();
    println!("at 1240: left column {tight_left:.1} px, lines column {tight_lines:.1} px");
    assert!(
        (tight_left + COLUMN_MARGIN_PX - 560.0).abs() <= OPEN_TOLERANCE_PX,
        "the left column keeps its 560 px opening when the window narrows: {tight_left:.1} px",
    );
    assert!(
        tight_lines <= narrow_lines,
        "\u{a7}A.1 sends every extra pixel to the RIGHT, so the lines column is the only one that ever gives ground when the window narrows: {:.1} px at \u{a7}1's minimum vs {:.1} px wide",
        tight_lines,
        narrow_lines
    );
    // The right column gives ground only down to its floor (the lines scroller's 240 px).
    assert!(
        tight_lines >= 240.0,
        "\u{a7}A.1 lets the RIGHT column pay, but not below what it asks for: measured {tight_lines:.1} px"
    );
    RAN_GROWTH.store(true, Ordering::SeqCst);
    tight.close();
    settle();
}

#[test]
fn sec_07_narrate_1_screen_the_page_splits_left_right_and_top_bottom() {
    let _ = gtk::init();
    scratch_root("page-split");
    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(|app| {
        check_the_second_divider(app);
        check_the_transport_is_one_row(app);
        check_extra_width_goes_right(app);
    });
    // `run` returns when the last window closes; `quit()` inside `activate` would fire before the main loop starts.
    app.run_with_args::<&str>(&[]);
    assert!(
        RAN_SPLIT.load(Ordering::SeqCst),
        "the second-divider check never ran"
    );
    assert!(
        RAN_TRANSPORT.load(Ordering::SeqCst),
        "the one-row transport check never ran"
    );
    assert!(
        RAN_GROWTH.load(Ordering::SeqCst),
        "the extra-width-goes-right check never ran"
    );
}
