// F2.8 — the wire: a border drag on `track-strip` lands where `cut_trim::clamp_edge` says, and the strip carries no
// right-button drag. One application, one `#[test]`: the checks share this window's cut slot and status line.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut;
use naivepost::cut_trim as trim;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{clip, fixture_dir, settle, status_text};

static RAN_TRIM: AtomicBool = AtomicBool::new(false);
static RAN_REAL_TRIM: AtomicBool = AtomicBool::new(false);
static RAN_NO_RIGHT: AtomicBool = AtomicBool::new(false);

/// A window on the Cut page with a three-scene cut seeded, so a trim has neighbours to be bounded by.
fn cut_window(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock) and this would \
         test the wrong page"
    );
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);

    let seeded = cut::Cut {
        segs: vec![clip(0.0, 9.5), clip(10.0, 30.0), clip(40.0, 70.0)],
        ..Default::default()
    };
    ui::seed_review_cut(&seeded);
    window
}

/// Past the first hour a border moves like any other: the wall is the recording, not a one-hour placeholder.
fn check_a_border_past_the_first_hour_moves(app: &adw::Application) {
    let window = cut_window(app);
    let mut seeded = ui::window_preview::newest_review_cut();
    seeded.segs = vec![clip(3638.5, 3683.9)];
    ui::seed_review_cut(&seeded);
    let end = |t: f64| {
        ui::window::press_trim_border(&window, 0, naivepost::cut_trim::Border::End, t);
        ui::window_preview::newest_review_cut().segs[0].e
    };
    assert!((end(3690.0) - 3690.0).abs() < 1e-9, "the end grows");
    assert!(
        (end(3650.0) - 3650.0).abs() < 1e-9,
        "and shrinks only as far as the hand went"
    );

    ui::set_session_recordings(&[naivepost::timeline::Recording {
        base: "take".to_string(),
        start: 3630.0,
        end: 3700.0,
    }]);
    assert!(
        (end(3800.0) - 3700.0).abs() < 1e-9,
        "with the takes known, its recording's end is the wall"
    );
    window.close();
}

fn check_a_border_drag_lands_where_the_rule_says(app: &adw::Application) {
    let window = cut_window(app);

    // The next clip starts at 40, so that is the wall the hand meets.
    let target = 45.0;
    let landed = ui::press_trim_border(&window, 1, trim::Border::End, target);
    let expected = trim::clamp_edge(
        &[clip(0.0, 9.5), clip(10.0, 30.0), clip(40.0, 70.0)],
        1,
        trim::Border::End,
        target,
        0.0,
        ui::TRACK_REC_END,
    );
    println!("TRIM LANDED {landed} EXPECTED {expected}");
    assert_eq!(
        landed, expected,
        "the seam wrote clamp_edge's answer, not its own idea of the bound"
    );
    assert_eq!(
        landed, 40.0,
        "the next clip's start is an exact stop, not a slope leading to it"
    );

    let printed = status_text(&window);
    println!("TRIM PRINTED {printed}");
    assert!(
        printed.starts_with("clip 2:") || printed.starts_with("joined into one scene"),
        "the release sentence names the clip or the join: {printed}"
    );

    let joined = ui::press_trim_border(&window, 1, trim::Border::Start, 9.5);
    println!("TRIM JOIN LANDED {joined}");
    let after = status_text(&window);
    assert!(
        after.contains("Undo puts the border back") || after.starts_with("clip 2:"),
        "either a join was reported or the clip simply moved: {after}"
    );

    window.close();
}

/// S1/S3: a left-drag within `cut_trim::EDGE_GRAB_PX` of a drawn border takes that border; an unmoved press does not.
fn check_a_border_drag_on_the_real_strip_trims_the_clip(app: &adw::Application) {
    let window = cut_window(app);
    let strip = ui::track_strip(&window).expect("the Cut page carries track-strip");
    let trimmer = ui::trim_gesture().expect("the strip carries the trim gesture");
    assert!(
        trimmer
            .upcast_ref::<gtk::EventController>()
            .widget()
            .is_some(),
        "the trim gesture is attached to a widget, not floating unclaimed"
    );

    let boxes = trim::clip_boxes(&ui::review_cut_segs(), ui::window::strip_pps());
    let end_px = boxes[1].x + boxes[1].w;
    assert!(
        trim::border_at(&boxes, end_px - 2.0) == Some((1, trim::Border::End)),
        "the press x must fall on clip 2's end border, or this proves nothing"
    );

    // Half a second short of the next clip at 40: a target past 40 would clamp onto it and read as no movement.
    let target = 39.5;
    let target_px = target * ui::window::strip_pps();
    trimmer.emit_by_name::<()>("drag-begin", &[&end_px, &0.0f64]);
    settle();
    trimmer.emit_by_name::<()>("drag-update", &[&target_px, &0.0f64]);
    settle();
    trimmer.emit_by_name::<()>("drag-end", &[&target_px, &0.0f64]);
    settle();

    let after = ui::review_cut_segs();
    let expected = trim::clamp_edge(
        &[clip(0.0, 9.5), clip(10.0, 30.0), clip(40.0, 70.0)],
        1,
        trim::Border::End,
        target,
        0.0,
        ui::TRACK_REC_END,
    );
    assert_eq!(
        after[1].e, expected,
        "the dragged end landed where the rule said, not where the pointer did"
    );
    assert_eq!(
        after.len(),
        3,
        "a drop half a second clear of the neighbour joins nothing"
    );
    assert_eq!(
        status_text(&window),
        trim::trim_status(2, after[1].s, after[1].e),
        "the status line IS the release sentence, spelled by the rule"
    );
    assert_eq!((after[0].s, after[0].e), (0.0, 9.5));
    assert_eq!((after[2].s, after[2].e), (40.0, 70.0));

    // S1's plain trim, no join: the next clip starts at 10, so nothing comes within a frame.
    let plain = ui::review_cut_segs()[0].e * ui::window::strip_pps();
    let plain_to = 5.0 * ui::window::strip_pps();
    trimmer.emit_by_name::<()>("drag-begin", &[&plain, &0.0f64]);
    settle();
    trimmer.emit_by_name::<()>("drag-update", &[&plain_to, &0.0f64]);
    settle();
    trimmer.emit_by_name::<()>("drag-end", &[&plain_to, &0.0f64]);
    settle();
    let trimmed = ui::review_cut_segs();
    assert_eq!(trimmed.len(), 3, "a trim with room around it joins nothing");
    assert_eq!(trimmed[0].e, 5.0);
    assert_eq!(
        status_text(&window),
        trim::trim_status(1, trimmed[0].s, trimmed[0].e),
        "the status line IS the release sentence, spelled by the rule"
    );

    // S3: an unmoved press on that very border is a click.
    let before_len = ui::review_cut_segs_count();
    let before_end = ui::review_cut_segs()[0].e;
    let grab_px = ui::review_cut_segs()[0].e * ui::window::strip_pps();
    trimmer.emit_by_name::<()>("drag-begin", &[&grab_px, &0.0f64]);
    settle();
    trimmer.emit_by_name::<()>("drag-end", &[&grab_px, &0.0f64]);
    settle();
    assert_eq!(
        ui::review_cut_segs()[0].e,
        before_end,
        "a press that went nowhere trimmed nothing"
    );
    assert_eq!(ui::review_cut_segs_count(), before_len);
    let _ = strip;
    window.close();
}

fn check_the_strip_has_no_right_button_drag(app: &adw::Application) {
    let window = cut_window(app);
    let strip = ui::track_strip(&window).expect("the Cut page carries track-strip");
    let controllers = strip.observe_controllers();
    let right_drags = (0..controllers.n_items())
        .filter_map(|i| controllers.item(i))
        .filter_map(|item| item.downcast::<gtk::GestureDrag>().ok())
        .filter(|drag| drag.button() == 3)
        .count();
    assert_eq!(right_drags, 0, "no right-button drag is wired to the strip");
    window.close();
}

fn window_round() {
    common::one_app_round(|app| {
        check_a_border_past_the_first_hour_moves(app);
        check_a_border_drag_lands_where_the_rule_says(app);
        RAN_TRIM.store(true, Ordering::SeqCst);
        check_a_border_drag_on_the_real_strip_trims_the_clip(app);
        RAN_REAL_TRIM.store(true, Ordering::SeqCst);
        check_the_strip_has_no_right_button_drag(app);
        RAN_NO_RIGHT.store(true, Ordering::SeqCst);
    });
}

#[test]
fn f2_8_s1_a_border_drag_on_the_track_strip_lands_where_the_rule_says() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_TRIM.load(Ordering::SeqCst),
        "the border-trim check never ran"
    );
    assert!(
        RAN_REAL_TRIM.load(Ordering::SeqCst),
        "the real-strip border-drag check never ran"
    );
    assert!(
        RAN_NO_RIGHT.load(Ordering::SeqCst),
        "the no-right-drag check never ran"
    );
}
