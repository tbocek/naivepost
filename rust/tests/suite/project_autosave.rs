//! §01 §2: "marshalled every 2 s, written only when the bytes differ, flushed on window close", through `tick`
//! (what the timer calls each interval) and `window.close()`; no test waits two seconds.

use crate::common;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;

use common::{fixture_dir, settle, widget_in};
use naivepost::project::{self, Project};
use naivepost::project_autosave::{self as autosave, Tick};
use naivepost::{startup, ui};

/// The working copy is `session.naivepost` beside the root, so a tick while cwd is `rust/` would stamp the repo.
fn pin_root(tag: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("naivepost-autosave-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    root
}

fn session_dir(root: &Path) -> PathBuf {
    startup::session_dir(root)
}

fn json_of(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join(project::PROJECT_FILE)).ok()
}

/// The first tick after `install` lands (nothing on disk yet); the second is kept off by `Autosave::last_written`.
#[test]
fn sec_01_project_and_files_2_naivepostjson_s5_a_tick_writes_then_writes_only_when_bytes_differ() {
    let root = pin_root("differ");
    let dir = session_dir(&root);
    let model = Project {
        policy: naivepost::project::Policy {
            language: naivepost::project::Field {
                value: "en".to_string(),
                origin: Default::default(),
                because: None,
            },
            ..Default::default()
        },
        ..Default::default()
    };
    let session: Rc<RefCell<Project>> = Rc::new(RefCell::new(model.clone()));
    let slot = autosave::slot_for_test(&session, &dir);

    assert_eq!(
        autosave::tick(&slot),
        Tick::Wrote,
        "the first tick after a project is taken on writes it"
    );
    let first = json_of(&dir).expect("the tick wrote naivepost.json");
    assert!(
        policy_language(&first) == "en",
        "what was written is the session, not a blank: {first}"
    );

    assert_eq!(
        autosave::tick(&slot),
        Tick::Unchanged,
        "an unchanged session costs no write (§2: only when the bytes differ)"
    );
    assert_eq!(
        json_of(&dir).as_deref(),
        Some(first.as_str()),
        "a refused tick leaves the file exactly as it was"
    );

    session.borrow_mut().policy.language.value = "de".to_string();
    assert_eq!(
        autosave::tick(&slot),
        Tick::Wrote,
        "an edited session is written on the next tick"
    );
    assert!(
        json_of(&dir).is_some_and(|text| policy_language(&text) == "de"),
        "the second write carries the edit"
    );
    assert_eq!(
        autosave::tick(&slot),
        Tick::Unchanged,
        "and then settles again"
    );
}

/// `write_session_now` writes through the newest slot's marker, and still writes with no window installed.
#[test]
fn sec_01_project_and_files_2_naivepostjson_s5_a_flow_write_leaves_the_timer_nothing_to_do() {
    let root = pin_root("flow-write");
    let dir = session_dir(&root);
    let model = Project {
        policy: naivepost::project::Policy {
            language: naivepost::project::Field {
                value: "en".to_string(),
                origin: Default::default(),
                because: None,
            },
            ..Default::default()
        },
        ..Default::default()
    };
    let session: Rc<RefCell<Project>> = Rc::new(RefCell::new(model.clone()));
    // The flow's door writes through the newest slot, so the session has to be in one.
    autosave::install(Rc::clone(&session), dir.clone());
    let slot = autosave::newest_slot();

    assert!(
        autosave::write_session_now(&session.borrow(), &dir),
        "the flow's write lands"
    );
    let written = json_of(&dir).expect("naivepost.json written by the flow");
    assert!(
        policy_language(&written) == "en",
        "the flow wrote the session it was handed: {written}"
    );

    assert_eq!(
        autosave::tick(&slot),
        Tick::Unchanged,
        "the timer does not repeat a write a flow already made"
    );

    session.borrow_mut().policy.language.value = "nl".to_string();
    assert_eq!(
        autosave::tick(&slot),
        Tick::Wrote,
        "a later edit is still written"
    );
}

#[test]
fn sec_01_project_and_files_2_naivepostjson_s5_a_tick_with_no_project_installed_writes_nothing() {
    let root = pin_root("empty");
    let slot = Rc::new(RefCell::new(autosave::Ticker::default()));
    assert_eq!(autosave::tick(&slot), Tick::Nothing);
    assert!(
        json_of(&session_dir(&root)).is_none(),
        "nothing was created"
    );
}

/// The close check needs a live main loop, so it runs inside `connect_activate` and records that it got there.
static RAN_CLOSE: AtomicBool = AtomicBool::new(false);

#[test]
fn sec_01_project_and_files_2_naivepostjson_s6_closing_the_window_flushes_the_project() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            check_close_writes_the_session(app);
            RAN_CLOSE.store(true, Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    assert!(
        RAN_CLOSE.load(Ordering::SeqCst),
        "the close check never ran"
    );
}

fn check_close_writes_the_session(app: &adw::Application) {
    let root = pin_root("close");
    let dir = session_dir(&root);
    let mut model = project::load(&fixture_dir()).expect("fixture loads");
    model.policy.language.value = "en".to_string();

    let window = ui::build_window(app, &model, "Prepare");
    // Read before the loop turns: the 2 s autosave writes on its own beat.
    assert!(
        json_of(&dir).is_none(),
        "nothing has written the working copy yet: the flush, not the build, is what saves"
    );
    window.present();
    settle();
    assert!(
        widget_in(&window, "save-button").is_some(),
        "the window is the built shell, so its close hook is the real one"
    );

    // An edit the live session holds and the model the window was built with does not.
    ui::window::set_session_context("recorded in German");
    settle();

    window.close();
    settle();
    let text = json_of(&dir).expect("closing wrote naivepost.json");
    assert!(
        text.contains("recorded in German"),
        "the flush wrote the LIVE session, not the model the window was built with: {text}"
    );
}

/// A session whose bytes already match the file is still written on the way out: the close is the safety net.
#[test]
fn sec_01_project_and_files_2_naivepostjson_s6_the_close_flush_is_not_skippable() {
    let root = pin_root("flush");
    let dir = session_dir(&root);
    std::fs::create_dir_all(&dir).expect("session folder");
    let model = Project {
        policy: naivepost::project::Policy {
            language: naivepost::project::Field {
                value: "pt".to_string(),
                origin: Default::default(),
                because: None,
            },
            ..Default::default()
        },
        ..Default::default()
    };
    project::save(&model, &dir).expect("a file that already matches the session");

    let session: Rc<RefCell<Project>> = Rc::new(RefCell::new(model.clone()));
    let slot = autosave::slot_for_test(&session, &dir);
    assert_eq!(
        autosave::tick(&slot),
        Tick::Wrote,
        "install forgets the last write"
    );
    assert_eq!(
        autosave::tick(&slot),
        Tick::Unchanged,
        "so the rule itself is the one being tested"
    );
    assert!(
        autosave::flush_on_close(&model, &dir),
        "the close writes whatever the tick would have refused"
    );
}

#[test]
fn sec_01_project_and_files_2_naivepostjson_s5_the_interval_is_two_seconds() {
    assert_eq!(
        project::AUTOSAVE_INTERVAL,
        std::time::Duration::from_secs(2),
        "P.window's autosave 2 s (10 §3)"
    );
}

fn policy_language(text: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text).unwrap_or_default()["policy"]["language"]
        ["value"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}
