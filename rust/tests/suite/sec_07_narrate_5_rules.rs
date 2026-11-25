//! §07-narrate#5-rules, each clause through the module that owns it: the bar is the preview's once it started, an
//! unoffered voice has no offer row, preview sound equals the render's, captions-only speaks nothing.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{Cut, Seg};
use naivepost::narrate_preview::{self, Failed, Take};
use naivepost::narrate_preview_leg as leg;
use naivepost::narrate_preview_media as media;
use naivepost::narrate_rules as rules;
use naivepost::narrate_screen as page;
use naivepost::narration::Entry;
use naivepost::run::{self, Transport};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{hold_last_window, release_last_window, settle};

static RAN_PICKER: AtomicBool = AtomicBool::new(false);
static RAN_BAR: AtomicBool = AtomicBool::new(false);

/// §5: read through the function that draws the bar, not through the rule's own boolean.
#[test]
fn sec_07_narrate_5_rules_the_bar_follows_the_page_only_once_the_preview_started() {
    let idle = Transport::default();
    assert!(!(idle).started);
    assert_eq!(
        run::controls(&None, run::transport_for(Page::Narrate, idle)).icon,
        run::PLAY_ICON,
        "an untouched Narrate page shows ▶ as \"write and speak\", not as a paused preview"
    );
    assert!(!run::controls(&None, run::transport_for(Page::Narrate, idle)).stop_sensitive);

    let playing = Transport {
        playing: true,
        started: true,
    };
    assert!((playing).started);
    assert_eq!(
        run::controls(&None, run::transport_for(Page::Narrate, playing)).icon,
        run::PAUSE_ICON,
        "a started preview turns ▶ into ⏸"
    );

    let cued = Transport {
        playing: false,
        started: true,
    };
    assert!((cued).started);
    assert!(run::controls(&None, run::transport_for(Page::Narrate, cued)).stop_sensitive);
}

/// §5: `None`, not row 0 (captions-only), which would hide that the project speaks someone else.
#[test]
fn sec_07_narrate_5_rules_a_voice_that_is_not_on_offer_has_no_row() {
    // One narrator tagged, no voices folder: the offer is captions + Narrator 1.
    let options = page::voice_options(1, &[]);
    assert_eq!(
        options[0].id,
        page::CAPTIONS,
        "row 0 is captions-only, which is what a wrong fallback would show"
    );
    assert_eq!(rules::picker_row(&options, "narrator1"), Some(1));
    assert_eq!(
        rules::picker_row(&options, "narrator3"),
        None,
        "a third narrator Prepare never tagged is not on offer, so no row may be shown for it"
    );
    assert_eq!(
        rules::picker_row(&options, "warm.wav"),
        None,
        "and a voices-folder file that is gone is not on offer either"
    );
    assert!(rules::missing_voice("narrator3", "/voices").contains("not tagged on the Prepare step"));
    assert!(rules::missing_voice("warm.wav", "/voices").contains("/voices"));
}

/// §5: the tick's numbers are the render's own, and a beat whose answer did not change must not re-cue.
#[test]
fn sec_07_narrate_5_rules_the_mix_reaches_the_bed_and_a_still_second_requeues_nothing() {
    let game = 0.3;
    let quiet = Cut {
        segs: vec![clip(0.0, 20.0)],
        ..Default::default()
    };
    let silent_second = leg::heard_at(&quiet, 5.0, false, game);
    let spoken_second = leg::heard_at(&quiet, 5.0, true, game);
    assert_eq!(
        silent_second.duck, 1.0,
        "nothing speaking: the bed keeps its own level"
    );
    assert_eq!(
        spoken_second.duck, game,
        "while a line speaks the bed sits at P.policy.gameVolume"
    );
    assert_ne!(
        silent_second.duck, spoken_second.duck,
        "the tick must not read one level for every second"
    );

    let idle_gain = media::bed_gain(&quiet, 5.0, false, game, 1.0);
    let ducked_gain = media::bed_gain(&quiet, 5.0, true, game, 1.0);
    assert!(
        ducked_gain < idle_gain,
        "the level handed to the player has to drop while the line speaks: {idle_gain} -> {ducked_gain}"
    );
    assert_eq!(
        ducked_gain, game,
        "with the slider at full the bed is exactly the duck"
    );
    // A hushed second is mute by property, not a paused stream (§05-cut#8 bullet 1).
    let hushed = Cut {
        segs: vec![Seg {
            mute: true,
            ..clip(0.0, 20.0)
        }],
        ..Default::default()
    };
    assert_eq!(media::bed_gain(&hushed, 5.0, false, game, 1.0), 0.0);

    // The stamp: asking for the level the bed already runs at answers `false`, so the tick spawns nothing.
    let mut preview = leg::Preview::default();
    assert!(
        preview.bed_gain_ask(ducked_gain),
        "a first answer is always a change"
    );
    assert!(
        !preview.bed_gain_ask(ducked_gain),
        "the same answer twice must not re-cue the bed"
    );
    assert!(
        preview.bed_gain_ask(idle_gain),
        "and a new duck is a change again"
    );
}

/// §5: the preview asks the one seam which lines may be spoken.
#[test]
fn sec_07_narrate_5_rules_a_blank_line_offers_no_take() {
    let (_root, tree) = common::tree_in("rules-seams");
    let spoken = Entry {
        s: 0.0,
        e: 10.0,
        at: 0.5,
        text: "a written line".into(),
        ..Default::default()
    };
    let blank = Entry {
        s: 10.0,
        e: 20.0,
        at: 0.5,
        text: String::new(),
        ..Default::default()
    };
    let entries = vec![spoken.clone(), blank.clone()];

    assert_eq!(
        naivepost::narration::lines_to_speak(&entries),
        vec![spoken.clone()],
        "a blank line is a deliberate silence, never a spoken one"
    );

    leg::set_voice("narrator");
    let key = naivepost::narration::key_for(&spoken, Some("narrator"));
    let wav = naivepost::narrate_tts::take_path(&tree, &key);
    std::fs::create_dir_all(wav.parent().expect("tts/ has a parent")).expect("tts/");
    std::fs::write(&wav, b"stub wav bytes").expect("a take on disk");
    let failed = Failed::default();

    assert_eq!(
        leg::take_states(&tree, &entries, &failed),
        vec![Take::Exists, Take::Missing],
        "the written line's take exists, the blank one has none to look for"
    );
}

fn run_round(app: &adw::Application) {
    unsafe {
        // This container has no decoder; the seam stays the leg's own spawn.
        std::env::set_var("NAIVEPOST_PICTURE_PLAYER", "/bin/true");
        std::env::set_var("NAIVEPOST_VOICE_PLAYER", "/bin/true");
    }
    run_picker_empty(app);
    run_bar_follows_the_page(app);
}

/// libgio lets only the first `run_with_args` acquire the default main context: the first test drives the round.
fn run_scenario(flag: &AtomicBool) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(run_round);
        app.run_with_args(&["naivepost"]);
    });
    assert!(
        flag.load(Ordering::SeqCst),
        "the scenario never reached its last assertion"
    );
}

/// Pinned as cwd before any window is built: the page resolves its session through `startup::session_dir`.
fn session() -> naivepost::layout::Tree {
    let root = std::env::temp_dir().join(format!("np-rules5-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned");
    let dir = std::env::current_dir()
        .expect("cwd just pinned")
        .join(naivepost::startup::SESSION_NAME);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("session folder");
    naivepost::layout::Tree::new(&dir).expect("the folder is a project")
}

fn state_with(voice: &str, narrators: usize, files: Vec<String>) -> ui::NarrateState {
    ui::NarrateState {
        entries: vec![],
        segs: vec![clip(0.0, 20.0)],
        takes: vec![],
        voice: voice.into(),
        pitch: 0.0,
        session: 5.0,
        cut_at: 5.0,
        length: 20.0,
        clips: 1,
        unwritten: 0,
        off_cut: 0,
        has_cut: true,
        has_timeline: true,
        narrators,
        voice_files: files,
        recording_covers_clip: true,
        playing: false,
        started: false,
        busy: false,
        sample_busy: false,
        language: String::new(),
        covered_spans: vec![],
    }
}

/// No narrator tagged: the offer is captions-only plus the voices folder, never a narrator slot.
fn footage_project() -> naivepost::project::Project {
    naivepost::project::Project {
        sources: vec![naivepost::project::Source {
            path: "cam0.mp4".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn narrate_window(
    app: &adw::Application,
    model: &naivepost::project::Project,
) -> adw::ApplicationWindow {
    release_last_window();
    let window = ui::build_window(app, model, "Narrate");
    hold_last_window(window.clone());
    window.set_default_size(1334, 900);
    window.present();
    ui::tab_button(&window, Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    // Not `set_state` + `refresh`: that fires the page's own `selected-notify` voice seam and switches the voice.
    window
}

fn picker_rows(picker: &gtk::DropDown) -> Vec<String> {
    let Some(list) = picker
        .model()
        .and_then(|m| m.downcast::<gtk::StringList>().ok())
    else {
        return Vec::new();
    };
    (0..list.n_items())
        .filter_map(|row| {
            list.item(row)
                .and_then(|item| item.downcast::<gtk::StringObject>().ok())
                .map(|o| o.string().to_string())
        })
        .collect()
}

/// §5's empty-picker clause at the widget: a stored voice the offer no longer holds.
fn run_picker_empty(app: &adw::Application) {
    let tree = session();
    // Published BEFORE the build: the page seeds its voice from `narrate/voice.txt` at build time.
    naivepost::narrate_data::write_voice(&tree, "narrator3").expect("a stored voice id");
    let window = narrate_window(app, &footage_project());
    let state = ui::read_state();
    let files: Vec<&str> = state.voice_files.iter().map(String::as_str).collect();
    let offered = page::voice_options(state.narrators, &files);
    assert_eq!(
        offered.len(),
        1,
        "nothing was tagged, so the offer is captions-only alone and narrator3 is NOT on it"
    );
    let shown = common::widget(&window, "voice-picker");
    let picker = shown
        .downcast_ref::<gtk::DropDown>()
        .expect("`voice-picker` is a dropdown");
    // Shown as what it is and chosen, never "no audio"; the offer follows it so another voice can be picked.
    let rows = picker_rows(picker);
    assert_eq!(
        rows.first().map(String::as_str),
        Some("narrator3 \u{2014} missing"),
        "the missing voice is the row shown: {rows:?}"
    );
    assert_eq!(
        picker.selected(),
        0,
        "and it is the chosen row, not captions-only"
    );
    assert!(
        !rows.iter().any(|row| row.contains("Narrator 3")),
        "a voice that is not on the offer has no row in the picker"
    );
    assert!(
        naivepost::narrate_rules::picker_row(&offered, &ui::read_state().voice).is_none(),
        "the stored voice resolves to NO row (§5: the picker is left empty of it) — it does NOT fall
        back to row 0, which would read 'no audio' while the page still speaks the vanished voice"
    );
    assert!(
        naivepost::narrate_rules::picker_row(&offered, "narrator99").is_none(),
        "an id off the list has no row, so ▶ Sample has nothing to ask for"
    );
    assert_eq!(
        ui::read_state().voice, "narrator3",
        "clearing the row must not rewrite the voice the page holds: the refusal says which one is missing"
    );

    // Once the voice is on offer the rows come back on its row; the stored voice already matches, so no seam fires.
    let mut offered = ui::read_state();
    offered.voice = "narrator3".into();
    offered.narrators = 3;
    ui::set_state(offered);
    ui::refresh(&window);
    settle();
    let rows = page::voice_options(3, &[]);
    let want = rows
        .iter()
        .position(|option| option.id == "narrator3")
        .expect("three narrators published means row 3 exists");
    let shown = common::widget(&window, "voice-picker");
    let picker = shown
        .downcast_ref::<gtk::DropDown>()
        .expect("`voice-picker` is a dropdown");
    let now = picker_rows(picker);
    assert_eq!(
        now,
        rows.iter().map(|o| o.label.clone()).collect::<Vec<_>>(),
        "the picker carries the whole offer now, in its order"
    );
    assert!(
        now.contains(&rows[want].label),
        "once the voice is on offer its row is in the picker again"
    );
    assert_eq!(picker.selected() as usize, want, "and on its row");
    RAN_PICKER.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// §5's bar clause at the page: `started` is false until a preview cues, and ⏹ puts it back.
fn run_bar_follows_the_page(app: &adw::Application) {
    let _tree = session();
    let window = narrate_window(app, &footage_project());
    assert!(
        !(ui::preview_player().transport).started,
        "a Narrate window nobody has played leaves ▶ as the step's button"
    );
    assert!(
        !ui::read_state().started,
        "and the page itself does not claim a started preview"
    );

    let segs = vec![clip(0.0, 20.0)];
    naivepost::cut::save(
        &naivepost::cut::Cut {
            segs: segs.clone(),
            ..Default::default()
        },
        &_tree,
    )
    .expect("cut.json written");
    std::fs::write(
        std::env::current_dir().unwrap().join("cam0.mp4"),
        b"stub footage",
    )
    .expect("footage on disk");
    naivepost::project::save(&footage_project(), _tree.dir()).expect("naivepost.json written");
    // The play seam reads the cut off disk and the record off the page's state, so the state goes in last.
    let mut playing = state_with("", 1, vec![]);
    playing.segs = segs;
    playing.entries = vec![Entry {
        s: 0.0,
        e: 20.0,
        at: 1.0,
        text: "one line".into(),
        ..Default::default()
    }];
    naivepost::narration::save(
        &naivepost::narration::Narration {
            entries: playing.entries.clone(),
            silent: Vec::new(),
        },
        &_tree,
    )
    .expect("narration.json written");
    ui::set_state(playing);
    ui::refresh(&window);
    settle();
    ui::narrate_page_transport::press_preview_picture(&window);
    settle();
    assert!(
        ui::read_state().playing,
        "▶ played the cut (or this check proves nothing)"
    );
    assert!(
        (ui::preview_player().transport).started,
        "once the preview started the bar answers for it"
    );
    // §1's transport "▶/⏸": the page's own button says the same as the bar.
    let face = || {
        ui::line_step_button(&window, "narrate-play")
            .and_then(|button| button.label())
            .unwrap_or_default()
            .to_string()
    };
    assert_eq!(
        face(),
        "\u{23f8}",
        "the page's \u{25b6} wears \u{23f8} while the preview plays"
    );

    naivepost::ui::narrate_page::press_preview_stop(&window);
    settle();
    assert_eq!(face(), "\u{25b6}", "and \u{25b6} again once it stopped");
    let after = ui::preview_player().transport;
    assert!(!after.playing, "⏹ stopped both players");
    assert!(
        !(after).started,
        "and ⏹ ENDS the preview: the bar goes back to the step rather than serving a dead preview"
    );
    assert!(
        !ui::read_state().started,
        "the page clears its own flag, so a re-press starts fresh instead of thawing nothing"
    );
    RAN_BAR.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

#[test]
fn sec_07_narrate_5_rules_an_unoffered_voice_leaves_the_picker_empty() {
    run_scenario(&RAN_PICKER);
}

#[test]
fn sec_07_narrate_5_rules_the_bar_serves_the_preview_only_once_it_started() {
    run_scenario(&RAN_BAR);
}

/// A kept footage clip off camera 0.
fn clip(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        dur: e - s,
        cam: 0,
        ..Default::default()
    }
}

/// `duck` reaches the bed only through the preview's stamp; a hush is `0.0`.
#[test]
fn sec_07_narrate_5_rules_the_duck_rule_is_the_render_s() {
    assert_eq!(narrate_preview::duck(false, 0.3), 1.0);
    assert_eq!(narrate_preview::duck(true, 0.3), 0.3);
    let quiet = Cut {
        segs: vec![clip(0.0, 10.0)],
        ..Default::default()
    };
    assert_eq!(
        media::bed_gain(&quiet, 4.0, true, 0.0, 1.0),
        0.0,
        "a game volume of zero is a bed that ducks out of the way entirely"
    );
}
