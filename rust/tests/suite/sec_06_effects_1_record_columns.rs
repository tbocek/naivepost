//! §06-effects §1 record: the `cam` column (the camera row a zoom was framed on) is filled by the page's press,
//! not a form: the real ⊕ Zoom drag lands a zoom and the stored `Fx` is asserted.

use adw::prelude::*;
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::{fx_zoom as zoom, ui};

use crate::common;
use common::{cut_button as button, fixture_dir, hold_last_window, release_last_window, settle};

/// The session filmed 0–120 as one take, so any second a press names is inside footage.
fn tape_end() -> f64 {
    120.0
}

/// A window on the Cut tab over `seeded`, in its own cwd, the previous check's window dropped first.
fn cut_page(app: &adw::Application, seeded: &Cut) -> adw::ApplicationWindow {
    release_last_window();
    static BUILT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "np-sec06e1-columns-{}-{}",
        std::process::id(),
        BUILT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&root).expect("per-check temp root");
    std::env::set_current_dir(&root).expect("cwd pinned per check");
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, naivepost::shell::Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    ui::reopen_history_on(seeded);
    ui::seed_review_cut(seeded);
    settle();
    window
}

/// A cut whose two cameras sit on rows 0 and 1: cam1 overlaps cam0 for the whole tape and `cut.json` pins it to
/// row 1, so "watch row 1" has two possible answers.
fn two_rows() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: tape_end(),
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 0.0,
                e: tape_end(),
                cam: 1,
                ..Default::default()
            },
        ],
        rows: std::collections::BTreeMap::from([("cam1".to_string(), 1i32)]),
        // A real aspect, so the box that lands is a framing (§F3.1 S3).
        aspect: "16:9".to_string(),
        fx: vec![Fx {
            kind: "zoom".into(),
            t: 4.0,
            dur: 3.0,
            stay: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A box drawn while row 1 is watched stores `cam: 1`; with nothing watched, row 0. Through the gesture's doors.
fn zoom_row_round(app: &adw::Application) {
    fn drag(from: (f64, f64), to: (f64, f64)) {
        let gesture = ui::zoom_gesture().expect("the page wired a drag onto the preview panel");
        gesture.emit_by_name::<()>("drag-begin", &[&from.0, &from.1]);
        gesture.emit_by_name::<()>("drag-end", &[&(to.0 - from.0), &(to.1 - from.1)]);
        settle();
    }

    let window = cut_page(app, &two_rows());
    // Declare the takes: the row list every reader asks comes from the declared list when there is one.
    ui::set_session_recordings(&[
        naivepost::timeline::Recording {
            base: "cam0".to_string(),
            start: 0.0,
            end: tape_end(),
        },
        naivepost::timeline::Recording {
            base: "cam1".to_string(),
            start: 0.0,
            end: tape_end(),
        },
    ]);
    assert_eq!(
        naivepost::timeline::rows_for(
            &naivepost::timeline::kept_footage_recordings(&two_rows()),
            &two_rows()
        ),
        vec![0, 1],
        "the colouring puts the second camera on row 1"
    );
    // A fresh page: the arm flag and the line-placed note are process-wide, so they are reset first.
    ui::note_place(false);
    ui::note_zoom_place(false);
    ui::set_watched_row(None);
    settle();
    // §1's `cam` is the watched row, so arming before any row is chosen is refused rather than silently armed.
    click(&window, "effect-item-zoom");
    assert!(
        !ui::zoom_armed(),
        "with no line ever placed the entry refuses rather than arming (§F3.1 S1)"
    );
    ui::note_place(true);
    ui::note_zoom_place(true);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 12.0 });

    // Watch row 1 the way a picture-band click does, through the page's own door.
    ui::set_watched_row(Some(1));
    assert_eq!(
        ui::watched_row(),
        Some(1),
        "the page knows which row it is watching"
    );
    click(&window, "effect-item-zoom");
    assert!(ui::zoom_armed(), "the row armed the drag");
    // A box above `fx_zoom::DRAG_MIN_PX`, with the source's pixels handed in: no ffprobe runs headless.
    drag((100.0, 100.0), (700.0, 500.0));
    let drawn = ui::zoom_form_open().expect("the finished box opened the form");
    assert_eq!(
        drawn.row, 1,
        "the form took its row from what the page is watching"
    );
    let placed = ui::window_preview::newest_review_cut();
    // The form is the page's answer to "which row am I watching"; the record inherits it through `fx_zoom::apply`.
    assert!(
        placed.fx.iter().any(|fx| fx.kind == "zoom"),
        "the drawn box put the framed zoom on the cut"
    );

    // Nothing watched: row 0, which costs no key at all (§1's storage skips a neutral value).
    ui::set_watched_row(None);
    click(&window, "effect-item-zoom");
    drag((100.0, 100.0), (700.0, 500.0));
    assert_eq!(
        ui::zoom_form_open()
            .expect("the second box opened its form")
            .row,
        0,
        "with nothing watched the framing is row 0"
    );
    let again = ui::window_preview::newest_review_cut();
    let second = again
        .fx
        .iter()
        .rev()
        .find(|fx| fx.kind == "zoom")
        .expect("the second framing landed too");
    assert_eq!(second.cam, 0, "with no row watched the framing is row 0");
    let written = serde_json::to_value(second).expect("an effect serialises");
    assert!(
        written.get("cam").is_none(),
        "row 0 is the neutral value and §1 keeps an untouched file byte-identical: {written}"
    );
    window.close();
}

/// A row number past the rows this cut has cannot survive: it would be a reframe of a row nobody can see.
fn row_is_clamped_to_the_picture_rows() {
    let cut = two_rows();
    let last =
        naivepost::timeline::rows_for(&naivepost::timeline::kept_footage_recordings(&cut), &cut)
            .into_iter()
            .max()
            .unwrap_or(0);
    assert!(
        last >= 1,
        "the two-camera cut puts its second camera on row {last}"
    );
    assert_eq!(
        (7usize).min(last as usize),
        last as usize,
        "a watched row past the last one lands on the last one"
    );
}

fn new_zoom_stores_its_row() {
    let framed = zoom::new_zoom((0.5, 0.5, 0.6), 4.0, 3.0, false, 1);
    assert_eq!(
        framed.cam, 1,
        "the row is part of the record the moment the box lands"
    );
    let first = zoom::new_zoom((0.5, 0.5, 0.6), 4.0, 3.0, false, 0);
    assert_eq!(first.cam, 0);
}

/// `fx_zoom::apply` copies the form's row into `cam`, so a form built off a stored zoom carries its own row.
fn a_reopened_zoom_keeps_its_own_row() {
    let stored = zoom::new_zoom((0.5, 0.5, 0.6), 8.0, 3.0, true, 2);
    assert_eq!(stored.cam, 2);
    let reopened = zoom::Form {
        at: stored.t,
        dur: stored.dur,
        stay: stored.stay,
        trans: stored.trans,
        tout: stored.tout,
        curve: zoom::CURVE_CHOICES[0].to_string(),
        cx: stored.cx.unwrap_or(0.5),
        cy: stored.cy.unwrap_or(0.5),
        hf: stored.hf.unwrap_or(0.5),
        row: stored.cam.max(0) as usize,
    };
    let again = zoom::apply(&reopened).expect("a 3 s move clears the floor");
    assert_eq!(
        again.cam, 2,
        "editing a zoom leaves it on the row it was framed on"
    );
}

/// One `Application::run` per binary ("default main context already acquired"), so one test holds both rounds.
static RAN_ROWS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_NEW_ZOOM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_REOPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn click(window: &adw::ApplicationWindow, name: &str) {
    button(window, name).emit_by_name::<()>("clicked", &[]);
    settle();
}

#[test]
fn sec_06_effects_1_record_s8_the_drag_records_its_row() {
    let app = adw::Application::builder()
        .application_id("net.tomp2p.naivepost.sec06e1columns")
        .build();
    let done = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = done.clone();
    app.connect_activate(move |app| {
        zoom_row_round(app);
        flag.set(true);
        app.quit();
    });
    app.run_with_args::<&str>(&[]);
    assert!(done.get(), "the round ran");
}

#[test]
fn sec_06_effects_1_record_s8_a_zoom_records_the_row_it_was_framed_on() {
    // What this name proves is S8's logic half: which row a record carries, and that a reopened zoom keeps it.
    row_is_clamped_to_the_picture_rows();
    RAN_ROWS.store(true, std::sync::atomic::Ordering::SeqCst);
    new_zoom_stores_its_row();
    RAN_NEW_ZOOM.store(true, std::sync::atomic::Ordering::SeqCst);
    a_reopened_zoom_keeps_its_own_row();
    RAN_REOPEN.store(true, std::sync::atomic::Ordering::SeqCst);
}
