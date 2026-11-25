//! §06-effects#5-cards-svg-inserts through the widgets: a card animating to 2 s opens the form's Seconds at `2.0`
//! ([`naivepost::produce_cards::offer_seconds`]), since ffprobe reads an SVG as one frame.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Seg};
use naivepost::cut_cards as cards;
use naivepost::cut_insert as ins;
use naivepost::cut_screen;
use naivepost::shell::Page;
use naivepost::timeline::Recording;
use naivepost::ui;

use crate::common;
use common::{clip, fixture_dir, hold_last_window, release_last_window, settle, status_text, tape};

static RAN_LENGTH: AtomicBool = AtomicBool::new(false);
static RAN_FIELD: AtomicBool = AtomicBool::new(false);
static RAN_APPLY: AtomicBool = AtomicBool::new(false);
static RAN_ANSWER: AtomicBool = AtomicBool::new(false);

fn cut_page(
    app: &adw::Application,
    tape: &[Recording],
    seeded: &cut::Cut,
) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock)"
    );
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
    ui::note_place(false);
    settle();
    window
}

/// A named widget anywhere under `root` (the form nests entries in rows); lookups start at this window.
fn child_named(root: &impl AsRef<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
    let root = root.as_ref();
    if root.widget_name() == name {
        return Some(root.clone());
    }
    for child in root.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Ok(widget) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        if let Some(found) = child_named(&widget, name) {
            return Some(found);
        }
    }
    None
}

fn child_entry(root: &impl AsRef<gtk::Widget>, name: &str) -> gtk::Entry {
    child_named(root, name)
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
        .unwrap_or_else(|| panic!("the insert form drew no {name}"))
}

/// Animates for exactly 2 s, then holds; no probe is handed in, so 2.0 can only come from the document.
fn timed_card(name: &str) -> String {
    write_card_file(
        name,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\"\
         viewBox=\"0 0 1920 1080\"><rect width=\"1920\" height=\"1080\" fill=\"#0d1117\"/>\
         <text x=\"100\" y=\"200\" opacity=\"0\">Board<animate attributeName=\"opacity\" values=\"0;1\"\
         keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/></text></svg>",
    )
}

/// Declares one hole; its value rides on the path as `?title=…` (§G).
fn declared_card(name: &str) -> String {
    let file = write_card_file(
        name,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\">\
         <!-- Input: title | Title | what the board says -->\
         <text x=\"100\" y=\"200\">{{title}}</text>\
         <text x=\"100\" y=\"300\" opacity=\"0\">New<animate attributeName=\"opacity\" values=\"0;1\"\
         keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/></text></svg>",
    );
    format!("{file}?title=Best maps")
}

fn write_card_file(name: &str, doc: &str) -> String {
    let dir = std::env::temp_dir().join(format!("np-card-len-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("card dir");
    let path = dir.join(name);
    std::fs::write(&path, doc).expect("card written");
    path.to_string_lossy().to_string()
}

/// S3 + §5: the form opens at the card's own seconds (`selection → file → default`).
fn the_form_opens_at_the_cards_own_seconds(app: &adw::Application) {
    let window = cut_page(
        app,
        &tape(),
        &cut::Cut {
            segs: vec![clip(0.0, 90.0)],
            ..Default::default()
        },
    );
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
    let path = timed_card("timed.svg");
    let said = ui::insert_chosen_with_length(&window, std::path::Path::new(&path), 20.0, None);
    settle();
    assert!(said.contains("timed.svg"), "{said}");
    let seconds = child_entry(&window, "insert-seconds").text().to_string();
    assert_eq!(
        seconds, "2.0",
        "the card's last moving moment, not the default: {said}"
    );
    assert_ne!(
        seconds,
        format!("{:.1}", ins::DEFAULT_SECONDS),
        "P.policy.insertDefaultSeconds never reached this"
    );
    window.close();
}

/// §5/S4: a card asked for with `?title=…` gets its hole's field, holding the path's value.
fn the_paths_argument_lands_in_its_field(app: &adw::Application) {
    let window = cut_page(
        app,
        &tape(),
        &cut::Cut {
            segs: vec![clip(0.0, 90.0)],
            ..Default::default()
        },
    );
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
    let asked = declared_card("declared.svg");
    // The chooser hands back the file; the query on its path is what the plan reads (§G).
    let file = asked.split('?').next().unwrap_or(&asked);
    ui::insert_chosen_with_length(&window, std::path::Path::new(file), 20.0, None);
    settle();
    assert!(
        child_named(&window, "insert-field-title").is_some(),
        "the card's declared `title` hole has its own entry"
    );
    // A card chosen fresh has nothing typed yet: the field asks rather than guessing.
    assert_eq!(
        child_entry(&window, "insert-field-title").text().as_str(),
        ""
    );
    assert_eq!(
        child_entry(&window, "insert-seconds").text().as_str(),
        "2.0"
    );
    window.close();
}

/// S4/S5 (live): choosing the card places it and says §G's sentence, as [`ins::status_line`] builds it.
fn placing_says_what_the_logic_would_say(app: &adw::Application) {
    let seeded = cut::Cut {
        segs: vec![clip(0.0, 90.0)],
        ..Default::default()
    };
    let was = cut_screen::cut_seconds(&seeded);
    let window = cut_page(app, &tape(), &seeded);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
    let path = timed_card("spliced.svg");
    ui::insert_chosen_with_length(&window, std::path::Path::new(&path), 20.0, None);
    settle();

    let after = cut_of();
    let placed: &Seg = after
        .segs
        .iter()
        .find(|seg| seg.is_insert())
        .expect("the card is in the cut");
    assert_eq!(
        (placed.s, placed.e),
        (20.0, 20.0),
        "BETWEEN splices: s == e"
    );
    assert_eq!(placed.dur, 2.0, "for the card's own two seconds");
    let now = cut_screen::cut_seconds(&after);
    let line = status_text(&window);
    let how = "between the footage, which is cut open for it";
    let expected = ins::status_line(&path, 20.0, 2.0, how, now, was);
    assert_eq!(
        line, expected,
        "the widget's sentence is the logic's sentence"
    );
    window.close();
}

/// §G + §5: what goes into `insert-field-title` lands on the clip's source path; a blank hole writes no argument,
/// and a path already carrying one keeps it.
fn typed_answers_land_on_the_paths_arguments(app: &adw::Application) {
    let window = cut_page(
        app,
        &tape(),
        &cut::Cut {
            segs: vec![clip(0.0, 90.0)],
            ..Default::default()
        },
    );
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });

    // (a) One hole, one answer: the stored source carries it, and the answered document has no hole left.
    let plain = write_card_file(
        "answered.svg",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\">\
         <!-- Input: title | Title | what the board says -->\
         <text x=\"100\" y=\"200\">{{title}}</text>\
         <text x=\"100\" y=\"300\" opacity=\"0\">New<animate attributeName=\"opacity\" values=\"0;1\" \
         keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/></text></svg>",
    );
    ui::insert_chosen_with_length(&window, std::path::Path::new(&plain), 20.0, Some(4.0));
    settle();
    field_entry(&window, "insert-field-title").set_text("Best maps");
    // The typed answer lands after the forms' pause, re-placing the same card.
    common::wait_until("the typed title lands on the card's path", || {
        cut_of()
            .segs
            .iter()
            .any(|seg| seg.is_insert() && seg.ins.contains("title="))
    });
    assert_eq!(
        cut_of().segs.iter().filter(|seg| seg.is_insert()).count(),
        1,
        "one card, rewritten in place"
    );
    let placed = cut_of()
        .segs
        .into_iter()
        .find(|seg| seg.is_insert())
        .expect("the answered card is in the cut");
    let args = cards::split_path(&placed.ins).args;
    assert_eq!(
        args,
        vec![("title".to_string(), "Best maps".to_string())],
        "the typed answer rides on the path the render will read: {:?}",
        placed.ins
    );
    // An explicit Seconds answer (4.0) outranks the card's own length (`cut_insert::default_length`).
    assert_eq!(
        placed.dur, 4.0,
        "what the entry held is what the slot got: {:?}",
        placed.ins
    );
    // §8's arrival sentence leads the line: what the typed parameters did, then where the card landed.
    let said = status_text(&window);
    assert!(
        said.starts_with(cards::FILLED_IN),
        "`{}` starts with §8's `{}`: {said}",
        cards::FILLED_IN,
        cards::FILLED_IN
    );
    assert!(
        said.contains("filled in \u{2014}"),
        "the note is ahead of the placement sentence, not after it: {said}"
    );
    let doc = std::fs::read_to_string(&plain).expect("the card file");
    let answered: Vec<String> = ins::answered_holes(&doc, &args)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        answered,
        vec!["title".to_string()],
        "that answer fills the hole it names"
    );
    assert!(
        !cards::fill(&doc, &args).contains("{{title}}"),
        "the filled document has no hole left for the producer to leave unfilled"
    );
    window.close();

    // (b) nothing typed: no `?` at all, so the card is asked about as the bare file it is.
    let window = cut_page(
        app,
        &tape(),
        &cut::Cut {
            segs: vec![clip(0.0, 90.0)],
            ..Default::default()
        },
    );
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
    ui::insert_chosen_with_length(&window, std::path::Path::new(&plain), 20.0, Some(4.0));
    settle();
    let bare = cut_of()
        .segs
        .into_iter()
        .find(|seg| seg.is_insert())
        .expect("the unanswered card is in the cut");
    assert_eq!(
        bare.ins, plain,
        "an empty field writes no argument: {}",
        bare.ins
    );
    window.close();

    // (c) a path that already carries an argument keeps it and gains the typed one, round-tripping split/join.
    let window = cut_page(
        app,
        &tape(),
        &cut::Cut {
            segs: vec![clip(0.0, 90.0)],
            ..Default::default()
        },
    );
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
    // Two holes, so one answer can join an argument the path already carried.
    let two_holes = write_card_file(
        "written.svg",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\">\
         <!-- Input: title | Title | what the board says -->\
         <!-- Input: who | Who | whose record it is -->\
         <text x=\"100\" y=\"200\">{{title}}</text>\
         <text x=\"100\" y=\"300\">{{who}}</text>\
         <text x=\"100\" y=\"400\" opacity=\"0\">New<animate attributeName=\"opacity\" values=\"0;1\" \
         keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/></text></svg>",
    );
    let written = format!("{two_holes}?keep=on");
    window.close();
    // `answer_path` asked directly about a source already carrying `keep=on`, as a re-edited card's clip is.
    let joined = ins::answer_path(
        &written,
        &[("title".to_string(), "Ranks & records".to_string())],
    );
    let args = cards::split_path(&joined).args;
    assert_eq!(
        args.iter().filter(|(key, _)| key == "keep").count(),
        1,
        "the argument the path already carried survives exactly once: {joined}"
    );
    assert!(
        args.iter()
            .any(|(key, value)| key == "title" && value == "Ranks & records"),
        "and the typed one joins it: {joined}"
    );
    assert_eq!(
        cards::join_path(&cards::split_path(&joined)),
        joined,
        "the path round-trips, so the render splits what the form wrote"
    );
    window.close();
}

/// The visible insert-form holder: an unscoped name exists once per tab and in closed windows, so it is reached from
/// a widget only the open form draws.
fn live_holder(window: &adw::ApplicationWindow) -> gtk::Box {
    child_named(window, "insert-mode-between")
        .and_then(|radio| radio.parent())
        .and_then(|parent| parent.downcast::<gtk::Box>().ok())
        .expect("the open insert form drew its BETWEEN radio inside the form box")
}

fn field_entry(window: &adw::ApplicationWindow, name: &str) -> gtk::Entry {
    let holder = live_holder(window);
    child_named(&holder, name)
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
        .unwrap_or_else(|| {
            panic!(
                "the open insert form drew no {name} under {:?}",
                all_names(holder.upcast_ref())
            )
        })
}

/// Every widget name below `root`, so a miss says what WAS drawn rather than only what was not.
fn all_names(root: &gtk::Widget) -> Vec<String> {
    let mut out = vec![root.widget_name().to_string()];
    for child in root.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Ok(widget) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        out.extend(all_names(&widget));
    }
    out
}

fn cut_of() -> cut::Cut {
    cut::Cut {
        segs: ui::review_cut_segs(),
        ..Default::default()
    }
}

fn window_round() {
    common::one_app_round(|app| {
        the_form_opens_at_the_cards_own_seconds(app);
        RAN_LENGTH.store(true, Ordering::SeqCst);
        the_paths_argument_lands_in_its_field(app);
        RAN_FIELD.store(true, Ordering::SeqCst);
        placing_says_what_the_logic_would_say(app);
        RAN_APPLY.store(true, Ordering::SeqCst);
        typed_answers_land_on_the_paths_arguments(app);
        RAN_ANSWER.store(true, Ordering::SeqCst);
    });
}

#[test]
fn sec_06_effects_5_cards_svg_inserts_wire_a_cards_own_length_reaches_the_form_through_real_widgets(
) {
    // Pin cwd before anything builds: the presses resolve the project from the working directory.
    let root = std::env::temp_dir().join(format!("np-card-len-root-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    window_round();
    assert!(
        RAN_LENGTH.load(Ordering::SeqCst),
        "the offered-length check never ran"
    );
    assert!(
        RAN_FIELD.load(Ordering::SeqCst),
        "the declared-field check never ran"
    );
    assert!(
        RAN_APPLY.load(Ordering::SeqCst),
        "the Apply check never ran"
    );
    assert!(
        RAN_ANSWER.load(Ordering::SeqCst),
        "the typed-answer-to-path check never ran"
    );
}
