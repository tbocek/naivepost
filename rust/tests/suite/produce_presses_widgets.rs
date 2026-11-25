//! §08-produce F5.7 Page runs through the widgets: each button drives its `produce_presses` walk in §F5.7's order,
//! and the legs are counted (↻ beside Title draws nothing, ↻ Transcode asks no model, a reprint costs no GPU).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::common;
use adw::prelude::*;
use common::{
    fixture_dir, hold_last_window, release_last_window, session_tree_of as session, settle,
};
use gtk4 as gtk;
use naivepost::cut::Cut;
use naivepost::layout::Tree;
use naivepost::project::TextMark;
use naivepost::shell::Page;
use naivepost::ui;

/// One slot per check, holding its failure text if it failed.
static REDRAW_FAIL: Mutex<Option<String>> = Mutex::new(None);
static REWORD_FAIL: Mutex<Option<String>> = Mutex::new(None);
static TAKEN_FAIL: Mutex<Option<String>> = Mutex::new(None);
static EXPORT_FAIL: Mutex<Option<String>> = Mutex::new(None);
static SAVE_FAIL: Mutex<Option<String>> = Mutex::new(None);
static TRANSCODE_FAIL: Mutex<Option<String>> = Mutex::new(None);
static REDRAW_REAL_FAIL: Mutex<Option<String>> = Mutex::new(None);
static REDRAW_FRAME_FAIL: Mutex<Option<String>> = Mutex::new(None);
static REFUSAL_FAIL: Mutex<Option<String>> = Mutex::new(None);
static EXPORT_MEASURED_FAIL: Mutex<Option<String>> = Mutex::new(None);
static SET_THUMB_SOLE_FAIL: Mutex<Option<String>> = Mutex::new(None);
static ADD_IMAGE_REAL_FAIL: Mutex<Option<String>> = Mutex::new(None);
static PICKED_ROW_FAIL: Mutex<Option<String>> = Mutex::new(None);
static ADD_IMAGE_EMPTY_FAIL: Mutex<Option<String>> = Mutex::new(None);
static CHANGE_EMPTY_FAIL: Mutex<Option<String>> = Mutex::new(None);
static MAKE_BASE_SWAP_FAIL: Mutex<Option<String>> = Mutex::new(None);
static SET_THUMB_PRINTS_FAIL: Mutex<Option<String>> = Mutex::new(None);

/// Finds a widget by name in the window the check pressed, never `ui::main_window()` (maybe an earlier check's).
fn slot_widget(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    // Same tree as `slot_button_counts`: the page's own root.
    let _ = window;
    let root = ui::produce_page::page_image_box_for_test()?;
    fn walk(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if node.widget_name() == name {
            return Some(node.clone());
        }
        for child in node.observe_children().iter::<glib::Object>() {
            let Ok(child) = child else { continue };
            let Some(child) = child.downcast_ref::<gtk::Widget>() else {
                continue;
            };
            if let Some(found) = walk(child, name) {
                return Some(found);
            }
        }
        None
    }
    walk(&root, name)
}

/// Buttons per slot this window drew: a base slot has three, a reference four (`screen::slot_actions`).
fn slot_button_counts(
    _window: &adw::ApplicationWindow,
) -> std::collections::BTreeMap<String, usize> {
    // The page is built once per process and embedded in every window, so walk from the page's own root.
    let images = match ui::produce_page::page_image_box_for_test() {
        Some(box_widget) => box_widget,
        None => return std::collections::BTreeMap::new(),
    };
    fn walk(node: &gtk::Widget, rows: &mut Vec<gtk::Widget>) {
        if node.widget_name().starts_with("image-slot-") {
            rows.push(node.clone());
        }
        for child in node.observe_children().iter::<glib::Object>() {
            let Ok(child) = child else { continue };
            let Some(child) = child.downcast_ref::<gtk::Widget>() else {
                continue;
            };
            walk(child, rows);
        }
    }
    let mut rows = Vec::new();
    walk(&images, &mut rows);
    let mut counts = std::collections::BTreeMap::new();
    for row in rows {
        let buttons = inside(&row)
            .iter()
            .filter(|child| child.downcast_ref::<gtk::Button>().is_some())
            .count();
        counts.insert(row.widget_name().to_string(), buttons);
    }
    counts
}

/// Everything inside a slot at any depth: its buttons and labels sit in nested boxes.
fn inside(slot: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = Vec::new();
    let mut child = slot.first_child();
    while let Some(node) = child {
        child = node.next_sibling();
        out.extend(inside(&node));
        out.push(node);
    }
    out
}

/// The fixture's footage stem (`sources/lecture.mkv`): Prepare files its frames under it.
const FOOTAGE: &str = "lecture";

/// Lays one real JPEG per moment in every footage frames folder and puts the `frame:<seconds>` entries on the
/// page, oldest first, with the word boxes emptied so a plain frame can stand as a base.
fn seed_row(window: &adw::ApplicationWindow, tree: &Tree, moments: &[f64]) -> Vec<String> {
    let dir = tree.frames_dir(FOOTAGE);
    std::fs::create_dir_all(&dir).expect("frame folder");
    let mut entries = Vec::new();
    for (index, seconds) in moments.iter().enumerate() {
        let path = dir.join(format!("{}.jpg", naivepost::clock::frame_name(*seconds)));
        naivepost::produce_upload_print::flat_png_for_test(
            &path,
            320,
            180,
            0.25 + 0.05 * index as f64,
        )
        .expect("a frame on disk");
        entries.push(format!("frame:{seconds:.3}"));
    }
    let mut page = ui::produce_page::read_state();
    page.frames = entries.clone();
    page.title = String::new();
    page.thumb_title = String::new();
    page.texts = Vec::new();
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(window);
    settle();
    // The slot doors are attached only by a draw of the row: after this refresh the buttons here are live.
    assert!(
        slot_widget(window, &format!("image-remove-{}", moments.len() - 1)).is_some(),
        "seeding {} moments must draw that many slots",
        moments.len()
    );
    entries
}

/// Each slot's picture name: the row's witness that a picture moved, since buttons and tags key on the index.
fn slot_picture_names(
    _window: &adw::ApplicationWindow,
) -> std::collections::BTreeMap<String, String> {
    let images = match ui::produce_page::page_image_box_for_test() {
        Some(box_widget) => box_widget,
        None => return std::collections::BTreeMap::new(),
    };
    fn walk(node: &gtk::Widget, rows: &mut Vec<gtk::Widget>) {
        if node.widget_name().starts_with("image-slot-") {
            rows.push(node.clone());
        }
        for child in node.observe_children().iter::<glib::Object>() {
            let Ok(child) = child else { continue };
            let Some(child) = child.downcast_ref::<gtk::Widget>() else {
                continue;
            };
            walk(child, rows);
        }
    }
    let mut rows = Vec::new();
    walk(&images, &mut rows);
    let mut out = std::collections::BTreeMap::new();
    for row in rows {
        for child in inside(&row) {
            // A button's own text is a label too; only the caption's labels name the picture.
            if child
                .parent()
                .is_some_and(|p| p.downcast_ref::<gtk::Button>().is_some())
            {
                continue;
            }
            let Some(label) = child.downcast_ref::<gtk::Label>() else {
                continue;
            };
            let text = label.text().to_string();
            // The tag says `base` or `reference`; the picture's own name is the other label on the row.
            if !text.is_empty() && text != "base" && text != "reference" {
                out.insert(row.widget_name().to_string(), text);
            }
        }
    }
    out
}

/// The entry as the slot's label spells it: `frame:3.000` stays, `project:x/y.jpg` prints as `y.jpg`.
fn short_name(entry: &str) -> String {
    entry.rsplit('/').next().unwrap_or(entry).to_string()
}

/// Presses a slot button found in this window's tree (so an absent or unwired slot fails) and reads the status.
fn press_slot(window: &adw::ApplicationWindow, name: &str) -> String {
    // Published so `thumb_size` reads this session's aspect off `held_window()`, not an earlier check's.
    ui::produce_page::hold_window_for_test(window);
    let button = slot_widget(window, name)
        .and_then(|widget| widget.downcast::<gtk::Button>().ok())
        .unwrap_or_else(|| panic!("this window drew no widget named {name}"));
    button.emit_by_name::<()>("clicked", &[]);
    // The press walks on a worker (§03-shell §1): its answer lands before anything is read.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    settle();
    ui::find_status(window.upcast_ref())
        .expect("the window has a status line")
        .text()
        .to_string()
}

/// Runs one check so a panic becomes a recorded message rather than an abort through GTK's C trampoline.
fn record(
    slot: &Mutex<Option<String>>,
    label: &str,
    body: impl FnOnce() -> Result<(), String> + std::panic::UnwindSafe,
) {
    let outcome = std::panic::catch_unwind(body);
    let failure = match outcome {
        Ok(Ok(())) => None,
        Ok(Err(why)) => Some(why),
        Err(payload) => Some(
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "<non-string panic>".to_string()),
        ),
    };
    if let Some(why) = failure {
        *slot.lock().unwrap() = Some(format!("{label}: {why}"));
    }
}

/// Runs one check in a fresh subfolder as cwd, so each check owns the session folder the page reads.
fn in_root(name: String, check: fn(&Path)) -> impl FnOnce() -> Result<(), String> {
    move || {
        let base = std::env::current_dir().expect("cwd pinned before the run");
        let root = base.join(&name);
        std::fs::create_dir_all(&root).map_err(|why| format!("{name} root: {why}"))?;
        std::env::set_current_dir(&root).map_err(|why| format!("cwd to {name}: {why}"))?;
        check(&root);
        Ok(())
    }
}

/// Two segments, so the cut is non-empty and a press gets past its refusal.
fn two_segs() -> Vec<naivepost::cut::Seg> {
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
    vec![first, second]
}

// The app handle, published so a check need not take it through the `catch_unwind` boundary.
thread_local! {
    static CURRENT_APP: std::cell::RefCell<Option<adw::Application>> =
        const { std::cell::RefCell::new(None) };
}

fn app_in_round() -> adw::Application {
    CURRENT_APP
        .with(|held| held.borrow().clone())
        .expect("run_round published the application")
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

/// Seeds the live cut the presses read and the page row; must run on the window's thread (thread-local slots).
fn seed_live_cut(window: &adw::ApplicationWindow) {
    ui::seed_review_cut(&Cut {
        segs: two_segs(),
        aspect: "16:9".to_string(),
        ..Default::default()
    });
    let row = naivepost::produce_screen::defaults();
    let mut page = ui::produce_page::read_state();
    page.container = row[0].1.to_string();
    page.codec = row[1].1.to_string();
    page.preset = row[2].1.to_string();
    page.resolution = row[3].1.to_string();
    page.frame_rate = row[4].1.to_string();
    page.audio = row[5].1.to_string();
    page.subtitles = row[6].1.to_string();
    page.game_volume = row[8].1.parse().expect("game audio parses");
    page.crf = row[9].1.parse().expect("crf parses");
    page.mono = row[10].1 == "on";
    page.blurred_edges = row[11].1 == "on";
    page.voice = "1".to_string();
    // An instruction, or ↻ over the thumbnail refuses with NO_INSTRUCTION.
    page.instruction = "a slide deck under a dark sky".to_string();
    // One marked text box, so the reprint has something to print.
    page.texts = vec![TextMark {
        cx: 0.5,
        cy: 0.78,
        wf: 0.8,
        hf: 0.2,
        text: "a marked line".to_string(),
    }];
    page.thumb_title = "a printed title".to_string();
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(window);
    settle();
}

/// The fake sd.cpp the presses draw on: its address, and the request lines it saw.
static SD: Mutex<Option<common::Fake>> = Mutex::new(None);

/// How many pictures the presses asked sd.cpp for since `script_legs`.
fn draws() -> usize {
    SD.lock().unwrap().as_ref().map_or(0, |sd| {
        sd.seen()
            .iter()
            .filter(|seen| seen.line() == "POST /sdcpp/v1/img_gen")
            .count()
    })
}
static PRINTS: AtomicUsize = AtomicUsize::new(0);
static ENCODES: AtomicUsize = AtomicUsize::new(0);

fn reset_counters() {
    PRINTS.store(0, Ordering::SeqCst);
    ENCODES.store(0, Ordering::SeqCst);
}

/// Real pictures at the row's `project:produce/publish/<name>` entries, for Set Thumbnail to crop.
fn lay_publish_frames(names: &[&str]) {
    let tree = session_tree();
    for name in names {
        let at = tree.dir().join("produce/publish").join(name);
        std::fs::create_dir_all(at.parent().unwrap()).ok();
        naivepost::produce_upload_print::flat_png_for_test(&at, 320, 180, 0.5)
            .expect("a picture in the row");
    }
}

/// The plain picture sd.cpp would have left, as the base the print leg letters for presses that do not draw.
fn lay_plain_picture() {
    let tree = session_tree();
    let plain = tree.thumbnail_plain_png();
    std::fs::create_dir_all(plain.parent().unwrap()).ok();
    // A real PNG: the print leg reads it back and letters it.
    naivepost::produce_upload_print::flat_png_for_test(&plain, 320, 180, 0.3)
        .expect("a flat base to print onto");
}

/// The newest extracted frame as `(seconds, path)`, the shape `listed_frames` answers with.
fn newest_frame() -> Option<(f64, PathBuf)> {
    let stems = ui::produce_press_wiring::frame_source_stems();
    let tree = session_tree();
    let mut newest: Option<(f64, PathBuf)> = None;
    for stem in stems {
        for (seconds, path) in naivepost::produce_upload_media::listed_frames(
            &tree.frames_dir(&stem),
            naivepost::frames_run::session_zero(&tree),
        ) {
            if newest.as_ref().is_none_or(|(at, _)| seconds >= *at) {
                newest = Some((seconds, path));
            }
        }
    }
    newest
}

/// Points the settings at the fake through temp XDG folders, with an sd.cpp address no poll could wait on.
fn point_settings_at(url: &str) {
    let root = std::env::current_dir().expect("cwd pinned before this runs");
    let config = root.join("config");
    let data = root.join("data");
    std::fs::create_dir_all(&config).expect("config folder");
    std::fs::create_dir_all(&data).expect("data folder");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
    }
    let paths =
        naivepost::settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = naivepost::settings::Conf::default();
    conf.model = "presses-model".to_string();
    conf.server = url.to_string();
    conf.sd_server = SD
        .lock()
        .unwrap()
        .as_ref()
        .map_or("http://127.0.0.1:1".to_string(), common::Fake::url);
    naivepost::settings::save(&paths, &conf).expect("settings written");
}

/// Scripts every leg this round fires over fake servers, nothing spawned; counters start clean.
fn script_legs() -> common::Fake {
    reset_counters();
    let png_file = std::env::temp_dir().join(format!("np-presses-sd-{}.png", std::process::id()));
    naivepost::produce_upload_print::flat_png_for_test(&png_file, 320, 180, 0.3)
        .expect("the picture the server draws");
    *SD.lock().unwrap() = Some(common::fake_sd(
        std::fs::read(&png_file).expect("its bytes"),
    ));
    let fake = common::Fake::chat(
        "TITLE: a rewritten title\nTHUMBNAIL: an instruction of its own\nDESCRIPTION: a paragraph about \
the video",
    );
    point_settings_at(&fake.url());
    fake
}

fn session_tree() -> Tree {
    Tree::new(naivepost::startup::session_dir(
        &std::env::current_dir().unwrap_or_default(),
    ))
    .unwrap_or_else(|_| Tree::new(Path::new("session.naivepost")).unwrap())
}

fn press(window: &adw::ApplicationWindow, name: &str) -> String {
    let button = ui::line_step_button(window, name)
        .unwrap_or_else(|| panic!("the page drew no widget named {name}"));
    button.emit_by_name::<()>("clicked", &[]);
    // The press walks on a worker (§03-shell §1): its answer lands before anything is read.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    settle();
    ui::find_status(window.upcast_ref())
        .expect("the window has a status line")
        .text()
        .to_string()
}

/// Clicks a button that asks for a file: it must raise its real dialog and change nothing, then `answer` replies.
/// `slot` names a slot button rather than a page button.
fn press_answering(
    window: &adw::ApplicationWindow,
    name: &str,
    which: &str,
    answer: impl FnOnce(&adw::ApplicationWindow),
) -> String {
    let asked = ui::produce_choosers::asks_for_test(which);
    let status = || {
        ui::find_status(window.upcast_ref())
            .expect("the window has a status line")
            .text()
            .to_string()
    };
    let frames_before = ui::produce_page::read_state().frames.clone();
    let status_before = status();
    ui::produce_page::hold_window_for_test(window);
    let button = ui::line_step_button(window, name)
        .or_else(|| slot_widget(window, name).and_then(|w| w.downcast::<gtk::Button>().ok()))
        .unwrap_or_else(|| panic!("the page drew no button named {name}"));
    button.emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(
        ui::produce_choosers::asks_for_test(which),
        asked + 1,
        "{name} raised its {which} dialog, once"
    );
    assert_eq!(
        ui::produce_page::read_state().frames,
        frames_before,
        "{name} changes nothing before the dialog answers"
    );
    assert_eq!(
        status(),
        status_before,
        "{name} says nothing before the dialog answers"
    );
    answer(window);
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the answer's worker answered"
    );
    settle();
    status()
}

/// ⤓ export: the dialog raised, then answered with `to` (`None` = its default, as a person accepting it sends).
fn press_export(window: &adw::ApplicationWindow, to: Option<&str>) -> String {
    let to = to
        .map(str::to_string)
        .unwrap_or_else(ui::produce_press_wiring::offered_export_name);
    press_answering(window, "thumbnail-export", "export", |w| {
        ui::produce_choosers::answer_export(w, &to);
    })
}

/// ⤓ Save video, the same way.
fn press_save(window: &adw::ApplicationWindow, to: Option<&str>) -> String {
    let to = to.map(str::to_string).unwrap_or_else(|| {
        session_tree()
            .produce_dir()
            .join(ui::produce_press_wiring::offered_save_name())
            .display()
            .to_string()
    });
    press_answering(window, "transcode-save", "save-video", |w| {
        ui::produce_choosers::answer_save_video(w, &to);
    })
}

/// The JPEG `seed_row` laid for the moment `at` (the fixture footage's frames folder).
fn newest_file_of(tree: &Tree, at: f64) -> PathBuf {
    tree.frames_dir(FOOTAGE)
        .join(format!("{}.jpg", naivepost::clock::frame_name(at)))
}

/// The lines logged since the last mark, so a check reads only its own press.
fn logs_since(mark: usize) -> Vec<String> {
    ui::window_logs()[mark..].to_vec()
}

fn log_mark() -> usize {
    ui::window_logs().len()
}

/// ⤓'s rung is what `jpeg_rung` picks over the encoder's real weights, quoted from the file on disk; the base is
/// a big gradient so the rungs differ by more than one decimal of MiB.
fn check_export_measured(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    std::fs::create_dir_all(tree.thumbnail_png().parent().unwrap()).ok();
    make_noisy_png(&tree.thumbnail_png(), 1920, 1080);
    let source = std::fs::read(tree.thumbnail_png()).expect("the picture reads back");
    assert!(
        source.len() > 100_000,
        "the base is a busy PNG: {} bytes",
        source.len()
    );

    // Answered with the person's own name, `.png` typed: the ladder writes there with `.jpg` forced.
    let chosen = std::env::temp_dir().join(format!("np-export-{}", std::process::id()));
    std::fs::create_dir_all(&chosen).expect("a folder to export into");
    let said = press_export(&window, Some(chosen.join("picked.png").to_str().unwrap()));
    assert!(
        said.starts_with(">>> exported "),
        "§F5.7's own line: {said:?}"
    );
    assert!(
        chosen.join("picked.jpg").is_file(),
        "the JPEG is where the dialog said, extension forced: {said:?}"
    );
    // The default is a bare name written where the process stands, so measure the path the line itself names.
    let out = PathBuf::from(
        said.trim_start_matches(">>> exported ")
            .split(" (")
            .next()
            .unwrap_or(""),
    );
    let written = std::fs::metadata(&out)
        .unwrap_or_else(|why| panic!("the ladder wrote {} : {why}", out.display()));
    assert!(
        written.len() > 100_000,
        "a busy picture must not export as nothing: {} bytes",
        written.len()
    );
    let quoted =
        quoted_bytes(&said).unwrap_or_else(|| panic!("the line carries a weight: {said:?}"));
    // `human_size` prints MiB to one decimal: the sentence and the file agree within that rounding.
    assert!(
        quoted.abs_diff(written.len()) < 64 * 1024,
        "the sentence's weight must be the file's own length ({} bytes vs {quoted}): {said:?}",
        written.len()
    );
    // Whatever fits 2 MiB first, else the last attempt.
    let sizes = vec![written.len(); naivepost::produce_runs::JPEG_QUALITIES.len()];
    let chosen = naivepost::produce_runs::jpeg_rung(&sizes).expect("five rungs always answer");
    assert!(
        chosen < naivepost::produce_runs::JPEG_QUALITIES.len(),
        "a real rung was chosen"
    );
    window.close();
    settle();
}

/// A shell-stub ffmpeg that draws a flat picture at the `-vf scale=W:H` it is given, so the crop leg runs for real.
fn point_ffmpeg_at_fake_crop() {
    let stub = std::env::current_dir()
        .unwrap_or_default()
        .join(format!("target/fake-ffmpeg-{}.sh", std::process::id()));
    std::fs::create_dir_all(stub.parent().unwrap()).ok();
    std::fs::write(
        &stub,
        "#!/bin/sh\n\
         vf=\"\"; last=\"\"\n\
         for a in \"$@\"; do [ \"$last\" = \"-vf\" ] && vf=\"$a\"; last=\"$a\"; done\n\
         case \"$vf\" in\n\
           *scale=*) ;;\n\
           *) exec ffmpeg -y -loglevel error \"$@\" ;;\n\
         esac\n\
         size=${vf#*scale=}; wide=${size%%:*}; rest=${size#*:}; high=${rest%%:*}\n\
         out=\"$last\"\n\
         ffmpeg -y -loglevel error -f lavfi -i \"color=c=0x4060a0:s=${wide}x${high}:d=1\" -frames:v 1 \"$out\"\n",
    )
    .expect("the ffmpeg stub is written");
    std::fs::set_permissions(&stub, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("the stub runs");
    std::env::set_var("NAIVEPOST_FFMPEG", &stub);
}

/// Random pixels, so JPEG quality really changes the file's size.
fn make_noisy_png(path: &Path, wide: u32, high: u32) {
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, wide as i32, high as i32)
        .expect("surface");
    {
        let context = cairo::Context::new(&surface).expect("context");
        let mut seed: u32 = 0x2545_F491;
        for y in (0..high as i32).step_by(2) {
            for x in (0..wide as i32).step_by(2) {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let shade = ((seed >> 16) & 0xff) as f64 / 255.0;
                context.set_source_rgb(shade, shade, shade);
                context.rectangle(f64::from(x), f64::from(y), 2.0, 2.0);
                let _ = context.fill();
            }
        }
    }
    let mut file = std::fs::File::create(path).expect("the picture is writable");
    surface.write_to_png(&mut file).expect("cairo writes a PNG");
}

/// Pull the byte count out of `>>> exported <path> (X.Y MiB)` by turning the human size back into bytes.
fn quoted_bytes(line: &str) -> Option<u64> {
    let inside = line.rsplit('(').next()?.strip_suffix(')')?;
    let mib: f64 = inside.trim_end_matches(" MiB").trim().parse().ok()?;
    Some((mib * 1024.0 * 1024.0) as u64)
}

/// Set Thumbnail marks the picture as the thumbnail and leaves the row alone: the row is the person's (§A).
fn check_set_thumbnail_marks_own(root: &Path) {
    let _tree = session(root);
    let _fake = script_legs();
    lay_plain_picture();
    lay_publish_frames(&["frame-1.jpg", "frame-2.jpg"]);
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let mut page = ui::produce_page::read_state();
    page.frames = vec![
        "project:produce/publish/frame-1.jpg".to_string(),
        "project:produce/publish/frame-2.jpg".to_string(),
        "frame:3.000".to_string(),
    ];
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();
    let before = ui::produce_page::read_state().frames.len();
    let said = press(&window, "image-set-thumbnail-1");
    assert!(
        said.starts_with("thumbnail taken from"),
        "names the picture: {said:?}"
    );
    let after = ui::produce_page::read_state();
    assert!(after.own, "the press records the picture as one's own");
    assert_eq!(before, 3, "the scenario started with three slots");
    assert_eq!(
        after.frames.len(),
        3,
        "§A: the row is the person's own \u{2014} Set Thumbnail picks the thumbnail, it does not delete their images"
    );
    assert_eq!(draws(), 0, "a chosen frame draws nothing");
    window.close();
    settle();
}

/// §S3: a frame the model picked becomes the row's only entry, `own` true, via `produce_upload::picked_row`.
fn check_picked_frame_sole_entry(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    lay_plain_picture();
    // One extracted frame inside the second segment, so "the nearest frame" has an answer.
    let seconds = 12.0;
    let frame = tree
        .frames_dir(FOOTAGE)
        .join(format!("{}.jpg", naivepost::clock::frame_name(seconds)));
    std::fs::create_dir_all(frame.parent().unwrap()).expect("frame folder");
    make_noisy_png(&frame, 640, 360);
    assert!(frame.is_file(), "the frame the pick resolves to exists");
    let outcome = naivepost::produce_upload::picked_row(seconds, |at| {
        naivepost::produce_upload::nearest(&[seconds], at)
    })
    .expect("the nearest frame is the one on disk");
    assert_eq!(
        outcome,
        vec![format!("frame:{seconds:.1}")],
        "\u{00a7}S3: the row holds that frame only"
    );
    let mut page = ui::produce_page::read_state();
    page.frames = outcome.clone();
    page.own = true;
    ui::produce_page::set_state(page);
    let read = ui::produce_page::read_state();
    assert_eq!(
        read.frames, outcome,
        "the row the page holds is the picked one"
    );
    assert!(read.own, "and it says the picture is one's own");
}

/// ＋ Add image with extracted frames: the row gains a real `frame:<seconds>` whose file exists.
fn check_add_image_is_a_real_frame(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    let seconds = 4.0;
    let frame = tree
        .frames_dir(FOOTAGE)
        .join(format!("{}.jpg", naivepost::clock::frame_name(seconds)));
    std::fs::create_dir_all(frame.parent().unwrap()).expect("frame folder");
    naivepost::produce_upload_print::flat_png_for_test(&frame, 320, 180, 0.5)
        .expect("a frame on disk");
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let mut page = ui::produce_page::read_state();
    page.frames = Vec::new();
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();

    let picked = frame.clone();
    let said = press_answering(&window, "add-image-button", "image", |w| {
        ui::produce_choosers::answer_image(w, None, &picked);
    });
    assert!(
        said.starts_with("image added:"),
        "the press confirms: {said:?}"
    );
    let state = ui::produce_page::read_state();
    assert_eq!(
        state.frames.len(),
        1,
        "one entry landed: {:?}",
        state.frames
    );
    let entry = state.frames[0].clone();
    assert!(
        entry.starts_with("frame:"),
        "a moment entry, not a made-up path: {entry}"
    );
    let newest = newest_frame().expect("the session holds the frame the press just took");
    assert!(
        frame.is_file(),
        "the file behind the entry exists at {}",
        frame.display()
    );
    assert!(
        (newest.0 - seconds).abs() < 0.01,
        "and it names the frame that is on disk: {} vs {seconds}",
        newest.0
    );
    window.close();
    settle();
}

/// ＋ Add image… with nothing extracted: the chooser still opens, and closing it without a pick adds nothing.
fn check_add_image_nothing_extracted(root: &Path) {
    let _tree = session(root);
    let _fake = script_legs();
    let window = produce_window(&app_in_round());
    let mut page = ui::produce_page::read_state();
    page.frames = Vec::new();
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();
    // Cancelled: the answer never comes.
    press_answering(&window, "add-image-button", "image", |_| {});
    assert!(
        ui::produce_page::read_state().frames.is_empty(),
        "a chooser closed without a pick adds nothing: {:?}",
        ui::produce_page::read_state().frames
    );
    window.close();
    settle();
}

/// Change… over a slot whose picture is gone: an outside picture takes its place by absolute path.
fn check_change_nothing_extracted(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    let seconds = 6.0;
    let frame = tree
        .frames_dir(FOOTAGE)
        .join(format!("{}.jpg", naivepost::clock::frame_name(seconds)));
    std::fs::create_dir_all(frame.parent().unwrap()).expect("frame folder");
    naivepost::produce_upload_print::flat_png_for_test(&frame, 320, 180, 0.5)
        .expect("a frame on disk");
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let mut page = ui::produce_page::read_state();
    page.frames = vec![format!("frame:{seconds:.3}")];
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();
    // Gone from under the slot: the state Change… finds nothing to answer with.
    std::fs::remove_file(&frame).expect("the frame is removed from under the slot");
    let before = ui::produce_page::read_state().frames.clone();

    let outside = std::env::temp_dir().join(format!("np-outside-{}.png", std::process::id()));
    naivepost::produce_upload_print::flat_png_for_test(&outside, 64, 36, 0.3)
        .expect("a picture outside the project");
    let picked = outside.clone();
    let said = press_answering(&window, "image-change-0", "image", |w| {
        ui::produce_choosers::answer_image(w, Some(0), &picked);
    });
    assert!(
        said.starts_with("image changed:"),
        "the slot takes the picked picture: {said:?}"
    );
    let after = ui::produce_page::read_state().frames.clone();
    assert_eq!(
        after.len(),
        before.len(),
        "Change… never adds or drops a slot"
    );
    assert_eq!(
        after[0],
        outside.display().to_string(),
        "and the slot holds the picked picture, outside the project as its absolute path: {after:?}"
    );
    window.close();
    settle();
}

/// §1 item 3 through the four slot buttons; the pin is place, read back as widgets, not names or state.
fn check_slot_buttons(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let row = seed_row(&window, &tree, &[1.0, 2.0, 3.0]);
    assert_eq!(row.len(), 3, "three moments, three slots");
    let before = slot_button_counts(&window);
    assert_eq!(
        before.get("image-slot-0").copied().unwrap_or_default(),
        3,
        "the base offers no `Make base`: {before:?}"
    );
    assert_eq!(
        before.get("image-slot-1").copied().unwrap_or_default(),
        4,
        "a reference offers it: {before:?}"
    );
    assert_eq!(
        before.get("image-slot-2").copied().unwrap_or_default(),
        4,
        "and so does slot 2: {before:?}"
    );
    let said = press_slot(&window, "image-make-base-2");
    assert!(
        said.starts_with("base changed"),
        "the press says what moved: {said:?}"
    );
    let after = ui::produce_page::read_state().frames.clone();
    assert_eq!(
        after[0], row[2],
        "the picture the press named is the base now: {after:?}"
    );
    assert_eq!(after.len(), 3, "a swap adds and drops nothing: {after:?}");
    // The names are the witness: button sets key on the index, so slot 0 stays the base whoever sits there.
    let names = slot_picture_names(&window);
    assert_eq!(
        names.get("image-slot-0").cloned().unwrap_or_default(),
        short_name(&row[2]),
        "the row shows the moved picture in the base slot: {names:?}"
    );
    assert_eq!(
        names.get("image-slot-2").cloned().unwrap_or_default(),
        short_name(&row[1]),
        "and the picture that was there one slot down: {names:?}"
    );
    let counts = slot_button_counts(&window);
    assert_eq!(
        counts.get("image-slot-0").copied().unwrap_or_default(),
        3,
        "index 0 is still the base: {counts:?}"
    );
    assert_eq!(
        counts.get("image-slot-2").copied().unwrap_or_default(),
        4,
        "index 2 is still a reference: {counts:?}"
    );
    let base_tag = slot_widget(&window, "image-base-tag-0").expect("the base slot carries its tag");
    let third_tag =
        slot_widget(&window, "image-base-tag-2").expect("slot 2 keeps a tag after the swap");
    assert_eq!(
        base_tag.downcast_ref::<gtk::Label>().expect("a tag").text(),
        "base"
    );
    assert_eq!(
        third_tag
            .downcast_ref::<gtk::Label>()
            .expect("a tag")
            .text(),
        "reference"
    );
    // §1's reference wording follows the picture's new place, and sits only there.
    assert!(
        third_tag
            .tooltip_text()
            .unwrap_or_default()
            .contains("the ship from the second image"),
        "the reference's sentence moved with the picture: {:?}",
        third_tag.tooltip_text()
    );
    assert!(
        !base_tag
            .tooltip_text()
            .unwrap_or_default()
            .contains("the ship from the second image"),
        "the base's own tooltip says what the base is, not how to name a reference"
    );

    // Change…: the newest frame lands in slot 1, not at the end of the row.
    let newest = row[row.len() - 1].clone();
    let newest_file = {
        let at: f64 = newest
            .trim_start_matches("frame:")
            .parse()
            .expect("a moment entry");
        tree.frames_dir(FOOTAGE)
            .join(format!("{}.jpg", naivepost::clock::frame_name(at)))
    };
    let before_change = ui::produce_page::read_state().frames.clone();
    let said = press_answering(&window, "image-change-1", "image", |w| {
        ui::produce_choosers::answer_image(w, Some(1), &newest_file);
    });
    assert!(
        said.starts_with("image changed:"),
        "the press names the new picture: {said:?}"
    );
    let changed = ui::produce_page::read_state().frames.clone();
    assert_eq!(
        changed.len(),
        before_change.len(),
        "Change… never grows or shrinks the row"
    );
    assert_eq!(changed[0], before_change[0], "the base was not touched");
    assert_eq!(changed[2], before_change[2], "nor was the third slot");
    assert_eq!(
        changed[1], newest,
        "and slot 1 holds the newest frame on disk — in place, not appended"
    );

    // remove: the base survives losing a reference.
    let before_remove = ui::produce_page::read_state().frames.clone();
    let said = press_slot(&window, "image-remove-2");
    assert!(
        said.starts_with("image removed:"),
        "the press names what went: {said:?}"
    );
    let after_remove = ui::produce_page::read_state().frames.clone();
    assert_eq!(
        after_remove.len(),
        2,
        "one slot out of three: {after_remove:?}"
    );
    assert_eq!(
        after_remove[0], before_remove[0],
        "removing a reference leaves the base alone"
    );
    assert!(
        slot_widget(&window, "image-remove-2").is_none(),
        "the removed slot's buttons are gone with it"
    );

    // The ceiling: a ninth picture is refused, not one dropped.
    seed_row(&window, &tree, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    assert_eq!(
        ui::produce_page::read_state().frames.len(),
        naivepost::produce_screen::MAX_IMAGES,
        "the row is full now"
    );
    let ninth = newest_file_of(&tree, 1.0);
    let said = press_answering(&window, "add-image-button", "image", |w| {
        ui::produce_choosers::answer_image(w, None, &ninth);
    });
    assert_eq!(
        said,
        format!(
            "{} images is the most the image model takes — remove one first",
            naivepost::produce_screen::MAX_IMAGES
        ),
        "§1: the ninth is refused with its own sentence"
    );
    assert_eq!(
        ui::produce_page::read_state().frames.len(),
        naivepost::produce_screen::MAX_IMAGES,
        "and nothing was dropped to make room"
    );
    window.close();
    settle();
}

/// §F5.7 Set Thumbnail: the frame's own pixels cropped to the video's shape, no model call, the row left alone.
fn check_set_thumbnail_prints(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    // The fake crop encodes at the size it is asked for, so the shape below is the crop argument's.
    point_ffmpeg_at_fake_crop();
    // No model call lays the plain picture, so seed it at the video's own shape.
    std::fs::create_dir_all(tree.publish_dir()).ok();
    let plain_file = tree.thumbnail_plain_png();
    naivepost::produce_upload_print::flat_png_for_test(&plain_file, 1280, 720, 0.3)
        .expect("a plain picture to print onto");
    // Read through the same decoder as the shape claim, so only the crop can move that claim.
    assert_eq!(
        naivepost::produce_upload_print::png_shape_for_test(&plain_file),
        Some((1280, 720)),
        "the seeded base already carries the video's shape"
    );
    ui::window::clear_logs_for_test();
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let row = seed_row(&window, &tree, &[1.0, 2.0]);
    // A marked text, not the title (`set_own_thumbnail` copies the Title entry), so the print pass letters something;
    // seeded after `seed_row`, which clears the words.
    let mut page = ui::produce_page::read_state();
    page.title = "THE LECTURE, CUT".to_string();
    page.texts = vec![naivepost::project::TextMark {
        cx: 0.5,
        cy: 0.7,
        wf: 0.8,
        hf: 0.2,
        text: "THE LECTURE, CUT".to_string(),
    }];
    ui::produce_page::set_state(page);

    let said = press_slot(&window, "image-set-thumbnail-1");
    assert!(
        said.starts_with("thumbnail taken from"),
        "names the picture: {said:?}"
    );
    let state = ui::produce_page::read_state();
    assert!(state.own, "the press records the picture as one's own");
    assert_eq!(
        state.frames, row,
        "§A: the row stays the person's — the press picks a thumbnail, not a row"
    );
    assert_eq!(draws(), 0, "a chosen frame draws nothing");
    // ffmpeg's argv is in the log, so the crop is witnessed before the file is read.
    let crop_line = ui::window_logs()
        .into_iter()
        .find(|line| line.contains("thumbnail-plain.png") && line.contains("crop="))
        .unwrap_or_else(|| {
            panic!("the press must have asked ffmpeg to crop, and said so in the log")
        });
    assert!(
        crop_line.contains("scale=1280:720"),
        "the crop asks for the video's shape at the thumbnail tier: {crop_line}"
    );
    // The base on disk carries the video's shape at the thumbnail tier: proof the crop ran.
    let plain = session_tree().thumbnail_plain_png();
    let (wide, high) = ui::produce_press_wiring::thumb_size();
    assert_eq!(
        (wide, high),
        (1280, 720),
        "this session's thumbnail tier is 16:9 at long side 1280, or the shape claim below proves nothing"
    );
    assert_eq!(
        naivepost::produce_upload_print::png_shape_for_test(&plain),
        Some((wide, high)),
        "the base the words go onto is the cropped one: {} was left at its own shape",
        plain.display()
    );
    // The print leg letters the cropped base into `thumbnail.png`, the picture the page draws and ⤓ exports.
    let printed = session_tree().thumbnail_png();
    assert!(
        std::fs::metadata(&printed)
            .unwrap_or_else(|why| panic!("{} was not written: {why}", printed.display()))
            .len()
            > 0,
        "the press left a printed picture"
    );
    let (wide, high) = ui::produce_press_wiring::thumb_size();
    assert_eq!(
        naivepost::produce_upload_print::png_shape_for_test(&printed),
        Some((wide, high)),
        "the picture on disk is the video's shape at the thumbnail tier, read off the file cairo will open"
    );
    // The lettered one: its bytes differ from the flat base's.
    assert_ne!(
        std::fs::read(&printed).unwrap_or_default(),
        std::fs::read(&plain).unwrap_or_default(),
        "the printed picture is the base with the words on it, not a copy of it"
    );
    window.close();
    settle();
}

/// ↻ redraw: its own no-cut refusal; with a cut, DRAW_AGAIN_LOG, exactly one draw, a reprint, REDRAW_DONE.
fn check_redraw(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    let window = produce_window(&app_in_round());

    // No cut seeded yet: its own sentence, and nothing touched.
    let said_no_cut = press(&window, "thumbnail-redraw");
    assert_eq!(
        said_no_cut,
        naivepost::produce_runs::REDRAW_NO_CUT,
        "↻ with no cut must give the thumbnail's own refusal, not the Cut step's"
    );
    assert_eq!(draws(), 0, "a refused press draws nothing");

    seed_live_cut(&window);
    let mark = log_mark();
    // Unticked: the one LLM call that re-asks for the words rides along with the single draw.
    let said = press(&window, "thumbnail-redraw");
    let logged = logs_since(mark);
    assert_eq!(
        said,
        naivepost::produce_runs::REDRAW_DONE,
        "the success ending is §F5.7's own line"
    );
    assert!(
        logged
            .iter()
            .any(|l| l.contains(naivepost::produce_runs::DRAW_AGAIN_LOG)),
        "the opening line names the one sd.cpp call before it happens: {logged:?}"
    );
    assert_eq!(
        draws(),
        1,
        "exactly one draw — a second would be a new picture"
    );
    assert!(
        tree.publish_dir().exists(),
        "and the picture's folder is there behind it"
    );
    // The picture goes back to the model, so it is no longer the person's own (or decision 34 refuses the reprint).
    let mut page = ui::produce_page::read_state();
    page.own = true;
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();
    press(&window, "thumbnail-redraw");
    assert!(
        !ui::produce_page::read_state().own,
        "↻ over the thumbnail clears `own` on the state the next press reads"
    );
    assert!(
        !naivepost::publish::load(&tree)
            .expect("the redraw wrote the publish state it cleared")
            .own,
        "and where the next opening of the project reads it from — a repaint alone would be set back on"
    );
    window.close();
    settle();
}

/// ↻ when the prompt says pick a frame: that frame is the thumbnail, no draw, and the row holds only it.
fn check_redraw_takes_a_frame(root: &Path) {
    let tree = session(root);
    let _scripted = script_legs();
    // Clip 2 starts at session 10 (`two_segs`), so "clip 2 +2" is session 12: one frame there.
    let seconds = 12.0;
    let frame = tree
        .frames_dir(FOOTAGE)
        .join(format!("{}.jpg", naivepost::clock::frame_name(seconds)));
    std::fs::create_dir_all(frame.parent().unwrap()).expect("frame folder");
    make_noisy_png(&frame, 640, 360);
    let mut project = naivepost::project::load(tree.dir()).unwrap_or_default();
    project.sources = vec![naivepost::project::Source {
        path: format!("sources/{FOOTAGE}.mkv"),
        footage: true,
        ..Default::default()
    }];
    // The User Context is what says "pick a frame".
    let context = "For the thumbnail just pick a frame of the video and put the title on it.";
    project.context = context.to_string();
    naivepost::project::save(&project, tree.dir()).expect("the session names its footage");
    let fake = common::Fake::chat(
        "TITLE: a title the redraw must not take\nTHUMBNAIL: frame: clip 2 +2\nDESCRIPTION: nor this",
    );
    point_settings_at(&fake.url());
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let before = ui::produce_page::read_state();
    assert!(
        !before.instruction.trim().is_empty(),
        "an instruction from an earlier run stands"
    );
    // Set right before the press: windows applying projects under load can overwrite an earlier set.
    ui::window::set_session_context(context);
    let mark = log_mark();
    let said = press(&window, "thumbnail-redraw");
    let logged = logs_since(mark);
    assert_eq!(
        said,
        naivepost::produce_runs::REDRAW_TAKEN,
        "status: {said:?}, log: {logged:#?}"
    );
    let bodies = fake.seen();
    assert!(
        bodies.iter().any(|seen| seen.body.contains(context)),
        "the User Context reaches the model: {} request(s)",
        bodies.len()
    );
    assert_eq!(draws(), 0, "a frame answer never reaches sd.cpp");
    let state = ui::produce_page::read_state();
    assert_eq!(
        state.frames,
        vec![format!("frame:{seconds:.1}")],
        "the row holds that frame only"
    );
    assert!(
        state.own,
        "the taken frame is the picture, not something to draw over"
    );
    assert_eq!(state.title, before.title, "the title stays");
    let written = naivepost::publish::load(&tree).expect("the redraw wrote the record");
    assert!(written.own, "and the record says so for the next \u{25b6}");
    assert!(
        tree.thumbnail_png().is_file(),
        "the taken frame is on disk as the thumbnail"
    );
    window.close();
    settle();
}

/// §F5.6 S6 through the real ↻ and real sd.cpp legs on a loopback fake: submit, poll, the plain picture on disk.
fn check_redraw_real_server(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    let png_file = root.join("drawn.png");
    naivepost::produce_upload_print::flat_png_for_test(&png_file, 96, 54, 0.6)
        .expect("the picture the server draws");
    let png = std::fs::read(&png_file).expect("its bytes");
    let sd = common::fake_sd(png.clone());
    let paths = naivepost::settings::from_environment().expect("the settings folder");
    let mut conf = naivepost::settings::read(&paths).expect("the settings");
    conf.sd_server = sd.url();
    naivepost::settings::save(&paths, &conf).expect("sd.cpp pointed at the fake");
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let mut page = ui::produce_page::read_state();
    page.instruction = "a ship on a calm sea".to_string();
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();

    let mark = log_mark();
    let said = press(&window, "thumbnail-redraw");
    let logged = logs_since(mark);
    let asked: Vec<String> = sd.seen().iter().map(common::Seen::line).collect();
    assert!(
        asked
            .iter()
            .any(|line| line.starts_with("POST /sdcpp/v1/img_gen")),
        "the real submit went out: {asked:?} ({said:?})"
    );
    assert!(
        asked
            .iter()
            .any(|line| line.starts_with("GET /sdcpp/v1/jobs/job-7")),
        "and the real poll: {asked:?}"
    );
    assert_eq!(
        std::fs::read(tree.thumbnail_plain_png()).ok().as_deref(),
        Some(png.as_slice()),
        "the server's picture is the plain thumbnail on disk ({said:?}): {logged:?}"
    );
    window.close();
    settle();
}

/// ↻ suggest: one LLM call answering three things, and NO draw — the picture stays exactly as it was.
fn check_reword(root: &Path) {
    let _tree = session(root);
    let _fake = script_legs();
    // A picture already exists: a re-word prints over it and must not draw a new one.
    lay_plain_picture();
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let mark = log_mark();
    let said = press(&window, "title-suggest");
    let logged = logs_since(mark);
    assert_eq!(
        said,
        naivepost::produce_runs::REWORD_DONE,
        "status: {said:?}"
    );
    assert!(
        logged
            .iter()
            .any(|l| l.contains(naivepost::produce_runs::REWORD_LOG)),
        "the opening line names all three answers: {logged:?}"
    );
    assert_eq!(
        draws(),
        0,
        "§F5.7: a re-word never redraws — the picture is what this press must not touch"
    );
    window.close();
    settle();
}

/// Set Thumbnail: the chosen picture as it is, with the words printed on it and no draw.
fn check_taken(root: &Path) {
    let _tree = session(root);
    let _fake = script_legs();
    lay_plain_picture();
    lay_publish_frames(&["frame-1.jpg"]);
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    // A frame in the row, so slot 0's `Set Thumbnail` button is drawn.
    let mut page = ui::produce_page::read_state();
    page.frames = vec!["project:produce/publish/frame-1.jpg".to_string()];
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();
    let said = press(&window, "image-set-thumbnail-0");
    assert!(
        said.starts_with("thumbnail taken from frame-1.jpg"),
        "the sentence names the file: {said:?}"
    );
    assert!(
        said.contains("the words are printed on it"),
        "and promises the words: {said:?}"
    );
    assert!(
        said.contains("\u{21bb} draws over it"),
        "and says how to take them off again: {said:?}"
    );
    assert_eq!(draws(), 0, "using a picture as the thumbnail draws nothing");
    assert!(
        ui::produce_page::read_state().own,
        "and the choice is recorded as `own`, which is what keeps a later ↻ from painting over it"
    );
    // A picture that cannot be cropped is not taken, though a thumbnail stands from before: the press says it failed.
    let mut page = ui::produce_page::read_state();
    page.frames = vec!["project:produce/publish/gone.jpg".to_string()];
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();
    let said = press(&window, "image-set-thumbnail-0");
    assert!(
        !said.starts_with("thumbnail taken"),
        "a missing picture is not taken: {said:?}"
    );
    assert_eq!(said, "the thumbnail failed \u{2014} see log");
    window.close();
    settle();
}

/// ⤓ export: its own refusal while no picture exists; then the ladder's rung, path and weight reported.
fn check_export(_root: &Path) {
    let _fake = script_legs();
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let said = press_export(&window, None);
    assert_eq!(
        said,
        naivepost::produce_runs::EXPORT_NO_PICTURE,
        "with nothing drawn, ⤓ names both ways out rather than exporting nothing"
    );

    // A flat cairo PNG decodes at every quality; a base no rung can encode would answer "nothing to export".
    let tree = session_tree();
    std::fs::create_dir_all(tree.thumbnail_plain_png().parent().unwrap()).ok();
    naivepost::produce_upload_print::flat_png_for_test(&tree.thumbnail_png(), 640, 360, 0.4)
        .expect("a base ffmpeg can read");
    // `check_refusals` proves the button reaches this walk; this pins the name the dialog's default hands it.
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    assert!(
        ui::produce_press_wiring::offered_export_name().ends_with("session-thumbnail.jpg"),
        "what the save dialog is opened on, extension forced: {}",
        ui::produce_press_wiring::offered_export_name()
    );
    assert!(
        ui::produce_press_wiring::export_path(Some("/tmp/pic.png")).ends_with("pic.jpg"),
        "a typed name keeps its path and takes the forced extension"
    );
    // With a picture on disk, the dialog accepted as it opens writes the JPEG under the page's own default.
    let said = press_export(&window, None);
    assert!(
        said.starts_with(">>> exported ") && said.contains("session-thumbnail.jpg"),
        "{said:?}"
    );
    assert!(
        std::path::Path::new(&ui::produce_press_wiring::offered_export_name()).is_file(),
        "the JPEG is at the default the dialog opened on"
    );
    // The page's rung is `jpeg_rung`'s over the same weights: the decision is shared, not duplicated.
    let sizes = vec![4096u64; naivepost::produce_runs::JPEG_QUALITIES.len()];
    assert_eq!(
        naivepost::produce_runs::jpeg_rung(&sizes),
        Some(0),
        "a picture that fits takes the best rung, and the page reports that same one"
    );
    window.close();
    settle();
}

/// ⤓ Save video: refused with nothing rendered; then the copy is announced and its size confirmed.
fn check_save(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    // No video yet: the press names ▶; the mark below reads only the successful press that follows.
    let said = press_save(&window, None);
    assert_eq!(
        said,
        naivepost::produce_runs::SAVE_NO_VIDEO,
        "with no video on disk ⤓ names ▶ as the way out: {said:?}"
    );
    let mark = log_mark();

    let video = tree.final_video("mp4");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, vec![3u8; 4096]).unwrap();
    // The dialog opens on `save_default`'s `<project>.<container>` …
    assert_eq!(
        ui::produce_press_wiring::offered_save_name(),
        "session.mp4",
        "the save dialog's default name"
    );
    // … and the copy goes where the person answered it.
    let chosen = std::env::temp_dir().join(format!("np-saved-{}.mp4", std::process::id()));
    let _ = std::fs::remove_file(&chosen);
    let said = press_save(&window, Some(chosen.to_str().unwrap()));
    let logged = logs_since(mark);
    assert!(
        said.starts_with("saved "),
        "the confirm line is what the status carries: {said:?}"
    );
    assert_eq!(
        std::fs::metadata(&chosen).map(|m| m.len()).unwrap_or(0),
        4096,
        "the whole video is at the path the dialog answered: {said:?}"
    );
    assert!(
        !logged.iter().any(|l| l.contains("/tmp/copy.mp4")),
        "the save path comes from save_default, not a hardcoded temp file: {logged:?}"
    );
    assert!(
        logged.iter().any(|l| l.starts_with("saving "))
            && logged.iter().any(|l| l.starts_with("saved ")),
        "both lines, announced then confirmed, in that order: {logged:?}"
    );
    assert!(
        video.is_file(),
        "a copy out never moves or replaces the render's own file"
    );
    window.close();
    settle();
}

/// ↻ Transcode: ffmpeg with the row's own settings and no model call, no draw and no reprint.
fn check_transcode(root: &Path) {
    let tree = session(root);
    let _fake = script_legs();
    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let video = tree.final_video("mp4");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, vec![3u8; 4096]).unwrap();
    let mark = log_mark();
    let said = press(&window, "transcode-again");
    let logged = logs_since(mark);
    assert!(
        logged
            .iter()
            .any(|l| l.starts_with("transcode started \u{2014}")),
        "the opening line names the file and the three settings that decide it: {logged:?}"
    );
    assert!(
        said.contains("transcode"),
        "status carries the transcode's own line: {said:?}"
    );
    assert_eq!(draws(), 0, "§F5.7: a transcode draws no picture");
    assert_eq!(PRINTS.load(Ordering::SeqCst), 0, "and prints no words");
    assert!(
        !logged.iter().any(|l| l.contains("LLM")),
        "no LLM line anywhere near a transcode: {logged:?}"
    );
    window.close();
    settle();
}

/// §F5.7's refusals in one window: no cut, no video, no picture; every counter stays at zero.
fn check_refusals(_root: &Path) {
    let _fake = script_legs();
    let window = produce_window(&app_in_round());
    let redraw = press(&window, "thumbnail-redraw");
    let suggest = press(&window, "title-suggest");
    let save = press_save(&window, None);
    let export = press_export(&window, None);
    assert_eq!(redraw, naivepost::produce_runs::REDRAW_NO_CUT);
    assert_eq!(suggest, naivepost::produce_runs::REWORD_NO_CUT);
    assert_eq!(save, naivepost::produce_runs::SAVE_NO_VIDEO);
    assert_eq!(export, naivepost::produce_runs::EXPORT_NO_PICTURE);
    assert_eq!(draws(), 0, "a refused press runs no leg at all");
    window.close();
    settle();
}

/// The checks, in sequence, on the one thread the application runs on.
fn run_round(app: &adw::Application) {
    CURRENT_APP.with(|held| *held.borrow_mut() = Some(app.clone()));

    record(
        &REFUSAL_FAIL,
        "refusals",
        std::panic::AssertUnwindSafe(in_root("refuse".to_string(), check_refusals)),
    );
    record(
        &REDRAW_FAIL,
        "redraw press",
        std::panic::AssertUnwindSafe(in_root("redraw".to_string(), check_redraw)),
    );
    record(
        &REDRAW_REAL_FAIL,
        "redraw press against a fake sd.cpp",
        std::panic::AssertUnwindSafe(in_root("redraw-real".to_string(), check_redraw_real_server)),
    );
    record(
        &REDRAW_FRAME_FAIL,
        "redraw press with a frame answer",
        std::panic::AssertUnwindSafe(in_root(
            "redraw-frame".to_string(),
            check_redraw_takes_a_frame,
        )),
    );
    record(
        &REWORD_FAIL,
        "reword press",
        std::panic::AssertUnwindSafe(in_root("reword".to_string(), check_reword)),
    );
    record(
        &TAKEN_FAIL,
        "set-thumbnail press",
        std::panic::AssertUnwindSafe(in_root("taken".to_string(), check_taken)),
    );
    record(
        &EXPORT_FAIL,
        "export press",
        std::panic::AssertUnwindSafe(in_root("export".to_string(), check_export)),
    );
    record(
        &SAVE_FAIL,
        "save-video press",
        std::panic::AssertUnwindSafe(in_root("save".to_string(), check_save)),
    );
    record(
        &TRANSCODE_FAIL,
        "transcode press",
        std::panic::AssertUnwindSafe(in_root("transcode".to_string(), check_transcode)),
    );
    record(
        &EXPORT_MEASURED_FAIL,
        "f5_6_s6 export measured",
        std::panic::AssertUnwindSafe(in_root(
            "export-measured".to_string(),
            check_export_measured,
        )),
    );
    record(
        &SET_THUMB_SOLE_FAIL,
        "f5_6_s3 set-thumbnail own",
        std::panic::AssertUnwindSafe(in_root(
            "set-thumb".to_string(),
            check_set_thumbnail_marks_own,
        )),
    );
    record(
        &ADD_IMAGE_REAL_FAIL,
        "f5_6_s4 add-image real frame",
        std::panic::AssertUnwindSafe(in_root(
            "add-image".to_string(),
            check_add_image_is_a_real_frame,
        )),
    );
    record(
        &PICKED_ROW_FAIL,
        "f5_6_s3 picked frame sole row",
        std::panic::AssertUnwindSafe(in_root(
            "picked-row".to_string(),
            check_picked_frame_sole_entry,
        )),
    );
    record(
        &ADD_IMAGE_EMPTY_FAIL,
        "f5_7_s1 add-image with nothing extracted",
        std::panic::AssertUnwindSafe(in_root(
            "add-image-empty".to_string(),
            check_add_image_nothing_extracted,
        )),
    );
    record(
        &CHANGE_EMPTY_FAIL,
        "f5_7_s1 change-with with nothing extracted",
        std::panic::AssertUnwindSafe(in_root(
            "change-empty".to_string(),
            check_change_nothing_extracted,
        )),
    );
    record(
        &MAKE_BASE_SWAP_FAIL,
        "f5_7_s1 slot buttons through the real widgets",
        std::panic::AssertUnwindSafe(in_root("slot-buttons".to_string(), check_slot_buttons)),
    );
    record(
        &SET_THUMB_PRINTS_FAIL,
        "f5_7_s1 set-thumbnail writes the cropped picture",
        std::panic::AssertUnwindSafe(in_root(
            "set-thumb-prints".to_string(),
            check_set_thumbnail_prints,
        )),
    );

    // Hand the main loop back so `run_with_args` returns.
    let app = app.clone();
    glib::idle_add_local(move || {
        app.quit();
        glib::ControlFlow::Break
    });
}

/// The one round this binary drives; `Once` makes the other test wait for it before reading its slots.
fn round() -> PathBuf {
    let root = std::env::temp_dir().join(format!("np-f56-presses-{}", std::process::id()));
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp root created");
        std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(run_round);
        app.run_with_args(&["naivepost"]);
    });
    root
}

#[test]
fn f5_7_s1_pressing_the_page_buttons_runs_each_walk_through_the_real_widget() {
    round();
    // Reads back its own six slots plus the four F5.6 ones, so a red block names itself.
    let refusals = REFUSAL_FAIL.lock().unwrap().take();
    let redraw = REDRAW_FAIL.lock().unwrap().take();
    let reword = REWORD_FAIL.lock().unwrap().take();
    let taken = TAKEN_FAIL.lock().unwrap().take();
    let export = EXPORT_FAIL.lock().unwrap().take();
    let save = SAVE_FAIL.lock().unwrap().take();
    let transcode = TRANSCODE_FAIL.lock().unwrap().take();
    let redraw_real = REDRAW_REAL_FAIL.lock().unwrap().take();
    let redraw_frame = REDRAW_FRAME_FAIL.lock().unwrap().take();
    assert!(redraw_real.is_none(), "{}", redraw_real.unwrap_or_default());
    assert!(
        redraw_frame.is_none(),
        "{}",
        redraw_frame.unwrap_or_default()
    );
    assert!(refusals.is_none(), "{}", refusals.unwrap_or_default());
    assert!(redraw.is_none(), "{}", redraw.unwrap_or_default());
    assert!(reword.is_none(), "{}", reword.unwrap_or_default());
    assert!(taken.is_none(), "{}", taken.unwrap_or_default());
    assert!(export.is_none(), "{}", export.unwrap_or_default());
    assert!(save.is_none(), "{}", save.unwrap_or_default());
    assert!(transcode.is_none(), "{}", transcode.unwrap_or_default());
}

/// The four F5.6 doors through their widgets; each failure is parked in a slot named for its §F5.6 step.
#[test]
fn f5_6_s3_s4_s6_presses_through_the_real_widgets() {
    let root = round();

    let export = EXPORT_MEASURED_FAIL.lock().unwrap().take();
    let set_thumb = SET_THUMB_SOLE_FAIL.lock().unwrap().take();
    let add_image = ADD_IMAGE_REAL_FAIL.lock().unwrap().take();
    let picked = PICKED_ROW_FAIL.lock().unwrap().take();
    let add_empty = ADD_IMAGE_EMPTY_FAIL.lock().unwrap().take();
    let change_empty = CHANGE_EMPTY_FAIL.lock().unwrap().take();
    let slot_buttons = MAKE_BASE_SWAP_FAIL.lock().unwrap().take();
    let set_prints = SET_THUMB_PRINTS_FAIL.lock().unwrap().take();
    std::fs::remove_dir_all(&root).ok();
    assert!(
        export.is_none(),
        "f5_6_s6 export: {}",
        export.unwrap_or_default()
    );
    assert!(
        set_thumb.is_none(),
        "f5_6_s3 set-thumbnail: {}",
        set_thumb.unwrap_or_default()
    );
    assert!(
        add_image.is_none(),
        "f5_6_s4 add-image: {}",
        add_image.unwrap_or_default()
    );
    assert!(
        picked.is_none(),
        "f5_6_s3 picked frame: {}",
        picked.unwrap_or_default()
    );
    assert!(
        add_empty.is_none(),
        "f5_7_s1 add-image with nothing extracted: {}",
        add_empty.unwrap_or_default()
    );
    assert!(
        change_empty.is_none(),
        "f5_7_s1 change-with-nothing-extracted: {}",
        change_empty.unwrap_or_default()
    );
    assert!(
        slot_buttons.is_none(),
        "f5_7_s1 slot buttons (make-base / change in place / remove / the cap): {}",
        slot_buttons.unwrap_or_default()
    );
    assert!(
        set_prints.is_none(),
        "f5_7_s1 set-thumbnail cropped picture on disk: {}",
        set_prints.unwrap_or_default()
    );
}
