//! §03-shell §1 The window — the title, header badges and project label, the bottom bar, the log drawing the
//! message alone, and the draggable page/bottom divider, read back off the real window (one application round).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::prepare;
use naivepost::project::Project;
use naivepost::shell::{self, Page};
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle};

static GTK: std::sync::Once = std::sync::Once::new();
static RAN: AtomicBool = AtomicBool::new(false);
static INFO_TIP_RAN: AtomicBool = AtomicBool::new(false);

/// `build_window` resolves its session folder from the cwd, so a round that cares pins the cwd here first.
fn scratch_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("naivepost-sec03win-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    std::env::set_current_dir(&dir).expect("cwd pinned to the scratch dir");
    dir
}

/// A freshly built window on `page`; the previous one is retired so a name lookup cannot land in a closed tree.
fn window(app: &adw::Application, page: &str) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("the snapshot fixture loads");
    let window = ui::build_window(app, &model, page);
    common::size_to_minimum(&window);
    hold_last_window(window.clone());
    settle();
    window
}

fn s1_title_and_default_size(app: &adw::Application) {
    let window = window(app, "Prepare");
    assert_eq!(
        window.title().as_deref(),
        Some(shell::WINDOW_TITLE),
        "§1: one window, titled Naivepost — without it GTK titles the window from the app id"
    );
    assert_eq!(
        (window.default_width(), window.default_height()),
        (shell::WINDOW_MIN_W, shell::WINDOW_MIN_H),
        "§1: 1240×900 is the size it OPENS at"
    );
    // The floor: `build_window` requests that size, so the window manager cannot take the shell below it.
    assert_eq!(
        (
            window.measure(gtk::Orientation::Horizontal, -1).0,
            window.measure(gtk::Orientation::Vertical, -1).0
        ),
        (shell::WINDOW_MIN_W, shell::WINDOW_MIN_H),
        "§1: the window 'cannot be made smaller' than 1240×900"
    );
    window.close();
}

/// S2: New/Open/Save and badge 4 pack from the left, the tab row is the title, Rescan/⚙/ⓘ pack from the right.
fn s2_header_badges_in_order(app: &adw::Application) {
    let window = window(app, "Prepare");
    let header = header_of(&window);
    let left = packed_names(&header, "start");
    for name in ["new-button", "open-button", "save-button"] {
        assert!(
            left.iter().any(|n| n == name),
            "New, Open, Save pack from the left: {left:?}"
        );
    }
    assert_eq!(
        position_of(&left, "project-title"),
        position_of(&left, "save-button") + 1,
        "§1 badge 4 is \"packed after Save\", not centred: {left:?}"
    );
    assert!(
        position_of(&left, "new-button") < position_of(&left, "open-button"),
        "New comes before Open, as §1's **1** **2**: {left:?}"
    );
    assert!(
        position_of(&left, "open-button") < position_of(&left, "save-button"),
        "Open comes before Save, as §1's **2** **3**: {left:?}"
    );
    let title = header
        .title_widget()
        .expect("§1 badge 5: the tab row is the header's title widget");
    assert_eq!(
        title.widget_name(),
        "page-tabs",
        "the header's centre slot holds the tab row"
    );
    assert!(
        common::widget_in(&window, "page-tabs").is_some(),
        "and it is still reachable by name from the window tree"
    );
    let right = packed_names(&header, "end");
    for name in ["rescan-button", "settings-button", "tab-info-button"] {
        assert!(
            right.iter().any(|n| n == name),
            "Rescan, Settings and ⓘ pack from the right edge: {right:?}"
        );
    }
    assert_eq!(
        position_of(&right, "tab-info-button"),
        0,
        "packed from the right edge INWARD, ⓘ is first of that group, so the bar reads ⓘ ⚙ ⟳: {right:?}"
    );
    window.close();
}

fn s4_project_label_names_the_open_project(app: &adw::Application) {
    let root = scratch_root("title");
    let window = window(app, "Prepare");
    let title = ui::window_doors::project_title_of().expect("§1 badge 4 is in the header");
    let shown = title.text().to_string();
    let session = naivepost::startup::session_dir(&std::env::current_dir().unwrap());
    let name = session.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        shown.contains(&name),
        "the header names the open project: {shown} / {name}"
    );
    assert!(
        shown.contains(Page::Prepare.label()),
        "at full width the tab's word is part of it: {shown}"
    );
    let cut_tab = ui::tab_button(&window, Page::Cut).expect("the tab row carries Cut");
    cut_tab.emit_by_name::<()>("clicked", &[]);
    settle();
    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

fn s4b_tab_row_icons(app: &adw::Application) {
    assert_eq!(
        Page::all().map(|page| page.icon()),
        [
            "view-list-symbolic",
            "edit-cut-symbolic",
            "audio-input-microphone-symbolic",
            "applications-multimedia-symbolic",
        ],
        "§1's tab row: Prepare (view-list), Cut (edit-cut), Narrate (microphone), Produce (multimedia)"
    );
    let root = scratch_root("tabs");
    release_last_window();
    let model = Project {
        sources: vec![common::footage("project:sources/a.mkv")],
        ..Default::default()
    };
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    hold_last_window(window.clone());
    settle();
    assert!(
        common::widget_in(&window, "page-tabs").is_some(),
        "the window carries its named tab row (§1 badge 5)"
    );
    assert!(
        !ui::tab_dimmed(&window, Page::Cut),
        "with a footage source the Cut tab is not greyed"
    );
    assert_eq!(
        ui::tab_tooltip(&window, Page::Cut).as_deref(),
        Some(Page::Cut.tip()),
        "an unlocked tab's tooltip is the page's own line, not a lock reason"
    );
    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// S5: one row of run bar, Inputs, Outputs button and readout; under it the log expander with the status at its
/// header's right end.
fn s5_bottom_bar_order(app: &adw::Application) {
    let root = scratch_root("bottom");
    let window = window(app, "Prepare");
    let bottom = common::widget_in(&window, "bottom-bar").expect("the divider's bottom half");
    let names = child_names(&bottom);
    assert_eq!(
        names,
        vec!["run-bar".to_string(), "log-expander".to_string()],
        "§1: the run bar's row on top, the log expander under it — the readouts are NOT a row of their own: {names:?}"
    );
    let run = common::widget_in(&window, "run-bar").expect("the run bar row");
    let run_names = child_names(&run);
    assert!(
        run_names.contains(&"run-controls".to_string()) && position_of(&run_names, "run-controls") < position_of(&run_names, "readout-row"),
        "§1: the controls scroll sideways inside the row, with the readouts to their right: {run_names:?}"
    );
    let controls =
        common::widget_in(&window, "run-controls-inner").expect("the run bar's controls");
    let control_names = child_names(&controls);
    assert_eq!(
        control_names,
        vec!["play-button", "stop-button", "reset-button"],
        "§2's run bar reads ▶ , ⏹ , ↺ inside its scroller"
    );
    let progress = position_of(&run_names, "run-progress");
    let readouts = position_of(&run_names, "readout-row");
    assert!(
        progress < readouts && readouts != usize::MAX,
        "§1: the progress bar and the readouts share the row, the bar first: {run_names:?}"
    );
    let readout_row =
        common::widget_in(&window, "readout-row").expect("the readouts share the run row");
    // The `Outputs:` word is a label of its own; the button draws the icon alone.
    assert_eq!(
        child_names(&readout_row),
        vec![
            "inputs-readout".to_string(),
            "outputs-label".to_string(),
            "outputs-folder-button".to_string(),
            "outputs-readout".to_string()
        ],
        "§1's order inside that row: Inputs readout, Outputs label, Outputs folder button, Outputs count"
    );
    let log = position_of(&names, "log-expander");
    assert!(
        position_of(&names, "run-bar") < log,
        "the log expander sits under the row: {names:?}"
    );
    let expander: gtk::Expander =
        ui::log_expander(&window).expect("the shell carries a log expander");
    let header = expander
        .label_widget()
        .expect("the expander's header carries the status line");
    let header_names = child_names(&header);
    assert_eq!(
        header_names.last().map(String::as_str),
        Some("status-line"),
        "§1: the status line is at the expander header's RIGHT end: {header_names:?}"
    );
    let view = ui::log_view(&window).expect("the expander holds the log body");
    assert!(!view.is_editable(), "§1: the log is read-only");
    assert!(view.is_monospace(), "§1: the log is monospace");
    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

fn s6b_log_messages_and_levels(app: &adw::Application) {
    use naivepost::ui::log_level;
    let root = scratch_root("loglevel");
    let window = window(app, "Prepare");
    let view = ui::log_view(&window).expect("the expander holds the log body");
    let expander: gtk::Expander =
        ui::log_expander(&window).expect("the shell carries a log expander");
    expander.set_expanded(true);
    let buffer = view.buffer();
    buffer.set_text("");
    naivepost::ui::log_link::paint_lines(
        &buffer,
        &[
            ">>> describe 1/2: chunk 4/12".to_string(),
            "!!! frames failed -- 'scening frames' exited 256".to_string(),
            "    $ ffmpeg -i in.mkv out.png".to_string(),
            "line restored to 00:11".to_string(),
        ],
    );
    assert_eq!(
        naivepost::ui::log_link::painted_lines_for_test(&buffer),
        vec![
            "describe 1/2: chunk 4/12",
            "frames failed -- 'scening frames' exited 256",
            "$ ffmpeg -i in.mkv out.png",
            "line restored to 00:11",
        ],
        "§1: each line is the message alone — no `>>> `, no `!!! `, no four-space prefix"
    );
    let tagged = |tag: &str| -> Vec<i32> {
        let t = buffer
            .tag_table()
            .lookup(tag)
            .unwrap_or_else(|| panic!("the painter installs its own {tag} tag"));
        (0..buffer.line_count())
            .filter(|line| buffer.iter_at_line(*line).is_some_and(|it| it.has_tag(&t)))
            .collect()
    };
    assert_eq!(
        tagged(log_level::FAILURE_TAG),
        vec![1],
        "the failure line is the red one"
    );
    assert_eq!(
        tagged(log_level::DETAIL_TAG),
        vec![2],
        "the detail line is the dimmed one"
    );
    // Plain is the absence of a tag, drawn in the view's own foreground.
    for plain in [0, 3] {
        let iter = buffer.iter_at_line(plain).expect("the line exists");
        let level_tags: Vec<String> = iter
            .tags()
            .into_iter()
            .map(|tag| tag.name().unwrap_or_default().to_string())
            .filter(|name| name == log_level::FAILURE_TAG || name == log_level::DETAIL_TAG)
            .collect();
        assert!(
            level_tags.is_empty(),
            "line {plain} draws plain, with no level tag: {level_tags:?}"
        );
    }
    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// `window_bench::LOG_MIN_BODY_PX`, the log scroller's `min_content_height`.
const LOG_BODY_PX: i32 = 60;

/// The bottom half as drawn below the divider's handle; `measure` would report an ask, not pixels.
fn drawn_band(paned: &gtk::Paned) -> f64 {
    (paned.height() - paned.position()) as f64
}

/// The log body's height once open: 0 while collapsed, else its allocation or its scroller's ask.
fn log_body_px(expander: &gtk::Expander) -> i32 {
    let Some(child) = expander.child() else {
        return 0;
    };
    if !expander.is_expanded() {
        return 0;
    }
    let asked = child
        .downcast_ref::<gtk::ScrolledWindow>()
        .map(|scroller| scroller.min_content_height())
        .unwrap_or(0);
    child.height().max(asked)
}

/// Pump the main context until `want` answers, failing after `limit` with the last value seen; a relayout lands
/// on a later frame-clock tick, so a bare drain or a counted number of turns is not enough.
fn settle_until(limit: std::time::Duration, want: impl Fn() -> Option<f64>) -> f64 {
    let deadline = std::time::Instant::now() + limit;
    loop {
        settle();
        if let Some(done) = want() {
            return done;
        }
        if std::time::Instant::now() >= deadline {
            panic!(
                "§1: the shell never settled into the asked layout within {} s",
                limit.as_secs()
            );
        }
        glib::MainContext::default().iteration(true);
    }
}

/// §1's divider sentence, fired through the expander's own `activate` signal, the call a click makes.
fn s1d_opening_and_closing_the_log_moves_the_page_height(app: &adw::Application) {
    let window = window(app, "Prepare");
    let paned: gtk::Paned = ui::find_source_widget(&window, "main-divider")
        .expect("§1: page and bottom bar are two halves of a divider")
        .downcast()
        .expect("the divider is a gtk::Paned");
    let expander: gtk::Expander = ui::log_expander(&window).expect("badge 16");
    assert!(!expander.is_expanded(), "§1: the log starts collapsed");
    let rest = drawn_band(&paned);
    let rest_handle = paned.position();
    let limit = std::time::Duration::from_secs(10);

    // A smaller handle position is the page's height shrinking.
    expander.emit_by_name::<()>("activate", &[]);
    let opened = settle_until(limit, || {
        // GTK clamps the handle at §1's size, so the drawn band alone cannot show the log got room.
        (log_body_px(&expander) > 0).then(|| log_body_px(&expander) as f64)
    });
    assert!(
        expander.is_expanded(),
        "the expander's own activate opens it"
    );
    assert!(
        opened > 0.0,
        "opening the log has to give its body drawn pixels: {opened} px"
    );
    // The handle went up, or GTK clamped it: the page half keeps its own minimum (`shrink-start-child` off).
    assert!(
        paned.position() <= rest_handle,
        "§1: expanding the log never takes height from anywhere but the page: {rest_handle} -> {}",
        paned.position()
    );
    let body_h = log_body_px(&expander);
    assert!(
        body_h >= LOG_BODY_PX,
        "the opened log must get the room its scroller asks for (§1: \"room of its own\"): body {body_h} px"
    );

    expander.emit_by_name::<()>("activate", &[]);
    let settled = settle_until(limit, || {
        (log_body_px(&expander) == 0).then_some(drawn_band(&paned))
    });
    assert!(!expander.is_expanded(), "the same activate closes it again");
    // GTK keeps the collapsed band a little shorter than its opening ask (the expander's frame), so it is printed.
    assert!(
        settled <= rest,
        "collapsing hands the log's room back to the page: {opened} -> {settled} (rest was {rest})"
    );
    assert!(
        paned.position() >= rest_handle,
        "§1: after a close the handle sits at or below its resting place, never higher: {rest_handle} -> {}",
        paned.position()
    );
    window.close();
}

fn s7_draggable_divider(app: &adw::Application) {
    let root = scratch_root("divider");
    let window = window(app, "Prepare");
    let paned: gtk::Paned = ui::find_source_widget(&window, "main-divider")
        .expect("the shell splits page from bottom bar with a named divider")
        .downcast()
        .expect("the divider is a gtk::Paned");
    assert_eq!(
        paned.orientation(),
        gtk::Orientation::Vertical,
        "the page sits above the bottom bar"
    );
    let start = paned
        .start_child()
        .expect("the divider's first half is the page");
    let end = paned
        .end_child()
        .expect("the divider's second half is the bottom bar");
    assert!(
        start.downcast::<adw::ViewStack>().is_ok(),
        "the page half is the stack itself, so dragging gives IT height"
    );
    let names = child_names(&end);
    assert!(
        names.contains(&"run-bar".to_string()) && names.contains(&"log-expander".to_string()),
        "the bottom half holds the run bar, the readouts and the log: {names:?}"
    );
    let before = paned.position();
    paned.set_position(before + 120);
    assert_eq!(
        paned.position(),
        before + 120,
        "the handle carries the page's height, not a fixed strip"
    );
    let expander: gtk::Expander =
        ui::log_expander(&window).expect("the shell carries a log expander");
    expander.set_expanded(true);
    settle();
    let tall = end.measure(gtk::Orientation::Vertical, -1).0;
    expander.set_expanded(false);
    settle();
    let short = end.measure(gtk::Orientation::Vertical, -1).0;
    assert!(
        short < tall,
        "collapsing the log expander must hand its height back, not keep reserving it: {tall} -> {short}"
    );
    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// S8: through the real Rescan: the footage file is not on disk, so the scan drops it, Cut loses its
/// prerequisite and the window moves to Prepare in silence (F0.1 S2's bounce is only for a click).
fn s8_a_page_whose_prerequisites_vanish_moves_to_prepare(app: &adw::Application) {
    use naivepost::project::{self, Project};
    use naivepost::rescan::RESCANNED;
    let root = scratch_root("vanished");
    // A footage row whose file does not exist: the prerequisite about to vanish.
    let session = naivepost::startup::session_dir(&std::env::current_dir().unwrap());
    std::fs::create_dir_all(&session).expect("session folder");
    project::save(
        &Project {
            sources: vec![common::footage("project:sources/gone.mkv")],
            ..Default::default()
        },
        &session,
    )
    .expect("the session project is written");
    let model = project::load(&session).expect("it loads back");
    let window = ui::build_window(app, &model, "Cut");
    window.present();
    hold_last_window(window.clone());
    settle();
    assert_eq!(
        ui::state(&window).page,
        Page::Cut,
        "the check starts on the page that will lose its base"
    );

    let rescan = common::widget_in(&window, "rescan-button")
        .expect("the header bar has a Rescan button")
        .downcast::<gtk::Button>()
        .expect("Rescan is a button");
    rescan.emit_by_name::<()>("clicked", &[]);
    settle();

    assert_eq!(
        ui::state(&window).page,
        Page::Prepare,
        "§1: a page whose prerequisites vanished while open goes to Prepare by itself"
    );
    assert_eq!(
        ui::state(&window).status,
        RESCANNED,
        "and it says the scan happened, not a lock reason -- this was no bounce"
    );
    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// S9: a half-typed narration line is written on close with no dialog; prompts have no owed write to flush.
fn s9_closing_flushes_without_asking(app: &adw::Application) {
    use naivepost::cut::{self, Cut, Seg};
    use naivepost::layout::Tree;
    use naivepost::narration::{self, Entry, Narration};
    use naivepost::project::{self, Project, Source};
    let root = scratch_root("closeflush");
    let session = naivepost::startup::session_dir(&std::env::current_dir().unwrap());
    std::fs::create_dir_all(&session).expect("session folder");
    let model = Project {
        sources: vec![Source {
            path: "project:sources/lecture.mkv".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    project::save(&model, &session).expect("session written");
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    cut::save(
        &Cut {
            segs: vec![Seg {
                s: 5.0,
                e: 12.0,
                ..Default::default()
            }],
            ..Default::default()
        },
        &tree,
    )
    .expect("a cut clip, so the row is drawn");
    narration::save(
        &Narration {
            entries: vec![Entry {
                s: 5.0,
                e: 12.0,
                text: "before".into(),
                ..Default::default()
            }],
            silent: vec![],
        },
        &tree,
    )
    .expect("narration on disk");
    let window = ui::build_window(app, &model, "Narrate");
    window.present();
    hold_last_window(window.clone());
    settle();
    ui::set_state(naivepost::ui::NarrateState {
        entries: vec![Entry {
            s: 5.0,
            e: 12.0,
            text: "before".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    ui::refresh(&window);
    let typed = "written on the way out";
    // Type into the row's own box so its `changed` handler marks the write owed, the path a person takes.
    let box_widget = common::widget_in(&window, "line-text-0").expect("the row's editable box");
    let entry = box_widget
        .downcast_ref::<gtk::TextView>()
        .expect("the row's box is an editable wrapped text view");
    ui::narrate_row::set_box_text(entry, typed);
    settle();
    assert_eq!(
        ui::narrate_row::box_text(entry),
        typed,
        "the row's live box holds what was typed into it"
    );
    let file = tree.narration_json();
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap_or_default()
            .contains(typed),
        "the edit is owed, not yet on disk"
    );
    let windows_before = app.windows().len();
    window.close();
    // A close is only a close once GTK has run it through the main loop.
    settle();
    assert!(
        std::fs::read_to_string(&file)
            .unwrap_or_default()
            .contains(typed),
        "§1: closing flushes what is owed before it closes"
    );
    assert_eq!(
        app.windows().len(),
        windows_before - 1,
        "§1: …then closes, with no prompt of its own"
    );
    let _ = std::fs::remove_dir_all(&root);
}

fn header_of(window: &adw::ApplicationWindow) -> adw::HeaderBar {
    let content = window.content().expect("the window has content");
    let header = content
        .first_child()
        .expect("the top box starts with the header bar");
    header
        .downcast()
        .expect("the first child is the header bar")
}

/// `adw::HeaderBar` keeps its start and end boxes private, so the children are walked and sorted into a side by
/// which buttons §1 puts there.
fn packed_names(header: &adw::HeaderBar, end: &str) -> Vec<String> {
    let mut all = Vec::new();
    collect_names(header.upcast_ref(), &mut all);
    all.dedup();
    let side: &[&str] = match end {
        "start" => &["new-button", "open-button", "save-button", "project-title"],
        _ => &["tab-info-button", "settings-button", "rescan-button"],
    };
    all.into_iter()
        .filter(|name| side.contains(&name.as_str()))
        .collect()
}

fn collect_names(widget: &gtk::Widget, out: &mut Vec<String>) {
    for child in widget
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
    {
        let Ok(child) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        let name = child.widget_name().to_string();
        if !name.is_empty() {
            out.push(name);
        }
        collect_names(&child, out);
    }
}

fn child_names(widget: &gtk::Widget) -> Vec<String> {
    widget
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .map(|child| child.widget_name().to_string())
        .collect()
}

fn position_of(names: &[String], name: &str) -> usize {
    names.iter().position(|n| n == name).unwrap_or(usize::MAX)
}

/// §1 badge 6: the header ⓘ names the shown tab and its help text, and follows the page (F0.1 S4's "sync ⓘ").
fn s2b_info_describes_the_shown_tab(app: &adw::Application) {
    let window = window(app, "Prepare");
    let (label, help) = ui::tab_info_parts().expect("the header ⓘ carries “label — help”");
    assert_eq!(
        label,
        Page::Prepare.label(),
        "\u{24d8} names the tab showing: {label:?}"
    );
    assert_eq!(
        help,
        Page::Prepare.tip(),
        "\u{24d8} carries that tab's help text: {help:?}"
    );
    if let Some(stack) = ui::view_stack(&window) {
        stack.set_visible_child_name("Cut");
        settle();
    }
    let (label, help) = ui::tab_info_parts().expect("the header \u{24d8} after the switch");
    assert_eq!(
        label,
        Page::Cut.label(),
        "\u{24d8} followed the tab to its label: {label:?}"
    );
    assert_eq!(help, Page::Cut.tip(), "and to its help text: {help:?}");
    window.close();
}

/// §1 badge 15: the Outputs button opens the shown page's output folder, resolved at press time; the opener is
/// injected so the test sees the path a press asks for.
fn s5b_outputs_folder_button_opens_the_pages_folder(app: &adw::Application) {
    use std::cell::RefCell;
    use std::rc::Rc;
    let root = scratch_root("outputsopen");
    // `layout::Tree` only accepts a folder ending in `.naivepost`, and it has to exist for a press to resolve.
    let session = root.join("outputs.naivepost");
    std::fs::create_dir_all(&session).expect("a project folder exists");
    // `open_apply::finish` decides which folder the row means; it needs the opened project.
    let model = naivepost::project::load(&fixture_dir()).expect("the snapshot fixture loads");
    // The repaint after a switch asks this folder whether it holds a project; without the file the button greys.
    naivepost::project::save(&model, &session).expect("the project file");
    release_last_window();
    let window = ui::window::build_window_at(app, &model, "Prepare", &session);
    window.present();
    hold_last_window(window.clone());
    settle();
    naivepost::ui::open_apply::move_row_for_test(&session, &model);

    let folder = ui::outputs_folder_button(&window)
        .expect("\u{00a7}1 badge 15: the Outputs row has its folder button");
    // The window was built from the fixture folder, not the session, so `paint_readouts` left the button inert.
    folder.set_sensitive(true);
    let asked: Rc<RefCell<Vec<std::path::PathBuf>>> = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    let opener: ui::OutputsOpener = Rc::new(move |path| {
        seen.borrow_mut().push(path);
    });
    // Beside the window's own handler: both read `folder_now`, so this records what the program resolved.
    ui::wire_outputs_folder_with(&folder, &opener);

    folder.emit_clicked();
    assert_eq!(
        asked.borrow().as_slice(),
        [session.join("prepare")],
        "a press asks for the shown page's output folder"
    );
    // The in-app file dialog the top bar's Open uses, so it works wherever the app runs.
    let shown = ui::outputs_dialog_for_test().expect("the press put up the file dialog");
    assert_eq!(
        shown.initial_folder().and_then(|f| f.path()),
        Some(session.join("prepare")),
        "the dialog starts in the output folder"
    );
    // The press resolves through the newest window's shell, so every other window is closed first.
    release_last_window();
    hold_last_window(window.clone());
    settle();
    ui::tab_button(&window, Page::Narrate)
        .expect("the Narrate tab")
        .emit_clicked();
    settle();
    assert_eq!(
        ui::state(&window).page,
        Page::Narrate,
        "the click did move the page: the button cannot be asked to follow a page that never moved"
    );
    assert_eq!(
        ui::folder_now().as_deref(),
        Some(session.join("narrate").as_path()),
        "the resolution follows the page the window now shows"
    );
    folder.emit_clicked();
    assert_eq!(
        asked.borrow().last(),
        Some(&session.join("narrate")),
        "after a switch the SAME button opens the new page's folder"
    );
    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// Every control §1 puts under the page has pixels inside the window at the minimum size; a name lookup cannot
/// catch a bottom half that got no height.
fn s1b_bottom_half_is_on_screen_at_the_minimum(app: &adw::Application) {
    let window = window(app, "Prepare");
    for name in [
        "run-bar",
        "play-button",
        "stop-button",
        "run-progress",
        "inputs-readout",
        "outputs-folder-button",
        "outputs-readout",
        "log-expander",
    ] {
        assert!(
            ui::window_shot::is_on_screen_for_test(window.upcast_ref(), name),
            "§1 wants {name} on screen at the minimum size; its drawn box is {:?}",
            ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), name),
        );
    }
    // Badge 18 is not measured: a collapsed `gtk::Expander` does not map its child (`s1d_…` opens it).
    let view = ui::log_view(&window).expect("badge 18: the expander holds the log body");
    assert!(
        view.downcast_ref::<gtk::TextView>().is_some(),
        "and it is the read-only monospace text view §1 describes"
    );
    let expander = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "log-expander")
        .expect("badge 16");
    assert!(
        expander.1 + expander.3 <= window.height() as f64 + 1.0,
        "the log expander must end inside the window, not past its floor: y {} h {} in a {} tall window",
        expander.1,
        expander.3,
        window.height()
    );
    window.close();
}

/// §1 badge 17: the status line rides at the right end of the log expander's header; the log starts collapsed.
fn s1c_the_log_starts_collapsed_with_the_status_in_its_header(app: &adw::Application) {
    let window = window(app, "Prepare");
    let expander: gtk::Expander =
        ui::log_expander(&window).expect("badge 16: the shell carries a log expander");
    assert!(!expander.is_expanded(), "§1: the log starts collapsed");
    let header = expander
        .label_widget()
        .expect("the expander's header carries the status line");
    assert_eq!(
        header.widget_name(),
        "log-header",
        "badges 16/17 share one named header row"
    );
    let title_x = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "log-header")
        .map(|(x, ..)| x);
    let status = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "status-line")
        .expect("badge 17 exists");
    assert!(
        status.0 > title_x.unwrap_or_default(),
        "§1: the status line sits at the expander header's RIGHT end, not beside the word Log: {status:?} vs {title_x:?}"
    );
    let band = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "log-expander")
        .expect("badge 16");
    assert!(
        status.1 >= band.1 && status.1 <= band.1 + band.3,
        "badge 17 belongs to the expander's header row: status y {} vs expander y {} h {}",
        status.1,
        band.1,
        band.3
    );
    window.close();
}

/// With the log closed, the bottom half is exactly the run-bar row plus the log expander's header.
fn s1g_the_collapsed_bottom_half_is_exactly_the_run_row_plus_the_log_header(
    app: &adw::Application,
) {
    let window = window(app, "Prepare");
    let expander: gtk::Expander = ui::log_expander(&window).expect("badge 16");
    assert!(!expander.is_expanded(), "§1: the log starts collapsed");
    let shot = |name: &str| {
        ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), name)
            .unwrap_or_else(|| panic!("{name} is not drawn at the minimum size"))
    };
    let (_, _, _, row_h) = shot("run-bar");
    let (_, _, _, header_h) = shot("log-header");
    let (x, y, w, h) = shot("bottom-bar");
    // What a `gtk::Box` adds around the two (spacing, the expander's frame and toggle) is tolerated as one gap.
    let want = row_h + naivepost::ui::margins::BAR_GAP_PX as f64 + header_h;
    assert!(
        (h - want).abs() <= 20.0,
        "§1: the collapsed bottom half is exactly the run-bar row + the 8 px gap + the log header: drawn {h} px vs {want} px (row {row_h}, header {header_h})"
    );
    let (_ex, ey, _ew, eh) = shot("log-expander");
    let margin = naivepost::ui::margins::BAR_EDGE_PX as f64;
    assert!(
        (ey + eh + margin - window.height() as f64).abs() <= 2.0,
        "§1: no empty space under the collapsed log but its 12 px margin: expander ends at {:.0} in a {} tall window",
        ey + eh,
        window.height()
    );
    assert!(
        w > 0.0 && h > 0.0 && x >= 0.0 && y >= 0.0,
        "the bottom bar is drawn: {x} {y} {w} {h}"
    );
    window.close();
}

/// §1's page has no control above "Add source files…" that the spec does not name, and exactly one ⓘ.
fn s1e_the_page_names_no_extra_heading_and_shows_its_controls(app: &adw::Application) {
    let window = window(app, "Prepare");
    let add_y = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "add-sources-menu")
        .expect("badge 9's first control is drawn")
        .1;
    // Only the visible page counts: a hidden one reports a stale position.
    let scroll = common::widget_in(window.upcast_ref(), "page-scroll-Prepare")
        .expect("§1 wraps each page in a scroller");
    let mut names: Vec<String> = Vec::new();
    collect_names(&scroll, &mut names);
    for name in &names {
        if name.ends_with("tab-info-button-") || name.starts_with("tab-info-button-") {
            panic!("badge 6 is the header's ONE ⓘ; a per-page copy `{name}` is an extra control");
        }
    }
    // A closed dropdown's popover keeps a stale allocation above its button, but it is not mapped.
    for shown in descendants_of(&scroll).iter().filter(|w| w.is_mapped()) {
        if let Some(rect) = shown.compute_bounds(&window) {
            let (y, h) = (f64::from(rect.y()), f64::from(rect.height()));
            if h > 0.0 && y + h <= add_y - 1.0 {
                panic!(
                    "something drawn above \"Add source files…\": {} at y {y}",
                    shown.widget_name()
                );
            }
        }
    }
    let titles: Vec<String> = descendants_of(window.upcast_ref())
        .iter()
        .filter(|node| node.css_classes().iter().any(|class| class == "title-1"))
        .map(|node| format!("{node:?}"))
        .collect();
    assert!(
        titles.is_empty(),
        "§1 gives the page no heading of its own, yet title-1 labels are drawn: {titles:?}"
    );
    let mut all: Vec<String> = Vec::new();
    collect_names(window.upcast_ref(), &mut all);
    let infos: Vec<&String> = all.iter().filter(|n| *n == "tab-info-button").collect();
    assert_eq!(
        infos.len(),
        1,
        "§1 badge 6: exactly one ⓘ in the window, got {infos:?}"
    );
    let info = common::widget_in(&window, "tab-info-button")
        .expect("the header's ⓘ")
        .downcast::<gtk::Button>()
        .expect("badge 6 is a button");
    // §F0.7 has no policy form: pressing the ⓘ must not open a window of its own.
    let windows_before = gtk::Window::list_toplevels().len();
    info.emit_clicked();
    settle();
    assert_eq!(
        gtk::Window::list_toplevels().len(),
        windows_before,
        "F0.7: the ⓘ opens no form — its whole job is its tooltip"
    );
    window.close();
}

fn descendants_of(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = Vec::new();
    for obj in root.observe_children().iter::<glib::Object>().flatten() {
        if let Ok(widget) = obj.downcast::<gtk::Widget>() {
            out.push(widget.clone());
            out.extend(descendants_of(&widget));
        }
    }
    out
}

/// §4's Prepare row under the source list is gone (Freq went last, with the text gate, F1.6 S6).
fn s1f_the_frame_row_is_gone(app: &adw::Application) {
    let window = window(app, "Prepare");
    assert!(
        common::widget_in(&window, "frame-controls").is_none(),
        "no row of frame controls under the source list"
    );
    for gone in [
        "freq-stepper",
        "freq-control",
        "language-entry",
        "frame-scale-control",
        "style-control",
    ] {
        assert!(
            common::widget_in(&window, gone).is_none(),
            "§4 drops {gone} in the rewrite, yet the page draws it"
        );
    }
    window.close();
}

#[test]
fn sec_03_shell_1_the_window_the_shell_draws_its_title_tabs_log_and_divider() {
    common::pin_private_cwd();
    GTK.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            s1_the_info_button_names_the_shown_tab(app);
            INFO_TIP_RAN.store(true, Ordering::SeqCst);
            s1_title_and_default_size(app);
            s2_header_badges_in_order(app);
            s1b_bottom_half_is_on_screen_at_the_minimum(app);
            s1c_the_log_starts_collapsed_with_the_status_in_its_header(app);
            s1d_opening_and_closing_the_log_moves_the_page_height(app);
            s1g_the_collapsed_bottom_half_is_exactly_the_run_row_plus_the_log_header(app);
            s1e_the_page_names_no_extra_heading_and_shows_its_controls(app);
            s1f_the_frame_row_is_gone(app);
            s2b_info_describes_the_shown_tab(app);
            s5b_outputs_folder_button_opens_the_pages_folder(app);
            s4_project_label_names_the_open_project(app);
            s4b_tab_row_icons(app);
            s5_bottom_bar_order(app);
            s15_the_outputs_row_reads_label_button_count(app);
            s6b_log_messages_and_levels(app);
            s7_draggable_divider(app);
            s8_a_page_whose_prerequisites_vanish_moves_to_prepare(app);
            s9_closing_flushes_without_asking(app);
            RAN.store(true, Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    assert!(RAN.load(Ordering::SeqCst), "the widget rounds never ran");
}

/// §1 badge 15: the row carries its own "Outputs:" word and the folder button carries none.
fn s15_the_outputs_row_reads_label_button_count(app: &adw::Application) {
    let root = scratch_root("outputsrow");
    let window = window(app, "Prepare");
    let label =
        ui::outputs_label(&window).expect("§1 badge 15: the row has its own Outputs: label");
    assert_eq!(
        label.text().as_str(),
        "Outputs:",
        "the label says exactly the word §1 spells"
    );
    let button = ui::outputs_folder_button(&window).expect("§1 badge 15: the folder button");
    assert_eq!(
        button.label().unwrap_or_default().as_str(),
        "",
        "the word belongs to the label, so the button draws the icon alone"
    );
    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// §1 badge 6: ⓘ's tooltip is `shell::info_tip(<shown page>)`, before and after a switch.
fn s1_the_info_button_names_the_shown_tab(app: &adw::Application) {
    let window = window(app, "Prepare");
    let info = ui::line_step_button(&window, "tab-info-button")
        .expect("§1 badge 6: the header carries \u{24d8}");
    assert_eq!(
        info.tooltip_text().as_deref(),
        Some(shell::info_tip(Page::Prepare).as_str()),
        "\u{24d8}'s tooltip is the shown tab's label + help text"
    );
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    settle();
    let tip = info.tooltip_text().unwrap_or_default().to_string();
    assert_eq!(
        Some(tip.as_str()),
        Some(shell::info_tip(Page::Cut).as_str()),
        "F0.1 S4: after a switch the tooltip is the new tab's own sentence"
    );
    assert!(
        tip.starts_with("Cut"),
        "and it begins with the tab's word: {tip:?}"
    );
    window.close();
}

/// One application per process, so the check rides inside the widget round and this reads back that it ran.
#[test]
fn sec_03_shell_1_the_window_s1_the_info_button_names_the_shown_tab() {
    common::pin_private_cwd();
    // `GTK` is a `Once`: this either runs the whole round or returns at once.
    sec_03_shell_1_the_window_the_shell_draws_its_title_tabs_log_and_divider();
    assert!(
        INFO_TIP_RAN.load(Ordering::SeqCst),
        "the \u{24d8} tooltip check never ran"
    );
}

/// S3: path + tab words → file name + tab words → file name alone.
#[test]
fn sec_03_shell_1_the_window_s3_the_project_label_narrows_path_then_name_then_name_only() {
    use naivepost::ui::header_title::{label_for, stage_for, Fit, APPROX_CHAR_PX};
    let dir = Path::new("/home/dev/videos/02-eth.naivepost");
    assert_eq!(
        label_for(dir, "Cut", Fit::Roomy),
        "/home/dev/videos/02-eth.naivepost · Cut",
        "roomy: the path and the tab's word"
    );
    assert_eq!(
        label_for(dir, "Cut", Fit::Tight),
        "02-eth.naivepost · Cut",
        "tight: the file name and the tab's word"
    );
    assert_eq!(
        label_for(dir, "Cut", Fit::Tightest),
        "02-eth.naivepost",
        "tightest: the file name alone (§1's \"file name + icons only\"; the icons are the bar's own buttons)"
    );
    assert_eq!(label_for(Path::new(""), "Cut", Fit::Roomy), "Cut");
    assert_eq!(
        label_for(Path::new("/a/b.naivepost"), "", Fit::Roomy),
        "/a/b.naivepost"
    );
    assert_eq!(label_for(Path::new(""), "", Fit::Tightest), "");
    let text = label_for(dir, "Cut", Fit::Roomy);
    let natural = text.chars().count() as i32 * APPROX_CHAR_PX;
    assert_eq!(stage_for(&text, natural), Fit::Roomy);
    assert_eq!(stage_for(&text, natural / 2), Fit::Tight);
    assert_eq!(stage_for(&text, natural / 4), Fit::Tightest);
    // An unallocated label (width 0) keeps the widest rung, the 1240 px window §1 opens at.
    assert_eq!(stage_for(&text, 0), Fit::Roomy);
}

/// §1 badge 15's count: the label, one space, then the count-and-size sentence.
#[test]
fn sec_03_shell_1_the_window_s15_the_count_reads_the_label_space_count_size() {
    let (line, _) = prepare::outputs_readout(5, 1_400_000, None);
    let shown = format!("{} {}", prepare::OUTPUTS_LABEL, line);
    assert!(
        shown.starts_with("Prepare: "),
        "§1 spells the row `Prepare: 5 files, 1.4 MB` — label, ONE space, count: {shown:?}"
    );
    let (label, body) = shown
        .split_once(' ')
        .expect("label and count separated by a space");
    assert_eq!(
        label,
        prepare::OUTPUTS_LABEL,
        "exactly one space joins them: {shown:?}"
    );
    assert!(
        !body.starts_with(' '),
        "no double blank after the label: {shown:?}"
    );
    assert!(
        !body.contains(':'),
        "the count carries no prefix of its own: {shown:?}"
    );
}

/// S6: the markers still decide the level but never reach the screen.
#[test]
fn sec_03_shell_1_the_window_s6_the_log_level_rule_strips_the_marker_and_colours_the_rest() {
    use naivepost::ui::log_level::{self, Level};
    assert_eq!(log_level::level_of(">>> cut: 3 clips"), Level::Progress);
    assert_eq!(log_level::level_of("!!! frames failed"), Level::Failure);
    assert_eq!(log_level::level_of("    $ ffmpeg -i x"), Level::Detail);
    assert_eq!(log_level::level_of("line restored to 00:11"), Level::Plain);
    assert_eq!(log_level::body_of(">>> cut: 3 clips"), "cut: 3 clips");
    assert_eq!(log_level::body_of("!!! frames failed"), "frames failed");
    assert_eq!(log_level::body_of("    $ ffmpeg -i x"), "$ ffmpeg -i x");
    assert_eq!(
        log_level::body_of("line restored to 00:11"),
        "line restored to 00:11"
    );
    // §7's link line keeps the indent inside its marker, so the message keeps it too.
    assert_eq!(
        log_level::body_of(">>>   this run's exchanges, images included: llm/x.html"),
        "  this run's exchanges, images included: llm/x.html"
    );
    assert_eq!(
        Level::Failure.tag(),
        Some(log_level::FAILURE_TAG),
        "failure is the red one"
    );
    assert_eq!(
        Level::Detail.tag(),
        Some(log_level::DETAIL_TAG),
        "detail is the dimmed one"
    );
    assert_eq!(
        Level::Progress.tag(),
        None,
        "progress is PLAIN: no tag, the theme's own colour"
    );
    assert_eq!(
        Level::Plain.tag(),
        None,
        "an unmarked line draws the same plain"
    );
}
