// F2.12 S4, THE FORM'S FOOT (2026-11-19): the Insert form is live like every effect form, so it ends with the note
// "Kept as you type — ↶ Undo takes the whole edit back." and has no buttons at all. Before, its "Insert it" and
// Cancel sat in a footer box of their own that the page laid out BELOW THE BAND, away from the form; the user picked
// a logo, saw no button, and nothing was placed. While the form is open the idle readings step aside
// (`cut_form_frame::set_readings`, §S4's "in place of the idle readings") and they come back when ✕ closes it.
// The rules behind the form stay `src/cut_insert.rs`'s; `f2_12_insert_form_is_live.rs` proves the live answers.
//
// Widgets asserted on: `insert-form-footer` (the note label at the form's foot), `cut-form` (the idle grid),
// `cut-form-close` (fired), `insert-heading`, `insert-seconds`.
//
// One application, one `connect_activate`, exactly one `#[test]`: like its siblings, these checks mutate
// process-shared state (this window's insert slot, its held clip, the status line), so they run once in
// sequence inside a single `Application::run` and report through flags the test asserts on afterwards. Each
// gets its own temp cwd root so nothing writes into `rust/`.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Seg};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle, status_text, tape};

static RAN_READINGS: AtomicBool = AtomicBool::new(false);
static RAN_FOOTER: AtomicBool = AtomicBool::new(false);
static RAN_APPLY: AtomicBool = AtomicBool::new(false);
static RAN_CANCEL: AtomicBool = AtomicBool::new(false);

/// A window sitting on the Cut tab with one kept scene, so a line has footage to stand on.
fn cut_page(app: &adw::Application, slug: &str) -> adw::ApplicationWindow {
    let root = std::env::temp_dir().join(format!("np-f212-foot-{}-{slug}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    ui::set_session_recordings(&tape());
    ui::seed_review_cut(&cut::Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 90.0,
            ..Default::default()
        }],
        ..Default::default()
    });
    ui::set_held_clip(None);
    ui::clear_selection(&window);
    // A claimed line: without it every door answers §S1's refusal and no form is drawn at all.
    ui::note_place(true);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
    settle();
    window
}

/// A card with a moving moment of its own, so the form has a length of its own to offer. The same file the
/// `05-insert-form` snapshot stages: an SVG with an `<animateTransform>` ending at 1.6 s.
fn write_timed_card() -> String {
    let dir = std::env::temp_dir().join(format!("np-f212-foot-cards-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("card dir");
    let path = dir.join("timed.svg");
    std::fs::write(
        &path,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\" viewBox=\"0 0 1920 1080\">\
         <!-- Input: title | Title | what the card says -->\
         <rect width=\"1920\" height=\"1080\" fill=\"#0d1117\"/>\
         <g transform=\"translate(0,40)\"><text x=\"960\" y=\"720\" font-size=\"240\" text-anchor=\"middle\" fill=\"#ffffff\">{{title}}</text>\
         <animateTransform attributeName=\"transform\" type=\"translate\" values=\"0 40;0 0\" keyTimes=\"0;1\" dur=\"1.6s\" fill=\"freeze\" additive=\"sum\"/></g></svg>",
    )
    .expect("timed card written");
    path.to_string_lossy().to_string()
}

/// Is `needle` somewhere under `hay`? The parent chain is not public, so the search runs downwards instead.
fn holds(hay: &gtk::Widget, needle: &gtk::Widget) -> bool {
    if std::ptr::eq(hay.as_ptr(), needle.as_ptr()) {
        return true;
    }
    for child in hay.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Ok(widget) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        if holds(&widget, needle) {
            return true;
        }
    }
    false
}

/// Open the insert form through the door the file chooser's own callback calls. The card is the animated one:
/// the snapshot's own `05-insert-form` stage, and the only staging that actually reaches the form drawing —
/// the chooser seam refuses a card with no length of its own, so a plain still never draws a form at all.
fn open_form(window: &adw::ApplicationWindow) {
    let card = write_timed_card();
    let said = ui::insert_chosen_with_length(window, std::path::Path::new(&card), 20.0, None);
    settle();
    assert!(said.contains("timed.svg"), "{said}");
    assert!(ui::insert_open().is_some(), "the form is open: {said}");
}

/// This window's cut as a whole, so its segments are read back the way the page measures them.
fn cut_of() -> cut::Cut {
    cut::Cut {
        segs: ui::review_cut_segs(),
        lanes: ui::review_lanes(),
        ..Default::default()
    }
}

/// §S4: opening a form puts it IN PLACE OF the idle readings — the eight-row grid is not drawn while the
/// form is, and comes back when the pinned ✕ closes it.
fn check_the_form_replaces_the_idle_readings(app: &adw::Application) {
    let window = cut_page(app, "readings");
    let readings =
        common::find_named(&window, "cut-form").expect("the idle readings are `cut-form`");
    assert!(readings.is_visible(), "an idle column shows its readings");

    open_form(&window);

    assert!(
        !readings.is_visible(),
        "§S4: the form sits in the form column IN PLACE OF THE IDLE READINGS, so the grid is not drawn"
    );
    assert!(
        common::find_named(&window, "insert-heading").is_some(),
        "the form drew its own heading line"
    );
    assert!(
        common::find_named(&window, "insert-seconds").is_some(),
        "the form drew its Seconds entry"
    );

    common::find_named(&window, "cut-form-close")
        .expect("the pinned heading carries its ✕")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(
        readings.is_visible(),
        "closing the form brings the idle readings back (§S4)"
    );
    RAN_READINGS.store(true, Ordering::SeqCst);
    window.close();
}

/// F3.8 S5 / F2.12 S4: the form's LAST row is the live note, inside the form, and no button is drawn anywhere for it
/// — not in the form, not in a footer of its own, not under the band.
fn check_the_form_ends_with_its_note_and_no_button(app: &adw::Application) {
    let window = cut_page(app, "footer");
    open_form(&window);
    let holder = common::find_named(&window, "insert-form")
        .and_then(|w| w.downcast::<gtk::Box>().ok())
        .expect("the insert holder is a box");
    let note = common::find_named(&window, "insert-form-footer")
        .and_then(|w| w.downcast::<gtk::Label>().ok())
        .expect("the form ends with its note label");
    assert!(
        holds(holder.upcast_ref(), note.upcast_ref()),
        "the note sits inside the form"
    );
    assert_eq!(
        holder
            .last_child()
            .map(|last| last.widget_name().to_string()),
        Some("insert-form-footer".to_string()),
        "and is its last row"
    );
    assert_eq!(note.text().as_str(), naivepost::fx_band::KEPT_AS_YOU_TYPE);
    assert!(note.is_visible(), "the note is on screen");
    for gone in ["insert-apply-button", "insert-cancel-button"] {
        assert!(
            common::find_named(&window, gone).is_none(),
            "{gone} is gone from the page"
        );
    }
    let mut buttons = Vec::new();
    let mut stack = vec![holder.clone().upcast::<gtk::Widget>()];
    while let Some(node) = stack.pop() {
        if node.downcast_ref::<gtk::Button>().is_some() {
            buttons.push(node.widget_name().to_string());
        }
        let mut child = node.first_child();
        while let Some(widget) = child {
            stack.push(widget.clone());
            child = widget.next_sibling();
        }
    }
    assert!(
        buttons.is_empty(),
        "no button inside the live form: {buttons:?}"
    );
    RAN_FOOTER.store(true, Ordering::SeqCst);
    window.close();
}

/// The file the chooser returned is IN THE CUT as soon as the form is drawn: nothing else was pressed.
fn check_choosing_places_the_card(app: &adw::Application) {
    let window = cut_page(app, "apply");
    let before = cut_of();
    assert_eq!(before.segs.len(), 1, "one kept scene before the insert");
    open_form(&window);

    let said = status_text(&window);
    assert!(
        said.contains("inserted at") && said.contains("\u{21b6} Undo"),
        "the choice said what it did, in cut_insert's own words: {said}"
    );
    let after = cut_of();
    assert_eq!(
        after.segs.iter().filter(|seg| seg.is_insert()).count(),
        1,
        "a card with nothing marked splices one card: {after:?}"
    );
    assert!(ui::insert_open().is_some(), "and the form stands on it");
    RAN_APPLY.store(true, Ordering::SeqCst);
    window.close();
}

/// ✕ closes the form and KEEPS the card: there is no Cancel to take it back, ↶ Undo is the way.
fn check_the_cross_keeps_the_card(app: &adw::Application) {
    let window = cut_page(app, "cancel");
    open_form(&window);
    let placed = cut_of();

    common::find_named(&window, "cut-form-close")
        .expect("the pinned heading carries its ✕")
        .emit_by_name::<()>("clicked", &[]);
    settle();

    assert_eq!(cut_of(), placed, "✕ kept the card as it was");
    assert!(ui::insert_open().is_none(), "✕ closed the form");
    assert!(
        common::find_named(&window, "cut-form")
            .expect("the idle readings")
            .is_visible(),
        "and brought the idle readings back (§S4)"
    );
    assert_eq!(
        status_text(&window),
        "insert kept \u{2014} \u{21b6} Undo takes the whole edit back"
    );
    RAN_CANCEL.store(true, Ordering::SeqCst);
    window.close();
}

#[test]
fn f2_12_s4_the_live_form_ends_with_its_note_and_no_button() {
    common::one_app_round(|app| {
        println!("CHECK 1 the open form replaces the idle readings (§S4)");
        check_the_form_replaces_the_idle_readings(app);
        println!("CHECK 2 the form ends with its live note and draws no button (F3.8 S5)");
        check_the_form_ends_with_its_note_and_no_button(app);
        println!("CHECK 3 choosing the file placed the card");
        check_choosing_places_the_card(app);
        println!("CHECK 4 ✕ closes the form and keeps the card");
        check_the_cross_keeps_the_card(app);
    });
    assert!(
        RAN_READINGS.load(Ordering::SeqCst),
        "the replace-the-readings check never ran"
    );
    assert!(
        RAN_FOOTER.load(Ordering::SeqCst),
        "the note check never ran"
    );
    assert!(
        RAN_APPLY.load(Ordering::SeqCst),
        "the placing check never ran"
    );
    assert!(
        RAN_CANCEL.load(Ordering::SeqCst),
        "the cross check never ran"
    );
}
