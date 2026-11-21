//! F2.12 S5 + F2.8 (2026-11-19) through the real pointer (`common::real_input`: xdotool on the test's X display, GTK's
//! own event route): the user's four asks on the band.
//!
//! THE DATA LOSS (the user's cut, 2026-11-19: 13:31.34–13:42.2 and 13:42.2–14:44.57 of camera 1 became 13:31.34–13:34.66,
//! the screenshot 13:39.05–13:48.97 and 14:30.33–14:44.57 — 45 s of footage gone): an insert laid OVER the footage is
//! written as segments, and the band's trim took their outer edges as a CLIP's (`Seg::is_insert` is false for one with
//! `s < e`). A drag of an edge inward moved the segment's own end and left the seconds it uncovered as a hole in the
//! cut; outward it stopped at the neighbouring footage. Reproduced below on a video laid over two scenes: with the old
//! trim the right edge dragged 3 s in drops 3 s from the cut. Now the edge RESIZES the insert — the footage it
//! uncovers is the camera's again, the footage it covers gives way, across scene boundaries and gaps — and the cut
//! keeps exactly its seconds.
//!
//! Also: the opaque still (the user's 1920 x 1080 screenshot, made here by ffmpeg as an opaque RGBA png) fills the
//! frame as an ▨ Image bar on the effects lane, cuts no scene, spans the scene boundary, and its bar's end drags.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::Cut;
use naivepost::ui;
use naivepost::ui::cut_band_marks::{self as marks, Mark};

use crate::common;
use crate::common::real_input::{real_drag, real_hover};

static RAN: AtomicBool = AtomicBool::new(false);

const TAKE: &str = "2026-11-19 20-10-00";

/// A 60 s take, and a cut of two scenes split at 20 s, a gap 30–35 s, and a third scene.
fn project(root: &Path) -> PathBuf {
    let dir = root.join("edges.naivepost");
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=size=160x90:rate=25:duration=60")
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=60",
            "-shortest",
        ])
        .arg(dir.join("sources").join(format!("{TAKE}.mkv")))
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the take was written");
    std::fs::write(
        dir.join("naivepost.json"),
        format!(
            r#"{{"sources": [{{"path": "project:sources/{TAKE}.mkv", "footage": true, "narrator": 1, "sepvoice": false, "tracks": []}}]}}"#
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    std::fs::write(
        dir.join("cut/cut.json"),
        r#"{"segs": [{"s": 2.0, "e": 20.0}, {"s": 20.0, "e": 30.0, "split": true}, {"s": 35.0, "e": 50.0}]}"#,
    )
    .unwrap();
    std::fs::write(dir.join("cut/line.json"), r#"{"t": 3.0}"#).unwrap();
    dir
}

/// A 3 s video card with a picture of its own.
fn sting(dir: &Path) -> PathBuf {
    let path = dir.join("assets").join("sting.mp4");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=size=160x90:rate=25:duration=3")
        .args(["-pix_fmt", "yuv420p"])
        .arg(&path)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the card was written");
    path
}

/// The user's screenshot as its kind: 1920 x 1080, RGBA, every pixel opaque.
fn screenshot(dir: &Path) -> PathBuf {
    let path = dir
        .join("assets")
        .join("Screenshot From 2026-11-19 20-41-21.png");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=size=1920x1080:rate=1:duration=1,format=rgba")
        .args(["-frames:v", "1"])
        .arg(&path)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the screenshot was written");
    path
}

fn cut_now() -> Cut {
    ui::window_preview::newest_review_cut()
}

/// The seconds the cut keeps — footage and inserts laid over alike: what no resize may change.
fn kept(cut: &Cut) -> f64 {
    cut.segs.iter().map(|seg| seg.e - seg.s).sum()
}

fn footage(cut: &Cut) -> Vec<(f64, f64)> {
    cut.segs
        .iter()
        .filter(|seg| seg.ins.is_empty())
        .map(|seg| (round(seg.s), round(seg.e)))
        .collect()
}

/// The insert's span as the band reads it: from its first piece's start to its last one's end.
fn span(cut: &Cut) -> (f64, f64) {
    let spans = naivepost::cut_over_span::spans(&cut.segs);
    assert_eq!(spans.len(), 1, "one insert laid over: {:?}", cut.segs);
    (round(spans[0].from), round(spans[0].to))
}

/// To a tenth: a pointer lands on a pixel, a pixel is a fraction of a second.
fn round(t: f64) -> f64 {
    (t * 10.0).round() / 10.0
}

/// The band's x for second `t`, where a press reads it back.
fn x_of(t: f64) -> f64 {
    let scene = ui::cut_view::band_scene_for();
    ui::cut_tracks::band_x(&scene, t) - ui::cut_view::origin()
}

fn status(window: &adw::ApplicationWindow) -> String {
    ui::state(window).status
}

#[test]
fn f2_12_an_over_insert_resizes_by_its_edges_and_no_footage_is_lost() {
    common::pin_private_cwd();
    let root = common::temp_dir("over-edges-real-input");
    let dir = project(&root);
    common::one_app_round(move |app| {
        let card = sting(&dir);
        let shot = screenshot(&dir);
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Cut", &dir);
        window.set_default_size(1240, 900);
        window.present();
        common::settle();
        common::settle_workers();
        let band = common::widget_in(&window, "track-band").expect("the tracks band");
        for _ in 0..3 {
            ui::line_step_button(&window, "zoom-in-button")
                .expect("zoom +")
                .emit_clicked();
            common::settle_workers();
        }
        ui::cut_view::set_origin(0.0, f64::MAX, 1.0);
        ui::cut_view::repaint_page(&window);
        common::settle();
        let opened = cut_now();
        let total = kept(&opened);
        assert_eq!(total, 43.0, "the cut as written: {:?}", opened.segs);

        // A video card laid OVER 5–25 s through Insert's own door: two pieces, one per scene it covers.
        ui::draw_selection(
            &window,
            naivepost::cut_select::Surface::PictureRow(0),
            None,
            5.0,
            25.0,
        );
        let said = ui::insert_chosen_with_length(&window, &card, 5.0, Some(3.0));
        ui::cut_form_frame::press_close(&window);
        ui::clear_selection(&window);
        ui::cut_view::repaint_page(&window);
        common::settle();
        let placed = cut_now();
        assert_eq!(span(&placed), (5.0, 25.0), "{said}");
        assert_eq!(kept(&placed), total, "laid over, the cut keeps its seconds");
        assert_eq!(
            footage(&placed),
            vec![(2.0, 5.0), (25.0, 30.0), (35.0, 50.0)]
        );

        let bands = ui::cut_tracks::bands_for(naivepost::fx_lane::row_count(&cut_now().fx));
        let picture_y = bands.first_picture + bands.row_height / 2.0;

        // Its outer edges are grips: the pointer says so.
        let cursor =
            |band: &gtk4::Widget| band.cursor().and_then(|c| c.name()).map(|n| n.to_string());
        real_hover(&band, x_of(25.0), picture_y);
        assert_eq!(
            cursor(&band).as_deref(),
            Some("col-resize"),
            "on its right edge"
        );
        real_hover(&band, x_of(5.0), picture_y);
        assert_eq!(
            cursor(&band).as_deref(),
            Some("col-resize"),
            "on its left edge"
        );

        // THE DATA LOSS: the right edge dragged 3 s in. The old trim moved the piece's end and dropped 22–25 s from the
        // cut; now the insert ends at 22 s and camera footage 22–30 s is back.
        real_drag(&band, (x_of(25.0), picture_y), (x_of(22.0), picture_y), 1);
        let shrunk = cut_now();
        assert_eq!(
            kept(&shrunk),
            total,
            "no footage lost: the cut kept {} s and now keeps {} s — {:?}",
            total,
            kept(&shrunk),
            shrunk.segs
        );
        assert_eq!(
            span(&shrunk),
            (5.0, 22.0),
            "the insert ends where the hand let go"
        );
        assert_eq!(
            footage(&shrunk),
            vec![(2.0, 5.0), (22.0, 30.0), (35.0, 50.0)]
        );
        assert!(
            status(&window).starts_with("Insert sting.mp4 resized to 00:05\u{2013}00:22"),
            "{}",
            status(&window)
        );
        // The left edge in too, as the user's was: 5–8 s is the camera's again.
        real_drag(&band, (x_of(5.0), picture_y), (x_of(8.0), picture_y), 1);
        let both = cut_now();
        assert_eq!(kept(&both), total, "no footage lost: {:?}", both.segs);
        assert_eq!(span(&both), (8.0, 22.0));
        assert_eq!(footage(&both), vec![(2.0, 8.0), (22.0, 30.0), (35.0, 50.0)]);

        // Out across the scene boundary... and the gap: it covers 22–30 s and 35–40 s now, the gap stays dropped.
        real_drag(&band, (x_of(22.0), picture_y), (x_of(40.0), picture_y), 1);
        let wide = cut_now();
        assert_eq!(
            kept(&wide),
            total,
            "nothing kept was lost or gained: {:?}",
            wide.segs
        );
        assert_eq!(
            span(&wide),
            (8.0, 40.0),
            "it goes over sections and the gap"
        );
        assert_eq!(footage(&wide), vec![(2.0, 8.0), (40.0, 50.0)]);
        // Its plate names it whole.
        ui::cut_view::repaint_page(&window);
        common::settle();
        let plate = marks::placed_on()
            .into_iter()
            .find(|placed| matches!(placed.mark, Mark::Insert(_)))
            .expect("its plate is on the band");
        assert_eq!(
            marks::tooltip_of(&ui::cut_view::band_scene_for(), &plate.mark).as_deref(),
            Some("Insert sting.mp4 00:08\u{2013}00:40 \u{2014} click to edit \u{00b7} right-click to remove")
        );
        // One ↶ takes the whole drag back.
        common::click(&window, "undo-button");
        assert_eq!(cut_now(), both, "one ↶ per drag");

        // Its end lands on a scene border within 8 px, as an effect's end does (first rewrite: it never snapped).
        real_drag(
            &band,
            (x_of(22.0), picture_y),
            (x_of(30.0) - 5.0, picture_y),
            1,
        );
        assert_eq!(
            span(&cut_now()),
            (8.0, 30.0),
            "the end snapped onto the scene's end at 30 s"
        );
        common::click(&window, "undo-button");
        assert_eq!(cut_now(), both);

        // --- the user's opaque screenshot: a full-frame ▨ Image over a scene boundary and a gap, no scene cut ----------
        let before = cut_now();
        ui::note_place(true);
        ui::draw_selection(
            &window,
            naivepost::cut_select::Surface::PictureRow(0),
            None,
            24.0,
            38.0,
        );
        let laid = ui::insert_chosen_with_length(&window, &shot, 24.0, None);
        ui::cut_form_frame::press_close(&window);
        ui::clear_selection(&window);
        let now = cut_now();
        assert_eq!(now.segs, before.segs, "no scene written, none cut: {laid}");
        let image = now
            .fx
            .iter()
            .find(|fx| fx.kind == "svg")
            .expect("an image effect")
            .clone();
        assert!(
            image.fill && image.wf == Some(1.0) && image.hf == Some(1.0),
            "{image:?}"
        );
        assert_eq!(
            (image.t, image.dur),
            (24.0, 14.0),
            "over the scene 22–30 s, the gap and the scene from 35 s"
        );
        // Its bar on the band's effects lane, named as every bar is (the kind, the lane's caption of the file, its
        // seconds); a real right-click on it takes it out, one ↶ brings it back.
        ui::cut_view::repaint_page(&window);
        common::settle();
        let index = now.fx.iter().position(|fx| fx.kind == "svg").unwrap();
        let bar = marks::placed_on()
            .into_iter()
            .find(|placed| placed.mark == Mark::Bar(index))
            .expect("its bar on the effects lane");
        let tip = marks::tooltip_of(&ui::cut_view::band_scene_for(), &bar.mark).unwrap_or_default();
        assert!(
            tip.starts_with("Image Screenshot From 2026-")
                && tip.ends_with(
                    "00:24\u{2013}00:38 \u{2014} click to edit \u{00b7} right-click to remove"
                ),
            "{tip}"
        );
        crate::common::real_input::real_click(&band, bar.x, bar.y, 3);
        assert!(
            cut_now().fx.iter().all(|fx| fx.kind != "svg"),
            "a right-click on its bar took it out"
        );
        assert_eq!(cut_now().segs, before.segs);
        common::click(&window, "undo-button");
        assert_eq!(cut_now(), now, "one ↶ brings it back");
        RAN.store(true, Ordering::SeqCst);
        window.close();
    });
    assert!(RAN.load(Ordering::SeqCst), "the checks never ran");
}
