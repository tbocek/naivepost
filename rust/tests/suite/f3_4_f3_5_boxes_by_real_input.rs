//! §06-effects F3.4 S5, F3.5 and F3.8 S3 by real input (2026-11-19): a caption's and a drawing's box are drawn,
//! moved and sized on the preview exactly as a zoom's is ([`super::f3_1_zoom_box_by_real_input`]): the pointer is
//! measured on the PICTURE, past the letterbox bars and at its displayed scale, and the box is kept inside it. The
//! first build measured both against a pinned 240 x 135 frame at the panel's corner, so on a real 650 px preview a
//! box landed far from the hand (and a press on a placed box missed it).
//!
//! Through xdotool on a preview with letterbox bars, for each kind: the drawn box is the rectangle drawn; with the
//! form open a move and an edge drag land through the form's door (the form holds the new box, one ↶ takes the
//! whole visit back); a box pushed past the picture stays inside it; with no form open each gesture is its own ↶.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{EffectKind, Fx};
use naivepost::fx_text::Box_;
use naivepost::ui;

use crate::common;
use crate::common::real_input::real_drag;

static RAN: AtomicBool = AtomicBool::new(false);

const A: &str = "2026-10-18 19-21-52";

fn project(root: &Path) -> PathBuf {
    let dir = root.join("boxes.naivepost");
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    let a = dir.join("sources").join(format!("{A}.mkv"));
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi"])
        .args(["-i", "testsrc=size=160x90:rate=25:duration=24"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=24",
            "-shortest",
        ])
        .arg(&a)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test clip was written");
    std::fs::write(
        dir.join("naivepost.json"),
        format!(
            r#"{{"sources": [{{"path": "project:sources/{A}.mkv", "footage": true, "narrator": 1, "sepvoice": false, "tracks": []}}]}}"#
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    std::fs::write(
        dir.join("cut/cut.json"),
        r#"{"segs": [{"s": 0.0, "e": 24.0}], "fx": []}"#,
    )
    .unwrap();
    std::fs::write(dir.join("cut/line.json"), r#"{"t": 4.0}"#).unwrap();
    std::fs::write(
        dir.join("logo.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="red"/></svg>"#,
    )
    .unwrap();
    dir
}

fn of_kind(kind: &str) -> Vec<Fx> {
    ui::window_preview::newest_review_cut()
        .fx
        .into_iter()
        .filter(|fx| fx.kind == kind)
        .collect()
}

fn the_one(kind: &str) -> Fx {
    let all = of_kind(kind);
    assert_eq!(all.len(), 1, "one {kind} on the cut: {all:?}");
    all[0].clone()
}

fn boxed(fx: &Fx) -> Box_ {
    Box_ {
        cx: fx.cx.unwrap(),
        cy: fx.cy.unwrap(),
        wf: fx.wf.unwrap(),
        hf: fx.hf.unwrap(),
    }
}

/// Within two pointer px of the picture.
fn near(what: &str, got: f64, want: f64, size: f64) {
    assert!(
        (got - want).abs() <= 2.0 / size,
        "{what}: {got:.4}, the hand says {want:.4}"
    );
}

fn near_box(what: &str, got: Box_, want: Box_, fit: (f64, f64)) {
    near(&format!("{what} cx"), got.cx, want.cx, fit.0);
    near(&format!("{what} cy"), got.cy, want.cy, fit.1);
    near(&format!("{what} wf"), got.wf, want.wf, fit.0);
    near(&format!("{what} hf"), got.hf, want.hf, fit.1);
}

fn inside(what: &str, b: Box_) {
    assert!(
        b.cx - b.wf / 2.0 >= -1e-9
            && b.cx + b.wf / 2.0 <= 1.0 + 1e-9
            && b.cy - b.hf / 2.0 >= -1e-9
            && b.cy + b.hf / 2.0 <= 1.0 + 1e-9,
        "{what}: {b:?} hangs off the picture"
    );
}

/// The open form's box: the form is the door a gesture with it open lands through.
fn form_box(kind: &str) -> Option<Box_> {
    match kind {
        "text" => ui::text_form_open().map(|form| form.on),
        _ => ui::svg_form_open().map(|form| form.on),
    }
}

fn geometry(window: &adw::ApplicationWindow) -> ((f64, f64), (f64, f64)) {
    let (origin, size) = ui::cut_preview_frame::picture_on_panel(window);
    println!("picture at {origin:?} sized {size:?}");
    (origin, size)
}

/// Draw, move, size, push and undo one kind's box on the preview, by real input.
fn one_kind(
    window: &adw::ApplicationWindow,
    preview: &gtk4::Widget,
    kind: &str,
    dir: &Path,
    line: f64,
) {
    ui::note_place(true);
    ui::set_playhead(window, line);
    common::settle();
    // Arm: ✐ Text from the dropdown; ▨ SVG by choosing its file (S1 asks for the file first).
    if kind == "text" {
        let said = ui::press_effect_item(window, EffectKind::Text);
        assert!(ui::text_armed(), "✐ Text armed: {said}");
    } else {
        let file = dir.join("logo.svg");
        let said = ui::svg_chosen(window, Some(file.to_str().unwrap()));
        assert!(ui::svg_armed(), "▨ SVG armed: {said}");
    }
    common::settle();
    let ((ox, oy), fit) = geometry(window);
    assert!(
        fit.0 > 400.0,
        "{kind}: the picture is shown at a realistic size"
    );
    assert!(
        ox > 20.0 || oy > 20.0,
        "{kind}: the panel shows letterbox bars: ({ox}, {oy})"
    );
    let at = |x: f64, y: f64| (ox + x * fit.0, oy + y * fit.1);

    // --- the drawn box is the rectangle drawn (lines kept clear of the snap lines) --------------------------
    real_drag(preview, at(0.15, 0.2), at(0.45, 0.5), 1);
    common::settle();
    if kind == "text" {
        // A caption is placed by its first answer with words.
        ui::text_type_words(window, "on the picture");
        ui::land_text_form(window);
        common::settle();
    }
    let drawn = boxed(&the_one(kind));
    println!("{kind} drawn: {drawn:?}");
    let want = Box_ {
        cx: 0.3,
        cy: 0.35,
        wf: 0.3,
        hf: 0.3,
    };
    near_box(&format!("{kind} drawn"), drawn, want, fit);
    assert_eq!(
        form_box(kind),
        Some(drawn),
        "{kind}: the form holds the drawn box"
    );
    ui::set_playhead(window, line + 0.5);
    common::settle();
    let ((ox, oy), fit) = geometry(window);
    let at = |x: f64, y: f64| (ox + x * fit.0, oy + y * fit.1);

    // --- with the form open: the interior slides it, through the form ---------------------------------------
    real_drag(
        preview,
        at(drawn.cx, drawn.cy),
        at(drawn.cx + 0.1, drawn.cy + 0.05),
        1,
    );
    common::settle();
    let moved = boxed(&the_one(kind));
    println!("{kind} moved: {moved:?} ({})", common::status_text(window));
    let want = Box_ {
        cx: drawn.cx + 0.1,
        cy: drawn.cy + 0.05,
        ..drawn
    };
    near_box(&format!("{kind} moved"), moved, want, fit);
    assert_eq!(
        form_box(kind),
        Some(moved),
        "{kind}: the form holds the moved box"
    );

    // --- the right edge travels as far as the hand; the left stays ------------------------------------------
    let right = (moved.cx + moved.wf / 2.0) * fit.0 - 2.0;
    real_drag(
        preview,
        (ox + right, oy + moved.cy * fit.1),
        (ox + right + 0.1 * fit.0, oy + moved.cy * fit.1),
        1,
    );
    common::settle();
    let sized = boxed(&the_one(kind));
    println!("{kind} sized: {sized:?}");
    near(&format!("{kind} sized wf"), sized.wf, moved.wf + 0.1, fit.0);
    near(
        &format!("{kind} sized left edge"),
        sized.cx - sized.wf / 2.0,
        moved.cx - moved.wf / 2.0,
        fit.0,
    );
    assert_eq!(sized.hf, moved.hf, "{kind}: a side edge leaves the height");
    assert_eq!(
        form_box(kind),
        Some(sized),
        "{kind}: the form holds the sized box"
    );

    // --- pushed past the picture's corner, it stays inside -------------------------------------------------
    let panel = (f64::from(preview.width()), f64::from(preview.height()));
    real_drag(
        preview,
        at(sized.cx, sized.cy),
        (panel.0 - 2.0, panel.1 - 2.0),
        1,
    );
    common::settle();
    let pushed = boxed(&the_one(kind));
    println!("{kind} pushed: {pushed:?}");
    inside(&format!("{kind} pushed"), pushed);
    near(
        &format!("{kind} pushed to the right edge"),
        pushed.cx + pushed.wf / 2.0,
        1.0,
        fit.0,
    );
    near(
        &format!("{kind} pushed to the bottom edge"),
        pushed.cy + pushed.hf / 2.0,
        1.0,
        fit.1,
    );
    assert_eq!(
        form_box(kind),
        Some(pushed),
        "{kind}: the form holds the pushed box"
    );

    // ONE ↶ takes the whole visit back: the new box and every gesture on it.
    ui::press_undo(window);
    common::settle();
    assert!(
        of_kind(kind).is_empty(),
        "{kind}: one ↶ took the visit back"
    );

    // --- with no form open, each gesture is its own ↶ --------------------------------------------------------
    ui::line_step_button(window, "redo-button")
        .expect("the Cut page has ↷ Redo")
        .emit_clicked();
    common::settle();
    ui::cut_form_frame::press_close(window);
    common::settle();
    assert!(form_box(kind).is_none(), "{kind}: the form is closed");
    let placed = boxed(&the_one(kind));
    assert_eq!(placed, pushed, "{kind}: ↷ put the visit back");
    let ((ox, oy), fit) = geometry(window);
    let at = |x: f64, y: f64| (ox + x * fit.0, oy + y * fit.1);
    real_drag(
        preview,
        at(placed.cx, placed.cy),
        at(placed.cx - 0.2, placed.cy - 0.15),
        1,
    );
    common::settle();
    let slid = boxed(&the_one(kind));
    println!(
        "{kind} slid: {slid:?} ({}; armed text {} svg {} held {:?})",
        common::status_text(window),
        ui::text_armed(),
        ui::svg_armed(),
        ui::cut_hand::held_effect().map(|fx| fx.kind)
    );
    near(&format!("{kind} slid cx"), slid.cx, placed.cx - 0.2, fit.0);
    near(&format!("{kind} slid cy"), slid.cy, placed.cy - 0.15, fit.1);
    ui::press_undo(window);
    common::settle();
    assert_eq!(
        boxed(&the_one(kind)),
        placed,
        "{kind}: one ↶ took that one gesture back"
    );
}

#[test]
fn f3_4_f3_5_caption_and_drawing_boxes_by_real_input_are_measured_on_the_picture() {
    common::pin_private_cwd();
    let root = common::temp_dir("boxes-real");
    let dir = project(&root);
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Cut", &dir);
        window.set_default_size(1240, 900);
        window.present();
        common::settle();
        common::settle_workers();
        let preview = common::widget_in(&window, "preview-panel").expect("the preview panel");
        one_kind(&window, &preview, "text", &dir, 4.0);
        // Clear of the caption's seconds, so a press finds the drawing and not the caption over it.
        one_kind(&window, &preview, "svg", &dir, 12.0);
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the checks ran");
}
