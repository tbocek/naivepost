//! §07-narrate#1-screen / F4.6 S1: a stored voice the page cannot offer is said, naming which of the two ways it
//! went missing, and `own` reaches the Narrator 1 row. One activate: GTK binds to the first thread.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use adw::prelude::*;
use gtk4 as gtk;

use naivepost::narrate_rules;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle, status_text};

static RAN_UNTAGGED: AtomicBool = AtomicBool::new(false);
static RAN_VANISHED: AtomicBool = AtomicBool::new(false);
static RAN_OWN: AtomicBool = AtomicBool::new(false);
static RAN_ONCE: AtomicBool = AtomicBool::new(false);
/// GLib-GObject criticals seen, e.g. an object handed over already freed.
static CRITICALS: AtomicUsize = AtomicUsize::new(0);

fn scratch_root(tag: &str) -> std::path::PathBuf {
    let root = naivepost::startup::session_dir(&std::env::temp_dir().join(format!(
        "np-sec07-missing-{}-{}",
        tag,
        std::process::id()
    )));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to this root");
    root
}

fn base_state() -> ui::NarrateState {
    ui::NarrateState {
        segs: vec![
            naivepost::cut::Seg {
                s: 0.0,
                e: 30.0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: 30.0,
                e: 60.0,
                ..Default::default()
            },
        ],
        voice: "narrator1".into(),
        session: 5.0,
        cut_at: 5.0,
        length: 60.0,
        clips: 2,
        has_cut: true,
        has_timeline: true,
        narrators: 1,
        voice_files: vec![],
        recording_covers_clip: true,
        ..Default::default()
    }
}

/// Built the way the shell builds it, so the picker's own `wire` runs.
fn narrate_page(
    app: &adw::Application,
    state: ui::NarrateState,
) -> (adw::ApplicationWindow, usize) {
    release_last_window();
    // The log is process-wide: this page's lines count from here.
    let mark = ui::window_logs().len();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.set_default_size(1280, 800);
    window.present();
    ui::tab_button(&window, naivepost::shell::Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    ui::set_state(state);
    // Clear the row so whatever the arrival printed is not taken for this item's sentence.
    if let Some(status) = ui::find_status(window.upcast_ref()) {
        status.set_text("");
    }
    ui::refresh(&window);
    settle();
    (window, mark)
}

fn picker(window: &adw::ApplicationWindow) -> gtk::DropDown {
    ui::find_source_widget(window, "voice-picker")
        .expect("`voice-picker` is on the page")
        .downcast()
        .expect("`voice-picker` is a dropdown")
}

/// S1's refusal sentences in the log from `mark` on.
fn refusals_in_log(mark: usize) -> usize {
    ui::window_logs()[mark..]
        .iter()
        .filter(|line| {
            line.contains("is not tagged on the Prepare step") || line.contains("is no longer in")
        })
        .count()
}

fn labels_of(picker: &gtk::DropDown) -> Vec<String> {
    let Some(list) = picker
        .model()
        .and_then(|m| m.downcast::<gtk::StringList>().ok())
    else {
        return vec![];
    };
    (0..list.n_items())
        .filter_map(|i| {
            list.item(i)
                .and_then(|item| item.downcast::<gtk::StringObject>().ok())
        })
        .map(|item| item.string().to_string())
        .collect()
}

/// Read through the app's own door, so the assertion holds wherever the settings point.
fn voices_dir() -> String {
    naivepost::ui::narrate_voices::voices_folder()
        .display()
        .to_string()
}

/// S1: a slot Prepare has no recording for is refused in Prepare's own words.
fn check_untagged_narrator(app: &adw::Application) {
    let _ = scratch_root("untagged");
    let mut state = base_state();
    state.voice = "narrator3".into();
    state.narrators = 2;
    let (window, mark) = narrate_page(app, state);
    // The missing voice is its own first row, shown chosen, and the voices on offer follow it so one can be picked.
    let shown = labels_of(&picker(&window));
    assert_eq!(
        shown.first().map(String::as_str),
        Some("narrator3 \u{2014} missing"),
        "{shown:?}"
    );
    assert!(
        shown.len() > 1,
        "and the voices on offer follow it: {shown:?}"
    );
    assert_eq!(
        picker(&window).selected(),
        0,
        "the missing voice is the row shown"
    );
    assert_eq!(
        status_text(&window),
        narrate_rules::missing_voice("narrator3", &voices_dir()),
        "the status line carries the rules module's sentence word for word"
    );
    assert!(
        refusals_in_log(mark) >= 1,
        "and it reached the log as well as the row"
    );
    // The pick removes the missing row; doing that inside the dropdown's own signal freed what GTK was notifying.
    let criticals = CRITICALS.load(Ordering::SeqCst);
    picker(&window).set_selected(2);
    common::settle();
    assert_eq!(
        CRITICALS.load(Ordering::SeqCst),
        criticals,
        "the pick handed GObject no freed object"
    );
    assert_ne!(
        naivepost::ui::narrate_page::read_state().voice,
        "narrator3",
        "another voice was picked"
    );
    RAN_UNTAGGED.store(true, Ordering::SeqCst);
}

/// S1: a voices-folder file that has gone is refused with the folder it is missing from.
fn check_vanished_voice_file(app: &adw::Application) {
    let _ = scratch_root("vanished");
    let mut state = base_state();
    state.voice = "aria".into();
    state.voice_files = vec![];
    let (window, _) = narrate_page(app, state);
    let shown = labels_of(&picker(&window));
    assert_eq!(
        shown.first().map(String::as_str),
        Some("aria \u{2014} missing"),
        "{shown:?}"
    );
    assert!(
        shown.len() > 1,
        "and the voices on offer follow it: {shown:?}"
    );
    let said = status_text(&window);
    assert!(
        said.contains("is no longer in") && said.contains(&voices_dir()),
        "the sentence names the folder the file left: {said}"
    );
    assert_eq!(said, narrate_rules::missing_voice("aria", &voices_dir()));
    RAN_VANISHED.store(true, Ordering::SeqCst);
}

/// `own` is the legacy spelling of recording slot 1, so it gets the Narrator 1 row and no complaint.
fn check_legacy_own_voice(app: &adw::Application) {
    let _ = scratch_root("own");
    let mut state = base_state();
    state.voice = naivepost::narrate_data::OWN_VOICE.into();
    state.narrators = 2;
    let narrators = state.narrators;
    let (window, mark) = narrate_page(app, state);
    // The log proves no refusal: the status line also carries whatever the arrival said.
    let refusals = || refusals_in_log(mark);
    let picker = picker(&window);
    let options = naivepost::narrate_screen::voice_options(narrators, &[]);
    assert_eq!(
        picker.selected(),
        narrate_rules::picker_row(&options, naivepost::narrate_data::OWN_VOICE)
            .expect("slot 1 is on offer") as u32,
        "the legacy `own` shows the Narrator 1 row: {} vs {:?}",
        picker.selected(),
        labels_of(&picker)
    );
    assert_eq!(
        refusals(),
        0,
        "a voice that IS on offer is not a refusal \u{2014} nothing was said about a missing one"
    );
    RAN_OWN.store(true, Ordering::SeqCst);
}

/// `refresh` runs on every seek, tick and row select, so the reason is told once per voice.
fn check_the_refusal_is_told_once(app: &adw::Application) {
    let _ = scratch_root("once");
    let mut state = base_state();
    state.voice = "narrator4".into();
    state.narrators = 1;
    let (window, mark) = narrate_page(app, state);
    let said = status_text(&window);
    assert!(said.contains("not tagged on the Prepare step"), "{said}");
    // The log holds every `say`, so a repeat shows there though the status line holds only the last.
    let count = refusals_in_log(mark);
    assert!(count >= 1, "the refusal reached the log too");
    for _ in 0..3 {
        ui::refresh(&window);
        settle();
    }
    assert_eq!(
        refusals_in_log(mark),
        count,
        "three more repaints of the same voice added no copy of the sentence"
    );
    assert_eq!(status_text(&window), said, "and the row still carries it");
    let mut next = ui::read_state();
    next.voice = "gone-take".into();
    ui::set_state(next);
    ui::refresh(&window);
    settle();
    assert!(
        status_text(&window).contains("\"gone-take\""),
        "another missing voice is told again: {}",
        status_text(&window)
    );
    RAN_ONCE.store(true, Ordering::SeqCst);
}

fn round(app: &adw::Application) {
    check_untagged_narrator(app);
    check_vanished_voice_file(app);
    check_legacy_own_voice(app);
    check_the_refusal_is_told_once(app);
    release_last_window();
}

#[test]
fn sec_07_narrate_1_screen_s1_a_stored_voice_that_is_not_on_offer_is_said() {
    let _ = gtk::init();
    gtk4::glib::log_set_handler(
        Some("GLib-GObject"),
        gtk4::glib::LogLevels::LEVEL_CRITICAL,
        false,
        false,
        |_domain, _level, message| {
            eprintln!("GLib-GObject critical: {message}");
            CRITICALS.fetch_add(1, Ordering::SeqCst);
        },
    );
    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(round);
    app.run_with_args::<&str>(&[]);
    assert!(
        RAN_UNTAGGED.load(Ordering::SeqCst),
        "the untagged-slot check ran"
    );
    assert!(
        RAN_VANISHED.load(Ordering::SeqCst),
        "the vanished-file check ran"
    );
    assert!(RAN_OWN.load(Ordering::SeqCst), "the legacy `own` check ran");
    assert!(RAN_ONCE.load(Ordering::SeqCst), "the told-once check ran");
}
