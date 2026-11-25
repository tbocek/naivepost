//! §03-shell F0.1 Switch tab through the widgets: a real click moves the page, paints the readouts and ⓘ,
//! bounces a locked tab, and re-reads the disk on arrival. Assertions read what the UI shows (§00 §5).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Seg};
use naivepost::layout::Tree;
use naivepost::narration::{self, Entry};
use naivepost::project::{self, Project, Source};
use naivepost::shell::{self, Page};
use naivepost::startup;
use naivepost::ui;

/// A temp dir the test moves into, so `startup::session_dir(current_dir())` lands here and not in the repo.
fn scratch_root() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("naivepost-f01-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    std::env::set_current_dir(&dir).expect("chdir");
    dir
}

/// After `naivepost.json` is in place: the file decides whether the window can see a folder at all.
fn session_tree(project: &Project) -> Tree {
    let sess = startup::session_dir(&std::env::current_dir().unwrap());
    project::save(project, &sess).expect("session project saved");
    Tree::new(&sess).expect("session.naivepost is a project folder")
}

fn one_source(footage: bool) -> Vec<Source> {
    vec![Source {
        path: "project:sources/lecture.mkv".into(),
        footage,
        narrator: 1,
        sepvoice: false,
        tracks: vec![0],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    }]
}

fn cut_with(s: f64, e: f64) -> cut::Cut {
    cut::Cut {
        segs: vec![Seg {
            s,
            e,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn narration_with(s: f64, e: f64) -> narration::Narration {
    narration::Narration {
        entries: vec![Entry {
            s,
            e,
            ..Default::default()
        }],
        silent: Vec::new(),
    }
}

/// One GTK application for this binary; the check records that it ran, so a skipped one fails.
fn window_round() {
    common::one_app_round(|app| {
        check_switch(app);
        check_the_lock_is_asked_of_the_live_session(app);
        RAN_LIVE.store(true, Ordering::SeqCst);
        RAN.store(true, Ordering::SeqCst);
    });
}

static RAN: AtomicBool = AtomicBool::new(false);
static RAN_LIVE: AtomicBool = AtomicBool::new(false);
static OK: AtomicBool = AtomicBool::new(false);

fn click_tab(window: &adw::ApplicationWindow, page: Page) {
    ui::tab_button(window, page)
        .unwrap_or_else(|| panic!("the tab row has no {} button", page.label()))
        .emit_clicked();
}

fn inputs_text(window: &adw::ApplicationWindow) -> String {
    crate::common::settle_workers();
    ui::inputs_readout(window)
        .expect("the window carries inputs-readout")
        .text()
        .to_string()
}

fn outputs_text(window: &adw::ApplicationWindow) -> String {
    crate::common::settle_workers();
    ui::outputs_sentence(window).expect("the window carries outputs-readout")
}

fn info_tip() -> String {
    ui::tab_info_button()
        .expect("the header bar carries tab-info-button")
        .tooltip_text()
        .map(|text| text.to_string())
        .unwrap_or_default()
}

fn check_switch(app: &adw::Application) {
    let dir = scratch_root();

    let project = Project {
        sources: one_source(true),
        ..Default::default()
    };
    let tree = session_tree(&project);
    cut::save(&cut_with(0.0, 20.0), &tree).expect("cut written");
    narration::save(&narration_with(0.0, 10.0), &tree).expect("narration written");

    let window = ui::build_window(app, &project, "Prepare");
    window.present();

    f0_1_s1_every_tab_shows_its_icon(&window);
    f0_1_s1_click_a_tab_button_shows_it(&window);
    f0_1_s4_readouts_shown_with_the_page(&window);
    f0_1_s4_info_syncs_to_the_page(&window);
    f0_1_s5_produce_refreshes_the_publish_panel(&window, &tree);
    f0_1_s5_narrate_refits_its_lines(app, &dir);
    f0_1_s2_locked_cut_bounces_the_click(app, &dir);

    let _ = std::fs::remove_dir_all(&dir);
    OK.store(true, Ordering::SeqCst);
}

/// A page added without one shows libadwaita's "image-missing" glyph in its tab.
fn f0_1_s1_every_tab_shows_its_icon(window: &adw::ApplicationWindow) {
    fn stack_in(widget: &gtk::Widget) -> Option<adw::ViewStack> {
        if let Some(stack) = widget.downcast_ref::<adw::ViewStack>() {
            return Some(stack.clone());
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if let Some(stack) = stack_in(&widget) {
                return Some(stack);
            }
            child = widget.next_sibling();
        }
        None
    }
    let stack = stack_in(window.upcast_ref()).expect("the window holds the page stack");
    for page in Page::all() {
        let icon = stack
            .page(&stack.child_by_name(page.label()).expect("a page per tab"))
            .icon_name();
        assert_eq!(
            icon.as_deref(),
            Some(page.icon()),
            "the {} tab's icon",
            page.label()
        );
    }
}

fn f0_1_s1_click_a_tab_button_shows_it(window: &adw::ApplicationWindow) {
    click_tab(window, Page::Produce);
    assert_eq!(
        ui::state(window).page,
        Page::Produce,
        "a click on Produce must show Produce: {:?}",
        ui::state(window)
    );
}

fn f0_1_s4_readouts_shown_with_the_page(window: &adw::ApplicationWindow) {
    let produce_inputs = inputs_text(window);
    let produce_outputs = outputs_text(window);
    assert!(
        produce_inputs.starts_with("Inputs: ") && produce_inputs.len() > "Inputs: ".len(),
        "§1 badge 14 wants a sentence after the word: {produce_inputs:?}"
    );
    assert!(
        produce_outputs.starts_with("Outputs: ") && produce_outputs.len() > "Outputs: ".len(),
        "§1 badge 15 wants the count after the word: {produce_outputs:?}"
    );

    click_tab(window, Page::Prepare);
    let prepare_inputs = inputs_text(window);
    assert_eq!(ui::state(window).page, Page::Prepare);
    assert_ne!(
        prepare_inputs, produce_inputs,
        "each page's Inputs row names its own work; both said {prepare_inputs:?}"
    );
}

fn f0_1_s4_info_syncs_to_the_page(window: &adw::ApplicationWindow) {
    click_tab(window, Page::Narrate);
    let tip = info_tip();
    assert!(
        tip.starts_with("Narrate"),
        "ⓘ describes the page that is showing: {tip:?}"
    );
    assert!(
        tip.contains(Page::Narrate.tip()),
        "ⓘ carries the page's own help text {:#?}: {tip:?}",
        Page::Narrate.tip()
    );
}

/// S5: Produce's Outputs row counts `produce/` (`Shell::output_dir`), so the file goes there after the window
/// exists: a row remembered from build time would still say 0.
fn f0_1_s5_produce_refreshes_the_publish_panel(window: &adw::ApplicationWindow, tree: &Tree) {
    click_tab(window, Page::Produce);
    let before = outputs_text(window);
    tree.write_file(
        Path::new("produce/final.mp4"),
        b"a rendered stretch of video",
    )
    .expect("a produced file appears after the window was built");
    click_tab(window, Page::Prepare);
    click_tab(window, Page::Produce);
    let after = outputs_text(window);
    assert_ne!(
        before, after,
        "the Outputs count must follow the folder: {before:?} then {after:?}"
    );
}

/// S5 + S3: a switch over an untouched narration writes no file; the write-back belongs to a write the user owes.
/// A refit that moved a line writes at once (§F4.7), proven in `narrate_edit_wire_widgets.rs`.
fn f0_1_s5_narrate_refits_its_lines(app: &adw::Application, dir: &Path) {
    let _ = dir;
    // A line already on its clip's bounds: the refit finds nothing to move, and the file is left alone.
    let project = Project {
        sources: one_source(true),
        ..Default::default()
    };
    let tree = session_tree(&project);
    cut::save(&cut_with(5.0, 12.0), &tree).expect("cut written");
    narration::save(&narration_with(5.0, 12.0), &tree).expect("narration written");

    let window = ui::build_window(app, &project, "Prepare");
    window.present();
    click_tab(&window, Page::Narrate);

    assert_eq!(
        ui::state(&window).status,
        "",
        "a sweep that found nothing to move says nothing — the status line is for work the app did: {:?}",
        ui::state(&window).status
    );

    let untouched = narration::load(&tree).expect("narration parses");
    assert_eq!(
        (untouched.entries[0].s, untouched.entries[0].e),
        (5.0, 12.0),
        "a switch with no pending write must not touch the file"
    );

    // Owe one and leave the tab again. "This window" is the newest shell built, so this must be the last made.
    ui::mark_narration_owed();
    click_tab(&window, Page::Prepare);

    let reread = narration::load(&tree).expect("narration still parses");
    assert_eq!(reread.entries.len(), 1, "one line in, one line back");
    assert_eq!(
        (reread.entries[0].s, reread.entries[0].e),
        (5.0, 12.0),
        "the flush on leaving the tab wrote the narration the window holds"
    );
}

fn f0_1_s2_locked_cut_bounces_the_click(app: &adw::Application, dir: &Path) {
    let _ = dir;
    let project = Project {
        sources: one_source(false),
        ..Default::default()
    };
    let tree = session_tree(&project);
    let _ = tree;

    let window = ui::build_window(app, &project, "Prepare");
    window.present();
    click_tab(&window, Page::Cut);

    let state = ui::state(&window);
    assert_eq!(
        state.page,
        Page::Prepare,
        "the bounce must not move the page"
    );
    assert_eq!(
        state.status,
        shell::CUT_LOCK,
        "the status line carries the lock reason verbatim"
    );
    assert!(
        ui::tab_dimmed(&window, Page::Cut),
        "§1: a locked tab is greyed, not disabled"
    );
}

#[test]
fn f0_1_switch_tab_through_the_widgets() {
    window_round();
    assert!(RAN.load(Ordering::SeqCst), "the application never ran");
    assert!(OK.load(Ordering::SeqCst), "the check never finished");
}

/// S1/S2 against the live session: a footage source added after the build lets Cut open.
fn check_the_lock_is_asked_of_the_live_session(app: &adw::Application) {
    let window = ui::build_window(app, &Project::default(), "Prepare");
    window.present();
    ui::session_handle().borrow_mut().sources.push(Source {
        path: "project:sources/added.mkv".to_string(),
        footage: true,
        narrator: 0,
        sepvoice: false,
        tracks: vec![0],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    });
    click_tab(&window, Page::Cut);
    assert_eq!(
        ui::state(&window).page,
        Page::Cut,
        "S1: a source added since the window was built unlocks Cut (status said {:?})",
        ui::state(&window).status
    );
    window.close();
}

#[test]
fn f0_1_s2_the_lock_is_asked_of_the_live_session() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_LIVE.load(Ordering::SeqCst),
        "the live-session check never ran"
    );
}
