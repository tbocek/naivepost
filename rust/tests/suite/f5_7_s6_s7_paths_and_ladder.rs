//! F5.7 S6/S7, what lands on disk: ⤓ export's ladder stops at the first rung of 92/85/75/60/40 that fits 2 MiB (when
//! none fits the last attempt is still written), named `<project>-thumbnail.jpg`; ⤓ Save video copies to the path the
//! save door answered, or `<project>.<container>`. Real ffmpeg; one `adw::Application::run` for the binary.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::common;
use adw::prelude::*;
use common::{
    fixture_dir, hold_last_window, pin_private_cwd, release_last_window,
    session_tree_of as session, settle,
};
use naivepost::cut::Cut;
use naivepost::project::Container;
use naivepost::shell::Page;
use naivepost::{produce_runs as runs, ui};

static NAME_FAIL: Mutex<Option<String>> = Mutex::new(None);
static LADDER_FAIL: Mutex<Option<String>> = Mutex::new(None);
static OVER_FAIL: Mutex<Option<String>> = Mutex::new(None);
static EXPORT_BUTTON_FAIL: Mutex<Option<String>> = Mutex::new(None);
static SAVE_DOOR_FAIL: Mutex<Option<String>> = Mutex::new(None);
static SAVE_DEFAULT_FAIL: Mutex<Option<String>> = Mutex::new(None);

thread_local! {
    static CURRENT_APP: std::cell::RefCell<Option<adw::Application>> =
        const { std::cell::RefCell::new(None) };
}

fn app_in_round() -> adw::Application {
    CURRENT_APP
        .with(|held| held.borrow().clone())
        .expect("run_round published the application")
}

/// An assert unwinding inside GTK's `extern "C"` trampoline aborts the process, so failures are parked for the test.
fn record(slot: &Mutex<Option<String>>, label: &str, body: impl FnOnce() + std::panic::UnwindSafe) {
    let failure = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
        Ok(()) => None,
        Err(payload) => Some(
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "<non-string panic>".to_string()),
        ),
    };
    let text = failure.map(|why| format!("{label}: {why}"));
    if let Some(previous) = slot.lock().expect("failure slot").take() {
        eprintln!("earlier failure in this slot: {previous}");
    }
    *slot.lock().expect("failure slot") = text;
}

/// cwd in its own folder, so each check's `session.naivepost` is its own.
fn in_root(name: &str) -> PathBuf {
    let base = std::env::current_dir().expect("cwd pinned before the run");
    let root = base.join(name);
    std::fs::create_dir_all(&root).expect("check root");
    std::env::set_current_dir(&root).expect("cwd to the check root");
    root
}

fn produce_window(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, Page::Produce.label());
    hold_last_window(window.clone());
    window.present();
    settle();
    window
}

/// A cut so no press refuses for want of one, and the row at its §A defaults.
fn seed_live_cut() {
    let first = naivepost::cut::Seg {
        s: 0.0,
        e: 9.5,
        ..Default::default()
    };
    let second = naivepost::cut::Seg {
        s: 10.0,
        e: 30.0,
        ..Default::default()
    };
    ui::seed_review_cut(&Cut {
        segs: vec![first, second],
        aspect: "16:9".to_string(),
        ..Default::default()
    });
    let row = naivepost::produce_screen::defaults();
    let mut page = ui::produce_page::read_state();
    page.container = row[0].1.to_string();
    page.codec = row[1].1.to_string();
    page.preset = row[2].1.to_string();
    ui::produce_page::set_state(page);
}

/// The real dialog is raised (counted by its opener), answered through its response's door, and the walk lands.
fn press_answering(
    window: &adw::ApplicationWindow,
    name: &str,
    which: &str,
    answer: impl FnOnce(&adw::ApplicationWindow),
) -> String {
    let asked = ui::produce_choosers::asks_for_test(which);
    let button = ui::line_step_button(window, name)
        .unwrap_or_else(|| panic!("the page drew no widget named {name}"));
    button.emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(
        ui::produce_choosers::asks_for_test(which),
        asked + 1,
        "{name} raised its {which} dialog"
    );
    answer(window);
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the answer's worker answered"
    );
    settle();
    ui::find_status(window.upcast_ref())
        .expect("the window has a status line")
        .text()
        .to_string()
}

/// High-frequency content: a flat block compresses to a few hundred bytes at every quality.
fn noisy_png(path: &Path, wide: u32, high: u32) {
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, wide as i32, high as i32)
        .expect("surface");
    {
        let context = cairo::Context::new(&surface).expect("context");
        let mut seed: u32 = 0x2545_F491;
        for y in (0..high as i32).step_by(2) {
            for x in (0..wide as i32).step_by(2) {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let shade = ((seed >> 16) & 0xff) as f64 / 255.0;
                context.set_source_rgb(shade, 1.0 - shade, (shade * 0.5) % 1.0);
                context.rectangle(f64::from(x), f64::from(y), 2.0, 2.0);
                let _ = context.fill();
            }
        }
    }
    let mut file = std::fs::File::create(path).expect("the picture is writable");
    surface.write_to_png(&mut file).expect("cairo writes a PNG");
}

/// Every ffmpeg call appends a line to `log` and runs the real ffmpeg, so the rungs can be counted.
fn count_ffmpeg_calls(root: &Path, log: &Path) {
    let stub = root.join("counting-ffmpeg.sh");
    std::fs::write(
        &stub,
        format!(
            "#!/bin/sh\necho \"$1 $2 $3\" >> {}\nexec ffmpeg \"$@\"\n",
            log.display()
        ),
    )
    .expect("the stub is written");
    std::fs::set_permissions(&stub, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("the stub runs");
    std::env::set_var("NAIVEPOST_FFMPEG", &stub);
}

fn rung_count(log: &Path) -> usize {
    std::fs::read_to_string(log)
        .map(|text| text.lines().count())
        .unwrap_or(0)
}

// S6: the ladder, on disk.

/// `force_suffix` replaces whatever extension a dialog was typed with, and the export's default name is the project's.
fn check_names() {
    assert_eq!(runs::force_suffix("pic.png", ".jpg"), "pic.jpg");
    assert_eq!(
        runs::force_suffix("pic", ".jpg"),
        "pic.jpg",
        "no extension to replace"
    );
    assert_eq!(
        runs::force_suffix("final.v2.png", ".jpg"),
        "final.v2.jpg",
        "only the last dot is an extension"
    );
    assert_eq!(runs::export_default("demo"), "demo-thumbnail.jpg");
}

/// The first fitting rung ends the ladder: one encode, and the file weighs exactly what the ladder returned.
fn check_ladder_stops(root: &Path) {
    let tree = session(root);
    std::fs::create_dir_all(tree.publish_dir()).expect("publish folder");
    noisy_png(&tree.thumbnail_png(), 640, 360);
    let log = root.join("rung-calls.log");
    std::fs::remove_file(&log).ok();
    count_ffmpeg_calls(root, &log);

    let out = root.join("one-rung.jpg");
    let sizes = naivepost::produce_upload_media::jpeg_ladder(
        &tree.thumbnail_png(),
        &out,
        &runs::JPEG_QUALITIES,
        |_| (),
    );
    let written = std::fs::metadata(&out).expect("a JPEG was written").len();
    assert_eq!(
        sizes.last(),
        Some(&written),
        "the LAST weight the ladder returned is the file that stands: {sizes:?} vs {written}"
    );
    assert_eq!(
        sizes.len(),
        rung_count(&log),
        "one encode per rung the ladder returned — it stops at the first that fits"
    );
    assert!(
        written <= runs::JPEG_MAX_BYTES,
        "the rung it stopped on fits 2 MiB: {written} bytes"
    );
    assert_eq!(
        runs::jpeg_rung(&sizes),
        Some(sizes.len() - 1),
        "and that rung is the one chosen"
    );
    std::env::remove_var("NAIVEPOST_FFMPEG");
}

/// Nothing fits (a stub writes 3 MiB at every quality): every rung is tried, the last attempt still written, never
/// rescaled, and `jpeg_target`'s reason logged.
fn check_last_attempt_written(root: &Path) {
    let tree = session(root);
    std::fs::create_dir_all(tree.publish_dir()).expect("publish folder");
    noisy_png(&tree.thumbnail_png(), 640, 360);
    let fat = root.join("fat.jpg");
    std::fs::write(&fat, vec![7u8; 3 * 1024 * 1024]).expect("a fat JPEG to hand back");
    let stub = root.join("fat-ffmpeg.sh");
    std::fs::write(
        &stub,
        format!(
            "#!/bin/sh\nlast=\"\"\nfor a in \"$@\"; do last=\"$a\"; done\ncp {} \"$last\"\n",
            fat.display()
        ),
    )
    .expect("the stub is written");
    std::fs::set_permissions(&stub, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("the stub runs");
    std::env::set_var("NAIVEPOST_FFMPEG", &stub);

    let log = root.join("over-calls.log");
    std::fs::remove_file(&log).ok();
    let out = root.join("over.jpg");
    let sizes = naivepost::produce_upload_media::jpeg_ladder(
        &tree.thumbnail_png(),
        &out,
        &runs::JPEG_QUALITIES,
        |_| (),
    );
    assert_eq!(
        sizes.len(),
        runs::JPEG_QUALITIES.len(),
        "nothing fits, so every rung is tried: {sizes:?}"
    );
    let written = std::fs::metadata(&out)
        .expect("the last attempt is still written")
        .len();
    assert!(
        written > runs::JPEG_MAX_BYTES,
        "and it is the over-cap file: {written}"
    );
    assert_eq!(
        runs::jpeg_rung(&sizes),
        Some(sizes.len() - 1),
        "the last attempt is the chosen rung"
    );
    let reason = runs::jpeg_target(written).expect_err("over the cap, so the bound has a reason");
    assert!(
        reason.contains("2 MiB after 92/85/75"),
        "the reason names the rungs the parameter row lists: {reason}"
    );
    std::env::remove_var("NAIVEPOST_FFMPEG");
}

/// `export_path(None)` is `<project>-thumbnail.jpg` in the produce folder, not the `<video>` tag's `produce/final.jpg`.
fn check_export_button(_root: &Path) {
    let offered = ui::produce_press_wiring::offered_export_name();
    assert!(
        offered.ends_with("session-thumbnail.jpg"),
        "named after the project the session folder is: {offered}"
    );
    assert!(offered.contains("/produce/"), "beside the video: {offered}");
    assert!(
        ui::produce_press_wiring::export_path(Some("/tmp/pic.png")).ends_with("pic.jpg"),
        "a typed name keeps its path and takes the forced extension"
    );
    // The refusal still comes first: with no picture on disk the button names both ways out.
    let window = produce_window(&app_in_round());
    seed_live_cut();
    let said = press_answering(&window, "thumbnail-export", "export", |w| {
        ui::produce_choosers::answer_export(w, &ui::produce_press_wiring::offered_export_name());
    });
    assert_eq!(
        said,
        runs::EXPORT_NO_PICTURE,
        "no picture, its own sentence: {said:?}"
    );
    window.close();
    settle();
}

// S7: the copy goes where the door says.

/// The copy lands outside the project, at the path the save dialog answered (`produce_choosers::answer_save_video`).
fn check_save_uses_the_door(root: &Path) {
    let tree = session(root);
    let video = tree.final_video("mp4");
    std::fs::create_dir_all(video.parent().unwrap()).expect("produce folder");
    std::fs::write(&video, vec![3u8; 9000]).expect("a rendered video to copy");
    let chosen = root.join("elsewhere/my-cut.mp4");
    std::fs::create_dir_all(chosen.parent().unwrap()).expect("the chosen folder");
    let window = produce_window(&app_in_round());
    seed_live_cut();
    let picked = chosen.to_string_lossy().to_string();
    let said = press_answering(&window, "transcode-save", "save-video", |w| {
        ui::produce_choosers::answer_save_video(w, &picked);
    });
    assert!(said.starts_with("saved "), "the confirm line: {said:?}");
    assert!(
        said.contains(chosen.to_string_lossy().as_ref()),
        "the copy went to the chosen path, not to the project's own: {said:?}"
    );
    let copy = std::fs::metadata(&chosen).expect("the copy exists where it was told");
    assert_eq!(copy.len(), 9000, "and it is the render's bytes");
    assert!(
        video.is_file(),
        "the render's own output stays where ▶ wrote it"
    );
    window.close();
    settle();
}

/// The dialog accepted as it opens: the copy goes under `<project>.<container>` for the Container row.
fn check_save_default_name(root: &Path) {
    let tree = session(root);
    let video = tree.final_video("mp4");
    std::fs::create_dir_all(video.parent().unwrap()).expect("produce folder");
    std::fs::write(&video, vec![5u8; 4096]).expect("a rendered video to copy");
    let window = produce_window(&app_in_round());
    seed_live_cut();
    ui::produce_press_wiring::answer_path(None);

    assert_eq!(
        ui::produce_press_wiring::offered_save_name(),
        runs::save_default("session", Container::Mp4),
        "the offer is the project name and the row's container"
    );
    let offer = tree
        .produce_dir()
        .join(ui::produce_press_wiring::offered_save_name())
        .display()
        .to_string();
    let said = press_answering(&window, "transcode-save", "save-video", |w| {
        ui::produce_choosers::answer_save_video(w, &offer);
    });
    assert!(said.starts_with("saved "), "{said:?}");
    assert!(
        said.contains("session.mp4"),
        "named after the project: {said:?}"
    );
    let landed = tree.produce_dir().join("session.mp4");
    assert!(
        landed.is_file(),
        "under the offer, in the produce folder: {said:?}"
    );
    window.close();
    settle();
}

fn run_round(app: &adw::Application) {
    CURRENT_APP.with(|held| *held.borrow_mut() = Some(app.clone()));
    record(&NAME_FAIL, "f5_7_s6 names", check_names);
    record(
        &LADDER_FAIL,
        "f5_7_s6 ladder stops at the first fitting rung",
        std::panic::AssertUnwindSafe(|| check_ladder_stops(&in_root("ladder-stop"))),
    );
    record(
        &OVER_FAIL,
        "f5_7_s6 last attempt written",
        std::panic::AssertUnwindSafe(|| check_last_attempt_written(&in_root("ladder-over"))),
    );
    record(
        &EXPORT_BUTTON_FAIL,
        "f5_7_s6 export through the button",
        std::panic::AssertUnwindSafe(|| check_export_button(&in_root("export-button"))),
    );
    record(
        &SAVE_DOOR_FAIL,
        "f5_7_s7 save uses the door",
        std::panic::AssertUnwindSafe(|| check_save_uses_the_door(&in_root("save-door"))),
    );
    record(
        &SAVE_DEFAULT_FAIL,
        "f5_7_s7 save default name",
        std::panic::AssertUnwindSafe(|| check_save_default_name(&in_root("save-default"))),
    );
}

fn report(slot: &Mutex<Option<String>>) {
    if let Some(why) = slot.lock().expect("failure slot").take() {
        panic!("{why}");
    }
}

#[test]
fn f5_7_s6_s7_paths_and_ladder_on_disk() {
    pin_private_cwd();
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(run_round);
        app.run_with_args::<&str>(&[]);
    });
    for slot in [
        &NAME_FAIL,
        &LADDER_FAIL,
        &OVER_FAIL,
        &EXPORT_BUTTON_FAIL,
        &SAVE_DOOR_FAIL,
        &SAVE_DEFAULT_FAIL,
    ] {
        report(slot);
    }
}
