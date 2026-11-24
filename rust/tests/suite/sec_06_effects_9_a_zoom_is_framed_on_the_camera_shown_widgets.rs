//! §06-effects#1 (`cam: the camera row it was framed on`) with 05 F2.10 S4 (`With no row watched, the preview shows
//! the camera of the kept scene the red line stands in`) and §9 (the render draws a zoom only on clips shown from its
//! camera; the preview the same). A box drawn on the preview while it shows a scene's camera, no row watched, is
//! framed on THAT camera. First rewrite: with no row watched the zoom recorded row 0, so a zoom drawn on a scene
//! shown from camera 1 was never rendered there, and once the preview read only the zooms of the scene's camera
//! it vanished from the preview the moment it was drawn.

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::fx_zoom::SETTLED;
use naivepost::ui;

use crate::common;
use common::{cut_button as button, fixture_dir, hold_last_window, release_last_window, settle};

const TAPE_END: f64 = 120.0;

/// Two cameras filming the whole tape (camera 1 pinned to row 1): the first minute shown from camera 0, the second
/// from camera 1.
fn interview() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 60.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 60.0,
                e: TAPE_END,
                cam: 1,
                ..Default::default()
            },
        ],
        rows: std::collections::BTreeMap::from([("cam1".to_string(), 1i32)]),
        ..Default::default()
    }
}

fn cut_page(app: &adw::Application, seeded: &Cut) -> adw::ApplicationWindow {
    release_last_window();
    let root = common::temp_root("zoom-shown-camera");
    std::env::set_current_dir(&root).expect("cwd pinned for the check");
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, naivepost::shell::Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    ui::reopen_history_on(seeded);
    ui::seed_review_cut(seeded);
    ui::set_session_recordings(&[
        naivepost::timeline::Recording {
            base: "cam0".to_string(),
            start: 0.0,
            end: TAPE_END,
        },
        naivepost::timeline::Recording {
            base: "cam1".to_string(),
            start: 0.0,
            end: TAPE_END,
        },
    ]);
    settle();
    window
}

fn drag(from: (f64, f64), to: (f64, f64)) {
    let gesture = ui::zoom_gesture().expect("the page wired a drag onto the preview panel");
    gesture.emit_by_name::<()>("drag-begin", &[&from.0, &from.1]);
    gesture.emit_by_name::<()>("drag-end", &[&(to.0 - from.0), &(to.1 - from.1)]);
    settle();
}

fn round(app: &adw::Application) {
    let window = cut_page(app, &interview());
    ui::note_place(true);
    ui::note_zoom_place(true);
    ui::set_watched_row(None);
    // The line in the second minute, shown from camera 1: the preview shows camera 1 (F2.10 S4).
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 70.0 });
    settle();
    assert_eq!(
        ui::preview_row(),
        1,
        "with no row watched the preview shows the scene's camera"
    );
    assert_eq!(
        ui::window_trim_strip::press_row(&window),
        1,
        "a press on that picture lands on the camera it shows"
    );
    button(&window, "effect-item-zoom").emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(ui::zoom_armed(), "⊕ Zoom armed at the line");
    drag((100.0, 100.0), (400.0, 300.0));
    let placed = ui::window_preview::newest_review_cut();
    let zoom = placed
        .fx
        .iter()
        .find(|effect| effect.kind == "zoom")
        .expect("the drawn box placed a zoom")
        .clone();
    assert_eq!(zoom.cam, 1, "framed on the camera the preview showed");
    // Held after its glide in: the preview frames it, as the render does on this camera's scene.
    let held_at = zoom.t + zoom.trans + 0.2;
    let frame = ui::cut_preview_frame::describe_at(
        &placed,
        held_at,
        false,
        false,
        (640.0, 360.0),
        &ui::cut_preview_frame::Held::default(),
    );
    let camera = ui::cut_preview_frame::observe(&frame, None).camera;
    assert!(
        camera.hf < SETTLED.hf,
        "the zoom just drawn frames the preview: {camera:?}"
    );
    let scene = placed
        .segs
        .iter()
        .find(|seg| seg.s <= held_at && held_at < seg.e)
        .expect("the line's scene");
    assert!(
        naivepost::effect_overlap::acts_on_scene(&zoom, scene),
        "and the render draws it on that scene"
    );
    window.close();
}

#[test]
fn sec_06_effects_9_a_zoom_drawn_with_no_row_watched_is_framed_on_the_camera_shown() {
    let done = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = done.clone();
    common::one_app_round(move |app| {
        round(app);
        flag.set(true);
    });
    assert!(done.get(), "the round ran");
}
