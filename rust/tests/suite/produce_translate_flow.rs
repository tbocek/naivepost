//! F5.4 S3 — translate each ticked language in batches of P.machine.translateBatch: the walk in
//! `produce_translate` through an injected [`Ask`], and the Produce page's ▶ that uses it.

use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Mutex;

use crate::common;
use adw::prelude::*;
use common::{
    fixture_dir, hold_last_window, release_last_window, session_tree_of as session, settle,
};
use gtk4 as gtk;
use naivepost::cut::Seg;
use naivepost::layout::Tree;
use naivepost::produce_subtitles as subs;
use naivepost::produce_translate as trans;
use naivepost::shell::Page;
use naivepost::ui;

fn ignore_log(_: &str) {}

/// `n` distinct cues, all at the bottom (`pos` empty means the player's default).
fn cues(n: usize) -> Vec<subs::Cue> {
    (0..n)
        .map(|i| subs::Cue {
            s: i as f64 * 3.0,
            e: i as f64 * 3.0 + 2.5,
            text: format!("original line number {i}"),
            pos: String::new(),
        })
        .collect()
}

type Shared<T> = std::sync::Arc<std::sync::Mutex<T>>;
type Translator = std::rc::Rc<dyn Fn(&str, &[usize]) -> Translated>;

type Translated = Result<BTreeMap<usize, String>, String>;

#[derive(Default)]
struct Asks {
    calls: Shared<Vec<(String, Vec<usize>)>>,
}

impl Asks {
    fn answer_all(&self) -> Box<trans::Ask> {
        let calls = self.calls.clone();
        Box::new(move |message: &str, numbers: &[usize]| {
            calls
                .lock()
                .unwrap()
                .push((message.to_string(), numbers.to_vec()));
            Ok(numbers
                .iter()
                .map(|n| (*n, format!("translated line {n}")))
                .collect::<BTreeMap<usize, String>>())
        })
    }

    fn answer_skipping(&self, skipped: Vec<usize>) -> Box<trans::Ask> {
        let calls = self.calls.clone();
        Box::new(move |message: &str, numbers: &[usize]| {
            calls
                .lock()
                .unwrap()
                .push((message.to_string(), numbers.to_vec()));
            Ok(numbers
                .iter()
                .filter(|n| !skipped.contains(n))
                .map(|n| (*n, format!("translated line {n}")))
                .collect::<BTreeMap<usize, String>>())
        })
    }

    /// Call k skips the numbers in `skipped_by_call[k]`, so a test sets round one and round two apart.
    fn answer_sequence(&self, skipped_by_call: Vec<Vec<usize>>) -> Box<trans::Ask> {
        let calls = self.calls.clone();
        let skipped = std::sync::Arc::new(std::sync::Mutex::new(skipped_by_call));
        Box::new(move |message: &str, numbers: &[usize]| {
            calls
                .lock()
                .unwrap()
                .push((message.to_string(), numbers.to_vec()));
            let mut rounds = skipped.lock().unwrap();
            let skip = if rounds.is_empty() {
                Vec::new()
            } else {
                rounds.remove(0)
            };
            drop(rounds);
            Ok(numbers
                .iter()
                .filter(|n| !skip.contains(n))
                .map(|n| (*n, format!("translated line {n}")))
                .collect::<BTreeMap<usize, String>>())
        })
    }

    fn count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }

    fn numbers_at(&self, index: usize) -> Vec<usize> {
        self.calls
            .lock()
            .unwrap()
            .get(index)
            .map(|(_, numbers)| numbers.clone())
            .unwrap_or_default()
    }

    fn message_at(&self, index: usize) -> String {
        self.calls
            .lock()
            .unwrap()
            .get(index)
            .map(|(message, _)| message.clone())
            .unwrap_or_default()
    }
}

fn ticked(languages: &[&str]) -> Vec<String> {
    languages.iter().map(|l| l.to_string()).collect()
}

#[test]
fn f5_4_s3_a_ticked_language_gets_translated_cues_not_the_original() {
    let original = cues(3);
    let asks = Asks::default();
    let ask = asks.answer_all();
    let tracked = trans::track(&original, "English", &ticked(&["German"]), &ask, ignore_log);

    assert_eq!(tracked.len(), 1, "one ticked language, one track");
    let german = &tracked[0];
    // The track goes by its code, which names its file (`final.de.srt`); the page ticked it by name.
    assert_eq!(german.language, "de");
    assert_eq!(tracked.len(), 1, "one ticked language, one track");
    assert_eq!(
        german
            .cues
            .iter()
            .map(|c| c.text.clone())
            .collect::<Vec<String>>(),
        vec![
            "translated line 1",
            "translated line 2",
            "translated line 3"
        ],
        "the track carries the answers, not the originals"
    );
    for (index, cue) in german.cues.iter().enumerate() {
        // Only the text travels: the spans stay where the original put them.
        assert_eq!(cue.s, original[index].s);
        assert_eq!(cue.e, original[index].e);
        assert_ne!(
            cue.text,
            original[index].text,
            "cue {} still the original",
            index + 1
        );
    }
    assert!(german.missing.is_empty(), "nothing missing: {german:?}");
    assert_eq!(
        german.cached,
        subs::cached(true),
        "a complete answer is cacheable"
    );
}

#[test]
fn f5_4_s3_150_lines_is_one_request_and_151_is_two() {
    assert_eq!(subs::batches(150).len(), 1, "a 150-line track is one batch");
    assert_eq!(subs::batches(151).len(), 2, "the 151st line opens a second");
    assert_eq!(subs::batches(151), vec![(0, 150), (150, 151)]);

    let asks = Asks::default();
    let ask = asks.answer_all();
    let tracked = trans::track(
        &cues(150),
        "English",
        &ticked(&["German"]),
        &ask,
        ignore_log,
    );
    assert_eq!(asks.count(), 1, "a full 150-line track asked once");
    assert_eq!(tracked[0].missing.len(), 0);

    let asks = Asks::default();
    let ask = asks.answer_all();
    let tracked = trans::track(
        &cues(151),
        "English",
        &ticked(&["German"]),
        &ask,
        ignore_log,
    );
    assert_eq!(asks.count(), 2, "151 lines asked twice, one per batch");
    assert_eq!(
        asks.numbers_at(1),
        vec![151],
        "second batch asked for line 151 by its own number"
    );
    assert!(tracked[0].missing.is_empty());
}

#[test]
fn f5_4_s3_a_missing_number_is_asked_once_more_with_its_original_number() {
    let original = cues(3);
    let asks = Asks::default();
    let seq: Vec<Vec<usize>> = vec![
        vec![2], // the first round keeps line 2 back
        vec![],  // the re-ask answers everything it is named
    ];
    let _asks = Asks::default();
    let ask = asks.answer_sequence(seq);
    let tracked = trans::track(&original, "English", &ticked(&["German"]), &ask, ignore_log);

    assert_eq!(
        asks.count(),
        2,
        "one batch, one refusal of line 2, so exactly one re-ask"
    );
    assert_eq!(
        asks.numbers_at(1),
        vec![2],
        "the re-ask named line 2 by the number it was given"
    );
    // The re-ask says outright the numbers do not start at 1, which stops the model renumbering them.
    let second = asks.message_at(1);
    assert!(
        second.contains("2") && second.contains('\t'),
        "the re-ask carries the number and a tab: {second:?}"
    );
    assert!(
        tracked[0].missing.is_empty(),
        "the second round filled it: {:?}",
        tracked[0]
    );
    assert_eq!(tracked[0].cues[1].text, "translated line 2");
    assert_eq!(tracked[0].cached, subs::cached(true));
}

#[test]
fn f5_4_s3_still_missing_ships_the_original_with_a_warning_and_caches_nothing() {
    let original = cues(3);
    let asks = Asks::default();
    let ask = asks.answer_skipping(vec![2, 2]);
    let tracked = trans::track(&original, "English", &ticked(&["German"]), &ask, ignore_log);
    assert_eq!(asks.numbers_at(1), vec![2]);

    let german = &tracked[0];
    assert_eq!(
        german.cues[1].text,
        subs::sent_text(&original[1]),
        "the line that stayed behind ships as the original text"
    );
    assert_eq!(german.cues[1].s, original[1].s, "its span is untouched");
    let warning = german.warning.clone().expect("a warning was raised");
    assert!(warning.contains('2'), "the warning names line 2: {warning}");
    assert!(
        warning.contains("German"),
        "and the language it belongs to: {warning}"
    );
    assert!(!german.cached, "a partial answer is never cached");
    assert_eq!(german.missing, vec![2]);
    assert_eq!(german.cues[0].text, "translated line 1");
    assert_eq!(german.cues[2].text, "translated line 3");
}

#[test]
fn f5_4_s3_the_session_language_is_track_zero_and_never_asked() {
    assert_eq!(
        subs::track_languages("English", &ticked(&["English", "German"])),
        vec!["de".to_string()],
        "the session's own language is dropped whatever the tick says"
    );

    let asks = Asks::default();
    let ask = asks.answer_all();
    let tracked = trans::track(
        &cues(3),
        "English",
        &ticked(&["English", "German"]),
        &ask,
        ignore_log,
    );
    assert_eq!(
        tracked.len(),
        1,
        "only the translated language gets a track here"
    );
    assert_eq!(tracked[0].language, "de");
    assert_eq!(asks.count(), 1, "exactly one ask for the whole run");
    assert!(
        asks.message_at(0).contains("German") && !asks.message_at(0).contains("English"),
        "the one ask was for German: {:?}",
        asks.message_at(0)
    );

    let asks = Asks::default();
    let ask = asks.answer_all();
    let tracked = trans::track(&cues(3), "English", &ticked(&["English"]), &ask, ignore_log);
    assert!(
        tracked.is_empty(),
        "the session's own language is not a translation target"
    );
    assert_eq!(
        asks.count(),
        0,
        "no ask was made for the session's own language"
    );
}

/// §3.10: also, the model's own row breaks survive instead of being re-wrapped.
#[test]
fn f5_4_s3_the_placement_tag_goes_stripped_and_comes_back_attached() {
    let top = subs::Cue {
        s: 0.0,
        e: 2.0,
        text: r"{\an8}the caption that sits at the top".to_string(),
        pos: "top".to_string(),
    };
    assert!(
        !subs::sent_text(&top).contains(r"\an8"),
        "sent_text strips the tag: {:?}",
        subs::sent_text(&top)
    );
    let asks = Asks::default();
    let ask = asks.answer_all();
    let tracked = trans::track(
        std::slice::from_ref(&top),
        "English",
        &ticked(&["German"]),
        &ask,
        ignore_log,
    );
    assert!(
        !asks.message_at(0).contains(r"\an8"),
        "the message carried no tag: {:?}",
        asks.message_at(0)
    );
    assert!(
        tracked[0].cues[0].text.starts_with(r"{\an8}"),
        "the placement came back attached: {:?}",
        tracked[0].cues[0].text
    );
    assert_eq!(
        tracked[0].cues[0].pos, "top",
        "and its pos field still says so"
    );

    // The model's own wrap is kept, not re-wrapped at P.policy.subtitleRowChars: it broke the line on purpose.
    let long_line =
        "a translated line long enough that the app would certainly break it at forty-two";
    let wanted = long_line.replace("that", "that\n");
    let answers: BTreeMap<usize, String> = BTreeMap::from([(1usize, wanted.clone())]);
    let asks = Asks::default();
    let calls = asks.calls.clone();
    let scripted: Translator = Rc::new(move |message: &str, numbers: &[usize]| {
        calls
            .lock()
            .unwrap()
            .push((message.to_string(), numbers.to_vec()));
        Ok(numbers
            .iter()
            .filter_map(|number| answers.get(number).cloned().map(|text| (*number, text)))
            .collect::<BTreeMap<usize, String>>())
    });
    let tracked = trans::track(
        &cues(1),
        "English",
        &ticked(&["German"]),
        &*scripted,
        ignore_log,
    );
    assert_eq!(
        tracked[0].cues[0].text, wanted,
        "the model's own break survived — a re-wrap at 42 would have moved it"
    );
    assert!(tracked[0].cues[0].text.contains('\n'));
    assert!(
        tracked[0].missing.is_empty(),
        "the answer covered line 1: {:?}",
        tracked[0]
    );
}

/// Each check's failure text, read after `run_with_args` returns so a failing assert never unwinds into GTK.
static SIDECAR_FAIL: Mutex<Option<String>> = Mutex::new(None);
static SHEET_FAIL: Mutex<Option<String>> = Mutex::new(None);

/// Records a panic as a message rather than aborting through the C trampoline.
fn record(
    slot: &Mutex<Option<String>>,
    label: &str,
    body: impl FnOnce() -> Result<(), String> + std::panic::UnwindSafe,
) {
    let outcome = std::panic::catch_unwind(body);
    let failure = match outcome {
        Ok(Ok(())) => None,
        Ok(Err(why)) => Some(why),
        Err(payload) => Some(
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "<non-string panic>".to_string()),
        ),
    };
    if let Some(why) = failure {
        *slot.lock().unwrap() = Some(format!("{label}: {why}"));
    }
}

thread_local! {
    static CURRENT_APP: std::cell::RefCell<Option<adw::Application>> = const { std::cell::RefCell::new(None) };
}

fn app_in_round() -> adw::Application {
    CURRENT_APP
        .with(|held| held.borrow().clone())
        .expect("run_round published the application")
}

/// A non-empty cut, so the press reaches the render instead of being refused.
fn two_segs() -> Vec<Seg> {
    let first = Seg {
        s: 0.0,
        e: 9.5,
        ..Default::default()
    };
    let second = Seg {
        s: 10.0,
        e: 30.0,
        ..Default::default()
    };
    vec![first, second]
}

fn produce_window(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, Page::Produce.label());
    hold_last_window(window.clone());
    window.present();
    settle();
    window
}

/// Seeds the page's row, ticks a language and names the session's own — the two fields S3 reads.
fn seed_page(_window: &adw::ApplicationWindow) {
    let row = naivepost::produce_screen::defaults();
    let mut page = ui::produce_page::read_state();
    page.container = row[0].1.to_string();
    page.codec = row[1].1.to_string();
    page.preset = row[2].1.to_string();
    page.resolution = row[3].1.to_string();
    page.frame_rate = row[4].1.to_string();
    page.audio = row[5].1.to_string();
    page.subtitles = row[6].1.to_string();
    page.game_volume = row[8].1.parse().expect("game audio parses");
    page.crf = row[9].1.parse().expect("crf parses");
    page.mono = row[10].1 == "on";
    page.blurred_edges = row[11].1 == "on";
    page.voice = "1".to_string();
    page.session_language = "English".to_string();
    ui::produce_page::set_state(page);
}

/// Stands in for ffmpeg: writes each command's own output file.
fn scripted_spawn() -> trans::SpawnSlot {
    std::sync::Arc::new(|command: &naivepost::produce_exec::Command| {
        if let Some(out) = command.argv.last() {
            let path = Path::new(out);
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, b"a rendered file of some length");
        }
        Ok(())
    })
}

/// Words inside the first segment, on a source `narrator` won't take for the mic: no cues means no sidecars.
fn write_words(tree: &Tree) {
    let words = vec![
        naivepost::word_list::Word {
            source: "/media/room.wav".to_string(),
            match_word: "alpha".to_string(),
            written: "alpha".to_string(),
            start: 1.0,
            end: 1.4,
            stray: false,
            dropped: false,
        },
        naivepost::word_list::Word {
            source: "/media/room.wav".to_string(),
            match_word: "bravo".to_string(),
            written: "bravo".to_string(),
            start: 1.6,
            end: 2.0,
            stray: false,
            dropped: false,
        },
        naivepost::word_list::Word {
            source: "/media/room.wav".to_string(),
            match_word: "charlie".to_string(),
            written: "charlie".to_string(),
            start: 2.2,
            end: 2.8,
            stray: false,
            dropped: false,
        },
    ];
    naivepost::word_list::save(tree, &words).expect("word list written");
}

/// Ticks on the page's own widget, so the toggle handler runs rather than a state poke.
fn tick_language(window: &adw::ApplicationWindow, language: &str) {
    let name = format!("translate-tick-{language}");
    let tick = ui::produce_page::widget_in(window, &name)
        .and_then(|w| w.downcast::<gtk::CheckButton>().ok())
        .unwrap_or_else(|| panic!("the page drew no {name}"));
    // `set_active` alone is swallowed by the page's repaint guard; the handler a click runs is `toggled`.
    tick.set_active(true);
    tick.emit_by_name::<()>("toggled", &[]);
    settle();
    let now = ui::produce_page::read_state().translate.clone();
    assert!(
        now.iter().any(|t| t == language),
        "emitting {name} did not reach `state.translate` (state is {now:?})"
    );
}

/// Nothing listens here: the refused connection is §F5.4 S3's unanswered batch.
fn dead_server_url() -> String {
    "http://127.0.0.1:1".to_string()
}

fn check_press_writes_the_translated_sidecar(root: &Path) {
    let tree = session(root);
    // The page reads `cut/cut.json` for the cut.
    let cut = naivepost::cut::Cut {
        segs: two_segs(),
        aspect: "16:9".to_string(),
        ..Default::default()
    };
    let file = tree.cut_json();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, serde_json::to_string_pretty(&cut).unwrap()).unwrap();
    write_words(&tree);

    // The leg dials whatever the settings name, per batch: an unused port is a translation server not there.
    crate::common::point_llm_at(&dead_server_url());
    trans::set_spawn_for_test(scripted_spawn());

    let window = produce_window(&app_in_round());
    ui::seed_review_cut(&naivepost::cut::Cut {
        segs: two_segs(),
        aspect: "16:9".to_string(),
        ..Default::default()
    });
    seed_page(&window);
    tick_language(&window, "German");

    let button =
        ui::line_step_button(&window, "play-button").expect("the run bar drew a play-button");
    button.emit_by_name::<()>("clicked", &[]);
    // The press walks on a worker (§03-shell §1): wait for its answer before reading.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    settle();

    let said = ui::find_status(window.upcast_ref())
        .expect("the window has a status line")
        .text()
        .to_string();
    assert_ne!(
        said,
        naivepost::cut::NO_CUT_YET,
        "the press thought there was no cut: {said:?}"
    );
    assert_ne!(
        said,
        naivepost::produce_flow::SKIP_LOG,
        "the press skipped the encode instead of rendering: {said:?}"
    );

    let logs = ui::window::window_logs();
    let sidecar_logged = logs
        .iter()
        .any(|l| l.contains("final.de.srt") && l.contains(".vtt"));
    assert!(
        sidecar_logged,
        "the run logged the ticked language's sidecars: {:?}",
        logs.iter()
            .filter(|l| l.contains("subtitles"))
            .collect::<Vec<&String>>()
    );

    let srt = tree.final_srt(Some("de"));
    let bare = tree.final_srt(None);
    assert!(
        bare.exists(),
        "the session's own .srt is beside it at {}",
        bare.display()
    );
    assert!(
        srt.exists(),
        "the ticked language's .srt was written at {}",
        srt.display()
    );
    let text = std::fs::read_to_string(&srt).expect("the sidecar reads back");
    assert!(
        text.contains("alpha bravo charlie"),
        "with no server the sidecar ships the original text: {text}"
    );
    let said_logs = ui::window::window_logs();
    assert!(
        said_logs
            .iter()
            .any(|l| l.contains("did not answer") || l.contains("original")),
        "the unanswered translation is said, not swallowed: {:?}",
        said_logs
            .iter()
            .filter(|l| l.contains("subtitles") || l.contains("translate"))
            .collect::<Vec<&String>>()
    );
    assert!(
        !text.contains("uebersetzt"),
        "nothing invented can appear in a track the model never answered: {text}"
    );
    let bare = tree.final_srt(None);
    if bare.exists() {
        let bare_text = std::fs::read_to_string(&bare).expect("the bare stem reads back");
        assert!(
            !bare_text.contains("uebersetzt"),
            "the session's own track stays in its own language: {bare_text}"
        );
    }
    window.close();
    settle();
}

/// §S4's sentence, built through the rule so it cannot drift from what `produce_exec` prints.
fn cue_count_sentence(counts: naivepost::produce_subtitles_run::CueCounts, cues: usize) -> String {
    naivepost::produce_subtitles_run::cue_count_log(cues, &counts)
}

/// Captions only, none in the video: F5.2 S2 warns, and `clips/final.srt` still carries the spoken words.
fn check_press_writes_the_sheet_and_says_what_it_holds(root: &Path) {
    let tree = session(root);
    let cut = naivepost::cut::Cut {
        segs: two_segs(),
        aspect: "16:9".to_string(),
        ..Default::default()
    };
    let file = tree.cut_json();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, serde_json::to_string_pretty(&cut).unwrap()).unwrap();
    write_words(&tree);
    trans::set_spawn_for_test(scripted_spawn());

    let window = produce_window(&app_in_round());
    ui::seed_review_cut(&cut);
    seed_page(&window);
    let mut page = ui::produce_page::read_state();
    page.voice = naivepost::narrate_screen::CAPTIONS.to_string();
    page.subtitles = "none in the video".to_string();
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();
    let button =
        ui::line_step_button(&window, "play-button").expect("the run bar drew a play-button");
    button.emit_by_name::<()>("clicked", &[]);
    // The press walks on a worker (§03-shell §1): wait for its answer before reading.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    settle();

    let said = ui::find_status(window.upcast_ref())
        .expect("the window has a status line")
        .text()
        .to_string();
    assert_ne!(
        said,
        naivepost::cut::NO_CUT_YET,
        "the press thought there was no cut: {said:?}"
    );

    let sheet_path = tree
        .clips_dir()
        .join(naivepost::produce_render::final_srt_name());
    let sheet = std::fs::read_to_string(&sheet_path)
        .unwrap_or_else(|why| panic!("{} was not written: {why}", sheet_path.display()));
    assert!(
        sheet.contains("alpha bravo charlie"),
        "the sheet holds the clip's speech: {sheet}"
    );

    let logs = ui::window::window_logs();
    assert!(
        logs.iter()
            .any(|l| l.starts_with(">>> subtitles:") && l.contains("cues from")),
        "S4 says what its sheet holds: {:?}",
        logs.iter()
            .filter(|l| l.contains("subtitles"))
            .collect::<Vec<&String>>()
    );
    assert!(
        logs.contains(
            &naivepost::produce_render::captions_only_warning(naivepost::project::Subtitles::None)
                .expect("that pairing has a warning")
                .to_string()
        ),
        "F5.2 S2's captions-only warning is logged, not only computed: {logs:?}"
    );
    assert!(
        !logs
            .iter()
            .any(|l| l.starts_with("!!! nothing to put in a subtitle")),
        "there WAS something to caption, so the refusal must not print: {logs:?}"
    );
    let counts = naivepost::produce_subtitles_run::CueCounts {
        from_lines: 0,
        from_speech: 1,
    };
    assert_eq!(
        cue_count_sentence(counts, 1),
        ">>> subtitles: 1 cues from 0 spoken line(s) and 1 clip(s) of their own speech."
    );
    window.close();
    settle();
}

fn run_round(app: &adw::Application) {
    CURRENT_APP.with(|held| *held.borrow_mut() = Some(app.clone()));

    let base = std::env::current_dir().expect("cwd pinned before the run");
    let root = base.join("translate");
    std::fs::create_dir_all(&root).expect("check root created");
    std::env::set_current_dir(&root).expect("cwd into the check root");
    record(
        &SIDECAR_FAIL,
        "translated-sidecar press",
        std::panic::AssertUnwindSafe(move || {
            check_press_writes_the_translated_sidecar(&root);
            Ok(())
        }),
    );

    // Same round: this binary may call `Application::run` only once; its own folder keeps its files apart.
    let sheet_root = base.join("sheet");
    std::fs::create_dir_all(&sheet_root).expect("sheet check root created");
    std::env::set_current_dir(&sheet_root).expect("cwd into the sheet check root");
    record(
        &SHEET_FAIL,
        "cue-sheet press",
        std::panic::AssertUnwindSafe(move || {
            check_press_writes_the_sheet_and_says_what_it_holds(&sheet_root);
            Ok(())
        }),
    );
    std::env::set_current_dir(&base).expect("cwd back out of the check roots");

    let app = app.clone();
    glib::idle_add_local(move || {
        app.quit();
        glib::ControlFlow::Break
    });
}

#[test]
fn f5_4_s4_press_on_the_produce_page_writes_the_cue_sheet() {
    // A real ▶ click reaches `produce_exec`'s §S4 step; the check ran in the one application round (`run_round`).
    let failed = SHEET_FAIL.lock().unwrap().clone();
    assert!(
        failed.is_none(),
        "the cue-sheet press check ran in-round: {}",
        failed.unwrap_or_default()
    );
}

#[test]
fn f5_4_s3_pressing_produce_with_a_language_ticked_writes_the_translated_sidecar() {
    // Pin cwd before anything builds: the press resolves the project from `current_dir()`.
    let root = std::env::temp_dir().join(format!("np-f54s3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(run_round);
        // Our own argv: libgio treats the harness's flags as fatal and aborts before activate runs.
        app.run_with_args(&["naivepost"]);
    });

    let failed = SIDECAR_FAIL.lock().unwrap().take();
    let sheet_fail = SHEET_FAIL.lock().unwrap().take();
    std::fs::remove_dir_all(&root).ok();
    assert!(failed.is_none(), "{}", failed.unwrap_or_default());
    assert!(sheet_fail.is_none(), "{}", sheet_fail.unwrap_or_default());
}
