//! Shared helpers for the integration tests.

use adw::prelude::*;
use gtk4 as gtk;
pub mod fake;
pub mod fit_geometry;
pub mod params;
pub mod params_narrate;
pub mod params_produce;
pub mod real_input;
pub use fake::{dead_port, Fake, Reply, Seen};
use naivepost::{
    cut::{Cut, Fx, Seg},
    edges::AlignedWord,
    project::Source,
    shell::Page,
    timeline::Recording,
    ui,
};

pub fn status_text(window: &adw::ApplicationWindow) -> String {
    ui::find_status(window.upcast_ref())
        .expect("the shell has a status line")
        .text()
        .to_string()
}

/// Every row of all five pages, so uniqueness is checked against the whole catalogue.
pub fn all_rows() -> Vec<params::Param> {
    params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .chain(crate::common::params_narrate::rows())
        .chain(params::produce())
        .collect()
}

/// A directory under the temp dir no other test run shares; `tag` names the test that made it.
pub fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("naivepost-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

pub fn temp_dir_created(tag: &str) -> std::path::PathBuf {
    let dir = temp_dir(tag);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// [`temp_dir`] without wiping it first, for a test that reads what another check left there.
pub fn temp_dir_noclean(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("naivepost-test-{}-{tag}", std::process::id()))
}

/// [`temp_dir`] with a per-call counter after `tag`, so the same tag twice gets two folders; exists on return.
pub fn temp_dir_tagged(tag: &str) -> std::path::PathBuf {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "naivepost-{tag}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

pub fn fixture_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo.naivepost")
}

/// The demo project copied into `into`: tests run side by side, so none may write into `fixtures/`.
pub fn copy_fixture(into: &std::path::Path) {
    copy_dir(&fixture_dir(), into);
}

fn copy_dir(from: &std::path::Path, into: &std::path::Path) {
    std::fs::create_dir_all(into).expect("folder exists");
    for entry in std::fs::read_dir(from).expect("folder readable") {
        let entry = entry.expect("an entry");
        let target = into.join(entry.file_name());
        if entry.file_type().expect("a file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("file copied");
        }
    }
}

/// Shorter than §1's 3 s, since a suite may not sleep three seconds.
pub const WATCHDOG_TEST_LIMIT: std::time::Duration = std::time::Duration::from_millis(300);

/// `$XDG_CONFIG_HOME` and `$XDG_DATA_HOME` of the caller's own: process-wide, and the watcher starts once per process.
/// `config_dir` is made first: `settings::write_hang_dump` only forces 0700 on a folder it creates itself.
pub fn watchdog_paths(tag: &str) -> naivepost::settings::Paths {
    let dir = temp_dir_tagged(&format!("sec03wd-{tag}"));
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    std::env::set_var("XDG_DATA_HOME", &dir);
    naivepost::settings::from_environment().expect("an absolute XDG_CONFIG_HOME is a config home")
}

pub fn hang_dumps(paths: &naivepost::settings::Paths) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(&paths.config_dir) else {
        return Vec::new();
    };
    let mut files: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        // A `.part` is a dump still being written.
        .filter(|path| {
            path.file_name()
                .map(|name| {
                    let name = name.to_string_lossy();
                    name.starts_with("hang-") && !name.ends_with(".part")
                })
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    files
}

/// At most 64 ready turns of the main context, never blocking.
pub fn settle() {
    // A Settings Test lands its verdict through the loop, so a settle after a press waits for it.
    assert!(
        naivepost::ui::settings::wait_for_tests(WAIT_LIMIT),
        "a Settings Test did not answer within {WAIT_LIMIT:?}"
    );
    let context = glib::MainContext::default();
    for _ in 0..64 {
        if !context.iteration(false) {
            break;
        }
    }
}

/// Generous: on a busy machine a timer, a thread or a child process takes longer.
pub const WAIT_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

pub fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + WAIT_LIMIT;
    while !done() {
        assert!(
            std::time::Instant::now() < deadline,
            "waited {WAIT_LIMIT:?}, and {what} never happened"
        );
        if !context.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

/// The window log's last line other than the autosave's and the settings dialog's, which land on real time.
pub fn last_log() -> Option<String> {
    ui::window_logs().into_iter().rev().find(|line| {
        line != naivepost::project_autosave::SAVED_STATUS && !line.contains("settings saved to ")
    })
}

/// Writes an executable script through a child process: a write handle that a fork on another thread inherits
/// makes running it fail with "Text file busy".
pub fn write_script(
    path: impl AsRef<std::path::Path>,
    body: impl AsRef<[u8]>,
) -> std::io::Result<()> {
    use std::io::Write;
    let path = path.as_ref();
    let mut child = std::process::Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .expect("a piped stdin")
        .write_all(body.as_ref())?;
    let status = child.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "writing {} failed: {status}",
            path.display()
        )))
    }
}

/// Moves this program into a working directory of its own, once: programs side by side would share one `cut.json`.
pub fn pin_private_cwd() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::env::set_current_dir(temp_dir_created("cwd")).expect("a private working directory");
    });
}

thread_local! {
    /// Dropped before the next check: a closed GTK window is not destroyed and its names stay parented.
    pub static LAST_WINDOW: std::cell::RefCell<Option<adw::ApplicationWindow>> =
        const { std::cell::RefCell::new(None) };
}

pub fn hold_last_window(window: adw::ApplicationWindow) {
    LAST_WINDOW.with(|cell| *cell.borrow_mut() = Some(window));
}

pub fn release_last_window() {
    LAST_WINDOW.with(|cell| {
        if let Some(old) = cell.borrow_mut().take() {
            old.close();
        }
    });
    settle();
}

pub fn find_named(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    fn walk(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if widget.widget_name() == name {
            return Some(widget.clone());
        }
        for child in widget.observe_children().iter::<glib::Object>() {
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
    walk(window.upcast_ref(), name)
}

pub fn widget_in(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    fn walk(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if node.widget_name() == name {
            return Some(node.clone());
        }
        if let Some(child) = node.first_child() {
            let mut cursor = Some(child);
            while let Some(current) = cursor {
                if let Some(found) = walk(&current, name) {
                    return Some(found);
                }
                cursor = current.next_sibling();
            }
        }
        None
    }
    walk(window.upcast_ref(), name)
}

pub fn seg(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        ..Default::default()
    }
}

pub fn seg_cam(s: f64, e: f64, cam: i32) -> naivepost::cut::Seg {
    naivepost::cut::Seg {
        s,
        e,
        cam,
        ..Default::default()
    }
}

/// Held while a scenario re-points the process-wide settings env and `cwd`; a poisoned lock is taken anyway.
pub fn scenario_lock() -> &'static std::sync::Mutex<()> {
    static SCENARIO: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    SCENARIO.get_or_init(|| std::sync::Mutex::new(()))
}

/// A clip with the camera layer down (no drawing).
pub fn clip(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        cam: 0,
        ..Default::default()
    }
}

pub fn fx(kind: &str, t: f64, dur: f64) -> Fx {
    Fx {
        kind: kind.into(),
        t,
        dur,
        ..Default::default()
    }
}

/// The session filmed 0–120 as one take.
pub fn tape() -> Vec<Recording> {
    vec![Recording {
        base: "session-tape".to_string(),
        start: 0.0,
        end: 120.0,
    }]
}

pub fn footage(path: &str) -> Source {
    Source {
        path: path.to_string(),
        footage: true,
        narrator: 0,
        sepvoice: false,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    }
}

pub fn click(window: &adw::ApplicationWindow, name: &str) {
    ui::line_step_button(window, name)
        .unwrap_or_else(|| panic!("the Cut page drew no clickable {name}"))
        .emit_by_name::<()>("clicked", &[]);
    settle();
}

/// Three 20 s clips: every sum on them is exact in binary.
pub fn three_clips() -> Vec<(u32, f64)> {
    vec![(1u32, 20.0), (2u32, 20.0), (3u32, 20.0)]
}

/// Clip 1 = 0–10, clip 2 = 10–20, clip 3 = 20–30.
pub fn three_clips_cut() -> naivepost::cut::Cut {
    naivepost::cut::Cut {
        segs: vec![
            naivepost::cut::Seg {
                s: 0.0,
                e: 10.0,
                cam: 0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: 10.0,
                e: 20.0,
                cam: 0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: 20.0,
                e: 30.0,
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}
/// A row from the Prepare and Cut lists only.
pub fn row(id: &str) -> params::Param {
    let mut found = params::prepare()
        .into_iter()
        .chain(params::cut())
        .filter(|row| row.id == id)
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "{id} catalogued {} times", found.len());
    found.pop().unwrap()
}

pub fn widget(window: &adw::ApplicationWindow, name: &str) -> gtk::Widget {
    ui::find_source_widget(window, name).unwrap_or_else(|| panic!("the Cut page drew no {name}"))
}

pub fn entry(window: &adw::ApplicationWindow, name: &str) -> gtk::Entry {
    widget(window, name)
        .downcast::<gtk::Entry>()
        .unwrap_or_else(|_| panic!("`{name}` is an Entry"))
}

/// A window on the Cut page with `seeded` as its review cut and history open over it.
pub fn cut_page(app: &adw::Application, seeded: &Cut) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock)"
    );
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    ui::reopen_history_on(seeded);
    ui::seed_review_cut(seeded);
    ui::refresh_effects_lane(&window);
    settle();
    window
}

pub fn word(text: &str, s: f64, e: f64) -> AlignedWord {
    AlignedWord {
        word: text.into(),
        s,
        e,
    }
}

pub fn anywhere(id: &str) -> params::Param {
    let found = all_rows()
        .into_iter()
        .filter(|row| row.id == id)
        .collect::<Vec<_>>();
    assert!(!found.is_empty(), "{id} catalogued nowhere");
    found.into_iter().next().unwrap()
}

pub const EPS: f64 = 1e-9;

pub fn assert_close(asked: &str, got: f64, want: f64) {
    assert!((got - want).abs() < EPS, "{asked}: got {got}, want {want}");
}

pub fn assert_close_nano(what: &str, got: f64, want: f64) {
    assert!(
        (got - want).abs() < 1e-9,
        "{what}: got {got}, want {want} (±1e-9)"
    );
}

pub fn cut_button(window: &adw::ApplicationWindow, name: &str) -> gtk::Button {
    ui::line_step_button(window, name).unwrap_or_else(|| panic!("the Cut page drew no {name}"))
}

pub fn cut_button_carries(window: &adw::ApplicationWindow, name: &str) -> gtk::Button {
    ui::line_step_button(window, name).unwrap_or_else(|| panic!("the Cut page carries {name}"))
}

pub fn narrate_button(window: &adw::ApplicationWindow, name: &str) -> gtk::Button {
    widget_in(window, name)
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .unwrap_or_else(|| panic!("the Narrate page carries {name}"))
}

pub fn project_tree(tag: &str) -> (std::path::PathBuf, naivepost::layout::Tree) {
    let root = temp_dir(tag);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    (root, naivepost::layout::Tree::new(&dir).unwrap())
}

pub fn produce_project() -> naivepost::project::Project {
    naivepost::project::Project {
        sources: vec![naivepost::project::Source {
            path: "/media/take.mp4".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub fn read_tree(t: &naivepost::layout::Tree) -> String {
    std::fs::read_to_string(t.dir().join(naivepost::project::PROJECT_FILE)).unwrap()
}

pub fn read_file_text(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

pub fn source_row(path: &str, footage: bool, narrator: u32) -> naivepost::project::Source {
    naivepost::project::Source {
        path: path.into(),
        footage,
        narrator,
        ..Default::default()
    }
}

pub fn session_row(
    start: f64,
    end: f64,
    source: &str,
    who: &str,
    text: &str,
) -> naivepost::textfmt::SessionLine {
    naivepost::textfmt::SessionLine {
        start,
        end,
        source: source.into(),
        who: who.into(),
        text: text.into(),
    }
}

pub fn produce_cues_for_test(languages: Vec<String>) -> naivepost::produce_exec::Cues {
    naivepost::produce_exec::Cues {
        languages,
        ..Default::default()
    }
}

pub fn produce_row(id: &str) -> String {
    params::produce()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| panic!("{} is catalogued in §10's Produce rows", id))
        .spelled
}

pub fn entry_span(s: f64, e: f64, text: &str) -> naivepost::narration::Entry {
    naivepost::narration::Entry {
        s,
        e,
        text: text.to_string(),
        ..Default::default()
    }
}

pub fn entry_span_default(s: f64, e: f64, text: &str) -> naivepost::narration::Entry {
    naivepost::narration::Entry {
        s,
        e,
        text: text.to_string(),
        ..Default::default()
    }
}

pub fn entry_at(s: f64, e: f64, at: f64, text: &str) -> naivepost::narration::Entry {
    naivepost::narration::Entry {
        s,
        e,
        at,
        text: text.to_string(),
        ..Default::default()
    }
}

/// [`cut_page`] without the effects-lane repaint.
pub fn cut_page_unpainted(app: &adw::Application, seeded: &Cut) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock)"
    );
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    ui::reopen_history_on(seeded);
    ui::seed_review_cut(seeded);
    settle();
    window
}

/// [`cut_page_unpainted`] with a settle before the seeding too.
pub fn cut_page_settled_first(app: &adw::Application, seeded: &Cut) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock)"
    );
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    ui::reopen_history_on(seeded);
    ui::seed_review_cut(seeded);
    settle();
    window
}

pub fn label_text(window: &adw::ApplicationWindow, name: &str) -> String {
    widget(window, name)
        .downcast::<gtk::Label>()
        .unwrap_or_else(|_| panic!("`{name}` is a Label"))
        .text()
        .to_string()
}

pub fn find_in(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if node.widget_name() == name {
        return Some(node.clone());
    }
    let mut child = node.first_child();
    while let Some(current) = child {
        if let Some(found) = find_in(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

/// The fake audio.cpp of this process: `/v1/models` names the models Prepare needs, any other path answers `{}`.
/// §S5: ▶ asks the server before any stage runs.
pub fn fake_audio_server() -> String {
    audio_fake().url()
}

fn audio_fake() -> &'static Fake {
    static AUDIO: std::sync::OnceLock<Fake> = std::sync::OnceLock::new();
    AUDIO.get_or_init(|| {
        Fake::answering(|seen| {
            if seen.path.contains("/v1/models") {
                AUDIO_MODELS.into()
            } else {
                "{}".into()
            }
        })
    })
}

pub const AUDIO_MODELS: &str =
    r#"{"data":[{"id":"qwen3-asr","task":"asr"},{"id":"sortformer-diar","task":"diar"}]}"#;

/// Rewrites the settings' LLM address: the next ask dials what the file says now.
pub fn point_llm_at(url: &str) -> String {
    let paths = naivepost::settings::from_environment().expect("settings folder");
    let mut conf = naivepost::settings::read(&paths).expect("settings read back");
    conf.server = url.to_string();
    naivepost::settings::save(&paths, &conf).expect("new address written");
    url.to_string()
}

pub fn serve_fake_audio() {
    unsafe {
        std::env::remove_var("AUDIOCPP_SERVER");
        std::env::remove_var("NAIVEPOST_TTS_URL");
    }
    let config = std::env::temp_dir().join(format!("np-audio-cfg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&config);
    let paths = naivepost::settings::Paths {
        config_dir: config.join("naivepost"),
        data_dir: config.join("data"),
    };
    let mut conf = naivepost::settings::Conf::default();
    conf.audio_server = fake_audio_server();
    naivepost::settings::save(&paths, &conf).expect("the conf points at the fake server");
    unsafe { std::env::set_var("XDG_CONFIG_HOME", &config) };
}

pub fn audio_asked(path: &str) -> bool {
    audio_fake()
        .seen()
        .iter()
        .any(|seen| seen.path.contains(path))
}

pub fn tree_in(tag: &str) -> (std::path::PathBuf, naivepost::layout::Tree) {
    let root = temp_root(tag);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    (root, naivepost::layout::Tree::new(&dir).unwrap())
}

/// Distinct per call: a root shared by tag would be wiped by a sibling test while another still writes into it.
pub fn temp_root(tag: &str) -> std::path::PathBuf {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("np-tree-{}-{tag}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn cut_page_empty(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    ui::reopen_history_on(&Cut::default());
    settle();
    window
}

/// One GTK application per test binary (`gio` refuses a second `run_with_args`): `checks` runs once, then the
/// app quits; a later call finds `ONCE` used and returns.
pub fn one_app_round(checks: impl FnOnce(&adw::Application) + 'static) {
    // A test run by hand gets what `just test` sets: nothing it starts may be heard.
    unsafe {
        std::env::set_var("PULSE_SERVER", "unix:/nonexistent");
        std::env::set_var("PIPEWIRE_REMOTE", "nonexistent");
    }
    naivepost::ui::cut_view::hold_open_zoom_for_test(true);
    static ONCE: std::sync::Once = std::sync::Once::new();
    let checks = std::rc::Rc::new(std::cell::RefCell::new(Some(checks)));
    ONCE.call_once(move || {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        let take = checks.clone();
        // `connect_activate` wants an `Fn`, so the one-shot lives in a cell that empties itself.
        app.connect_activate(move |app| {
            if let Some(round) = take.borrow_mut().take() {
                round(app);
            }
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}

pub fn session_tree_of(root: &std::path::Path) -> naivepost::layout::Tree {
    let dir = naivepost::startup::session_dir(root);
    std::fs::create_dir_all(&dir).expect("session folder created");
    naivepost::layout::Tree::new(&dir).expect("the session folder is a project tree")
}

/// A Cut-page window over the fixture; asserts its footage row, without which `shell::lock` keeps the Cut tab shut.
pub fn cut_window_with_footage(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock) and this would \
         test the wrong page"
    );
    let window = ui::build_window(app, &model, "Prepare");
    size_to_minimum(&window);
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(
        ui::state(&window).page,
        Page::Cut,
        "the Cut page is showing"
    );
    wait_for_stable_layout(&window);
    window
}

/// Gives a window §1's minimum size for real and waits for GTK's layout at it (a `size_allocate` box is undone at
/// the next frame).
pub fn size_to_minimum(window: &adw::ApplicationWindow) {
    let (w, h) = (
        naivepost::shell::WINDOW_MIN_W,
        naivepost::shell::WINDOW_MIN_H,
    );
    window.set_default_size(w, h);
    window.present();
    wait_for_stable_layout(window);
    // The X window is checked: without a window manager GTK keeps a 5 px resize border inside it on every side.
    let surface = window.surface().expect("a presented window has a surface");
    assert_eq!(
        (surface.width(), surface.height()),
        (w, h),
        "the window laid out at another size than §1's minimum: its content asks for more"
    );
}

/// Paints in a row with every widget unmoved before a layout counts as settled (Xvfb takes two to three).
const STABLE_PAINTS: u32 = 3;

/// Runs the main loop until [`STABLE_PAINTS`] paints in a row leave every box unchanged; fails after [`WAIT_LIMIT`].
pub fn wait_for_stable_layout(window: &adw::ApplicationWindow) {
    let clock = window
        .frame_clock()
        .expect("a presented window has a frame clock");
    let paints = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let counter = paints.clone();
    let handler = clock.connect_after_paint(move |_| counter.set(counter.get() + 1));
    let (mut seen, mut same, mut last) = (0, 0, None);
    window.queue_draw();
    wait_until("the window's layout came to rest", || {
        if paints.get() == seen {
            return false;
        }
        seen = paints.get();
        let now = boxes(window.upcast_ref(), window.upcast_ref(), Vec::new());
        if last.as_ref() == Some(&now) {
            same += 1;
        } else {
            same = 1;
            last = Some(now);
        }
        // A frame is only painted when something asks for one; ask, so a layout at rest is seen to stay so.
        window.queue_draw();
        same >= STABLE_PAINTS
    });
    clock.disconnect(handler);
}

fn boxes(root: &gtk::Widget, widget: &gtk::Widget, mut out: Vec<[i32; 4]>) -> Vec<[i32; 4]> {
    if widget.is_mapped() {
        if let Some(r) = widget.compute_bounds(root) {
            out.push([r.x(), r.y(), r.width(), r.height()].map(|v| v.round() as i32));
        }
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        out = boxes(root, &c, out);
        child = c.next_sibling();
    }
    out
}

/// A narration entry spoken from halfway through its span.
pub fn entry_at_mid(s: f64, e: f64, text: &str) -> naivepost::narration::Entry {
    naivepost::narration::Entry {
        s,
        e,
        at: 0.5,
        text: text.into(),
        ..Default::default()
    }
}

/// An envelope of `total` seconds, silent at `room` except in these spans.
pub fn wave(total: f64, spans: &[(f64, f64, u8)], hz: f64, room: u8) -> naivepost::wave::Wave {
    let mut peaks = vec![room; (total * hz) as usize];
    for (start, end, level) in spans {
        peaks[(start * hz) as usize..(end * hz) as usize].fill(*level);
    }
    naivepost::wave::Wave {
        hz,
        chans: vec![peaks],
    }
}

pub fn call(name: &str, args: &str) -> naivepost::exchanges::ToolCall {
    naivepost::exchanges::ToolCall {
        name: name.to_string(),
        args: args.to_string(),
        result: String::new(),
    }
}

/// The Firefox the program would find with an empty box; a machine without one fails here.
pub fn firefox() -> std::path::PathBuf {
    naivepost::web_browser::firefox_path("")
        .expect("a firefox to drive (firefox-esr in the build container)")
}

/// A local web server for the browser checks: pages by path (changeable while it runs), `/slow` silent for 30 s,
/// anything else 404; one thread per connection.
pub struct Site {
    fake: Fake,
    pages: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
}

impl Site {
    pub fn start() -> Site {
        let pages: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>> = Default::default();
        let served = std::sync::Arc::clone(&pages);
        let fake = Fake::answering(move |seen| {
            if seen.path == "/slow" {
                return Reply::hang_up().after(std::time::Duration::from_secs(30));
            }
            let route = seen.path.split('?').next().unwrap_or("/");
            let found = served
                .lock()
                .expect("the page table")
                .iter()
                .find(|(at, _)| at == route)
                .map(|(_, body)| body.clone());
            match found {
                Some(body) => Reply::ok(body),
                None => Reply::status(404, ""),
            }
            .typed("text/html; charset=utf-8")
        });
        Site { fake, pages }
    }

    pub fn set(&self, path: &str, body: impl Into<String>) {
        let mut pages = self.pages.lock().expect("the page table");
        pages.retain(|(at, _)| at != path);
        pages.push((path.to_string(), body.into()));
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.fake.url())
    }
}

/// Turns on `stop_legs`' process-wide describe flags (in the stage, a restart armed).
pub fn describe_flags_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Lets every worker the window handed work to land (§03-shell §1).
pub fn settle_workers() {
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the window's workers did not land within a minute"
    );
}

/// A silent mono 16 kHz wav of `seconds`, real enough for §F1.11's envelope reader.
pub fn silent_wav_bytes(seconds: f64) -> Vec<u8> {
    let data = vec![0u8; (seconds * 16_000.0) as usize * 2];
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // one channel
    out.extend_from_slice(&16_000u32.to_le_bytes());
    out.extend_from_slice(&32_000u32.to_le_bytes()); // bytes per second
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

pub fn respelling_llm() -> Fake {
    Fake::answering(|seen| respelled_rows_answer(&seen.body).into())
}

/// A fix ask's own rows, each text replaced by "respelled line n"; an ask with no rows gets an empty answer.
pub fn respelled_rows_answer(body: &str) -> String {
    let sent: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let user: String = sent["messages"]
        .as_array()
        .and_then(|messages| {
            messages
                .iter()
                .rev()
                .find(|message| message["role"].as_str() == Some("user"))
        })
        .and_then(|message| message["content"].as_array())
        .map(|parts| {
            parts
                .iter()
                .filter_map(|part| part["text"].as_str())
                .collect::<Vec<&str>>()
                .join("\n")
        })
        .unwrap_or_default();
    let rows: Vec<String> = naivepost::fix_transcripts::answered_rows(&user)
        .iter()
        .enumerate()
        .map(|(index, row)| {
            format!(
                "{:.2}\t{:.2}\t{}\trespelled line {}",
                row.start,
                row.end,
                row.speaker,
                index + 1
            )
        })
        .collect();
    serde_json::json!({ "choices": [ { "message": { "content": rows.join("\n") } } ] }).to_string()
}

/// Points a folder variable at a place never the person's own: `NAIVEPOST_TEST_<NAME>` when `just test` set it,
/// else a folder under the temp dir.
pub fn park_env(name: &str) {
    let own = std::env::var(format!("NAIVEPOST_TEST_{name}"))
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            std::env::temp_dir()
                .join("naivepost-tests-parked")
                .join(name.to_lowercase())
                .to_string_lossy()
                .into_owned()
        });
    let _ = std::fs::create_dir_all(&own);
    std::env::set_var(name, own);
}

/// Where the band draws the first mark `pick` accepts, in the band's pixels, after a repaint.
pub fn band_mark(
    window: &adw::ApplicationWindow,
    pick: impl Fn(&naivepost::ui::cut_band_marks::Mark) -> bool,
) -> Option<naivepost::ui::cut_band_marks::Placed> {
    ui::cut_view::repaint_page(window);
    settle();
    naivepost::ui::cut_band_marks::placed_on()
        .into_iter()
        .find(|placed| pick(&placed.mark))
}

/// A click on the band through its own click gesture (its release answers a mark's press).
pub fn band_click(x: f64, y: f64) {
    let gesture = ui::window::band_line_gesture_for_test().expect("the band takes clicks");
    gesture.emit_by_name::<()>("released", &[&1i32, &x, &y]);
    settle();
}

pub fn click_effect_cross(window: &adw::ApplicationWindow, index: usize) {
    let cross = band_mark(
        window,
        |mark| matches!(mark, naivepost::ui::cut_band_marks::Mark::EffectCross(i) if *i == index),
    )
    .unwrap_or_else(|| {
        panic!(
            "effect #{index} has no ✕ on the band: {:?}",
            naivepost::ui::cut_band_marks::placed_on()
        )
    });
    band_click(cross.x, cross.y);
}

/// The effects the band's lane shows as a bar or a badge: their indices in the cut's `fx`, in band order.
pub fn effects_on_band(window: &adw::ApplicationWindow) -> Vec<usize> {
    use naivepost::ui::cut_band_marks::Mark;
    ui::cut_view::repaint_page(window);
    settle();
    naivepost::ui::cut_band_marks::placed_on()
        .into_iter()
        .filter_map(|placed| match placed.mark {
            Mark::Bar(index) | Mark::Effect(index) => Some(index),
            _ => None,
        })
        .collect()
}

/// A render stamp's input for one camera that never moved.
pub static NO_ROWS: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
pub static NO_SHIFT: std::collections::BTreeMap<String, f64> = std::collections::BTreeMap::new();

pub trait CallOf {
    fn of(&self, model: &str) -> Option<&naivepost::model_calls::Call>;
}

impl CallOf for naivepost::model_calls::Summary {
    fn of(&self, model: &str) -> Option<&naivepost::model_calls::Call> {
        self.calls.iter().find(|call| call.model == model)
    }
}

pub trait TakeWav {
    fn wav(&self) -> Option<&std::path::Path>;
}

impl TakeWav for naivepost::narrate_tts::Outcome {
    fn wav(&self) -> Option<&std::path::Path> {
        match self {
            naivepost::narrate_tts::Outcome::Take(file) => Some(file),
            naivepost::narrate_tts::Outcome::Refused(_) => None,
        }
    }
}

/// `scenes.tsv` as describe reads it: each change's second and score; nothing for no file.
pub fn read_scenes(
    tree: &naivepost::layout::Tree,
    source: &str,
) -> Vec<naivepost::requests::SceneChange> {
    naivepost::describe::read_pixel_changes_scored(tree, source)
        .into_iter()
        .map(|(time, score)| naivepost::requests::SceneChange { time, score })
        .collect()
}

/// The band's scene for `segs` over one tape filmed 0–1000 s, nothing folded, unscrolled.
pub fn band_scene(
    segs: Vec<naivepost::cut::Seg>,
    shift: std::collections::BTreeMap<String, f64>,
    pps: f64,
) -> naivepost::ui::cut_tracks::Scene {
    naivepost::ui::cut_tracks::Scene {
        pps,
        origin: 0.0,
        segs,
        fx: Vec::new(),
        recordings: vec![naivepost::timeline::Recording {
            base: "cam0".into(),
            start: 0.0,
            end: 1000.0,
        }],
        recording_rows: Vec::new(),
        marks: Default::default(),
        folds: Vec::new(),
        selection: None,
        watched_row: None,
        row_count: 1,
        shift,
        thumbs: Vec::new(),
        line: 0.0,
    }
}

/// A render's run: the page's cut (else `cut.json`), its clip count, and "written" whenever a publish state is given.
#[allow(clippy::too_many_arguments)]
pub fn produce_run(
    page_cut: Option<naivepost::cut::Cut>,
    tree: &naivepost::layout::Tree,
    lines: Vec<naivepost::narration::Entry>,
    settings: naivepost::project::Produce,
    project: &naivepost::project::Project,
    publish: Option<naivepost::project::Publish>,
    voice: String,
) -> naivepost::produce_flow::Run {
    let cut = naivepost::produce_flow::what_is_the_cut(page_cut, tree);
    let aspect = cut.aspect.clone();
    naivepost::produce_flow::Run {
        clips: cut.segs.len(),
        publish_written: publish.is_some(),
        sources: naivepost::run::snapshot_sources(project),
        cut,
        lines,
        settings,
        publish,
        aspect,
        voice,
    }
}

/// `cut` painted by the band's own painter at 1240 px and `snapshot_lane::PPS`, over one 400 s take with one staged
/// frame and its envelope, into `out`. Returns the log sentence.
pub fn lane_png(
    cut: &naivepost::cut::Cut,
    dir: &std::path::Path,
    out: &std::path::Path,
) -> Result<String, String> {
    use naivepost::ui::cut_tracks;
    const WIDTH: i32 = 1240;
    let pps = naivepost::snapshot_lane::PPS;
    cut_tracks::allow_frame_decoding();
    naivepost::ui::cut_picture::set_snapshot_dir(dir);
    let thumb_px = cut_tracks::THUMB_DEFAULT_PX;
    let base = "session-tape";
    stage_lane_frame(dir, base, 0.0);
    if let Err(why) = naivepost::snapshot_lane::stage_envelope(dir, base) {
        eprintln!("lane picture: wave cache | {why}");
    }
    let mut scene = band_scene(
        if cut.segs.is_empty() {
            vec![naivepost::cut::Seg {
                s: 0.0,
                e: WIDTH as f64 / pps,
                ..Default::default()
            }]
        } else {
            cut.segs.clone()
        },
        Default::default(),
        pps,
    );
    scene.fx = cut.fx.clone();
    scene.recordings = vec![naivepost::timeline::Recording {
        base: base.to_string(),
        start: 0.0,
        end: 400.0,
    }];
    scene.thumbs = naivepost::snapshot_lane::staged_tree(dir)
        .ok()
        .map(|tree| vec![(base.to_string(), cut_tracks::frame_paths(&tree, base))])
        .unwrap_or_default();
    let height = cut_tracks::band_height_px(&scene, thumb_px).ceil() as i32;
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, WIDTH, height)
        .map_err(|why| format!("the lane surface: {why}"))?;
    {
        let cr = cairo::Context::new(&surface).map_err(|why| format!("the lane context: {why}"))?;
        cut_tracks::paint_at(&cr, &scene, WIDTH as f64, height as f64, thumb_px);
    }
    let mut file = std::fs::File::create(out).map_err(|why| format!("{}: {why}", out.display()))?;
    surface
        .write_to_png(&mut file)
        .map_err(|why| format!("writing the lane: {why}"))?;
    let (w, h) = naivepost::snapshot_face::png_size(out);
    Ok(format!(
        "lane painted at {} px/s: {} effect bars in {} rows, {} px tall; file {w}x{h} px on disk",
        pps,
        cut.fx.len(),
        naivepost::fx_lane::row_count(&cut.fx),
        height,
    ))
}

pub fn stage_lane_frame(
    dir: &std::path::Path,
    base: &str,
    second: f64,
) -> Option<std::path::PathBuf> {
    let tree = naivepost::snapshot_lane::staged_tree(dir).ok()?;
    naivepost::snapshot_face::seed_structured_frame(tree.dir(), base, second)
}

/// The Add press without its worker, chooser or repair: each file copied in when `copy`, then the rows (no group).
pub fn add_sources(
    project: &mut naivepost::project::Project,
    root: &std::path::Path,
    dir: &std::path::Path,
    files: &[std::path::PathBuf],
    copy: bool,
) -> Result<naivepost::add_sources::Added, String> {
    use naivepost::add_sources;
    if copy {
        std::fs::create_dir_all(dir.join("sources"))
            .map_err(|_| add_sources::NO_SOURCES_DIR.to_string())?;
        for file in files {
            add_sources::copy_one(file, dir, None)?;
        }
    }
    Ok(add_sources::add_rows_grouped(
        project, root, dir, files, copy, "",
    ))
}

/// The speed ask's message as `ui::cut_speeds_pass` builds it, with no camera rows.
pub fn speed_brief(clips: &naivepost::tools::clips::Clips) -> String {
    let lengths: Vec<(u32, f64)> = clips
        .clips()
        .iter()
        .map(|clip| (clip.n, clip.length))
        .collect();
    let captioned: Vec<(u32, usize)> = clips
        .clips()
        .iter()
        .map(|clip| (clip.n, clips.captions_of(clip.n).len()))
        .filter(|(_, count)| *count > 0)
        .collect();
    let total: f64 = lengths.iter().map(|(_, length)| length).sum();
    naivepost::speeds_ask::user_message_over(&lengths, &captioned, total, &[])
}

/// A caption's `(box_px, size, lines)` as the preview draws it: its box and the shared fitter over its size.
pub fn caption_layout(
    effect: &naivepost::cut::Fx,
    fit: (f64, f64),
) -> ((f64, f64, f64, f64), f64, Vec<String>) {
    let box_px = naivepost::ui::cut_preview_caption::box_of(effect, fit);
    let (size, lines) = naivepost::fx_text::fit(&effect.text, box_px.2, box_px.3);
    (box_px, size, lines)
}

pub fn write_events(
    events: &[naivepost::textfmt::FrameEvent],
    path: &std::path::Path,
) -> Result<(), String> {
    let rows: String = events
        .iter()
        .map(|event| {
            format!(
                "{}\n",
                naivepost::textfmt::event_row(event.start, event.end, &event.text)
            )
        })
        .collect();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|why| why.to_string())?;
    }
    std::fs::write(path, rows).map_err(|why| why.to_string())
}

pub fn project_dirs(tree: &naivepost::layout::Tree) {
    for rel in [
        "sources",
        "stems",
        "prepare/inputs/frames",
        "prepare/describe",
        "prepare/transcript",
        "cache/llm",
        "cache/waves",
        "cache/edges",
        "cache/svg",
        "cut",
        "narrate/tts",
        "narrate/samples",
        "produce/clips",
        "produce/publish",
        "llm",
    ] {
        std::fs::create_dir_all(tree.dir().join(rel)).expect("a project folder");
    }
}

/// The `-filter_complex` a clip's real encode sends.
pub fn audio_graph(
    clip: &naivepost::produce_render::Clip,
    settings: &naivepost::project::Produce,
) -> String {
    let argv = naivepost::produce_render::encode_command_with(
        clip,
        settings,
        &[("video", Some("/tmp/clip.mp4"))],
        None,
        std::path::Path::new("/tmp/out.mkv"),
        false,
        0.0,
    );
    argv.windows(2)
        .filter(|pair| pair[0] == "-filter_complex")
        .map(|pair| pair[1].clone())
        .collect()
}

/// A fake sd.cpp: `POST /sdcpp/v1/img_gen` answers a job id, any other request answers it done with `png`.
pub fn fake_sd(png: Vec<u8>) -> Fake {
    let done = serde_json::json!({
        "id": "job-7",
        "status": "done",
        "result": { "images": [ { "b64_json": naivepost::checks::base64(&png) } ] },
    })
    .to_string();
    Fake::answering(move |seen| {
        if seen.line() == "POST /sdcpp/v1/img_gen" {
            r#"{"id":"job-7"}"#.into()
        } else {
            done.as_str().into()
        }
    })
}
