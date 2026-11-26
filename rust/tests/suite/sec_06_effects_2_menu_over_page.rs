// §06-effects §2 S2 (§06 answer 3(b)): the Effect-menu shot is the Cut page with the menu open over it, in the
// window's shape, the panel at its own compact size and placed under the ✚ Effect button.

use std::path::PathBuf;

use adw::prelude::*;
use naivepost::{snapshot_effect_menu, snapshot_face, ui};

use crate::common;
use common::settle;

/// This test binary's own folder — never a fixed path, since the suite runs files in parallel.
fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("np-s06e2menu-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp root created");
    dir
}

/// `gio` refuses a second `run_with_args` in a process, so every window-building check is a step of one run.
static RAN_SHOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The spec's picture gives the panel under a fifth of the width; wider than a third is the rejected sheet.
const MAX_PANEL_SHARE_OF_WIDTH: f64 = 1.0 / 3.0;
const MAX_PANEL_SHARE_OF_HEIGHT: f64 = 2.0 / 3.0;

/// Decode one pixel of a PNG the way a viewer would: through gdk-pixbuf, from the file on disk.
fn pixel_at(path: &std::path::Path, x: i32, y: i32) -> (u32, u32, u32) {
    let pixbuf = gtk4::gdk_pixbuf::Pixbuf::from_file(path)
        .unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    let (bytes, stride) = unsafe {
        let raw = std::slice::from_raw_parts(
            pixbuf.pixels().as_ptr(),
            (pixbuf.height() * pixbuf.rowstride()) as usize,
        );
        (raw.to_vec(), pixbuf.rowstride() as usize)
    };
    let at = y as usize * stride + x as usize * 3;
    (bytes[at] as u32, bytes[at + 1] as u32, bytes[at + 2] as u32)
}

/// Paint the screen's own shot into a file and read the numbers back off the ARTIFACT.
fn paint_the_shot(app: &adw::Application) {
    let root = temp_root("shot");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    let seeded = naivepost::cut::Cut {
        segs: vec![naivepost::cut::Seg {
            s: 10.0,
            e: 30.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let window = common::cut_page(app, &seeded);
    window.set_default_size(
        naivepost::shell::WINDOW_MIN_W,
        naivepost::shell::WINDOW_MIN_H,
    );
    window.present();
    // The material around the menu, staged as the snapshot bench does: a session recording and one extracted
    // frame in the folder `set_snapshot_dir` lists from.
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(&session).expect("the session folder exists");
    ui::set_session_recordings(&[naivepost::timeline::Recording {
        base: "session-tape".to_string(),
        start: 0.0,
        end: 120.0,
    }]);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 5.0 });
    snapshot_face::seed_structured_frame(&session, "session-tape", 5.0);
    ui::cut_picture::set_preview_camera_base("session-tape");
    ui::cut_picture::set_snapshot_dir(&session);
    let _ = ui::cut_picture::refresh(&window);
    // Under X with no compositor nothing paints unless frames are asked for; without this there is no render node.
    common::wait_for_stable_layout(&window);
    settle();
    // Staging pops the dropdown through its own toggle, which gives the painter the app's popover to copy.
    let rows = snapshot_effect_menu::stage(&window);
    let out = root.join("06-effect-menu.png");
    snapshot_face::set_shot_size(window.width().max(1), window.height().max(1));
    // The menu has no render node to paint from until GTK has drawn its holder.
    let staged = snapshot_effect_menu::stage_open_over_window(&window)
        .expect("the menu stages in its holder");
    common::wait_for_stable_layout(&window);
    let mut painted = None;
    common::wait_until(
        "the menu's holder was drawn and the menu painted over the page",
        || match snapshot_effect_menu::paint_staged(&window, &staged, &out) {
            Ok(result) => {
                painted = Some(result);
                // Under load the first ask can come before the panel is laid out: black means ask again.
                let _ = ui::cut_picture::refresh(&window);
                let Some(bounds) =
                    ui::find_source_widget(&window, "preview-picture").and_then(|picture| {
                        picture.compute_bounds(window.upcast_ref::<gtk4::Widget>())
                    })
                else {
                    return false;
                };
                pixel_at(
                    &out,
                    (bounds.x() + bounds.width() / 2.0).round() as i32,
                    (bounds.y() + bounds.height() / 2.0).round() as i32,
                ) != (0, 0, 0)
            }
            Err(_) => false,
        },
    );
    let (entries, panel, at) = painted.expect("the menu paints over the page");
    // (d) The page is painted behind the menu: inside the picture's box the pixels are the staged frame's bands.
    let picture = ui::find_source_widget(&window, "preview-picture")
        .expect("the Cut page drew the preview picture");
    let pbounds = picture
        .compute_bounds(window.upcast_ref::<gtk4::Widget>())
        .expect("the picture has a box");
    let (px, py) = (
        (pbounds.x() + pbounds.width() / 2.0).round() as i32,
        // The middle band: the fitted picture is letterboxed, so the box's centre can be letterbox.
        (pbounds.y() + pbounds.height() / 2.0).round() as i32,
    );
    let centre = pixel_at(&out, px, py);
    // Any of the three staged bands counts; none is the empty plate's near-white.
    let off = |got: u32, want: f64| (got as f64 - want).abs() <= 12.0;
    let bands = [
        snapshot_face::BAND_SKY,
        snapshot_face::BAND_MID,
        snapshot_face::BAND_LOWER,
    ];
    let on_frame = bands.iter().any(|(r, g, b)| {
        off(centre.0, r * 255.0) && off(centre.1, g * 255.0) && off(centre.2, b * 255.0)
    });
    assert!(
        on_frame,
        "the preview picture reads {centre:?}, which is none of the staged frame's bands {bands:?}: the page \
         behind the menu has no frame on it"
    );
    assert_eq!(
        entries + 1,
        rows.len(),
        "the painted panel holds a different set of rows than the popover does"
    );
    let (file_w, file_h) = snapshot_face::png_size(&out);
    eprintln!("MENU shot file {file_w}x{file_h}, panel {panel:?} at {at:?}");
    // (a) The file is the page: the PNG has the window's shape.
    assert_eq!(
        (file_w, file_h),
        (window.width().max(1), window.height().max(1)),
        "the asked file must be the window shot with the menu over it, not the menu box on its own"
    );
    // (b) At its own size: compact, never stretched over the frame.
    assert!(
        panel.0 as f64 <= file_w as f64 * MAX_PANEL_SHARE_OF_WIDTH,
        "the menu panel is {} px of a {file_w} px frame — the spec draws a compact popup, not a sheet",
        panel.0
    );
    assert!(
        panel.1 as f64 <= file_h as f64 * MAX_PANEL_SHARE_OF_HEIGHT,
        "the menu panel is {} px of a {file_h} px frame",
        panel.1
    );
    // (c) Where it opens: below the ✚ Effect button, inside the window.
    let button =
        ui::find_source_widget(&window, "effect-button").expect("the Cut page drew effect-button");
    let bounds = button
        .compute_bounds(window.upcast_ref::<gtk4::Widget>())
        .expect("the button has a box");
    assert!(
        at.1 >= bounds.y() as i32,
        "the menu hangs at y={} but its button's top edge is at {}",
        at.1,
        bounds.y() as i32
    );
    assert!(
        at.0 >= 0 && at.0 + panel.0 <= file_w,
        "the menu's x={}..{} leaves the {file_w} px frame",
        at.0,
        at.0 + panel.0
    );
    assert!(
        at.1 + panel.1 <= file_h,
        "the menu's y={}..{} leaves the {file_h} px frame",
        at.1,
        at.1 + panel.1
    );
    RAN_SHOT.store(true, std::sync::atomic::Ordering::SeqCst);
    window.close();
    settle();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_menu_shot_is_the_page_with_the_menu_over_it() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(paint_the_shot);
        app.run_with_args::<&str>(&[]);
    });
    assert!(
        RAN_SHOT.load(std::sync::atomic::Ordering::SeqCst),
        "the menu-over-page shot check never ran"
    );
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_panel_is_placed_under_its_button() {
    // GTK points a menu's left edge at the button's centre, its top one gap below, both clamped inside the window.
    let (x, y) = (600.0_f32, 400.0_f32);
    let (bw, bh) = (120.0_f32, 34.0_f32);
    let (pw, ph) = (180_i32, 160_i32);
    let placed_x = snapshot_effect_menu::panel_x(x, bw, pw, 1280);
    let placed_y = snapshot_effect_menu::panel_y(y, bh, ph, 900);
    assert!(
        (placed_x - (x + bw / 2.0)).abs() < 1.0,
        "the menu's left edge should point at the button's centre: {placed_x} vs {}",
        x + bw / 2.0
    );
    assert!(
        placed_y > y + bh,
        "the menu hangs BELOW its button: y={placed_y}, button bottom {}",
        y + bh
    );
    assert!(
        snapshot_effect_menu::panel_x(1270.0, 40.0, pw, 1280) + pw as f32 <= 1280.0,
        "a menu by the right edge must stay inside the window"
    );
    assert!(
        snapshot_effect_menu::panel_y(895.0, 34.0, ph, 900) + ph as f32 <= 900.0,
        "a menu by the bottom edge must stay inside the window"
    );
}
