//! §05-cut §1 Screen: every control §1 numbers 5-22 painted inside its own toolbar group, and badge 31's geared
//! scrollbar once the tape outgrows the view, driven through the page's own − / + doors.

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, hold_last_window, release_last_window, settle};
use gtk4 as gtk;
use std::sync::atomic::{AtomicBool, Ordering};

static RAN_PAINTS: AtomicBool = AtomicBool::new(false);
static RAN_S31: AtomicBool = AtomicBool::new(false);
static RAN_S15_S16: AtomicBool = AtomicBool::new(false);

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
    ("effect-button", "17 Effect"),
    ("undo-button", "18 Undo"),
    ("redo-button", "19 Redo"),
    ("revert-button", "20 Revert"),
    ("clear-cut-button", "21 Clear"),
    ("zoom-in-button", "22 zoom +"),
];

/// A Cut page over a session with footage at §1's minimum size, which `just snapshot 05-cut` renders at.
fn cut_page(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let root = std::env::temp_dir().join(format!("cut-paint-w-{}", std::process::id()));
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
    window.set_default_size(1240, 900);
    common::size_to_minimum(&window);
    naivepost::ui::tab_button(&window, naivepost::shell::Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    common::wait_for_stable_layout(&window);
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

/// The scroller inside a control's `group-‹name›` box: a control past its right edge paints clipped.
fn viewport_of(window: &adw::ApplicationWindow, widget: &gtk::Widget) -> (String, f64, f64) {
    let mut owner: Option<gtk::Widget> = Some(widget.clone().upcast());
    while let Some(node) = owner {
        let name = node.widget_name().to_string();
        if name.starts_with("group-") && !name.ends_with("-row") {
            let scroll = node
                .downcast_ref::<gtk::Box>()
                .and_then(|b| b.first_child())
                .unwrap_or_else(|| node.clone());
            let bounds = scroll
                .compute_bounds(window.upcast_ref::<gtk::Widget>())
                .expect("the group's scroller has bounds once laid out");
            return (
                name,
                f64::from(bounds.x()),
                f64::from(bounds.x() + bounds.width()),
            );
        }
        owner = node.parent();
    }
    panic!("no `group-*` ancestor above `{}`", widget.widget_name());
}

fn check_every_control_paints_inside_its_group(app: &adw::Application) {
    let window = cut_page(app);
    let mut clipped: Vec<String> = Vec::new();
    for (name, what) in BAR_CONTROLS {
        let widget = common::find_named(&window, name)
            .unwrap_or_else(|| panic!("\u{a7}1 item {what} is missing from the page: `{name}`"));
        let bounds = widget
            .compute_bounds(window.upcast_ref::<gtk::Widget>())
            .unwrap_or_else(|| panic!("`{name}` ({what}) has no bounds -- never laid out"));
        let right = f64::from(bounds.x() + bounds.width());
        let (group, left, group_right) = viewport_of(&window, &widget);
        println!(
            "PAINT {name}: right={right:.0} inside {group} viewport {left:.0}..{group_right:.0} \
             mapped={} visible={}",
            widget.is_mapped(),
            widget.is_visible()
        );
        if !widget.is_visible() || !widget.is_mapped() {
            clipped.push(format!("{name} ({what}) is not painted"));
        } else if right > group_right + 1.0 {
            clipped.push(format!(
                "{name} ({what}) ends at {right:.0}, past {group}'s viewport {left:.0}..{group_right:.0}"
            ));
        }
    }
    assert!(
        clipped.is_empty(),
        "{} of {} \u{a7}1 controls are CLIPPED inside their own group: {}",
        clipped.len(),
        BAR_CONTROLS.len(),
        clipped.join("; ")
    );
    RAN_PAINTS.store(true, Ordering::SeqCst);
    window.close();
}

/// Badge 31, both branches of §A's rule through the − / + buttons; one screenful is `DRAG_PER_SCREENFUL_PX`.
fn check_the_scrollbar_paints_a_geared_thumb(app: &adw::Application) {
    // `PPS` and `ORIGIN` are process-wide and other files move them, so the ladder starts where §2 opens the page.
    naivepost::ui::cut_view::set_pps(naivepost::cut_screen::ZOOM_AT_OPEN);
    naivepost::ui::cut_view::set_origin(0.0, 1e9, 1.0);
    let window = cut_page(app);
    let bar = common::find_named(&window, "track-scrollbar")
        .expect("badge 31 is on the page")
        .downcast::<gtk::Scrollbar>()
        .expect("`track-scrollbar` is a scrollbar");
    let zoom_in =
        common::find_named(&window, "zoom-in-button").expect("\u{a7}1 item 22 is on the bar");
    let zoom_out = common::find_named(&window, "zoom-out-button")
        .expect("\u{a7}1 item 22's twin is on the bar");
    let view = naivepost::ui::cut_view::surface_width(&window);

    // Walk down with the page's own − door: the ladder's floor is the film length fitting.
    for _ in 0..20 {
        zoom_out.emit_by_name::<()>("clicked", &[]);
    }
    common::wait_until("`track-scrollbar` has been laid out", || bar.width() >= 0);
    let (total_floor, view_floor) = naivepost::ui::cut_view::extents(view);
    println!("S31 at floor: total {total_floor} px vs view {view_floor} px");
    assert!(
        naivepost::ui::cut_view::fits(total_floor, view_floor),
        "at the zoom floor the whole session fits the view: {total_floor} <= {view_floor}"
    );
    assert!(
        !bar.is_visible(),
        "\u{a7}A: the bar is hidden when everything fits"
    );

    for _ in 0..12 {
        zoom_in.emit_by_name::<()>("clicked", &[]);
        let (total, _) = naivepost::ui::cut_view::extents(view);
        if !naivepost::ui::cut_view::fits(total, view) {
            break;
        }
    }
    common::wait_until("the scrollbar is shown once the tape overflows", || {
        bar.is_visible()
    });
    let (total, view_now) = naivepost::ui::cut_view::extents(view);
    assert!(
        !naivepost::ui::cut_view::fits(total, view_now),
        "zooming in over the toolbar's own + door made the tape wider than the view: {total} > {view_now}"
    );
    let adjustment = bar.adjustment();
    println!(
        "S31 zoomed: total {total} px over view {view_now} px; page_size {}; upper {}",
        adjustment.page_size(),
        adjustment.upper()
    );
    assert!(bar.is_visible(), "so badge 31 shows");
    assert!(
        (adjustment.page_size() - view_now).abs() < 1.0,
        "the thumb is the view's share of the tape (inventory \u{a7}B page = viewW): page_size {}, view {view_now}",
        adjustment.page_size()
    );
    assert_eq!(
        naivepost::ui::cut_view::DRAG_PER_SCREENFUL_PX,
        40.0,
        "\u{a7}B spells the gearing as 40 px of drag per screenful"
    );

    // And back down, measured against `surface_width` (the band a person sees): the − ladder's floor is
    // narrower than the band's fit, so at that floor the bar may stay up.
    for _ in 0..20 {
        zoom_out.emit_by_name::<()>("clicked", &[]);
    }
    settle();
    let (total_back, view_back) = naivepost::ui::cut_view::extents(view);
    assert!(
        naivepost::ui::cut_view::fits(total_back, view_back),
        "walking − back to the floor fits the session again: {total_back} <= {view_back}"
    );
    assert!(!bar.is_visible(), "and the bar hides again at the floor");
    RAN_S31.store(true, Ordering::SeqCst);
    window.close();
}

fn round() {
    // One app round for the file, each check closing its page before the next: a second open window keeps
    // badge 31's scrollbar invisible forever.
    common::one_app_round(|app| {
        println!("CHECK 1 every \u{a7}1 control 5-22 paints inside its own group");
        check_every_control_paints_inside_its_group(app);
        println!(
            "CHECK 2 badge 31 shows a geared thumb when the tape overflows, and hides at the floor"
        );
        check_the_scrollbar_paints_a_geared_thumb(app);
        RAN_S31.store(true, Ordering::SeqCst);
        println!("CHECK 3 the row list (\u{a7}1's name plates and sound switches) is painted");
        check_the_row_list_is_painted(app);
        RAN_ROW_LIST.store(true, Ordering::SeqCst);
        println!("CHECK 4 badge 15 fits inside `group-verbs` in the shot's own layout");
        check_the_verbs_fit_without_clipping(app);
    });
}

static RAN_ROW_LIST: AtomicBool = AtomicBool::new(false);

/// §1 badges 28 (row name plate) and 29 (row sound switch) are on the band, inside the surface the pane gave it.
fn check_the_row_list_is_painted(app: &adw::Application) {
    let window = cut_page(app);
    naivepost::ui::refresh_camera_rows(&window);
    settle();
    let band = common::find_named(&window, "track-band").expect("the band is on the page");
    assert!(band.is_mapped(), "the band is on the page and mapped");
    let switch = naivepost::ui::cut_band_marks::placed_on()
        .into_iter()
        .find(|placed| {
            matches!(
                placed.mark,
                naivepost::ui::cut_band_marks::Mark::RowSound(0, _)
            )
        })
        .expect("\u{a7}1 badge 29: row 1's sound switch is on the band");
    assert!(
        switch.pinned && switch.x < naivepost::cut_screen::GUTTER_PX,
        "it sits in the gutter: {switch:?}"
    );
    assert!(
        switch.y < f64::from(band.height()),
        "and inside the pixels the pane gave the band ({} px): {switch:?}",
        band.height()
    );
    let scene = naivepost::ui::cut_view::band_scene_for();
    let first = scene
        .recordings
        .first()
        .expect("the session's recording is on the band");
    assert!(
        !naivepost::ui::cut_tracks::plates(&scene, first).is_empty(),
        "\u{a7}1 badge 28: the row's plate names its recording"
    );
}

/// A Cut page as `just snapshot 05-cut` renders it: 1280×900 before `present()`, the transport staged, the
/// folded cut with its lane, both dividers re-asked. The staged transport asks more than `cut_page`'s.
fn cut_page_as_shot(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let root = std::env::temp_dir().join(format!("cut-shot-w-{}", std::process::id()));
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
    // The shot's order: size, tab, staging, then `present()`; a paned lays out only a visible page.
    window.set_default_size(1280, 900);
    naivepost::ui::tab_button(&window, naivepost::shell::Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    naivepost::snapshot_layout::stage_cut_transport(&window);
    naivepost::ui::set_session_recordings(&[naivepost::timeline::Recording {
        base: "session-tape".into(),
        start: 0.0,
        end: 120.0,
    }]);
    let folded = naivepost::cut::Cut {
        segs: vec![
            naivepost::cut::Seg {
                s: 10.0,
                e: 30.0,
                cam: 0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: 40.0,
                e: 60.0,
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    naivepost::ui::seed_review_cut(&folded);
    naivepost::ui::refresh_fold_badges(&window);
    naivepost::ui::press_fold_gap(&window, 1);
    naivepost::ui::refresh_camera_rows(&window);
    window.present();
    settle();
    naivepost::ui::set_playhead(&window, 24.0);
    // The shot's own clamp and divider re-ask, so the toolbar is measured at the PNG's size.
    window.set_size_request(1280, 900);
    window.set_default_size(1280, 900);
    settle();
    naivepost::snapshot_layout::rest_page_splits(&window);
    settle();
    window
}

/// Badge 15: Insert stays in the verbs group, which holds §1's six controls in order, in the shot's state.
/// Visibility is `is_visible`, not `is_mapped`: headless GTK never maps widgets below the window's fold.
fn check_the_verbs_fit_without_clipping(app: &adw::Application) {
    let window = cut_page_as_shot(app);
    println!("SHOT window {}x{}", window.width(), window.height());
    let mut wrong: Vec<String> = Vec::new();
    let (name, what) = ("insert-button", "15 Insert");
    let widget = common::find_named(&window, name)
        .unwrap_or_else(|| panic!("\u{a7}1 item {what} is missing from the page: `{name}`"));
    let group = group_of(&widget);
    println!(
        "BTN {name}: visible={} mapped={} in {group:?}",
        widget.is_visible(),
        widget.is_mapped()
    );
    if !widget.is_visible() {
        wrong.push(format!("{name} ({what}) is not visible on the shot's page"));
    }
    if group.as_deref() != Some("group-verbs") {
        wrong.push(format!(
            "{name} ({what}) stands in {group:?}, not in `group-verbs` where \u{a7}1 puts it"
        ));
    }
    let row = common::find_named(&window, "group-verbs-row")
        .expect("the verbs group packs its buttons into `group-verbs-row`");
    let names: Vec<String> = row
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .map(|child| child.widget_name().to_string())
        .collect();
    let wanted: Vec<String> = naivepost::cut_screen::VERB_BUTTONS
        .iter()
        .map(|tool| tool.name.to_string())
        .collect();
    println!("VERBS row: {:?}", names);
    assert_eq!(
        names, wanted,
        "the verbs row is not \u{a7}1's controls in \u{a7}1's order"
    );
    assert!(
        wrong.is_empty(),
        "{} of \u{a7}1's last verb control is not on the shot's page in its own group: {}",
        wrong.len(),
        wrong.join("; ")
    );
    RAN_S15_S16.store(true, Ordering::SeqCst);
    window.close();
}

fn group_of(widget: &gtk::Widget) -> Option<String> {
    let mut owner = widget.parent();
    while let Some(node) = owner {
        let name = node.widget_name().to_string();
        if name.starts_with("group-") && !name.ends_with("-row") {
            return Some(name);
        }
        owner = node.parent();
    }
    None
}

#[test]
fn sec_05_cut_1_screen_toolbar_paints_each_numbered_control_in_its_group() {
    common::pin_private_cwd();
    round();
    assert!(RAN_PAINTS.load(Ordering::SeqCst), "check 1 did not run");
}

#[test]
fn sec_05_cut_1_screen_s31_the_scrollbar_paints_a_geared_thumb_when_the_tape_overflows() {
    common::pin_private_cwd();
    round();
    assert!(RAN_S31.load(Ordering::SeqCst), "check 2 did not run");
}

#[test]
fn sec_05_cut_1_screen_s28_s29_the_row_list_is_painted() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_ROW_LIST.load(Ordering::SeqCst),
        "check 3 (the row list painted) did not run"
    );
}

#[test]
fn sec_05_cut_1_screen_s15_s16_verbs_fit_without_clipping() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_S15_S16.load(Ordering::SeqCst),
        "check 4 (badge 15 unclipped) did not run"
    );
}
