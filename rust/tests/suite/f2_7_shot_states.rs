//! F2.7's three pictures (`05-add.png`, `05-split.png`, `05-remove.png`), pinned by state: each check calls the
//! snapshot recipe's own `stage` and asserts on the cut, selection and status row it left.
//! One application, one `#[test]`: a second fixture in one binary races the page's process-wide slots.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::Cut;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle, status_text};

static RAN_ADD: AtomicBool = AtomicBool::new(false);
static RAN_SPLIT: AtomicBool = AtomicBool::new(false);
static RAN_REMOVE: AtomicBool = AtomicBool::new(false);
static RAN_DISTINCT: AtomicBool = AtomicBool::new(false);

fn live_segs() -> Vec<naivepost::cut::Seg> {
    ui::window_preview::newest_review_cut().segs
}

/// Fixture seconds for all three shots: two clips with a real 10 s hole (see `snapshot_verbs::seeded`).
const FIRST: (f64, f64) = (10.0, 30.0);
const SECOND: (f64, f64) = (40.0, 60.0);

/// A Cut-page window in its own temp folder, so the verb presses have a real `cut/cut.json` to write.
fn shot_window(app: &adw::Application, slug: &str) -> adw::ApplicationWindow {
    let root =
        std::env::temp_dir().join(format!("naivepost-f27-shots-{}-{slug}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(session.join("cut")).expect("a session cut folder");
    std::fs::create_dir_all(session.join("prepare")).expect("a session prepare folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    // Seeding the fixture first lets a check say what changed against it rather than against an empty page.
    ui::reopen_history_on(&fixture_cut());
    ui::seed_review_cut(&fixture_cut());
    ui::refresh_camera_rows(&window);
    settle();
    window
}

fn fixture_cut() -> Cut {
    Cut {
        segs: vec![
            naivepost::cut::Seg {
                s: FIRST.0,
                e: FIRST.1,
                cam: 0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: SECOND.0,
                e: SECOND.1,
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Footage spans kept: a verb may split a clip into pieces and keep the same footage.
fn kept(segs: &[naivepost::cut::Seg]) -> Vec<(f64, f64)> {
    segs.iter()
        .filter(|seg| seg.ins.is_empty() && seg.e > seg.s)
        .map(|seg| (seg.s, seg.e))
        .collect()
}

fn total(segs: &[naivepost::cut::Seg]) -> f64 {
    kept(segs).iter().map(|(s, e)| e - s).sum()
}

/// The fold badges drawn over the band, one `fold-button-<i>` per gap wide enough to carry a −.
fn fold_badges(window: &adw::ApplicationWindow) -> Vec<String> {
    let Some(band) = ui::fold_overlay(window) else {
        return Vec::new();
    };
    band.observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .map(|child| child.widget_name().to_string())
        .filter(|name| name.starts_with("fold-button-"))
        .collect()
}

fn button(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Button> {
    let content = window.content()?;
    find_named(content.upcast_ref(), name)?
        .downcast::<gtk::Button>()
        .ok()
}

fn find_named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = find_named(&node, name) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

/// S1: the band in the 30–40 hole becomes kept footage, and the status row says the one-row sentence.
fn check_add_shot(app: &adw::Application) {
    let window = shot_window(app, "add");
    let before = live_segs();
    assert_eq!(total(&before), 40.0, "the fixture keeps two 20 s clips");
    let dir = fixture_dir();
    let said = naivepost::snapshot_verbs::stage(&window, "05-add", &dir);
    let line = said.last().cloned().unwrap_or_default();
    println!("ADD shot status: {line}");
    assert!(
        line.starts_with("added") && line.contains('\u{21b6}'),
        "the shot's status row carries §F2.7's add sentence, got {line:?}"
    );
    assert_eq!(
        status_text(&window),
        line,
        "and the painted status row says the same thing the stage returned"
    );
    let after = live_segs();
    assert!(
        kept(&after).iter().any(|(s, e)| *s <= 32.0 && *e >= 37.0),
        "the selected stretch of the hole is now kept footage, kept = {:?}",
        kept(&after)
    );
    assert!(
        total(&after) > total(&before),
        "Add kept more than the fixture did: {} -> {}",
        total(&before),
        total(&after)
    );
    // The toolbar's own ＋ Add, fired as GTK does: Add spent the band, so §F2.7's no-band refusal proves the click
    // reached the verb.
    let add = button(&window, "add-button").expect("the Cut page carries add-button");
    add.emit_by_name::<()>("clicked", &[]);
    println!("ADD button status: {}", status_text(&window));
    assert_eq!(
        status_text(&window),
        "drag a region on a track first",
        "with nothing selected the real button gives §F2.7's no-band refusal"
    );
    window.close();
}

/// S2: borders at both ends of the band, nothing removed, the selection still up.
fn check_split_shot(app: &adw::Application) {
    let window = shot_window(app, "split");
    let before = live_segs();
    let dir = fixture_dir();
    let said = naivepost::snapshot_verbs::stage(&window, "05-split", &dir);
    let line = said.last().cloned().unwrap_or_default();
    println!("SPLIT shot status: {line}");
    assert!(
        line.starts_with("split at") && line.contains("scenes, was"),
        "the shot's status row names the borders it drew, got {line:?}"
    );
    assert!(
        line.contains("00:14") && line.contains("00:24"),
        "both ends of the band are named, since both were new borders: {line:?}"
    );
    assert!(
        ui::selection().is_some(),
        "Split leaves the selection up on purpose, so the shot can show the band between its borders"
    );
    let after = live_segs();
    assert_eq!(
        total(&after),
        total(&before),
        "| Split removes nothing: {} -> {}",
        total(&before),
        total(&after)
    );
    let edges: Vec<f64> = kept(&after).into_iter().flat_map(|(s, e)| [s, e]).collect();
    assert!(
        edges.contains(&14.0) && edges.contains(&24.0),
        "the two borders the sentence names are in the cut, edges = {edges:?}"
    );
    assert_eq!(
        kept(&after).len(),
        4,
        "one clip became two and the other stayed: {:?}",
        kept(&after)
    );
    window.close();
}

/// S3: exactly the band goes, both remainders survive, the selection clears, the new gap wears a fold badge.
fn check_remove_shot(app: &adw::Application) {
    let window = shot_window(app, "remove");
    let before = live_segs();
    let dir = fixture_dir();
    let said = naivepost::snapshot_verbs::stage(&window, "05-remove", &dir);
    let line = said.last().cloned().unwrap_or_default();
    println!("REMOVE shot status: {line}");
    assert!(
        line.starts_with("removed") && line.contains('\u{21b6}'),
        "the shot's status row is §F2.7's remove sentence, got {line:?}"
    );
    // Dropping 20–26 out of the 10–30 clip leaves two pieces, so the sentence says "the scene it went through is two
    // now" (`cut_verbs::remove`, S3).
    assert!(
        line.contains("6.0 s") && line.contains("two now") && line.contains('\u{21b6}'),
        "it names the six seconds that went and says the clip became two: {line:?}"
    );
    assert!(
        ui::selection().is_none(),
        "Remove spends the selection — the band it dropped is gone, so nothing should still be drawn"
    );
    let after = kept(&live_segs());
    assert!(
        after
            .iter()
            .any(|(s, e)| (*s - FIRST.0).abs() < 1e-9 && (*e - 20.0).abs() < 1e-9),
        "the remainder before the band survives: {after:?}"
    );
    assert!(
        after
            .iter()
            .any(|(s, e)| (*s - 26.0).abs() < 1e-9 && (*e - FIRST.1).abs() < 1e-9),
        "and the remainder after it: {after:?}"
    );
    assert!(
        !after.iter().any(|(s, e)| *s < 26.0 && *e > 20.0),
        "nothing kept overlaps the dropped span 20-26: {after:?}"
    );
    let now = total(&live_segs());
    assert!(
        now < total(&before),
        "the cut got shorter: {} -> {}",
        total(&before),
        now
    );
    // The gap is foldable, read off the badges §B drew.
    let badges = fold_badges(&window);
    println!("REMOVE shot fold badges = {}", badges.join(","));
    assert!(
        !badges.is_empty(),
        "the hole Remove opened wears a fold badge over it"
    );
    window.close();
}

/// Three screens, three different states: the same segments, selection and status row made the PNGs identical.
fn check_the_three_shots_differ(app: &adw::Application) {
    let dir = fixture_dir();
    let mut lines: Vec<String> = Vec::new();
    let mut segs: Vec<Vec<(f64, f64)>> = Vec::new();
    for screen in ["05-add", "05-split", "05-remove"] {
        // A fresh fixture each time, or shot 2 would inherit shot 1's edit.
        let window = shot_window(app, &screen.replace('0', "z"));
        let said = naivepost::snapshot_verbs::stage(&window, screen, &dir);
        lines.push(said.last().cloned().unwrap_or_default());
        segs.push(kept(&live_segs()));
        window.close();
    }
    println!("THREE statuses: {}", lines.join(" // "));
    for (a, b) in [(0usize, 1usize), (0, 2), (1, 2)] {
        assert_ne!(
            lines[a], lines[b],
            "shots {a} and {b} print the same sentence ({})",
            lines[a]
        );
        assert_ne!(
            segs[a], segs[b],
            "shots {a} and {b} left the same cut: {:?}",
            segs[a]
        );
    }
}

/// The four checks inside one activation: a second `adw::Application` in a process is refused, and a failure is
/// collected as a message rather than a panic into GTK's C loop.
fn round() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let failures = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = failures.clone();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        let log = log.clone();
        app.connect_activate(move |app| {
            for (index, check) in [
                ("add", check_add_shot as fn(&adw::Application)),
                ("split", check_split_shot),
                ("remove", check_remove_shot),
                ("distinct", check_the_three_shots_differ),
            ] {
                if let Err(panic) =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(app)))
                {
                    let why = panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_else(|| "a non-string panic".to_string());
                    log.lock().unwrap().push(format!("{index}: {why}"));
                } else {
                    match index {
                        "add" => RAN_ADD.store(true, Ordering::SeqCst),
                        "split" => RAN_SPLIT.store(true, Ordering::SeqCst),
                        "remove" => RAN_REMOVE.store(true, Ordering::SeqCst),
                        _ => RAN_DISTINCT.store(true, Ordering::SeqCst),
                    }
                }
            }
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    let failed = failures.lock().unwrap().clone();
    assert!(
        failed.is_empty(),
        "shot checks failed -> {}",
        failed.join(" // ")
    );
}

#[test]
fn f2_7_s1_the_add_shot_stages_a_gap_into_a_kept_scene() {
    round();
    assert!(
        RAN_ADD.load(Ordering::SeqCst),
        "the add-shot check never ran"
    );
}

#[test]
fn f2_7_s2_the_split_shot_leaves_the_band_up_with_a_border_at_each_end() {
    round();
    assert!(
        RAN_SPLIT.load(Ordering::SeqCst),
        "the split-shot check never ran"
    );
}

#[test]
fn f2_7_s3_the_remove_shot_drops_the_selection_and_opens_a_foldable_gap() {
    round();
    assert!(
        RAN_REMOVE.load(Ordering::SeqCst),
        "the remove-shot check never ran"
    );
}

#[test]
fn f2_7_s5_the_three_shots_are_three_different_cuts_and_sentences() {
    round();
    assert!(
        RAN_DISTINCT.load(Ordering::SeqCst),
        "the three-shots-differ check never ran"
    );
}
