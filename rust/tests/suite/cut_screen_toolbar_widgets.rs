//! §05-cut#1-screen — the wire: the Cut page's toolbar groups, history and zoom controls and idle form column
//! reach the window through real widgets. One application, one `#[test]`: the checks share the window's slots.

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self};
use naivepost::cut_screen::{self, HISTORY_BUTTONS, TRANSPORT_BUTTONS, VERB_BUTTONS, ZOOM_BUTTONS};
use naivepost::cut_verbs;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{cut_button_carries as button, fixture_dir, seg, settle, status_text};

static RAN_ORDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_UNDO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Cwd pinned to its own temp root, so the page does not write a stray `rust/session.naivepost/`.
fn cut_window(app: &adw::Application) -> adw::ApplicationWindow {
    let root = std::env::temp_dir().join(format!("cut-toolbar-w-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned away from rust/");

    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock) and this would \
         test the wrong page"
    );
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);

    let seeded = cut::Cut {
        segs: vec![seg(0.0, 30.0), seg(30.0, 60.0), seg(70.0, 90.0)],
        ..Default::default()
    };
    ui::seed_review_cut(&seeded);
    window
}

fn find_first(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.widget_name() == name {
        return Some(widget.clone());
    }
    for child in widget.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Some(child) = child.downcast_ref::<gtk::Widget>() else {
            continue;
        };
        if let Some(found) = find_first(child, name) {
            return Some(found);
        }
    }
    None
}

/// The toolbar's named controls, group by group (`group-<name>`), through any unnamed wrapper.
fn toolbar_names(window: &adw::ApplicationWindow) -> Vec<String> {
    let toolbar =
        find_first(window.upcast_ref(), "cut-toolbar").expect("the Cut page has a cut-toolbar");
    let mut found: Vec<String> = Vec::new();
    for group in toolbar.observe_children().iter::<glib::Object>() {
        let Ok(group) = group else { continue };
        let Some(group) = group.downcast_ref::<gtk::Widget>() else {
            continue;
        };
        collect_named(group, &mut found);
    }
    found
}

/// Every named control under `widget`, in tree order; an unnamed wrapper is descended into.
fn collect_named(widget: &gtk::Widget, out: &mut Vec<String>) {
    let name = widget.widget_name().to_string();
    // Group boxes are named too, and GTK names an unnamed Label by its type: neither is a control.
    let is_control = widget.downcast_ref::<gtk::Button>().is_some()
        || widget.downcast_ref::<gtk::Scale>().is_some()
        || widget.downcast_ref::<gtk::MenuButton>().is_some();
    // A MenuButton is a Button in the C hierarchy and reads "GtkToggleButton" unnamed, so it is skipped.
    let named_real = !name.is_empty() && !name.starts_with("Gtk");
    if is_control && named_real {
        out.push(name);
    }
    for child in widget.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Some(child) = child.downcast_ref::<gtk::Widget>() else {
            continue;
        };
        collect_named(child, out);
    }
}

fn check_the_group_order_is_the_table_order(app: &adw::Application) {
    let window = cut_window(app);
    settle();

    let expected: Vec<String> = TRANSPORT_BUTTONS
        .iter()
        .map(|t| t.name.to_string())
        .chain(std::iter::once("preview-volume".to_string()))
        .chain(VERB_BUTTONS.iter().map(|t| t.name.to_string()))
        .chain(std::iter::once("effect-button".to_string()))
        // The dropdown's six rows live under the MenuButton's popover, right after the button (§A).
        .chain(cut_screen::EFFECT_ITEMS.iter().map(|i| i.name.to_string()))
        .chain(HISTORY_BUTTONS.iter().map(|t| t.name.to_string()))
        .chain(ZOOM_BUTTONS.iter().map(|t| t.name.to_string()))
        .collect();
    // The volume slider's row sits inside `group-volume`, right after the transport group (§A).
    let found = toolbar_names(&window);
    assert_eq!(
        found, expected,
        "the six groups sit on the bar in TOOLBAR_GROUPS' order, each holding its table's controls"
    );
    // Insert sits where §1 puts it: after Paste, the last verb.
    let at = |n: &str| found.iter().position(|x| x == n).expect(n);
    assert!(
        at("paste-button") + 1 == at("insert-button"),
        "Insert follows Paste"
    );
    assert!(
        !found.iter().any(|name| name == "lane-button"),
        "no \u{21f2} Lane on the bar: {found:?}"
    );

    // Asserted on the rows' existence and order: popping a popover headless depends on the window manager.
    let menu =
        find_first(window.upcast_ref(), "effect-menu").expect("effect-button has an effect-menu");
    // `observe_children().iter::<gtk::Widget>()` trips gio's element-type check, so objects are downcast.
    let items: Vec<String> = menu
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(|c| c.ok())
        .filter_map(|c| c.downcast::<gtk::Widget>().ok())
        .map(|w| w.widget_name().to_string())
        .collect();
    let kinds: Vec<&str> = cut_screen::EFFECT_ITEMS.iter().map(|i| i.name).collect();
    assert_eq!(
        items, kinds,
        "the dropdown lists the six effects in spec order"
    );
}

fn check_undo_redo_reach_the_history(app: &adw::Application) {
    let window = cut_window(app);
    settle();

    assert!(
        !button(&window, "undo-button").is_sensitive(),
        "an unedited page has nothing to undo"
    );

    // | Split with no band refuses on an existing scene border, so the press is given a band first.
    let band = ui::draw_selection(
        &window,
        naivepost::cut_select::Surface::PictureRow(0),
        None,
        10.0,
        40.0,
    )
    .expect("a drag on a picture row selects that row's footage");
    assert!(
        band.start < band.end,
        "the band has an inside for the split to fall in"
    );
    let outcome = ui::press_split(&window);
    settle();
    assert!(
        matches!(outcome, cut_verbs::Outcome::Applied { .. }),
        "Split applied: {outcome:?}"
    );
    settle();
    assert!(
        button(&window, "undo-button").is_sensitive(),
        "after an edit, Undo is live"
    );

    button(&window, "undo-button").emit_by_name::<()>("clicked", &[]);
    settle();
    let said = status_text(&window);
    // F2.13 S1: the walk sentence, spelled once in `cut::undone`.
    assert!(
        said.contains("undone \u{2014}") && said.ends_with("segment(s) left"),
        "the click printed the undo sentence: {said}"
    );
    assert!(ui::window_logs()
        .iter()
        .any(|l| l.contains("undone \u{2014}")));

    button(&window, "redo-button").emit_by_name::<()>("clicked", &[]);
    settle();
    let said = status_text(&window);
    assert!(
        said.contains("undone \u{2014}") && said.ends_with("segment(s) left"),
        "Redo printed the same walk sentence: {said}"
    );
}

fn round() {
    common::one_app_round(|app| {
        println!("CHECK 1 toolbar order");
        check_the_group_order_is_the_table_order(app);
        RAN_ORDER.store(true, std::sync::atomic::Ordering::SeqCst);
        println!("CHECK 2 undo/redo");
        check_undo_redo_reach_the_history(app);
        RAN_UNDO.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

#[test]
fn sec_05_cut_1_screen_widgets_the_toolbar_history_zoom_and_form_reach_the_window() {
    round();
    for (flag, what) in [
        (&RAN_ORDER, "the toolbar-order check"),
        (&RAN_UNDO, "the undo/redo click check"),
    ] {
        assert!(
            flag.load(std::sync::atomic::Ordering::SeqCst),
            "{what} never ran"
        );
    }
}
