// F2.14 §S2a — `P.policy.cutMode = words`: the cut is BUILT FROM THE WORDS, no model asked.
//
// spec/05-cut.md §F2.14 S2a: marks from `retakes.tsv`; every filmed run trimmed to its words (just
// before the first to just after the last, never outside the run); marked stretches removed; coalesced;
// then persist, become the base, say "cut by the words: N segments" and log
// ">>> cut by the words: N stretch(es) taken out, m:ss of silence, N segments, M:SS total".
//
// The reading half is `cut_suggest_words_run`, the arithmetic is `suggest::words_cut`, and the landing
// is `cut_suggest_land::land_spans` — this file only feeds real files into them and reads back what the
// page was left with, which is why every case here writes real `words.json` / `words.aligned.json` /
// `retakes.tsv` in a throwaway `.naivepost` instead of mocking anything.
//
// The dead-air half of S2a is NOT pinned here on purpose: §S2a's silences come from each row's cached
// wave (`cut_wave_edges::read_lanes`, which needs a `cache/waves` file that matches the recording's
// size and mtime). Faking one would test the fake, not the reader, so the case is left to the item that
// owns wave caching; what IS pinned is that an absent cache contributes no silences at all.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::cut_suggest_words_run::{self as words_run};
use naivepost::layout::Tree;
use naivepost::project::Project;
use naivepost::requests::{self, AlignedDoc, Word, WordsDoc};
use naivepost::shell::Page;
use naivepost::textfmt::{self, Retake};
use naivepost::ui;

use crate::common;
use common::{fixture_dir, settle, status_text, temp_dir};

static RAN_TRIM: AtomicBool = AtomicBool::new(false);
static RAN_MARKS: AtomicBool = AtomicBool::new(false);
static RAN_SILENCES: AtomicBool = AtomicBool::new(false);
static RAN_LANDED: AtomicBool = AtomicBool::new(false);
static RAN_EMPTY: AtomicBool = AtomicBool::new(false);

/// A project folder under a throwaway root, gone when the test ends.
struct Project_ {
    root: std::path::PathBuf,
    tree: Tree,
    project: Project,
}

impl Project_ {
    fn fresh(tag: &str) -> Self {
        let root = temp_dir(tag);
        std::fs::create_dir_all(&root).expect("create the throwaway root");
        let dir = root.join(format!("{tag}.naivepost"));
        std::fs::create_dir_all(&dir).expect("create the fixture project");
        let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
        let project = naivepost::project::load(&fixture_dir()).expect("fixture loads");
        // Write the project file so `open_project_dir`-style readers find a real project here.
        let json = serde_json::to_string_pretty(&project).expect("project serialises");
        std::fs::write(dir.join(naivepost::project::PROJECT_FILE), json)
            .expect("write naivepost.json");
        Self {
            root,
            tree,
            project,
        }
    }

    /// Words for `source`, at the aligner's 16 kHz: both files, aligned answered. An empty `spoken`
    /// means an aligner that answered NOTHING, which the word gate reads as "not aligned" — the dry
    /// case below wants the gate passed and `words_cut` given no words, so it writes real ASR words and
    /// then removes the aligner's answer.
    fn with_words(self, source: &str, spoken: &[(&str, f64)]) -> Self {
        let this = self.with_asr_words(source, spoken);
        if spoken.is_empty() {
            return this;
        }
        let words = this.asr(source);
        requests::write_aligned(&this.tree, source, &AlignedDoc { words })
            .expect("write words.aligned.json");
        this
    }

    /// `words.json` only — the ASR's answer with no aligner behind it.
    fn with_asr_words(self, source: &str, spoken: &[(&str, f64)]) -> Self {
        let words: Vec<Word> = spoken
            .iter()
            .map(|(text, at)| Word {
                word: text.to_string(),
                start_sample: (*at * 16000.0) as u64,
                end_sample: ((at + 0.3) * 16000.0) as u64,
            })
            .collect();
        let doc = WordsDoc {
            text: spoken
                .iter()
                .map(|(w, _)| *w)
                .collect::<Vec<&str>>()
                .join(" "),
            words,
        };
        requests::write_words(&self.tree, source, &doc).expect("write words.json");
        self
    }

    /// The word list `with_asr_words` just wrote for `source`.
    fn asr(&self, source: &str) -> Vec<Word> {
        requests::read_words(&self.tree, source)
            .ok()
            .flatten()
            .map(|doc| doc.words)
            .unwrap_or_default()
    }

    /// `retakes.tsv`, written by the same writer `hand_edit::write_marks` uses.
    fn with_marks(self, marks: &[Retake]) -> Self {
        textfmt::write_retakes(marks, &self.tree.retakes_tsv()).expect("write retakes.tsv");
        self
    }
}

impl Drop for Project_ {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A cut showing one camera's footage from `s` to `e` — what `runs_of` builds its runs from.
fn cam_cut(s: f64, e: f64) -> Cut {
    Cut {
        segs: vec![Seg {
            s,
            e,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The same footage shown from a hand-slid tape (§B's `shift`): the words §S2a trims to are the ones
/// the tape holds, and the slide is what puts them on the session clock.
fn cam_cut_shifted(s: f64, e: f64, shift: f64) -> Cut {
    Cut {
        segs: vec![Seg {
            s,
            e,
            cam: 0,
            ..Default::default()
        }],
        shift: [("cam0".to_string(), shift)].into_iter().collect(),
        ..Default::default()
    }
}

/// The cut the page is seeded with below — footage plus one hand-placed card.
fn seeded_cut() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 60.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 0.0,
                e: 0.0,
                dur: 3.0,
                ins: "card.png".to_string(),
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn retake(s: f64, e: f64) -> Retake {
    Retake {
        s,
        e,
        again: 0.0,
        to: e,
        text: String::new(),
        whole: String::new(),
    }
}

/// A word at `at` seconds, for the trim case.
/// The same spans, to the millisecond: an edge is a sum of a word's time and the pad.
fn assert_spans(got: &[(f64, f64)], want: &[(f64, f64)], why: &str) {
    assert_eq!(got.len(), want.len(), "{why}: {got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(
            (g.0 - w.0).abs() < 1e-3 && (g.1 - w.1).abs() < 1e-3,
            "{why}: {got:?}, want {want:?}"
        );
    }
}

fn spoken(at: f64) -> (&'static str, f64) {
    ("word", at)
}

#[test]
fn f2_14_s2a_a_run_is_trimmed_to_its_words_never_outside_the_run() {
    common::pin_private_cwd();
    let p = Project_::fresh("trim").with_words("cam0", &[spoken(3.0), spoken(9.0)]);
    let runs = words_run::runs_of(&p.tree, &cam_cut(0.0, 30.0));
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].span, (0.0, 30.0), "the run is the filmed span");
    assert_eq!(runs[0].first_spoken, 3.0, "where the first word starts");
    assert!(
        (runs[0].last_spoken - 9.3).abs() < 1e-3,
        "where the last word ENDS: {}",
        runs[0].last_spoken
    );
    // No envelope here, so the word pad stands in; the trimmed span is what §S2a says to build.
    let made = naivepost::suggest::words_cut(&runs, &[], &[]);
    assert_spans(
        &made.segs,
        &[(2.92, 9.38)],
        "just before the first, just after the last",
    );
    // And never outside the run: words whose reach crosses the run's own end stay inside it.
    let clamped = Project_::fresh("clamp").with_words("cam0", &[spoken(29.9)]);
    let clamped_runs = words_run::runs_of(&clamped.tree, &cam_cut(0.0, 30.0));
    assert_spans(
        &naivepost::suggest::words_cut(&clamped_runs, &[], &[]).segs,
        &[(29.82, 30.0)],
        "the reach stops at the run's end",
    );
    // No words at all: `runs_of` says so by answering no run for that footage — with nothing said there
    // is no stretch of video the trim could point at, which is §S2a's "trimmed to its words" read to
    // its end rather than a reason to keep a silent minute.
    let quiet = Project_::fresh("quiet");
    let quiet_runs = words_run::runs_of(&quiet.tree, &cam_cut(0.0, 30.0));
    assert_eq!(
        quiet_runs,
        Vec::new(),
        "footage with no words contributes no run"
    );
    // A tape's seconds are its OWN (§04 F1.9 files them that way); §B's `sessionAt` is what moves them
    // onto the session clock, and a hand slide (`cut.json shift`) rides along with them.
    let slid = Project_::fresh("slid").with_words("cam0", &[spoken(1.0), spoken(4.0)]);
    let slid_runs = words_run::runs_of(&slid.tree, &cam_cut_shifted(20.0, 30.0, 3.0));
    assert_eq!(
        slid_runs[0].first_spoken, 21.0,
        "1 s into the tape, slid +3 s = session 21"
    );
    // ...and the run is CLAMPED to its own footage: the tape's later words (session 24) are outside the
    // scene this cut keeps, so §S2a trims to what the run actually shows.
    assert!(
        (slid_runs[0].last_spoken - 21.3).abs() < 1e-3,
        "{}",
        slid_runs[0].last_spoken
    );
    RAN_TRIM.store(true, Ordering::SeqCst);
}

#[test]
fn f2_14_s2a_a_mark_over_gone_footage_is_not_counted() {
    common::pin_private_cwd();
    let p = Project_::fresh("marks")
        .with_words(
            "cam0",
            &[spoken(2.0), spoken(6.0), spoken(20.0), spoken(26.0)],
        )
        .with_marks(&[retake(4.0, 5.0), retake(100.0, 110.0)]);
    let marks = words_run::marks_of(&p.tree);
    assert_eq!(
        marks,
        vec![(4.0, 5.0), (100.0, 110.0)],
        "the file's own spans"
    );
    let runs = words_run::runs_of(&p.tree, &cam_cut(0.0, 30.0));
    let made = naivepost::suggest::words_cut(&runs, &marks, &[]);
    assert_eq!(
        made.marks_out, 1,
        "only the mark that took seconds out counts"
    );
    assert!(made.log.contains("1 stretch(es) taken out"), "{}", made.log);
    RAN_MARKS.store(true, Ordering::SeqCst);
}

#[test]
fn f2_14_s2a_an_absent_wave_cache_contributes_no_silences() {
    common::pin_private_cwd();
    // The §S2a dead-air step reads cached waves; with none on disk the list is empty, which is what
    // lets `remove_dead_air` find nothing long enough rather than guess a cut in a sentence.
    let p = Project_::fresh("nowave");
    assert!(words_run::silences_of(&p.tree, &p.project).is_empty());
    RAN_SILENCES.store(true, Ordering::SeqCst);
}

#[test]
fn f2_14_s2a_the_cut_lands_persists_and_keeps_hand_placed_inserts() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_LANDED.load(Ordering::SeqCst),
        "the landing check never ran"
    );
    assert!(
        RAN_EMPTY.load(Ordering::SeqCst),
        "the empty-cut check never ran"
    );
}

fn run_checks(app: &adw::Application) {
    let p = Project_::fresh("land")
        .with_words(
            "cam0",
            &[spoken(2.0), spoken(6.0), spoken(20.0), spoken(26.0)],
        )
        .with_marks(&[retake(4.0, 5.0)]);
    let window = ui::build_window(app, &p.project, "Prepare");
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    // The page shows cam0 with one hand-placed card nobody may trim.
    ui::seed_review_cut(&seeded_cut());
    // The page opened on the cut it was seeded with: without this the history would still be the one
    // `build_window` took from an empty page, and ↶ would answer with nothing instead of the pre-cut cut.
    ui::reopen_history_on(&seeded_cut());
    ui::cut_suggest_land::point_session_at(Some(p.tree.clone()));
    settle();

    let made = words_run::run_words(&window, &p.tree, &p.project);
    assert_eq!(
        made.status, "cut by the words: 2 segments",
        "the page's own sentence"
    );
    assert_eq!(
        made.log,
        ">>> cut by the words: 1 stretch(es) taken out, 00:00 of silence, 2 segments, 00:23 total",
        "the log's own line"
    );
    assert!(made.wrote, "a real cut was written");
    let on_screen = ui::window_preview::newest_review_cut();
    assert_eq!(
        on_screen.segs.len(),
        3,
        "two scenes plus the card that was already there"
    );
    assert!(
        on_screen.segs.iter().any(|seg| seg.is_insert()),
        "a hand-placed insert survives a words cut: {:?}",
        on_screen.segs
    );
    // §S2a's persist: the same file the page reads back is what a re-open would read.
    let saved = naivepost::cut::load(&p.tree).expect("cut.json is there");
    assert_eq!(saved.segs.len(), 3, "the landed cut is the one on disk");
    // One ↶ takes the whole words cut back, and Revert keeps it as the new base.
    ui::press_undo(&window);
    settle();
    assert!(
        ui::window_preview::newest_review_cut()
            .segs
            .iter()
            .any(|seg| seg.e == 60.0),
        "one Undo undid the words cut in one step"
    );
    RAN_LANDED.store(true, Ordering::SeqCst);

    // An empty result writes nothing and says the same status: no new sentence was invented for it.
    // No footage on the page means no runs at all, which is the one input that cannot answer anything
    // but zero — the emptiness is structural, not a coincidence of word times.
    let dry = Project_::fresh("dry");
    ui::seed_review_cut(&Cut::default());
    ui::reopen_history_on(&Cut::default());
    ui::cut_suggest_land::point_session_at(Some(dry.tree.clone()));
    let empty = words_run::run_words(&window, &dry.tree, &dry.project);
    assert_eq!(empty.status, "cut by the words: 0 segments");
    assert!(!empty.wrote, "nothing was written");
    assert_eq!(
        naivepost::cut::load(&dry.tree).expect("a cut loads").segs,
        vec![],
        "and the project's cut file was not touched"
    );
    RAN_EMPTY.store(true, Ordering::SeqCst);
    ui::cut_suggest_land::point_session_at(None);
    window.close();
}

fn window_round() {
    common::one_app_round(|app| {
        run_checks(app);
    });
}

// `status_text` is used by the guard-order binary's shape of this file; keep the import honest here too.
#[allow(dead_code)]
fn printed(window: &adw::ApplicationWindow) -> String {
    status_text(window)
}

/// §S2a on a fresh project, the user's case on 07-news (2026-10-26): stamped footage recordings, each one's words
/// filed under its own name the way Prepare files them, the page's tape published, and NO cut yet. "Every filmed
/// run trimmed to its words" gives one segment per spoken recording. The first rewrite read the runs from the cut
/// on screen (empty here) and looked the words up under `cam<N>`, and answered "cut by the words: 0 segments".
#[test]
fn f2_14_s2a_a_fresh_project_cuts_by_the_words_of_every_filmed_recording() {
    let (a, b) = ("2026-10-25 10-28-46", "2026-10-25 10-29-52");
    let p = Project_::fresh("fresh-words")
        .with_words(a, &[("first", 2.0), ("take", 20.0)])
        .with_words(b, &[("second", 1.0), ("take", 30.0)]);
    // The tape the Cut page publishes once it has measured its recordings: each under its own name, on the
    // session clock (b starts 66 s after a, as their stamps say).
    ui::set_session_recordings(&[
        naivepost::timeline::Recording {
            base: a.to_string(),
            start: 0.0,
            end: 60.0,
        },
        naivepost::timeline::Recording {
            base: b.to_string(),
            start: 66.0,
            end: 120.0,
        },
    ]);
    let read = words_run::inputs(&p.tree, &p.project, &Cut::default());
    let made = naivepost::suggest::words_cut(&read.runs, &read.marks, &read.silences);
    assert_spans(
        &made.segs,
        &[(1.92, 20.38), (66.92, 96.38)],
        "one segment per spoken recording, trimmed to its words",
    );
    assert_eq!(made.status, "cut by the words: 2 segments");
}

/// The peak between two seconds over a list of (from, to, level) stretches: an envelope by hand.
fn sound_of(stretches: &'static [(f64, f64, i32)]) -> impl FnMut(f64, f64) -> Option<i32> {
    move |from, to| {
        stretches
            .iter()
            .filter(|(a, b, _)| *a < to && *b > from)
            .map(|(_, _, level)| *level)
            .max()
            .or(Some(0))
    }
}

/// A first word stamped on a breath, with the word itself in the "gap" before the next one, moves onto its sound:
/// 08-dex 17-54-32's numbers, "Dass" stamped 0.58..0.74 (peak 25), "der" at 1.30, speech (peak 63) from 1.10.
/// A gap with nothing in it (18-00-36, the only other first word followed by a gap), a quiet noise in the gap and
/// no gap at all leave the word where it is; nothing measured moves nothing.
#[test]
fn f2_14_s2a_a_first_word_stamped_ahead_of_its_sound_moves_onto_it() {
    use naivepost::edges::misplaced_first_word as moved;
    let words = [(0.58, 0.74), (1.30, 1.38), (1.38, 1.86), (1.86, 2.34)];
    let dass = moved(
        &words,
        sound_of(&[(0.65, 0.95, 25), (1.10, 1.30, 63), (1.30, 2.34, 40)]),
    )
    .expect("the word is in the gap");
    assert!(
        (dass.0 - 1.10).abs() < 0.011,
        "from where the sound starts: {dass:?}"
    );
    assert_eq!(dass.1, 1.30, "up to the next word");

    let silent_gap = [(3.01, 3.41), (3.65, 3.9), (3.9, 4.4)];
    assert_eq!(
        moved(
            &silent_gap,
            sound_of(&[(3.01, 3.41, 73), (3.41, 3.65, 5), (3.65, 4.4, 52)])
        ),
        None,
        "a gap with nothing in it"
    );
    assert_eq!(
        moved(
            &words,
            sound_of(&[(0.65, 0.95, 40), (1.10, 1.30, 45), (1.30, 2.34, 40)])
        ),
        None,
        "sound in the gap no louder than the word itself"
    );
    assert_eq!(
        moved(&[(0.58, 1.30), (1.30, 1.38)], sound_of(&[(0.6, 1.4, 40)])),
        None,
        "no gap"
    );
    assert_eq!(
        moved(&words, |_, _| None),
        None,
        "nothing measured moves nothing"
    );
}

/// The envelope of a second is the recording playing then, however the project lists its sources: 08-dex lists
/// them newest first, and the lookup took the first recording for every second, so no edge was placed by sound.
#[test]
fn f2_14_s2a_the_envelope_of_a_second_does_not_depend_on_the_order_of_the_sources() {
    use naivepost::edges::{finder, Edges, Lane};
    let lane = |off: f64| {
        (
            Lane {
                key: format!("at-{off}"),
                off,
                size: 0,
                mtime: 0,
            },
            Edges::new(
                naivepost::wave::Wave {
                    hz: 200.0,
                    chans: vec![vec![off as u8 + 1; 2000]],
                },
                off,
            ),
        )
    };
    let newest_first = vec![lane(100.0), lane(50.0), lane(0.0)];
    let oldest_first = vec![lane(0.0), lane(50.0), lane(100.0)];
    for held in [&newest_first, &oldest_first] {
        let find = finder(held);
        assert_eq!(find(1.0).expect("a lane").off, 0.0);
        assert_eq!(find(55.0).expect("a lane").off, 50.0);
        assert_eq!(find(101.0).expect("a lane").off, 100.0);
    }
    assert!(
        finder(&newest_first)(-1.0).is_none(),
        "before the first take nothing plays"
    );
}

/// 20 ms envelope maxima from `from` on, as `sound_of`'s stretches (leaked: the helper holds them for the test).
fn every_20ms(from: f64, levels: &[i32], more: &[(f64, f64, i32)]) -> &'static [(f64, f64, i32)] {
    let mut out: Vec<(f64, f64, i32)> = levels
        .iter()
        .enumerate()
        .map(|(i, level)| (from + i as f64 * 0.02, from + (i + 1) as f64 * 0.02, *level))
        .collect();
    out.extend_from_slice(more);
    Box::leak(out.into_boxed_slice())
}

/// 11-scaling 09-52-00 (2026-11-20), the cut's own envelope: "Ein" stamped 2509.74..2509.82 on its loudest 80 ms (90),
/// the rest of it in the "gap" (to 85), a 40 ms stop, then "ZK" (239). The move took "Ein" onto "ZK" and the cut
/// began after "Ein". A sound that follows a stop is the next word: the first word stays.
#[test]
fn f2_14_s2a_a_first_word_on_its_own_sound_is_not_moved_onto_the_next() {
    use naivepost::edges::misplaced_first_word as moved;
    let words = [
        (2509.74, 2509.82),
        (2510.30, 2510.62),
        (2510.62, 2510.86),
        (2510.86, 2510.94),
    ];
    let sound = every_20ms(
        2509.20,
        &[
            0, 0, 0, 1, 3, 3, 3, 5, 7, 7, 7, 8, 8, 8, 9, 9, 11, 8, 7, 5, 5, 3, 3, 3, 0, 1, 8, 57,
            90, 90, 55, 44, 42, 25, 39, 61, 76, 85, 71, 48, 12, 7, 50, 30, 147, 212, 239, 200, 192,
            164, 134, 131, 74, 75, 29, 40, 128, 144, 152, 135,
        ],
        &[
            (2510.40, 2510.62, 146),
            (2510.62, 2510.86, 255),
            (2510.86, 2510.94, 41),
        ],
    );
    assert_eq!(
        moved(&words, sound_of(sound)),
        None,
        "\"Ein\" is on its own sound"
    );
    assert_eq!(
        naivepost::edges::late_first_word(&words, 2509.0, sound_of(sound)),
        None,
        "nor stamped late: before it is a breath, under the voice's level"
    );
}

/// 11-scaling 09-44-30 (2026-11-20): "Zero-Knowledge-Rollups" stamped 2061.26, a second into its own sound, which rises
/// at 2060.28 out of 80 ms of silence after a breath. The cut began at the stamp and lost "Zero-Know"; by hand it was
/// moved to 2060.22. The start goes back to where the voice starts, over the dips inside the word, not past the quiet.
#[test]
fn f2_14_s2a_a_first_word_stamped_after_its_voice_started_starts_with_it() {
    use naivepost::edges::late_first_word;
    let words = [
        (2061.26, 2061.74),
        (2061.74, 2062.14),
        (2062.14, 2062.30),
        (2062.30, 2062.62),
    ];
    let sound = every_20ms(
        2059.80,
        &[
            0, 0, 0, 0, 12, 106, 7, 24, 13, 13, 12, 13, 14, 14, 15, 19, 15, 9, 8, 4, 2, 1, 0, 1, 9,
            17, 26, 28, 53, 115, 115, 107, 104, 104, 89, 73, 114, 141, 173, 173, 153, 137, 149,
            150, 118, 62, 45, 45, 36, 24, 33, 44, 44, 44, 76, 219, 232, 216, 213, 231, 199, 109,
            177, 184, 174, 120, 26, 16, 27, 67, 73, 60, 46, 18, 21, 79, 147, 189, 209, 204, 160,
            173, 172, 204, 255, 237,
        ],
        &[
            (2061.52, 2061.74, 200),
            (2061.74, 2062.14, 70),
            (2062.14, 2062.30, 64),
            (2062.30, 2062.62, 123),
        ],
    );
    let onset = late_first_word(&words, 2059.0, sound_of(sound))
        .expect("the voice was speaking before the stamp");
    assert!(
        (onset - 2060.28).abs() < 0.011,
        "where the voice rises out of the silence: {onset}"
    );
    assert_eq!(
        late_first_word(&words, 2061.0, sound_of(sound)),
        None,
        "a voice running back to where the recording may start has no onset to move to"
    );
    assert_eq!(
        late_first_word(&words, 2059.0, |_, _| None),
        None,
        "nothing measured moves nothing"
    );
}

/// The same two rules on the other first words they touched across 32 projects (2026-11-20), real envelopes:
/// 08-dex's "Dass" stamped on a breath 380 ms before it still moves onto it; 02-eth's "wie", whose voice rises
/// straight out of the stamp, stays (the old rule cut its first 100 ms); 05-tokens' "und", after a breath at 13 with
/// the words at 70, is not stamped late.
#[test]
fn f2_14_s2a_the_first_word_rules_on_three_more_recordings() {
    use naivepost::edges::{late_first_word, misplaced_first_word as moved};
    let dex = every_20ms(
        69.38,
        &[
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 91, 64, 45, 25, 25, 16, 16, 13, 15, 26, 14,
            14, 15, 12, 15, 15, 6, 3, 1, 0, 0, 3, 33, 200, 229, 229, 89, 85, 72, 30, 51, 74, 129,
            125, 139, 40, 11, 14,
        ],
        &[],
    );
    let dass = moved(
        &[(69.578, 69.738), (70.298, 70.378), (70.378, 70.858)],
        sound_of(dex),
    )
    .expect("the breath and the word are apart");
    assert!(
        (dass.0 - 70.11).abs() < 0.02,
        "onto where \"Dass\" sounds: {dass:?}"
    );

    let eth = every_20ms(
        2136.92,
        &[
            2, 1, 0, 0, 0, 0, 0, 0, 0, 6, 27, 48, 47, 50, 78, 152, 152, 166, 169, 169, 62, 13, 10,
            10, 7, 4, 3, 2, 2, 16, 49, 46, 17, 32, 183, 241,
        ],
        &[(2137.64, 2138.56, 200)],
    );
    assert_eq!(
        moved(
            &[
                (2137.118, 2137.198),
                (2137.518, 2138.158),
                (2138.158, 2138.558)
            ],
            sound_of(eth)
        ),
        None,
        "\"wie\" rises out of its own stamp"
    );

    let tokens = every_20ms(
        1045.00,
        &[
            1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 16, 16, 7, 11, 11, 7, 10, 14, 12, 20, 15, 13, 13, 9,
            9, 4, 4, 1, 1, 12, 23, 38, 62, 66, 70, 56, 36, 36, 16, 39, 39, 14, 7, 23, 50, 134, 195,
            167, 160,
        ],
        &[(1046.0, 1046.52, 112), (1046.52, 1046.76, 57)],
    );
    assert_eq!(
        late_first_word(
            &[(1045.56, 1045.88), (1045.88, 1046.52), (1046.52, 1046.76)],
            1040.0,
            sound_of(tokens)
        ),
        None,
        "a breath before the stamp is no voice"
    );
}
