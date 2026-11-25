//! F0.6 Open at start: the four doors through a real launch, and the pair each leaves in `llm.conf` for the next.
//! One application, every scenario inside its `activate` (GTK allows one run per process); checks read [`SLOTS`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::common;
use adw::prelude::*;
use common::temp_dir;
use naivepost::project::{self, Project, Source};
use naivepost::settings::{self, Conf, Paths};
use naivepost::ui;

#[derive(Default, Clone)]
struct Slot {
    /// Which project the window ended up on.
    sources: Vec<String>,
    /// Carries the `>>> opening …` line naming the door.
    log: String,
    projects: BTreeMap<String, String>,
    /// The conf rendered before and after, so "remembering changed nothing" can be pinned.
    conf_before: String,
    conf_after: String,
    /// The launch folder right after the launch call: the autosave writes the session on its first beat.
    root_after_launch: Vec<String>,
}

static SLOTS: std::sync::Mutex<[Slot; 4]> = std::sync::Mutex::new([
    Slot {
        sources: Vec::new(),
        log: String::new(),
        projects: BTreeMap::new(),
        conf_before: String::new(),
        conf_after: String::new(),
        root_after_launch: Vec::new(),
    },
    Slot {
        sources: Vec::new(),
        log: String::new(),
        projects: BTreeMap::new(),
        conf_before: String::new(),
        conf_after: String::new(),
        root_after_launch: Vec::new(),
    },
    Slot {
        sources: Vec::new(),
        log: String::new(),
        projects: BTreeMap::new(),
        conf_before: String::new(),
        conf_after: String::new(),
        root_after_launch: Vec::new(),
    },
    Slot {
        sources: Vec::new(),
        log: String::new(),
        projects: BTreeMap::new(),
        conf_before: String::new(),
        conf_after: String::new(),
        root_after_launch: Vec::new(),
    },
]);

fn slot(id: usize) -> Slot {
    SLOTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()[id - 1]
        .clone()
}
fn record(id: usize, fill: impl FnOnce(&mut Slot)) {
    let mut slots = SLOTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    fill(&mut slots[id - 1]);
}

/// One distinctive recording, so which project the window shows is read off the live session.
fn plant_project(dir: &Path, marker: &str) -> PathBuf {
    std::fs::create_dir_all(dir).expect("project folder");
    let project = Project {
        sources: vec![Source {
            path: format!("project:sources/{marker}.mkv"),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    project::save(&project, dir).expect("project written");
    // On disk: a launch drops a source whose file is missing (F0.9 S3).
    let sources = dir.join("sources");
    std::fs::create_dir_all(&sources).expect("sources folder");
    std::fs::write(sources.join(format!("{marker}.mkv")), "video bytes")
        .expect("recording planted");
    dir.to_path_buf()
}

/// Built from the default so the private `unknown` keys stay whatever this build writes.
fn remembering(root: &Path, file: &Path) -> Conf {
    let mut conf = Conf::default();
    conf.projects
        .insert(root.display().to_string(), file.display().to_string());
    conf
}

/// `XDG_CONFIG_HOME`/`XDG_DATA_HOME` are process-wide, so the scenarios share one folder, one at a time.
fn config_home() -> Paths {
    let dir = std::env::temp_dir().join(format!("np-f06-conf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("config home");
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    std::env::set_var("XDG_DATA_HOME", &dir);
    settings::from_environment().expect("an absolute XDG_CONFIG_HOME is a config home")
}

fn conf_on_disk(paths: &Paths) -> Conf {
    settings::read(paths).expect("the conf reads back")
}

/// Compared rendered, not raw: a first write fills in every key the seed left at its default (§8).
fn rendered(paths: &Paths) -> String {
    settings::render(&conf_on_disk(paths))
}

fn capture(id: usize, paths: &Paths) {
    let window = ui::window::window_logs();
    let _ = window;
    record(id, |slot| {
        slot.log = ui::window::window_logs().join("\n");
        slot.projects = conf_on_disk(paths).projects.clone();
        slot.conf_after = rendered(paths);
    });
}

/// A mutex, not a thread-local: a check may land on a different worker than the one that ran the round.
#[derive(Default)]
struct ScenarioRecord {
    root: Option<PathBuf>,
}

static ROOTS: std::sync::Mutex<[ScenarioRecord; 4]> = std::sync::Mutex::new([
    ScenarioRecord { root: None },
    ScenarioRecord { root: None },
    ScenarioRecord { root: None },
    ScenarioRecord { root: None },
]);

fn note_root(id: usize, root: &Path) {
    ROOTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())[id - 1]
        .root = Some(root.to_path_buf());
}

fn root_of(id: usize) -> PathBuf {
    ROOTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())[id - 1]
        .root
        .clone()
        .unwrap_or_else(|| panic!("scenario S{id} recorded no root"))
}

/// §7 stores the `naivepost.json` inside the `.naivepost` folder; the folder is what S2 opens.
fn remembered_file(root: &Path, leaf: &str) -> String {
    root.join(leaf).join("naivepost.json").display().to_string()
}

fn launch_round() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // Windows may only be built on the thread that enters `run`; the scenarios run on it, one by one.
        let fired = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let runner = fired.clone();
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            // NON_UNIQUE keeps a test run off the session bus; every door answers inside one `activate`.
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(move |app| {
            // S1 hands its files explicitly, as gio's `connect_open` would after parsing argv.
            if !runner.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            runner.store(false, std::sync::atomic::Ordering::SeqCst);
            scenario_handed(app);
            scenario_remembered(app);
            scenario_session(app);
            scenario_blank(app);
        });
        // Ends on a timer: `run` returns when the last window closes, and these stay open to be read.
        let _ = glib::timeout_add_local(std::time::Duration::from_millis(50), {
            let app = app.clone();
            move || {
                app.quit();
                glib::ControlFlow::Break
            }
        });
        let _ = app.run_with_args::<String>(&[]);
    });
}

fn remember_sources(id: usize, app: &adw::Application, paths: &Paths) {
    let _window = app
        .active_window()
        .or_else(|| app.windows().first().cloned())
        .expect("the launch presented a window")
        .downcast::<adw::ApplicationWindow>()
        .expect("an adwaita window");
    let sources = ui::session_sources();
    record(id, |slot| slot.sources = sources);
    capture(id, paths);
}

fn scenario_handed(app: &adw::Application) {
    let root = temp_dir("f06-s1");
    std::fs::create_dir_all(&root).expect("root");
    let first = plant_project(&root.join("first.naivepost"), "first-recording");
    plant_project(&root.join("second.naivepost"), "second-recording");
    std::env::set_current_dir(&root).expect("cwd pinned");
    let paths = config_home();
    settings::save(&paths, &Conf::default()).expect("empty conf");
    record(1, |slot| slot.conf_before = rendered(&paths));
    note_root(1, &root);
    ui::window::clear_logs_for_test();
    fresh_start(app);
    let handed = vec![first, root.join("second.naivepost")];
    naivepost::ui::launch::open_at_start(app, &handed);
    remember_sources(1, app, &paths);
}

fn scenario_remembered(app: &adw::Application) {
    let root = temp_dir("f06-s2");
    std::fs::create_dir_all(&root).expect("root");
    let jan = plant_project(&root.join("jan.naivepost"), "january-recording");
    // The working copy exists too: S2 must win over S3.
    plant_project(&naivepost::startup::session_dir(&root), "working-copy");
    std::env::set_current_dir(&root).expect("cwd pinned");
    let paths = config_home();
    // §7 stores the file inside the folder: seeding the bare folder would make the launch rewrite the pair.
    settings::save(&paths, &remembering(&root, &jan.join("naivepost.json"))).expect("conf seeded");
    record(2, |slot| slot.conf_before = rendered(&paths));
    note_root(2, &root);
    ui::window::clear_logs_for_test();
    fresh_start(app);
    naivepost::ui::launch::open_at_start(app, &[]);
    remember_sources(2, app, &paths);
}

fn scenario_session(app: &adw::Application) {
    let root = temp_dir("f06-s3");
    std::fs::create_dir_all(&root).expect("root");
    // An `icons/` folder in the cwd, where the launch searches for §8's icon tree.
    std::fs::create_dir_all(root.join("icons")).expect("icons tree");
    plant_project(&naivepost::startup::session_dir(&root), "the-working-copy");
    std::env::set_current_dir(&root).expect("cwd pinned");
    let paths = config_home();
    settings::save(&paths, &Conf::default()).expect("conf with no pairs");
    note_root(3, &root);
    ui::window::clear_logs_for_test();
    fresh_start(app);
    naivepost::ui::launch::open_at_start(app, &[]);
    remember_sources(3, app, &paths);
}

fn scenario_blank(app: &adw::Application) {
    let root = temp_dir("f06-s4");
    std::fs::create_dir_all(&root).expect("root");
    std::env::set_current_dir(&root).expect("cwd pinned");
    let paths = config_home();
    settings::save(&paths, &Conf::default()).expect("conf with no pairs");
    ui::window::clear_logs_for_test();
    fresh_start(app);
    naivepost::ui::launch::open_at_start(app, &[]);
    let left: Vec<String> = std::fs::read_dir(&root)
        .expect("root readable")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    record(4, |slot| slot.root_after_launch = left);
    remember_sources(4, app, &paths);
    record(4, |slot| slot.conf_before = slot.conf_after.clone());
    // Left for the check: S4 must not have created the session folder or touched the root.
    note_root(4, &root);
}

/// S1: the desktop hands two folders and only the first opens.
#[test]
fn f0_6_s1_a_handed_folder_opens_and_is_remembered() {
    launch_round();
    let got = slot(1);
    assert_eq!(
        got.sources,
        vec!["project:sources/first-recording.mkv".to_string()],
        "only the first handed folder opens (log: {})",
        got.log
    );
    assert!(
        got.log.contains("handed by the desktop"),
        "the launch says which door answered: {}",
        got.log
    );
    // §7: the pair is keyed by the folder the launch started in, the key S2 reads with.
    let root = root_of(1);
    let expected = remembered_file(&root, "first.naivepost");
    assert_eq!(
        got.projects.get(&root.display().to_string()),
        Some(&expected),
        "the launch remembered what it opened: {:?}",
        got.projects
    );
    assert_eq!(
        got.projects.len(),
        1,
        "and nothing else: {:?}",
        got.projects
    );
}

/// Over a working copy that is also there, and re-opening it changes no byte.
#[test]
fn f0_6_s2_the_project_remembered_by_the_last_launch_opens() {
    launch_round();
    let got = slot(2);
    assert_eq!(
        got.sources,
        vec!["project:sources/january-recording.mkv".to_string()],
        "S2 opens what was remembered, not the session beside the root (log: {})",
        got.log
    );
    assert!(
        got.log.contains("remembered for this root"),
        "the launch says which door answered: {}",
        got.log
    );
    assert_eq!(
        got.conf_before, got.conf_after,
        "re-opening the remembered project rewrote nothing (§7's byte-identical save)"
    );
}

#[test]
fn f0_6_s3_the_session_beside_the_root_opens() {
    launch_round();
    let got = slot(3);
    assert_eq!(
        got.sources,
        vec!["project:sources/the-working-copy.mkv".to_string()],
        "S3 opens the working copy beside the root (log: {})",
        got.log
    );
    assert!(
        got.log.contains("the session beside the root"),
        "the launch says which door answered: {}",
        got.log
    );
    assert!(
        got.log.contains("icons from"),
        "the launch names the icon tree it found: {}",
        got.log
    );
    let root = root_of(3);
    let expected = remembered_file(&root, "session.naivepost");
    assert_eq!(
        got.projects.get(&root.display().to_string()),
        Some(&expected),
        "the session the launch opened is remembered: {:?}",
        got.projects
    );
}

#[test]
fn f0_6_s4_nothing_to_open_is_a_blank_session_and_writes_nothing() {
    launch_round();
    let got = slot(4);
    assert!(
        got.sources.is_empty(),
        "a blank session shows no sources (log: {})",
        got.log
    );
    assert!(
        got.log.contains("a blank session"),
        "the launch says which door answered: {}",
        got.log
    );
    assert!(
        got.projects.is_empty(),
        "nothing was remembered for a path that does not exist: {:?}",
        got.projects
    );
    assert_eq!(
        got.conf_before, got.conf_after,
        "and the conf kept its bytes"
    );
    // The autosave writes the session on its beat, so the folder is read right after the launch.
    assert!(
        got.root_after_launch.is_empty(),
        "the launch wrote into the folder it started from: {:?}",
        got.root_after_launch
    );
}

/// No window of an earlier scenario is still open: one that is would make this a second launch (F0.6 S5).
fn fresh_start(app: &adw::Application) {
    for window in app.windows() {
        window.close();
    }
    crate::common::settle();
}
