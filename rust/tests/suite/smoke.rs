//! Smoke tests: the project file round-trips, and GTK actually links and draws.

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, temp_dir};
use naivepost::project::{self, Project, Source};
use naivepost::shell::{self, Page};

#[test]
fn project_round_trip() {
    common::pin_private_cwd();
    let dir = temp_dir("roundtrip");
    let want = Project {
        sources: vec![Source {
            path: "project:sources/cam.mkv".to_string(),
            footage: true,
            narrator: 2,
            sepvoice: true,
            tracks: vec![0, 1],
            sound_off: false,
            sound_from: Vec::new(),
            group: String::new(),
            clip: false,
        }],
        policy: naivepost::project::Policy {
            language: naivepost::project::Field {
                value: "de".to_string(),
                origin: Default::default(),
                because: None,
            },
            ..Default::default()
        },
        reference_sources: true,
        context: "a lecture with two cameras".to_string(),
        ..Default::default()
    };

    project::save(&want, &dir).expect("save");
    let got = project::load(&dir).expect("load");
    std::fs::remove_dir_all(&dir).ok();

    assert_eq!(want, got);
}

#[test]
fn empty_project_file_holds_the_spec_defaults() {
    common::pin_private_cwd();
    let dir = temp_dir("defaults");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(project::PROJECT_FILE), "{}").unwrap();

    let loaded = project::load(&dir).expect("load");
    std::fs::remove_dir_all(&dir).ok();

    assert_eq!(loaded.policy.language.value, "en");
    assert!(!loaded.reference_sources);
    assert_eq!(loaded.context, "");
    assert!(loaded.sources.is_empty());
}

#[test]
fn fixture_project_loads() {
    common::pin_private_cwd();
    let loaded = project::load(&fixture_dir()).expect("fixture loads");
    assert_eq!(loaded.sources.len(), 1);
    assert!(!loaded.context.is_empty());
}

/// One GTK application per test binary (`g_application_run` claims the default main context once): the window
/// checks run in its single `activate` and record that they ran; the `#[test]`s below assert on those flags.
fn window_round() {
    common::one_app_round(|app| {
        // Each check records itself only if it got that far.
        check_four_pages(app);
        RAN_FOUR_PAGES.store(true, std::sync::atomic::Ordering::SeqCst);
        check_locked_tab(app);
        RAN_LOCKED.store(true, std::sync::atomic::Ordering::SeqCst);
        check_unlocked_tab(app);
        RAN_UNLOCKED.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

static RAN_FOUR_PAGES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_LOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_UNLOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ran(flag: &std::sync::atomic::AtomicBool, what: &str) {
    window_round();
    assert!(
        flag.load(std::sync::atomic::Ordering::SeqCst),
        "{what} never ran"
    );
}

#[test]
fn window_shows_the_four_pages() {
    common::pin_private_cwd();
    ran(&RAN_FOUR_PAGES, "the four-page check");
}

#[test]
fn clicking_a_locked_tab_bounces_and_says_why() {
    common::pin_private_cwd();
    ran(&RAN_LOCKED, "the locked-tab check");
}

#[test]
fn clicking_an_unlocked_tab_shows_its_page() {
    common::pin_private_cwd();
    ran(&RAN_UNLOCKED, "the unlocked-tab check");
}

/// Needs a real display (the justfile runs tests under `xvfb-run`).
fn check_four_pages(app: &adw::Application) {
    let model = project::load(&fixture_dir()).expect("fixture loads");
    let window = naivepost::ui::build_window(app, &model, "Prepare");
    window.present();

    let names = page_names(&window);
    let text = context_label(&window);
    assert_eq!(
        names,
        ["Prepare", "Cut", "Narrate", "Produce"],
        "page labels on screen"
    );
    assert!(
        text.contains("blockchain lecture"),
        "user context missing from the window: {text}"
    );
}

/// The click is real (`emit_clicked`) and nothing about the decision is repeated here (§00 §5).
fn check_locked_tab(app: &adw::Application) {
    // No source is marked footage, which is the state that locks Cut (§1).
    let model = Project {
        sources: vec![Source {
            path: "voice.wav".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let window = naivepost::ui::build_window(app, &model, "Prepare");
    window.present();

    // Greyed and holding the reason, but still clickable — that is how a click gets to bounce at all.
    assert!(
        naivepost::ui::tab_dimmed(&window, Page::Cut),
        "the Cut tab is greyed"
    );
    assert!(!naivepost::ui::tab_dimmed(&window, Page::Prepare));
    assert_eq!(
        naivepost::ui::tab_tooltip(&window, Page::Cut).as_deref(),
        Some(shell::CUT_LOCK),
        "tooltip = the reason"
    );

    let cut = naivepost::ui::tab_button(&window, Page::Cut).expect("a Cut tab");
    assert!(cut.is_sensitive(), "greyed, not disabled");
    cut.emit_clicked();

    let state = naivepost::ui::state(&window);
    assert_eq!(state.page, Page::Prepare, "the page did not move");
    assert_eq!(state.status, shell::CUT_LOCK, "status = the lock reason");
}

fn check_unlocked_tab(app: &adw::Application) {
    let model = project::load(&fixture_dir()).expect("fixture loads");
    let window = naivepost::ui::build_window(app, &model, "Prepare");
    window.present();

    assert!(
        !naivepost::ui::tab_dimmed(&window, Page::Cut),
        "the fixture has footage"
    );
    assert_eq!(
        naivepost::ui::tab_tooltip(&window, Page::Cut).as_deref(),
        Some(Page::Cut.tip()),
        "an unlocked tab describes its page instead"
    );

    naivepost::ui::tab_button(&window, Page::Cut)
        .expect("a Cut tab")
        .emit_clicked();
    let state = naivepost::ui::state(&window);
    assert_eq!(state.page, Page::Cut);
    assert_eq!(
        state.status, "",
        "a switch that worked has nothing to report"
    );
}

/// Depth-first; children are iterated as objects, since a `gtk::Widget` iteration asserts on a GtkConstraint.
fn widgets(root: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let mut out = vec![root.clone()];
    for child in root.observe_children().iter::<glib::Object>().flatten() {
        if let Ok(widget) = child.downcast::<gtk4::Widget>() {
            out.extend(widgets(&widget));
        }
    }
    out
}

fn labels(window: &adw::ApplicationWindow) -> Vec<String> {
    let all = widgets(&window.clone().upcast());
    all.iter()
        .filter_map(|w| {
            w.downcast_ref::<gtk4::Label>()
                .map(|l| l.text().to_string())
        })
        .collect()
}

fn page_names(window: &adw::ApplicationWindow) -> Vec<&'static str> {
    let shown = labels(window);
    Page::all()
        .map(|page| page.label())
        .into_iter()
        .filter(|page| shown.iter().any(|t| t == page))
        .collect()
}

/// The User Context as the window shows it: §04 §1 puts it in the bench's `gtk::TextView`, not a label.
fn context_label(window: &adw::ApplicationWindow) -> String {
    common::widget_in(window, "bench-text")
        .and_then(|widget| widget.downcast::<gtk4::TextView>().ok())
        .map(|editor| {
            let buffer = editor.buffer();
            buffer
                .slice(&buffer.start_iter(), &buffer.end_iter(), false)
                .to_string()
        })
        .unwrap_or_default()
}
