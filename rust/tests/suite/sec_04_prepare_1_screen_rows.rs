//! §04-prepare §1 Screen badge 1: the source rows' faces read off a real window, the symbols in §4's order and a
//! split toggle that is not the mic. One application round, every check inside it.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use gtk4 as gtk;
use naivepost::project::Project;
use naivepost::ui;

const ITEM: &str = "sec_04_prepare_1_screen";

static RAN_ORDER: AtomicBool = AtomicBool::new(false);
static RAN_SPLIT_FACE: AtomicBool = AtomicBool::new(false);

fn rows_round() {
    common::one_app_round(|app| {
        let window = prepare_window(app);
        lay_out();
        let mut ran: Vec<&str> = Vec::new();
        run_check(&mut ran, "order", || {
            the_row_draws_the_symbols_in_order(&window)
        });
        run_check(&mut ran, "split", || {
            the_split_toggle_is_not_the_mic(&window)
        });
        window.close();
        // Each flag is set only by a check that passed, so a red check stays red however cargo orders the tests.
        if ran.contains(&"order") {
            RAN_ORDER.store(true, Ordering::SeqCst);
        }
        if ran.contains(&"split") {
            RAN_SPLIT_FACE.store(true, Ordering::SeqCst);
        }
        assert_eq!(
            ran,
            vec!["order", "split"],
            "{ITEM}: a row-face check failed — {ran:?} passed"
        );
    });
}

/// Run one check, marking it passed only if it did; the round reports every failure together.
fn run_check<'a>(ran: &mut Vec<&'a str>, name: &'a str, check: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)).is_ok() {
        ran.push(name);
    }
}

#[test]
fn sec_04_prepare_1_screen_s4_the_row_draws_name_warning_more_and_remove_in_order() {
    common::pin_private_cwd();
    rows_round();
    assert!(RAN_ORDER.load(Ordering::SeqCst), "the round never ran");
}

#[test]
fn sec_04_prepare_1_screen_s4_the_split_toggle_is_not_the_mic() {
    common::pin_private_cwd();
    rows_round();
    assert!(
        RAN_SPLIT_FACE.load(Ordering::SeqCst),
        "the split-toggle face check never ran"
    );
}

/// §4's row left to right: the name taking the free width, ⚠ where earned, ⋯, 🗑; the rest is in ⋯.
fn the_row_draws_the_symbols_in_order(window: &adw::ApplicationWindow) {
    let row = widget(window, "source-row-0");
    let inner = row
        .first_child()
        .expect("the row holds its box of controls");
    let names: Vec<String> = inner
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|o| o.downcast_ref::<gtk::Widget>().cloned())
        .map(|child| child.widget_name().to_string())
        .collect();
    println!("{ITEM} s4 row-0 children in order: {names:?}");

    // What §4 gives every row, plus ⚠ only if the fixture's name has no timestamp.
    let symbols: Vec<&str> = [
        "pick-0",
        "source-name-0",
        "length-0",
        "warning-0",
        "more-0",
        "remove-0",
    ]
    .into_iter()
    .filter(|wanted| names.iter().any(|name| name == wanted))
    .collect();
    let expected: Vec<&str> = if names.iter().any(|name| name == "warning-0") {
        vec![
            "pick-0",
            "source-name-0",
            "length-0",
            "warning-0",
            "more-0",
            "remove-0",
        ]
    } else {
        vec!["pick-0", "source-name-0", "length-0", "more-0", "remove-0"]
    };
    assert_eq!(
        symbols, expected,
        "{ITEM} §4: the row's faces are not check, name, length, ⚠, ⋯, 🗑 in that order — found {names:?}"
    );
    // The settings are no longer on the line: they sit in ⋯.
    for gone in ["kind-0", "narrator-0", "separate-0", "sound-0"] {
        assert!(
            !names.iter().any(|name| name == gone),
            "{ITEM} §4: {gone} stands on the row's line, not in ⋯ — found {names:?}"
        );
    }

    // The length takes the free width, so it stays beside the name and the tools sit at the row's end.
    assert!(
        widget(window, "length-0").hexpands() && !widget(window, "source-name-0").hexpands(),
        "{ITEM} §4: the length is the expander"
    );
    // ⋯ faint on a row nobody points at, checked or not; the check not drawn until a file is checked, then on every
    // row.
    let more = widget(window, "more-0");
    assert!(
        more.opacity() > 0.0 && more.opacity() < 0.5 && more.can_target(),
        "{ITEM} §4: ⋯ is faint, and can be hit, on a row nobody points at"
    );
    let pick = widget(window, "pick-0")
        .downcast::<gtk::CheckButton>()
        .expect("the row's check");
    assert_eq!(
        pick.opacity(),
        0.0,
        "{ITEM} §4: no check drawn on a row nobody points at"
    );
    pick.set_active(true);
    assert_eq!(
        pick.opacity(),
        1.0,
        "{ITEM} §4: a checked row shows its check"
    );
    assert!(
        more.opacity() > 0.0 && more.can_target(),
        "{ITEM} §4: a checked row keeps its ⋯"
    );
    pick.set_active(false);
    assert_eq!(pick.opacity(), 0.0);
}

/// The split check says what it is in words, not with the mic, and §4 greys it on a split product.
fn the_split_toggle_is_not_the_mic(window: &adw::ApplicationWindow) {
    let separate = widget(window, "separate-0")
        .downcast::<gtk::CheckButton>()
        .expect("the split control is a check in ⋯");
    assert_eq!(
        separate.label().unwrap_or_default().as_str(),
        naivepost::sources::SEPARATE_LABEL,
        "{ITEM} §4: the split check is labelled, so it cannot read as a mic after the file name"
    );
    let tip = separate.tooltip_text().unwrap_or_default().to_string();
    assert!(
        tip.contains(naivepost::sources::SEPARATE_TIP.trim_end()),
        "{ITEM} §4: the check still explains itself, got {tip:?}"
    );
    // Renaming the first source to a split product's name (what `sources::separable` reads) greys the check.
    let session = ui::session_handle();
    let renamed = {
        let mut project = session.borrow_mut();
        let held = project
            .sources
            .first_mut()
            .expect("the fixture has a source row");
        let stem = held
            .path
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(held.path.as_str());
        held.path = format!("{stem}.voice.mkv");
        held.path.clone()
    };
    ui::source_rows_refresh::redraw(window);
    lay_out();
    let split_product = widget(window, "separate-0")
        .downcast::<gtk::CheckButton>()
        .expect("the row keeps its split check");
    assert!(
        !split_product.is_sensitive(),
        "{ITEM} §4: the split is greyed on a split product — {renamed:?} is one, and the check stayed live"
    );
}

fn fixture() -> Project {
    naivepost::project::load(&common::fixture_dir()).expect("the fixture loads")
}

fn prepare_window(app: &adw::Application) -> adw::ApplicationWindow {
    let window = ui::build_window(app, &fixture(), "Prepare");
    common::size_to_minimum(&window);
    window
}

/// Let GTK allocate the tree: `present()` alone lays nothing out until pending events run.
fn lay_out() {
    let context = glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
}

fn widget(window: &adw::ApplicationWindow, name: &str) -> gtk::Widget {
    ui::find_source_widget(window, name).unwrap_or_else(|| panic!("{ITEM}: no widget named {name}"))
}
