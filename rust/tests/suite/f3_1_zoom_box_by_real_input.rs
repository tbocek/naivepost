//! §06-effects F3.1 S2 and F3.8 S3 by real input (2026-11-19): a zoom's box is set on the preview only, and the
//! pointer is measured on the PICTURE, not on the panel around it. The first build divided the panel's px by a
//! pinned 240 x 135 picture, so a box drawn with a real drag on a 650 px preview stored `cx` 2.0 — off the picture.
//!
//! Here, through xdotool on a preview with letterbox bars: a drawn box is stored as the fractions of the rectangle
//! drawn; moving and sizing a placed box move and size it by the hand's travel on the picture; a box pushed past
//! the picture's edge stays inside it (its height at most the picture's); with the zoom form open every gesture
//! lands through the form's door (the form holds the new box at once, one ↶ takes the whole visit back), and with
//! no form open each gesture is its own ↶.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::Fx;
use naivepost::ui;

use crate::common;
use crate::common::real_input::real_drag;

static RAN: AtomicBool = AtomicBool::new(false);

const A: &str = "2026-10-18 19-21-52";

fn project(root: &Path) -> PathBuf {
    let dir = root.join("zoom-box.naivepost");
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
    dir
}

fn zooms() -> Vec<Fx> {
    ui::window_preview::newest_review_cut()
        .fx
        .into_iter()
        .filter(|fx| fx.kind == "zoom")
        .collect()
}

fn the_zoom() -> Fx {
    let all = zooms();
    assert_eq!(all.len(), 1, "one zoom on the cut: {all:?}");
    all[0].clone()
}

fn boxed(fx: &Fx) -> (f64, f64, f64) {
    (fx.cx.unwrap(), fx.cy.unwrap(), fx.hf.unwrap())
}

/// Within two pointer px of the picture, on the axis `size` measures.
fn near(what: &str, got: f64, want: f64, size: f64) {
    assert!(
        (got - want).abs() <= 2.0 / size,
        "{what}: {got:.4}, the drawn rectangle says {want:.4}"
    );
}

/// Inside the picture: `0..1`, the height at most the picture's, the box's edges on the picture.
fn inside(what: &str, fx: &Fx) {
    let (cx, cy, hf) = boxed(fx);
    assert!(
        (0.0..=1.0).contains(&hf) && hf > 0.0,
        "{what}: hf {hf} is a share of the picture"
    );
    for (axis, c) in [("cx", cx), ("cy", cy)] {
        assert!(
            c - hf / 2.0 >= -1e-9 && c + hf / 2.0 <= 1.0 + 1e-9,
            "{what}: {axis} {c} with hf {hf} hangs off the picture"
        );
    }
}

/// The open zoom form holds the record's box: the form is the door the gesture landed through.
fn form_holds(what: &str, fx: &Fx) {
    let form = ui::zoom_form_open().unwrap_or_else(|| panic!("{what}: the zoom form is open"));
    assert_eq!(
        (form.cx, form.cy, form.hf),
        boxed(fx),
        "{what}: the open form holds the box the gesture left"
    );
}

/// The panel's size, and where the picture stands on it (top-left past the letterbox bars, displayed size), as the
/// window lays it out now; a point on the picture is then `origin + share * size` in the panel's px.
fn geometry(
    window: &adw::ApplicationWindow,
    preview: &gtk4::Widget,
) -> ((f64, f64), (f64, f64), (f64, f64)) {
    let panel = (f64::from(preview.width()), f64::from(preview.height()));
    let (origin, size) = ui::cut_preview_frame::picture_on_panel(window);
    println!("panel {panel:?}, picture at {origin:?} sized {size:?}");
    (panel, origin, size)
}

#[test]
fn f3_1_a_zoom_box_drawn_moved_and_sized_by_real_input_is_measured_on_the_picture() {
    common::pin_private_cwd();
    let root = common::temp_dir("zoom-box-real");
    let dir = project(&root);
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Cut", &dir);
        window.set_default_size(1240, 900);
        window.present();
        common::settle();
        common::settle_workers();
        let preview = common::widget_in(&window, "preview-panel").expect("the preview panel");

        // --- F3.1 S2: draw a box with ⊕ Zoom armed --------------------------------------------------------
        ui::note_place(true);
        ui::note_zoom_place(true);
        ui::set_playhead(&window, 4.0);
        common::settle();
        let armed = ui::press_zoom_item(&window);
        assert!(ui::zoom_armed(), "⊕ Zoom armed: {armed}");
        common::settle();
        let (_, (ox, oy), (fw, fh)) = geometry(&window, &preview);
        // A realistic preview: hundreds of px, and the 16:9 picture letterboxed inside a taller panel.
        assert!(
            fw > 400.0,
            "the picture is shown at a realistic size: {fw} x {fh}"
        );
        assert!(
            oy > 20.0 || ox > 20.0,
            "the panel shows letterbox bars around the picture: offset ({ox}, {oy})"
        );
        assert!(
            (fw / fh - 16.0 / 9.0).abs() < 0.02,
            "the picture keeps the footage's shape"
        );
        let at = |x: f64, y: f64| (ox + x * fw, oy + y * fh);
        real_drag(&preview, at(0.2, 0.3), at(0.6, 0.7), 1);
        common::settle();
        let drawn = the_zoom();
        println!("drawn: {:?}", boxed(&drawn));
        inside("drawn", &drawn);
        near("drawn cx", drawn.cx.unwrap(), 0.4, fw);
        near("drawn cy", drawn.cy.unwrap(), 0.5, fh);
        near("drawn hf", drawn.hf.unwrap(), 0.4, fh);
        form_holds("drawn", &drawn);

        // The line into the zoom's hold, so the painted rect and the box under the pointer are the zoom's own.
        ui::set_playhead(&window, drawn.t + drawn.trans + 0.5);
        common::settle();
        assert!(
            !ui::preview_player().transport.playing,
            "the preview is paused"
        );

        // --- F3.8 S3: the interior slides it, through the open form --------------------------------------
        // The form column opened, so the panel may have been laid out again: measure where the picture is now.
        let (panel, (ox, oy), (fw, fh)) = geometry(&window, &preview);
        let at = |x: f64, y: f64| (ox + x * fw, oy + y * fh);
        let (cx, cy, hf) = boxed(&drawn);
        real_drag(&preview, at(cx, cy), at(cx + 0.1, cy + 0.05), 1);
        common::settle();
        let moved = the_zoom();
        println!(
            "moved: {:?} ({})",
            boxed(&moved),
            common::status_text(&window)
        );
        inside("moved", &moved);
        near("moved cx", moved.cx.unwrap(), cx + 0.1, fw);
        near("moved cy", moved.cy.unwrap(), cy + 0.05, fh);
        assert_eq!(moved.hf.unwrap(), hf, "a slide never sizes the box");
        form_holds("moved", &moved);

        // --- the bottom edge sizes its height, the top edge staying put -----------------------------------
        let (cx, cy, hf) = boxed(&moved);
        let top = cy - hf / 2.0;
        let bottom = (cy + hf / 2.0) * fh - 2.0;
        real_drag(
            &preview,
            (ox + cx * fw, oy + bottom),
            (ox + cx * fw, oy + bottom + 0.1 * fh),
            1,
        );
        common::settle();
        let sized = the_zoom();
        println!("sized: {:?}", boxed(&sized));
        inside("sized", &sized);
        near("sized hf", sized.hf.unwrap(), hf + 0.1, fh);
        near(
            "sized top edge",
            sized.cy.unwrap() - sized.hf.unwrap() / 2.0,
            top,
            fh,
        );
        form_holds("sized", &sized);

        // --- past the picture: dragged off its right and bottom, the box stays inside ---------------------
        let (cx, cy, _) = boxed(&sized);
        real_drag(&preview, at(cx, cy), (panel.0 - 2.0, panel.1 - 2.0), 1);
        common::settle();
        let pushed = the_zoom();
        println!("pushed: {:?}", boxed(&pushed));
        inside("pushed off the corner", &pushed);
        near(
            "pushed to the right edge",
            pushed.cx.unwrap() + pushed.hf.unwrap() / 2.0,
            1.0,
            fw,
        );
        near(
            "pushed to the bottom edge",
            pushed.cy.unwrap() + pushed.hf.unwrap() / 2.0,
            1.0,
            fh,
        );
        form_holds("pushed", &pushed);
        // The bottom edge pulled up past the top of the panel: the height is never more than the picture's.
        let (cx, cy, hf) = boxed(&pushed);
        let top_edge = oy + (cy - hf / 2.0) * fh + 2.0;
        real_drag(&preview, (ox + cx * fw, top_edge), (ox + cx * fw, 1.0), 1);
        common::settle();
        let tall = the_zoom();
        println!("tall: {:?}", boxed(&tall));
        inside("the top edge pulled past the picture", &tall);
        form_holds("tall", &tall);

        // ONE ↶ takes the whole visit back: the drawn zoom and every gesture on it.
        ui::press_undo(&window);
        common::settle();
        assert!(
            zooms().is_empty(),
            "one ↶ took the drawn box and its moves back: {:?}",
            zooms()
        );

        // --- with no form open, each gesture is its own ↶ ----------------------------------------------------
        ui::line_step_button(&window, "redo-button")
            .expect("the Cut page has ↷ Redo")
            .emit_clicked();
        common::settle();
        ui::cut_form_frame::press_close(&window);
        common::settle();
        assert!(ui::zoom_form_open().is_none(), "the form is closed");
        let (_, (ox, oy), (fw, fh)) = geometry(&window, &preview);
        let at = |x: f64, y: f64| (ox + x * fw, oy + y * fh);
        let placed = the_zoom();
        assert_eq!(boxed(&placed), boxed(&tall), "↷ put the visit back");
        // The whole-picture box's bottom line pulled half the picture up: a resize of its own.
        let (cx, cy, hf) = boxed(&placed);
        let bottom = (cy + hf / 2.0) * fh - 2.0;
        real_drag(
            &preview,
            (ox + cx * fw, oy + bottom),
            (ox + cx * fw, oy + bottom - 0.5 * fh),
            1,
        );
        common::settle();
        let halved = the_zoom();
        println!("halved: {:?}", boxed(&halved));
        inside("halved without a form", &halved);
        near("halved hf", halved.hf.unwrap(), 0.5, fh);
        near(
            "halved top edge",
            halved.cy.unwrap() - halved.hf.unwrap() / 2.0,
            0.0,
            fh,
        );
        // Then its interior slid right and down.
        let (cx, cy, _) = boxed(&halved);
        real_drag(&preview, at(cx, cy), at(cx + 0.2, cy + 0.1), 1);
        common::settle();
        let slid = the_zoom();
        println!("slid: {:?}", boxed(&slid));
        inside("slid without a form", &slid);
        near("slid cx", slid.cx.unwrap(), cx + 0.2, fw);
        near("slid cy", slid.cy.unwrap(), cy + 0.1, fh);
        ui::press_undo(&window);
        common::settle();
        assert_eq!(
            boxed(&the_zoom()),
            boxed(&halved),
            "one ↶ took the slide back alone"
        );
        ui::press_undo(&window);
        common::settle();
        assert_eq!(
            boxed(&the_zoom()),
            boxed(&placed),
            "a second ↶ took the resize back"
        );
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the checks ran");
}
