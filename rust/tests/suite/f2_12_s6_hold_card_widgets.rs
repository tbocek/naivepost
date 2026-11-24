// F2.12 S6 (`double left-click a card → holds it and Insert becomes Edit`) — THE WIRE. The rule lives in
// `src/ui/cut_card_hold.rs`; this file proves the painted band's own gesture reaches it: a press is emitted on
// the gesture the page attached, at a pixel the card was painted at, and what comes back is the held card plus the
// button's word — the two things S6 says change.
//
// Review Cut UI #13: a right-click takes an insert OUT (§06 §2) and holds nothing; a press holds only on the
// card's ink (its marker over the pictures, or its plate), not anywhere in its seconds at any height; and a miss
// says nothing, so the footage pick-up the same double click makes keeps its sentence.
//
// One application, one `connect_activate`, exactly one `#[test]`, like `insert_form_widgets.rs`: these checks
// mutate process-shared state (this window's cut slot, its held clip, the status line), so they run once in
// sequence and report through flags the test asserts on at the end.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{self, Seg};
use naivepost::shell::Page;
use naivepost::timeline::Recording;
use naivepost::ui;
use naivepost::ui::cut_card_hold as hold;

use crate::common;
use common::{
    clip, cut_button as button, fixture_dir, hold_last_window, release_last_window, settle,
    status_text, tape,
};

static RAN_DOUBLE: AtomicBool = AtomicBool::new(false);
static RAN_RIGHT: AtomicBool = AtomicBool::new(false);
static RAN_FOOTAGE: AtomicBool = AtomicBool::new(false);
static RAN_PRESSED: AtomicBool = AtomicBool::new(false);
static RAN_RULE: AtomicBool = AtomicBool::new(false);

/// A spliced card: `s == e` with a `dur`, which is what makes it an insert (`Seg::is_insert`).
fn card(at: f64, dur: f64, path: &str) -> Seg {
    Seg {
        s: at,
        e: at,
        dur,
        ins: path.to_string(),
        ..Default::default()
    }
}

/// A button's word, as the page's own accessor reads it (`label` is an Option on a button built from icon
/// name, so an unwrap names the widget rather than hiding that it went missing).
fn word(window: &adw::ApplicationWindow, name: &str) -> String {
    button(window, name).label().unwrap_or_default().to_string()
}

/// A window sitting on the Cut tab with this tape and cut, the way `insert_form_widgets.rs` builds one.
fn cut_page(
    app: &adw::Application,
    tape: &[Recording],
    seeded: &cut::Cut,
) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);
    ui::set_session_recordings(tape);
    ui::seed_review_cut(seeded);
    ui::set_held_clip(None);
    ui::clear_selection(&window);
    settle();
    window
}

/// Fire the band's own hold gesture the toolkit's way, at band pixel `(x, y)`. `released` carries
/// `(n_press, x, y)`; the gesture is the left button's, so the button is not the question.
fn press_left_at(x: f64, y: f64, n_press: i32) {
    let gesture = ui::cut_card_hold::card_hold_gesture_for_test()
        .expect("the page wired a card-hold press onto the painted band");
    gesture.emit_by_name::<()>("released", &[&n_press, &x, &y]);
    settle();
}

/// The middle of the first picture row: where a card's marker is drawn.
fn picture_y() -> f64 {
    let rows = ui::cut_tracks::rows_for_press(&ui::cut_view::band_scene_for());
    rows.pictures + rows.row_h / 2.0
}

/// A press on the picture row at `x`.
fn press_left(x: f64, n_press: i32) {
    press_left_at(x, picture_y(), n_press);
}

/// The x of a second, through the span the band paints its bars with — so the press lands where the ink is.
fn x_of(t: f64) -> f64 {
    ui::cut_card_hold::span_of_for_test().x_of(t)
}

/// S6: a double left click on a card holds it, and `insert-button` says `Edit` under the hand.
fn f2_12_s6_a_double_click_on_a_card_holds_it(app: &adw::Application) {
    let seeded = cut::Cut {
        segs: vec![clip(0.0, 90.0), card(30.0, 4.0, "assets/tier.svg")],
        ..Default::default()
    };
    let window = cut_page(app, &tape(), &seeded);
    assert_eq!(
        ui::cut_hand::held_clip(),
        None,
        "the page opened with nothing in hand"
    );
    assert_eq!(word(&window, "insert-button"), "Insert");

    // A spliced card is drawn as a marker at its second (it costs the session no time): the press lands on it.
    press_left(x_of(30.0) + 1.0, 2);

    let held = ui::cut_hand::held_clip().expect("the double click took the card up");
    assert_eq!(
        held.ins, "assets/tier.svg",
        "the card under the ink came into the hand"
    );
    assert_eq!(
        held.s, 30.0,
        "and it is that card, not its neighbour: {:?}",
        held
    );
    assert_eq!(
        word(&window, "insert-button"),
        naivepost::cut_insert::edit_verb(true),
        "S6: Insert becomes Edit under a held card"
    );
    assert!(
        status_text(&window).contains("tier.svg"),
        "{}",
        status_text(&window)
    );
    let held_now = ui::cut_hand::held_clip().expect("the gesture left the card in hand");
    assert!(
        naivepost::cut_insert::hold(Some(&held_now)),
        "a card held by the double click is a card to the button's own predicate: {held_now:?}"
    );
    assert!(
        status_text(&window).contains("Edit"),
        "the line names the new word: {}",
        status_text(&window)
    );
    window.close();
}

/// §06 §2: the right button takes an insert out and holds nothing (first rewrite: the hold's gesture took every
/// button, so the same right press removed the card and put it in the hand).
fn f2_12_s6_a_right_click_takes_the_card_out_and_holds_nothing(app: &adw::Application) {
    let seeded = cut::Cut {
        segs: vec![clip(0.0, 90.0), card(30.0, 4.0, "assets/tier.svg")],
        ..Default::default()
    };
    let window = cut_page(app, &tape(), &seeded);
    let gesture = ui::cut_card_hold::card_hold_gesture_for_test().expect("the hold is wired");
    assert_eq!(gesture.button(), 1, "the hold is the left button's");
    assert!(!hold::holds_card(1), "one press is not a hold");
    let rows = ui::cut_tracks::rows_for_press(&ui::cut_view::band_scene_for());
    // The card's plate, where a right press takes it out.
    let took = ui::cut_band_marks::right_press_at(&window, x_of(30.0) + 4.0, rows.pictures + 4.0);
    assert!(took, "the right press on the plate took the card out");
    assert_eq!(
        ui::cut_hand::held_clip(),
        None,
        "and nothing came into the hand"
    );
    assert!(
        !ui::window::newest_review_cut()
            .segs
            .iter()
            .any(|seg| !seg.ins.is_empty()),
        "the card left the cut"
    );
    window.close();
}

/// S6's other half: a press on footage holds NOTHING and changes nothing — a card nobody aimed at must not
/// drop a card someone already holds.
fn f2_12_s6_a_press_on_footage_holds_nothing(app: &adw::Application) {
    let seeded = cut::Cut {
        segs: vec![clip(0.0, 90.0), card(30.0, 4.0, "assets/tier.svg")],
        ..Default::default()
    };
    let window = cut_page(app, &tape(), &seeded);
    // Take a card up first: the refusal must leave THAT hand alone, not merely hold nothing new.
    press_left(x_of(30.0) + 1.0, 2);
    let before = ui::cut_hand::held_clip().expect("the card is in hand before the miss");

    let status = ui::window::find_status(window.upcast_ref()).expect("the status line");
    status.set_text("the footage pick-up's own sentence");
    press_left(x_of(10.0), 2);

    assert_eq!(
        ui::cut_hand::held_clip().map(|seg| seg.ins).as_deref(),
        Some("assets/tier.svg"),
        "a miss keeps the hand"
    );
    assert_eq!(ui::cut_hand::held_clip().unwrap().s, before.s);
    assert_eq!(
        status_text(&window),
        "the footage pick-up's own sentence",
        "a miss says nothing over what the same double click said"
    );

    // The card's four seconds after its marker are the footage's, drawn as footage: a press there holds nothing.
    ui::set_held_clip(None);
    ui::refresh_insert_button(&window);
    press_left(x_of(32.0), 2);
    assert_eq!(
        ui::cut_hand::held_clip(),
        None,
        "a press in the footage after a spliced card is not on the card"
    );
    // Nor does a press on the ruler above the marker.
    press_left_at(x_of(30.0) + 1.0, 2.0, 2);
    assert_eq!(ui::cut_hand::held_clip(), None, "the ruler is not the card");
    press_left(x_of(30.0) + 1.0, 2);
    assert!(ui::cut_hand::held_clip().is_some(), "the marker is");
    assert_eq!(
        word(&window, "insert-button"),
        "Edit",
        "and a miss does not un-word the button either"
    );
    window.close();
}

/// S6 through the BUTTON's own predicate: a card held by the gesture is a card to `cut_insert::hold`, which
/// is the one door `refresh_insert_button` reads the `Edit` word from. The word is not free text on the
/// button, so proving the pair here is what makes the gesture's work load-bearing rather than cosmetic.
fn f2_12_s6_a_held_card_presses_as_edit(app: &adw::Application) {
    let seeded = cut::Cut {
        segs: vec![clip(0.0, 90.0), card(30.0, 4.0, "assets/tier.svg")],
        ..Default::default()
    };
    let window = cut_page(app, &tape(), &seeded);
    press_left(x_of(30.0) + 1.0, 2);
    let held = ui::cut_hand::held_clip().expect("the double click held the card");
    assert!(
        naivepost::cut_insert::hold(Some(&held)),
        "the press's own predicate must call a card held by the gesture a card: {held:?}"
    );
    assert_eq!(
        word(&window, "insert-button"),
        naivepost::cut_insert::edit_verb(true)
    );
    // And the hand is the card the band was aimed at, not the footage around it: same `s`, same file.
    // The hand is the card the band was aimed at, not the footage around it: same `s`, same file.
    assert_eq!(
        (held.s, held.e, held.dur),
        (30.0, 30.0, 4.0),
        "the spliced card, whole: {held:?}"
    );
    // With the card gone from the hand the same predicate stops answering yes, so the word follows the hand
    // back -- which is the other side of the same door the gesture pressed.
    ui::set_held_clip(None);
    ui::refresh_insert_button(&window);
    assert!(
        !naivepost::cut_insert::hold(ui::cut_hand::held_clip().as_ref()),
        "no hand, no card"
    );
    assert_eq!(
        word(&window, "insert-button"),
        "Insert",
        "the word follows the hand back"
    );
    window.close();
}

/// The gate the handler asks, stated once: a second or later click of the left button's gesture.
fn f2_12_s6_the_gate_is_the_rule(app: &adw::Application) {
    assert!(hold::holds_card(2), "a second left click is a hold");
    assert!(hold::holds_card(3), "and a third is");
    assert!(
        !hold::holds_card(1),
        "a lone left click is the line's, not this rule's"
    );
    let _ = app;
}

fn window_round() {
    common::one_app_round(|app| {
        f2_12_s6_a_double_click_on_a_card_holds_it(app);
        RAN_DOUBLE.store(true, Ordering::SeqCst);
        f2_12_s6_a_right_click_takes_the_card_out_and_holds_nothing(app);
        RAN_RIGHT.store(true, Ordering::SeqCst);
        f2_12_s6_a_press_on_footage_holds_nothing(app);
        RAN_FOOTAGE.store(true, Ordering::SeqCst);
        f2_12_s6_a_held_card_presses_as_edit(app);
        RAN_PRESSED.store(true, Ordering::SeqCst);
        f2_12_s6_the_gate_is_the_rule(app);
        RAN_RULE.store(true, Ordering::SeqCst);
    });
}

#[test]
fn f2_12_s6_hold_card_wire() {
    // Pin cwd to our own temp root BEFORE anything builds: the presses resolve the project through
    // `startup::session_dir(current_dir())`, and leaving it at rust/ writes a stray
    // `rust/session.naivepost/` into the repo.
    let root = std::env::temp_dir().join(format!("np-cardhold-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    window_round();
    assert!(
        RAN_DOUBLE.load(Ordering::SeqCst),
        "the double-click check never ran"
    );
    assert!(
        RAN_RIGHT.load(Ordering::SeqCst),
        "the right-click check never ran"
    );
    assert!(
        RAN_FOOTAGE.load(Ordering::SeqCst),
        "the footage-miss check never ran"
    );
    assert!(
        RAN_PRESSED.load(Ordering::SeqCst),
        "the held-card Edit check never ran"
    );
    assert!(RAN_RULE.load(Ordering::SeqCst), "the gate check never ran");
}
