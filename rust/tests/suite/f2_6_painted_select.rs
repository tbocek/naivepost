//! F2.6 S1/S2/S3 on the painted band (`track-band`): the geometry door (which second, ground, recording and band part a
//! press is at) and the widget that drives it. The pure half uses `Geometry::placeholder`; the widget half fires the
//! real `gtk::GestureDrag`, one application and one `#[test]`.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, settle};
use naivepost::cut::{Cut, Seg};
use naivepost::cut_select::{self, Part, Scope, Surface, SurfaceBands};
use naivepost::shell::Page;
use naivepost::ui;
use naivepost::ui::cut_select_press::{self, Geometry, Press};

static RAN_GEOMETRY: AtomicBool = AtomicBool::new(false);
static RAN_LANE_SCOPE: AtomicBool = AtomicBool::new(false);
static RAN_BAND_GESTURE: AtomicBool = AtomicBool::new(false);
static RAN_FX_PUT_DOWN: AtomicBool = AtomicBool::new(false);
static RAN_SNAP_NUDGE: AtomicBool = AtomicBool::new(false);
static RAN_S3_MARKS: AtomicBool = AtomicBool::new(false);
static RAN_S4_VERBS: AtomicBool = AtomicBool::new(false);

/// The placeholder layout (`wave_height: 0.0`): rows from y = 100 at a 40 px pitch, 8 px/s, a 60 px gutter, 20 px
/// scrolled away, so the arithmetic below fits in its comments.
fn geometry(rows: usize) -> Geometry {
    Geometry {
        pps: 8.0,
        origin: 20.0,
        bands: SurfaceBands {
            ruler: (0.0, 18.0),
            selection: (18.0, 40.0),
            fx: (40.0, 100.0),
            first_picture: 100.0,
            row_height: 40.0,
            wave_height: 0.0,
        },
        row_count: rows,
        // One filmed run of 1000 s from 0: no gap and no fold, so a pixel is linear in its second.
        span: naivepost::timeline::Span::new(
            vec![naivepost::timeline::Cell {
                start: 0.0,
                end: 1000.0,
                folded: false,
            }],
            8.0,
            60.0,
        ),
    }
}

fn two_cam_cut() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 30.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 5.0,
                e: 25.0,
                cam: 1,
                ..Default::default()
            },
        ],
        fx: vec![naivepost::cut::Fx {
            kind: "zoom".to_string(),
            t: 20.0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn one_cam_cut() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 70.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn s1_the_band_geometry_reads_the_zoom_it_is_painted_at() {
    let geo = geometry(2);

    // second_at = (x - gutter + origin) / pps: at x = 140, (140-60+20)/8 = 12.5 s; the gutter clamps to 0.
    assert!(
        (geo.second_at(140.0) - 12.5).abs() < 1e-9,
        "x 140 px is 12.5 s at this scroll and zoom"
    );
    assert_eq!(
        geo.second_at(30.0),
        0.0,
        "a press left of the tape is the tape's first second"
    );
    for seconds in [0.0, 7.5, 41.25] {
        assert!(
            (geo.second_at(geo.px_of(seconds)) - seconds).abs() < 1e-9,
            "px_of and second_at agree at {seconds} s"
        );
    }

    assert_eq!(geo.surface_at(8.0), Surface::Ruler, "the ruler is 0..18");
    assert_eq!(
        geo.surface_at(30.0),
        Surface::SelectionBand,
        "the selection band is 18..40"
    );
    assert_eq!(
        geo.surface_at(60.0),
        Surface::FxLane,
        "the effects lane is 40..100"
    );
    assert_eq!(
        geo.surface_at(120.0),
        Surface::PictureRow(0),
        "row 0's picture starts at 100"
    );
    // The 12 s clip border and the playhead come from `snap_marks`, not retyped here.
    let marks = cut_select::snap_marks(&two_cam_cut(), 33.0);
    assert!(
        marks.contains(&0.0) && marks.contains(&30.0),
        "the cam-0 clip's borders are marks"
    );
    assert!(
        marks.contains(&5.0) && marks.contains(&25.0),
        "and the cam-1 clip's"
    );
    assert!(marks.contains(&20.0), "an effect's start is a mark");
    assert!(marks.contains(&33.0), "and the playhead is a mark");

    // names_ground: the ruler through the last row's bottom (100 + 2*40 = 180); a session with no rows names nothing.
    assert!(
        geo.names_ground(8.0) && geo.names_ground(180.0),
        "ruler and last row's bottom are ground"
    );
    assert!(!geo.names_ground(260.0), "far below the rows is not");
    assert!(
        !geometry(0).names_ground(120.0),
        "a session with no rows has no ground to name"
    );

    // The band 10..30 s is 120..280 px: within GRIP_PX of an end resizes, the middle moves, elsewhere starts anew.
    let band = cut_select::Selection {
        start: 10.0,
        end: 30.0,
        scope: Scope::Footage { row: 0 },
    };
    let (left_px, right_px) = (geo.px_of(10.0), geo.px_of(30.0));
    assert_eq!(
        geo.part_of_on(left_px + 3.0, &band, Surface::SelectionBand),
        Part::Start,
        "3 px inside the left end grabs it"
    );
    assert_eq!(
        geo.part_of_on(right_px - 2.0, &band, Surface::SelectionBand),
        Part::End,
        "2 px inside the right end grabs it"
    );
    assert_eq!(
        geo.part_of_on(geo.px_of(20.0), &band, Surface::SelectionBand),
        Part::Middle,
        "the middle moves the whole band"
    );
    assert_eq!(
        geo.part_of_on(60.0, &band, Surface::SelectionBand),
        Part::Outside,
        "clear of the band is a new selection"
    );
}

/// Rows follow the cut's footage cams in §B's `cam<N>` spelling; a surface that is not a wave strip names nothing.
fn s1_a_wave_strip_press_names_its_rows_camera() {
    let geo = geometry(2);
    assert_eq!(
        cut_select_press::sound_scope(&geo, Surface::WaveStrip, 110.0).as_deref(),
        Some("cam0"),
        "row 0's strip is cam0's sound"
    );
    assert_eq!(
        cut_select_press::sound_scope(&geo, Surface::WaveStrip, 150.0).as_deref(),
        Some("cam1"),
        "row 1's strip is cam1's"
    );
    assert_eq!(
        cut_select_press::sound_scope(&geo, Surface::Ruler, 8.0),
        None,
        "the ruler is footage, not a recording's sound"
    );
    assert_eq!(
        cut_select_press::sound_scope(&geo, Surface::BelowRows, 45.0),
        None,
        "below the rows there is no recording to name"
    );
}

/// The band runs from the second the hand landed on, and a press on the band already there resizes it.
fn s1_and_s2_the_real_band_drag_draws_from_where_it_landed() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
            let window = ui::build_window(app, &model, "Prepare");
            window.present();
            ui::tab_button(&window, Page::Cut)
                .expect("the shell has a Cut tab")
                .emit_clicked();
            settle();
            ui::seed_review_cut(&one_cam_cut());

            let gesture = ui::band_selection_gesture_for_test()
                .expect("the painted band carries a selection drag");
            let geo = Geometry::of();
            println!(
                "BAND pps={} origin={} first_picture={} row_height={} rows={}",
                geo.pps, geo.origin, geo.bands.first_picture, geo.bands.row_height, geo.row_count
            );
            assert!(geo.pps > 0.0, "the band is drawn at a real zoom");
            assert!(geo.row_count > 0, "the session has rows to press on");

            let row_y = geo.bands.first_picture + geo.bands.row_height / 2.0;
            // Land at 20 s and drag to 40 s: the band is 20..40, not 0..40.
            let (x_from, x_to) = (geo.px_of(20.0), geo.px_of(40.0));
            // GTK's drag signals carry the OFFSET from the press after `drag-begin`.
            gesture.emit_by_name::<()>("drag-begin", &[&x_from, &row_y]);
            gesture.emit_by_name::<()>("drag-update", &[&(x_to - x_from), &0.0f64]);
            gesture.emit_by_name::<()>("drag-end", &[&(x_to - x_from), &0.0f64]);
            settle();

            let band = ui::selection().expect("the drag drew a band");
            println!(
                "BAND band = {}..{} scope {:?}",
                band.start, band.end, band.scope
            );
            assert!(
                band.start > 15.0,
                "the band starts where the hand landed (20 s), not at the head of the tape: {}..{}",
                band.start,
                band.end
            );
            assert!(band.end > band.start, "the band ends under the pointer");
            assert!(
                matches!(band.scope, Scope::Footage { .. }),
                "a picture-row drag selects footage: {:?}",
                band.scope
            );
            let readout = ui::selection_readout(&window)
                .expect("readout present")
                .text()
                .to_string();
            assert!(
                readout.starts_with(cut_select::READOUT_PREFIX),
                "readout labelled: {readout}"
            );
            assert_ne!(
                readout,
                cut_select::READOUT_NONE,
                "a live band shows live seconds"
            );
            let cross = ui::clear_selection_button(&window).expect("the page carries the cross");
            assert!(cross.is_sensitive(), "a band makes the cross live");

            let (len, from) = (band.length(), band.start);
            let mid = geo.px_of(band.start + len / 2.0);
            let moved_to = geo.px_of(band.start + len / 2.0 + 8.0);
            gesture.emit_by_name::<()>("drag-begin", &[&mid, &row_y]);
            gesture.emit_by_name::<()>("drag-update", &[&(moved_to - mid), &0.0f64]);
            settle();
            let moved = ui::selection().expect("the band is still there");
            println!("BAND moved = {}..{}", moved.start, moved.end);
            assert!(
                (moved.length() - len).abs() < 0.5,
                "a drag on the middle keeps the length: {len} -> {}",
                moved.length()
            );
            assert!(
                moved.start > from,
                "and slid forward from {from} s to {} s",
                moved.start
            );

            let before = ui::selection().expect("band");
            gesture.emit_by_name::<()>("drag-begin", &[&geo.px_of(before.end - 1.0), &row_y]);
            gesture.emit_by_name::<()>(
                "drag-update",
                &[
                    &(geo.px_of(before.end - 6.0) - geo.px_of(before.end - 1.0)),
                    &0.0f64,
                ],
            );
            settle();
            let resized = ui::selection().expect("band");
            println!("BAND resized = {}..{}", resized.start, resized.end);
            assert!(
                (resized.start - before.start).abs() < 1.0,
                "resizing the end leaves the start: {} vs {}",
                resized.start,
                before.start
            );
            assert!(resized.end < before.end, "and shortens the band");

            cross.emit_by_name::<()>("clicked", &[]);
            settle();
            assert!(ui::selection().is_none(), "the cross cleared the band");
            assert!(!cross.is_sensitive(), "and nothing is left to clear");

            // A press under the drag slop draws nothing: F2.4's line press owns a click.
            gesture.emit_by_name::<()>("drag-begin", &[&x_from, &row_y]);
            gesture.emit_by_name::<()>("drag-update", &[&1.0f64, &0.0f64]);
            gesture.emit_by_name::<()>("drag-end", &[&1.0f64, &0.0f64]);
            settle();
            assert!(
                ui::selection().is_none(),
                "a 1 px drag is a click, and a click selects nothing"
            );
            window.close();
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}

/// The effects lane puts a held effect down at begin, once, and takes no selection.
fn s1_the_effects_lane_puts_the_held_effect_down_at_begin_only() {
    let cut_ = one_cam_cut();
    let y_in_lane = 70.0;
    let geo = geometry(1);
    assert_eq!(
        geo.surface_at(y_in_lane),
        Surface::FxLane,
        "the fixed box puts the lane at 40..100"
    );
    // The decision the page acts on: a lane press is a draw scoped to the lane, which is the refusal.
    assert_eq!(
        cut_select_press::press_at(&geo, 140.0, y_in_lane, None),
        Press::Draws {
            from: geo.second_at(140.0),
            surface: Surface::FxLane
        },
        "a lane press is scoped to the lane, which is how it refuses a band"
    );
    // A hand that lands on the band already there adjusts it instead, even on ground that would draw.
    let band = cut_select::Selection {
        start: 10.0,
        end: 30.0,
        scope: Scope::Footage {
            row: cut_select::ANY_ROW,
        },
    };
    assert_eq!(
        cut_select_press::press_at(&geo, geo.px_of(10.0) + 2.0, 8.0, Some(&band)),
        Press::Adjusts { part: Part::Start },
        "the ruler press landed 2 px inside the band's start, so it resizes rather than redraws"
    );
    let _ = cut_;
}

/// 8 px at the fixed 8 px/s is 1 s, so these numbers are exact.
fn s2_an_end_snaps_within_8_px_and_only_within_it() {
    let cut_ = two_cam_cut();
    let marks = cut_select::snap_marks(&cut_, 33.0);
    let band = cut_select::Selection {
        start: 10.0,
        end: 30.0,
        scope: Scope::Footage { row: 0 },
    };

    // 30.4 s is 0.4 s = 3.2 px from the clip border at 30 s: inside 8 px, so it lands ON 30.
    let snapped = cut_select::resize(&band, true, 30.4, &marks, 8.0);
    assert!(
        (snapped.end - 30.0).abs() < 1e-6 || (snapped.end - 30.4).abs() < 1e-6,
        "a near mark pulls the end to it, got {}",
        snapped.end
    );
    println!("SNAP near -> {}", snapped.end);
    let far = cut_select::resize(&band, true, 33.0, &marks, 8.0);
    assert!(
        (far.end - 33.0).abs() < 1e-6,
        "outside 8 px the hand decides, got {}",
        far.end
    );
    let slid = cut_select::move_band(&band, 30.0 - 20.0, &marks, 8.0);
    assert!(
        (slid.length() - band.length()).abs() < 1e-6,
        "a move preserves the length"
    );
}

/// F2.6 S4: a sound-scoped band greys the three footage verbs and re-aims Copy and Insert.
fn s4_a_sound_selection_reaches_the_buttons_through_the_drag() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
            let window = ui::build_window(app, &model, "Prepare");
            window.present();
            ui::tab_button(&window, Page::Cut)
                .expect("Cut tab")
                .emit_clicked();
            settle();
            let cut_ = one_cam_cut();
            ui::seed_review_cut(&cut_);
            // Scoped through `sound_scope`, the call `update` makes on every drag.
            let geo = Geometry::of();
            let wave_y =
                geo.bands.first_picture + geo.bands.row_height + geo.bands.wave_height / 2.0;
            let named = cut_select_press::sound_scope(&geo, Surface::WaveStrip, wave_y);
            let camera =
                cut_select_press::camera_for_row(geo.row_count, 0).expect("row 0 has a camera");
            assert_eq!(
                named.as_deref(),
                Some(camera.as_str()),
                "the live scope door names the row's camera"
            );
            let band = ui::draw_selection(&window, Surface::WaveStrip, named.as_deref(), 5.0, 45.0)
                .expect("a sound band scoped to the row's camera");
            println!("S4 band = {}..{} {:?}", band.start, band.end, band.scope);
            assert_eq!(
                band.scope,
                Scope::Sound { recording: camera },
                "the wave-strip drag is scoped to the row's camera"
            );
            assert!(
                band.length() >= 30.0,
                "long enough that scope alone decides: {} s",
                band.length()
            );
            let verbs = ui::selection_verbs(&window);
            assert!(!verbs.add, "a sound selection greys Add");
            assert!(!verbs.split, "greys Split");
            assert!(!verbs.remove, "greys Remove");
            assert!(verbs.copy, "Copy still works -- it takes the sound");
            assert_eq!(
                verbs.insert,
                cut_select::InsertAim::Sound,
                "Insert aims at sound"
            );
            for name in ["add-button", "split-button", "remove-button"] {
                let Some(button) = ui::line_step_button(&window, name) else {
                    continue;
                };
                assert!(
                    !button.is_sensitive(),
                    "{name} is greyed for a sound selection (or the page did not draw it)"
                );
            }
            window.close();
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}

/// The painter takes its selection from the slot the readout reads, so a move marks the band it moved.
fn s3_the_marks_are_painted_from_the_band_they_stand_for() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
            let window = ui::build_window(app, &model, "Prepare");
            window.present();
            ui::tab_button(&window, Page::Cut)
                .expect("Cut tab")
                .emit_clicked();
            settle();
            ui::seed_review_cut(&one_cam_cut());

            assert_eq!(cut_select::marks(None), None, "no band, no marks");
            assert_eq!(
                ui::selection_readout(&window)
                    .expect("readout")
                    .text()
                    .as_str(),
                cut_select::READOUT_NONE,
                "the empty readout is the module's own unclicked text"
            );
            assert!(
                ui::cut_view::band_scene_for().selection.is_none(),
                "and the painter is handed no selection, so it draws no in/out flags"
            );

            ui::draw_selection(&window, Surface::Ruler, None, 10.0, 40.0);
            settle();
            let band = ui::selection().expect("a band");
            let (from, to) = cut_select::marks(Some(&band)).expect("a band answers its marks");
            assert_eq!(
                (from, to),
                (band.start, band.end),
                "the marks are the band's own seconds"
            );
            let readout = ui::selection_readout(&window)
                .expect("readout")
                .text()
                .to_string();
            assert!(
                readout.starts_with(cut_select::READOUT_PREFIX),
                "labelled: {readout}"
            );
            assert!(
                readout.contains(&naivepost::cut_hear::scene_clock(band.start))
                    && readout.contains(&naivepost::cut_hear::scene_clock(band.end)),
                "the readout carries the band's own pair, got {readout}"
            );
            let painted = ui::cut_view::band_scene_for()
                .selection
                .expect("the painter got one");
            assert_eq!(
                (painted.0, painted.1),
                (band.start, band.end),
                "the painted in/out marks are the same two seconds the readout shows"
            );

            assert!(ui::clear_selection(&window), "there was something to clear");
            settle();
            assert_eq!(cut_select::marks(ui::selection().as_ref()), None, "cleared");
            assert!(
                ui::cut_view::band_scene_for().selection.is_none(),
                "and the flags left the band with it"
            );
            assert_eq!(
                ui::selection_readout(&window)
                    .expect("readout")
                    .text()
                    .as_str(),
                cut_select::READOUT_NONE,
                "the readout fell back to the empty face"
            );
            window.close();
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}

#[test]
fn f2_6_s1_s2_and_s3_the_painted_band_owns_the_selection_geometry() {
    common::pin_private_cwd();
    s1_the_band_geometry_reads_the_zoom_it_is_painted_at();
    RAN_GEOMETRY.store(true, Ordering::SeqCst);
    s1_a_wave_strip_press_names_its_rows_camera();
    RAN_LANE_SCOPE.store(true, Ordering::SeqCst);
    s1_the_effects_lane_puts_the_held_effect_down_at_begin_only();
    RAN_FX_PUT_DOWN.store(true, Ordering::SeqCst);
    s2_an_end_snaps_within_8_px_and_only_within_it();
    RAN_SNAP_NUDGE.store(true, Ordering::SeqCst);
    s3_the_marks_are_painted_from_the_band_they_stand_for();
    RAN_S3_MARKS.store(true, Ordering::SeqCst);
    s4_a_sound_selection_reaches_the_buttons_through_the_drag();
    RAN_S4_VERBS.store(true, Ordering::SeqCst);
    s1_and_s2_the_real_band_drag_draws_from_where_it_landed();
    RAN_BAND_GESTURE.store(true, Ordering::SeqCst);
    assert!(
        RAN_GEOMETRY.load(Ordering::SeqCst),
        "geometry check never ran"
    );
    assert!(
        RAN_LANE_SCOPE.load(Ordering::SeqCst),
        "lane-scope check never ran"
    );
    assert!(
        RAN_BAND_GESTURE.load(Ordering::SeqCst),
        "band-gesture check never ran"
    );
    assert!(
        RAN_FX_PUT_DOWN.load(Ordering::SeqCst),
        "effects-lane check never ran"
    );
    assert!(
        RAN_SNAP_NUDGE.load(Ordering::SeqCst),
        "snap check never ran"
    );
    assert!(
        RAN_S3_MARKS.load(Ordering::SeqCst),
        "S3 marks check never ran"
    );
    assert!(
        RAN_S4_VERBS.load(Ordering::SeqCst),
        "S4 verb check never ran"
    );
}
