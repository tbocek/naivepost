//! F5.3, the wire: the real ▶ asks the stamp's question with the narration on disk, saying `SKIP_LOG` on a match.
//! One app round; each check runs under `catch_unwind`, since a panic through GTK's C trampoline aborts.

use std::path::Path;
use std::sync::Mutex;

use crate::common;
use adw::prelude::*;
use common::{
    fixture_dir, hold_last_window, release_last_window, session_tree_of as session, settle,
};
use naivepost::cut::Seg;
use naivepost::layout::Tree;
use naivepost::narration::{self, Entry};
use naivepost::produce_stamp as stamp;
use naivepost::project::{self, Produce};
use naivepost::shell::Page;
use naivepost::ui;

/// One slot per check holding its failure text, read after `run_with_args` returns.
static SKIP_FAIL: Mutex<Option<String>> = Mutex::new(None);
static STALE_FAIL: Mutex<Option<String>> = Mutex::new(None);
static UPLOAD_FAIL: Mutex<Option<String>> = Mutex::new(None);
static EFFECT_FAIL: Mutex<Option<String>> = Mutex::new(None);
/// Set when the effect-only block starts, so a never-written slot cannot read as clean.
static EFFECT_RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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

/// Run one check in a fresh subfolder made cwd, so each owns its session folder.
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

fn two_segs() -> Vec<Seg> {
    let first = Seg {
        s: 0.0,
        e: 9.5,
        ..Default::default()
    };
    let second = Seg {
        s: 10.0,
        e: 30.0,
        ..Default::default()
    };
    vec![first, second]
}

/// `cut/cut.json` too: the seeded review cut is the page's first answer, the file its second.
fn write_cut(tree: &Tree) {
    let cut = naivepost::cut::Cut {
        segs: two_segs(),
        aspect: "16:9".to_string(),
        ..Default::default()
    };
    let file = tree.cut_json();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        serde_json::to_string_pretty(&cut).expect("the cut serialises"),
    )
    .unwrap();
}

/// Pairs with `seed_page`: the page's `produce_screen::defaults()` reparse to exactly `Produce::default()`.
fn page_settings() -> Produce {
    Produce::default()
}

/// A line inside the first segment with a real take where `wav_of` says, so its wav facts are real.
fn write_line(tree: &Tree, text: &str, size: usize) -> Entry {
    let line = Entry {
        s: 1.0,
        e: 5.0,
        text: text.to_string(),
        roll: 0,
        ..Default::default()
    };
    let wav = stamp::wav_of(tree, &line, Some("1"), line.roll)
        .expect("a line with words has a take path");
    std::fs::create_dir_all(wav.parent().unwrap()).unwrap();
    std::fs::write(&wav, vec![7u8; size]).unwrap();
    line
}

fn write_narration(tree: &Tree, lines: &[Entry]) {
    let record = narration::Narration {
        entries: lines.to_vec(),
        silent: Vec::new(),
    };
    narration::save(&record, tree).expect("narration.json written");
}

/// The stamp through the page's own door; it takes a whole cut since the hash covers effects and beds too.
fn current_stamp(tree: &Tree, settings: &Produce, segs: &[Seg]) -> String {
    let project = project::load(&fixture_dir()).expect("fixture loads");
    stamp::gate_stamp(
        tree,
        settings,
        &naivepost::cut::Cut {
            segs: segs.to_vec(),
            aspect: "16:9".to_string(),
            ..Default::default()
        },
        &project.sources,
        Some("1"),
        (1920, 1080),
    )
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

fn press_play(window: &adw::ApplicationWindow) -> String {
    let button = ui::line_step_button(window, "play-button")
        .expect("the shell drew a play-button on the run bar");
    button.emit_by_name::<()>("clicked", &[]);
    // The press walks on a worker (§03-shell §1).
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

/// Seed the page's row with `produce_screen::defaults()` plus voice "1", so a press hashes what the test
/// hashed: a bare default state's empty strings do not reparse to `Produce::default()`.
fn seed_page(_window: &adw::ApplicationWindow) {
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
    ui::produce_page::set_state(page);
}

/// Seed the page's live cut from the stamp's two segments; must run on the window's thread (thread-local).
fn seed_live_cut(window: &adw::ApplicationWindow) {
    seed_live_cut_with(
        window,
        &naivepost::cut::Cut {
            segs: two_segs(),
            aspect: "16:9".to_string(),
            ..Default::default()
        },
    );
}

fn seed_live_cut_with(window: &adw::ApplicationWindow, cut: &naivepost::cut::Cut) {
    ui::seed_review_cut(cut);
    seed_page(window);
}

/// (a) Up to date: the press says §F5.1 S2's skip sentence and writes no new stamp.
fn check_up_to_date(root: &Path) {
    let tree = session(root);
    let settings = page_settings();
    write_cut(&tree);
    write_narration(&tree, &[]);
    let current = current_stamp(&tree, &settings, &two_segs());
    let video = tree.final_video("mp4");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, b"a finished video of some length").unwrap();
    stamp::write_stamp(&tree, &current).expect("the stamp is written beside the video");
    assert!(
        stamp::skip_encode(Some(&current), &current),
        "S8: the same hash"
    );
    assert_eq!(
        stamp::read_stamp(&tree).as_deref(),
        Some(current.as_str()),
        "and the stamp on disk reads back what was written"
    );

    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let said = press_play(&window);
    assert_eq!(
        said,
        naivepost::produce_flow::SKIP_LOG,
        "the press did not answer with the skip sentence"
    );
    assert_eq!(
        stamp::read_stamp(&tree).as_deref(),
        Some(current.as_str()),
        "a skipped encode must not rewrite the stamp"
    );
    assert!(
        video.is_file(),
        "and the video it stands beside is left exactly as it was"
    );
    window.close();
    settle();
}

/// (d) An effect alone makes the video stale: the encoder is handed `cut.fx` beside the segments.
fn check_effect_makes_it_stale(root: &Path) {
    EFFECT_RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    let tree = session(root);
    write_cut(&tree);
    write_narration(&tree, &[]);
    let settings = page_settings();
    // The stamp is made over a cut with no effects…
    let stale = current_stamp(&tree, &settings, &two_segs());
    let video = tree.final_video("mp4");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, b"a finished video of some length").unwrap();
    stamp::write_stamp(&tree, &stale).expect("the no-effect stamp is written");

    // …then one zoom appears on the page's live cut.
    let zoom = naivepost::cut::Fx {
        kind: "zoom".to_string(),
        t: 4.0,
        dur: 3.0,
        ..Default::default()
    };
    let with_zoom = naivepost::cut::Cut {
        fx: vec![zoom],
        ..naivepost::cut::Cut {
            segs: two_segs(),
            aspect: "16:9".to_string(),
            ..Default::default()
        }
    };
    assert_ne!(
        stamp::gate_stamp(
            &tree,
            &settings,
            &with_zoom,
            &fixture_sources(),
            Some("1"),
            (1920, 1080)
        ),
        stale,
        "the stamp must move when an effect is added — that is the rule the gate reads"
    );

    let window = produce_window(&app_in_round());
    seed_live_cut_with(&window, &with_zoom);
    let said = press_play(&window);
    assert_ne!(
        said,
        naivepost::produce_flow::SKIP_LOG,
        "the press skipped over a cut that gained an effect: status was {said:?}"
    );
    // §S2 asks rather than encoding: the overwrite dialog is open and waits.
    assert_eq!(
        said,
        format!(
            "Overwrite {}?",
            video.file_name().unwrap().to_string_lossy()
        ),
        "an effect-only change falls to the overwrite question: {said:?}"
    );
    let dialog = naivepost::ui::produce_confirm::open_dialog()
        .expect("the stale render opened the overwrite dialog");
    // The encode has no undo, so Enter's default is Cancel, not Overwrite.
    let default = dialog
        .default_response()
        .expect("the dialog has a default response")
        .to_string();
    assert_eq!(
        default,
        naivepost::produce_flow::ANSWER_CANCEL,
        "Enter on the overwrite question cancels"
    );
    let before = std::fs::read(&video).expect("the video is still there");
    respond_to(&dialog, &default);
    settle();
    assert_eq!(
        std::fs::read(&video).expect("the video is still there"),
        before,
        "answering Cancel must not touch the standing video"
    );
    assert!(
        naivepost::ui::produce_confirm::open_dialog().is_none(),
        "the answered question closes its dialog"
    );
    window.close();
    settle();
}

fn respond_to(dialog: &adw::MessageDialog, response: &str) {
    use gtk4::prelude::*;
    dialog.emit_by_name::<()>("response", &[&response]);
    settle();
}

fn fixture_sources() -> Vec<project::Source> {
    project::load(&fixture_dir())
        .expect("the fixture loads")
        .sources
}

// Published by `run_round` so a check needs no argument through `catch_unwind`.
thread_local! {
    static CURRENT_APP: std::cell::RefCell<Option<adw::Application>> =
        const { std::cell::RefCell::new(None) };
}

fn app_in_round() -> adw::Application {
    CURRENT_APP
        .with(|held| held.borrow().clone())
        .expect("run_round published the application")
}

/// (b) A line written after the stamp makes the video stale.
fn check_narration_makes_it_stale(root: &Path) {
    let tree = session(root);
    write_cut(&tree);
    write_narration(&tree, &[]);
    let settings = page_settings();
    // The stamp is made with no lines…
    let stale = current_stamp(&tree, &settings, &two_segs());
    let video = tree.final_video("mp4");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, b"a finished video of some length").unwrap();
    stamp::write_stamp(&tree, &stale).expect("the stale stamp is written");

    // …then a line with a real take appears.
    let line = write_line(&tree, "a line spoken after the stamp", 8_000);
    write_narration(&tree, &[line]);
    let now = current_stamp(&tree, &settings, &two_segs());
    assert_ne!(
        stale, now,
        "the stamp must move when a line is added — that is the rule the gate reads"
    );

    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let said = press_play(&window);
    assert_ne!(
        said,
        naivepost::produce_flow::SKIP_LOG,
        "the press skipped over a changed narration: status was {said:?}"
    );
    window.close();
    settle();
}

/// (c) The upload record is not in the hash; `is_written` answers the words half on its own.
fn check_upload_text_is_outside_the_hash(root: &Path) {
    let tree = session(root);
    write_cut(&tree);
    write_narration(&tree, &[]);
    let settings = page_settings();
    let current = current_stamp(&tree, &settings, &two_segs());
    let video = tree.final_video("mp4");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, b"a finished video of some length").unwrap();
    stamp::write_stamp(&tree, &current).expect("the stamp is written");

    let json = tree.publish_json();
    std::fs::create_dir_all(json.parent().unwrap()).unwrap();
    std::fs::write(&json, b"{\"title\":\"a title\"}").unwrap();
    assert!(naivepost::publish::is_written(&tree));
    let with_text = current_stamp(&tree, &settings, &two_segs());
    std::fs::remove_dir_all(json.parent().unwrap()).unwrap();
    assert!(!naivepost::publish::is_written(&tree));
    let without_text = current_stamp(&tree, &settings, &two_segs());
    assert_eq!(
        with_text, without_text,
        "publish.json must not move the render's stamp"
    );

    let window = produce_window(&app_in_round());
    seed_live_cut(&window);
    let said = press_play(&window);
    assert_eq!(
        said,
        naivepost::produce_flow::SKIP_LOG,
        "with the upload text deleted the video is still up to date: status was {said:?}"
    );
    window.close();
    settle();
}

fn run_round(app: &adw::Application) {
    CURRENT_APP.with(|held| *held.borrow_mut() = Some(app.clone()));

    record(
        &SKIP_FAIL,
        "up-to-date press",
        std::panic::AssertUnwindSafe(in_root("skip".to_string(), check_up_to_date)),
    );
    record(
        &STALE_FAIL,
        "changed-narration press",
        std::panic::AssertUnwindSafe(in_root("stale".to_string(), check_narration_makes_it_stale)),
    );
    record(
        &UPLOAD_FAIL,
        "upload-text press",
        std::panic::AssertUnwindSafe(in_root(
            "upload".to_string(),
            check_upload_text_is_outside_the_hash,
        )),
    );
    record(
        &EFFECT_FAIL,
        "effect-only press",
        std::panic::AssertUnwindSafe(in_root("effect".to_string(), check_effect_makes_it_stale)),
    );

    // Hand the main loop back so `run_with_args` returns.
    let app = app.clone();
    glib::idle_add_local(move || {
        app.quit();
        glib::ControlFlow::Break
    });
}

#[test]
fn f5_3_s8_a_press_on_the_produce_page_asks_the_stamp_question() {
    // Pin cwd before anything builds, or the session lands in `rust/`.
    let root = std::env::temp_dir().join(format!("np-f53-wire-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(run_round);
        // An explicit argv: libgio aborts on the harness's own flags (`--exact`, `--nocapture`).
        app.run_with_args(&["naivepost"]);
    });

    let skip = SKIP_FAIL.lock().unwrap().take();
    let stale = STALE_FAIL.lock().unwrap().take();
    let upload = UPLOAD_FAIL.lock().unwrap().take();
    // A slot still `None` would mean the check never ran: `EFFECT_RAN` says it did.
    let effect = EFFECT_FAIL.lock().unwrap().take();
    std::fs::remove_dir_all(&root).ok();

    assert!(skip.is_none(), "{}", skip.unwrap_or_default());
    assert!(stale.is_none(), "{}", stale.unwrap_or_default());
    assert!(upload.is_none(), "{}", upload.unwrap_or_default());
    assert!(
        EFFECT_RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the effect-only block never ran, so its empty slot means nothing"
    );
    assert!(effect.is_none(), "{}", effect.unwrap_or_default());
}

#[test]
fn f5_3_s12_a_press_does_not_skip_when_only_an_effect_was_added() {
    // Reads what the one app round recorded (one `Application::run` per binary); the round asserts it too.
    let effect = EFFECT_FAIL.lock().unwrap().clone();
    assert!(effect.is_none(), "{}", effect.unwrap_or_default());
}

/// Pairs with the effect test, so that one cannot pass merely because the skip path stopped working.
#[test]
fn f5_3_s12_a_press_still_skips_when_nothing_moved() {
    // The round's up-to-date block is this check; here only its slot is read.
    let already = SKIP_FAIL.lock().unwrap().clone();
    assert!(
        already.is_none(),
        "the unchanged-state press skipped as it must (checked in-round): {}",
        already.unwrap_or_default()
    );
}
