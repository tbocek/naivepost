//! §07-narrate#5-rules: one test per standing rule, in §5's order, each through the module that owns it.

use std::path::PathBuf;

use crate::common;
use common::seg;
use naivepost::cut::Fx;
use naivepost::cut_hear;
use naivepost::narrate_preview as view;
use naivepost::narrate_rules as rules;
use naivepost::narrate_screen as page;
use naivepost::narration::{self, Entry, Narration, Silent};
use naivepost::run::{self, Transport};
use naivepost::shell::{self, Page};

fn tree(tag: &str) -> (PathBuf, naivepost::layout::Tree) {
    let root = std::env::temp_dir().join(format!(
        "naivepost-narraterules-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    (root, naivepost::layout::Tree::new(&dir).unwrap())
}

fn line(s: f64, e: f64, at: f64, text: &str) -> Entry {
    Entry {
        s,
        e,
        at,
        text: text.into(),
        ..Default::default()
    }
}

/// Both directions of the file put it in playing order; [`narration::Narration::sort`] is the one rule.
#[test]
fn sec_07_narrate_5_rules_s1_entries_are_always_sorted() {
    let (root, tree) = tree("s1");

    // Written out of order: a later clip first, and two placements on one clip swapped.
    let record = Narration {
        entries: vec![
            line(20.0, 30.0, 0.0, "the second clip"),
            line(1.5, 10.0, 3.0, "later in the clip"),
            line(1.5, 10.0, 1.0, "earlier in the clip"),
        ],
        silent: vec![],
    };
    narration::save(&record, &tree).unwrap();

    let saved = narration::load(&tree).unwrap();
    let order: Vec<(f64, f64)> = saved.entries.iter().map(|e| (e.s, e.at)).collect();
    assert_eq!(order, vec![(1.5, 1.0), (1.5, 3.0), (20.0, 0.0)]);

    // A hand-edited file is put back in order on the way in.
    std::fs::write(
        tree.narration_json(),
        r#"{"entries": [{"s": 20.0, "e": 30.0, "text": "second"},
                      {"s": 1.5, "e": 10.0, "at": 3.0, "text": "late"},
                      {"s": 1.5, "e": 10.0, "at": 1.0, "text": "early"}]}"#,
    )
    .unwrap();
    let again = narration::load(&tree).unwrap();
    let order: Vec<(&str, f64)> = again
        .entries
        .iter()
        .map(|entry| (entry.text.as_str(), entry.at))
        .collect();
    assert_eq!(
        order,
        vec![("early", 1.0), ("late", 3.0), ("second", 0.0)],
        "a line's window runs to the next entry, so an unsorted file misplaces every line after it"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// [`shell::refit`] keeps the second a line speaks over, not its offset into a clip that moved.
#[test]
fn sec_07_narrate_5_rules_s2_a_line_holds_its_clips_numbers() {
    let clips = [seg(10.0, 20.0)];
    let mut entries = vec![line(10.0, 20.0, 5.0, "one line")];
    assert_eq!(shell::refit(&clips, &mut entries), (0, 0));
    assert_eq!((entries[0].s, entries[0].at), (10.0, 5.0));

    // `clip_for` picks by overlap, so the moved clip still brackets the old one; `at` is re-based.
    let moved = [seg(15.0, 40.0)];
    let mut entries = vec![line(10.0, 20.0, 5.0, "one line")];
    assert_eq!(shell::refit(&moved, &mut entries), (1, 0));
    assert_eq!(entries[0].s, 15.0);
    assert_eq!(entries[0].e, 40.0);
    assert_eq!(
        entries[0].at, 0.0,
        "the line kept its place against the video"
    );
    assert_eq!(
        shell::refit_sentence(1, 0),
        "the cut moved \u{2014} 1 line(s) followed their clips"
    );

    // With no overlap left anywhere the line is an orphan: the words survive and the count says so.
    let gone = [seg(10.0, 20.0), seg(100.0, 110.0)];
    let mut entries = vec![line(50.0, 60.0, 5.0, "orphaned")];
    assert_eq!(shell::refit(&gone, &mut entries), (0, 1));
    assert_eq!(
        (entries[0].s, entries[0].e, entries[0].at),
        (50.0, 60.0, 5.0),
        "deleting narration because a clip went away is worse than a line that needs a look"
    );
    assert_eq!(
        shell::refit_sentence(0, 1),
        "the cut moved \u{2014} 0 line(s) followed their clips, 1 sit on video the cut no longer has"
    );
}

/// Both doors into a placement clamp at the clip's last second.
#[test]
fn sec_07_narrate_5_rules_s3_a_line_never_starts_in_the_last_second() {
    let (at, clamped) = page::tag_moves_line(10.0, 20.0, 19.0, 2.0);
    assert_eq!(
        (at, clamped),
        (9.0, false),
        "19.0 is the last keepable second"
    );
    let (at, clamped) = page::tag_moves_line(10.0, 20.0, 19.5, 2.0);
    assert!(
        clamped,
        "a second in the clip's last second is refused: {at}"
    );

    let (at, clamped) = page::tag_moves_line(10.0, 20.0, 40.0, 2.0);
    assert_eq!((at, clamped), (2.0, true));

    // ＋ (`narrate_edit::add_below`): half a second after the line above, unless that is the last second.
    use naivepost::narrate_edit as edit;
    assert_eq!(
        edit::add_below(12.0, 20.0, edit::BELOW_WORDED_SECONDS),
        Ok(12.5)
    );
    let refused = edit::add_below(19.0, 20.0, edit::BELOW_WORDED_SECONDS);
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.contains("no room after this line")),
        "{refused:?}"
    );
}

#[test]
fn sec_07_narrate_5_rules_s4_empty_text_is_an_answer_not_a_blank() {
    let blank = line(10.0, 20.0, 0.0, "");
    assert_eq!(page::status(&blank, false, 0.0), page::RowStatus::Silent);
    // A take under a silent line does not unsay it: the row still reads as silence.
    assert_eq!(page::status(&blank, true, 1.0), page::RowStatus::Silent);

    let caption = Entry {
        pos: "top".into(),
        ..line(10.0, 20.0, 0.0, "read this")
    };
    assert_eq!(page::status(&caption, false, 1.0), page::RowStatus::Caption);

    // En dash U+2013 as the inventory writes it.
    assert_eq!(
        page::status_line(page::RowStatus::Silent),
        "(no line \u{2014} this clip plays on its own audio)"
    );

    let record = Narration {
        entries: vec![],
        silent: vec![Silent { s: 10.0, e: 20.0 }],
    };
    assert!(record.is_silent(10.0, 20.0));
    assert!(!record.is_silent(30.0, 40.0));

    let spoken = line(10.0, 20.0, 0.0, "words");
    let kept = naivepost::narration::lines_to_speak(&[blank.clone(), spoken.clone()]);
    assert_eq!(kept, vec![spoken], "silence is never sent to the voice");
}

#[test]
fn sec_07_narrate_5_rules_s5_the_preview_hears_what_the_render_will_hear() {
    let fast = vec![Fx {
        kind: "speed".into(),
        t: 10.0,
        dur: 10.0,
        rate: 2.0,
        ..Default::default()
    }];
    assert_eq!(cut_hear::rate_under(&fast, 12.0), 2.0);
    assert_eq!(cut_hear::rate_under(&fast, 5.0), 1.0);
}

/// Held while the line is within its clip's end + P.eng.narrationMaxExtendSeconds, the render's ceiling.
#[test]
fn sec_07_narrate_5_rules_s6_a_boundary_is_held_while_a_line_speaks() {
    // The row's bound and the render's ceiling are one number, or the preview runs on early.
    let row: f64 = crate::common::params_narrate::rows()
        .into_iter()
        .find(|param| param.id == "P.eng.narrationMaxExtendSeconds")
        .expect("the hold has a catalogue row")
        .spelled
        .parse()
        .unwrap();
    assert_eq!(row, view::MAX_EXTEND_SECONDS);
    assert_eq!(view::MAX_EXTEND_SECONDS, 4.0);

    let clips = [seg(10.0, 20.0), seg(50.0, 60.0)];
    let entries = [line(10.0, 20.0, 8.0, "a line still speaking into the gap")];

    assert_eq!(
        view::tick(22.0, &clips, &entries, &[], Some(0)),
        view::Tick::Hold
    );
    assert_eq!(
        view::tick(23.9, &clips, &entries, &[], Some(0)),
        view::Tick::Hold
    );
    // Past the ceiling the render would not have grown the clip, so skip on.
    assert_eq!(
        view::tick(24.1, &clips, &entries, &[], Some(0)),
        view::Tick::SkipTo(50.0)
    );
    assert_eq!(
        view::tick(70.0, &clips, &entries, &[], Some(0)),
        view::Tick::Pause
    );
    // With nothing speaking an empty gap is jumped.
    assert_eq!(
        view::tick(22.0, &clips, &entries, &[], None),
        view::Tick::SkipTo(50.0)
    );
}

#[test]
fn sec_07_narrate_5_rules_s7_a_hold_resumes_at_the_line_start() {
    // Waiting for a take is not watching a still: resume where the words begin.
    assert_eq!(view::resume_after_synthesis(12.5, 20.0, true), 20.0);
    assert_eq!(view::resume_after_synthesis(12.5, 20.0, false), 12.5);
}

/// Remembered by take, not by row: the same bad take stays mute while a re-edit gets a fresh chance.
#[test]
fn sec_07_narrate_5_rules_s8_a_failed_take_stays_mute_until_its_own_button() {
    let mut failed = view::Failed::default();
    assert!(!failed.holds("a.wav"));
    failed.add("a.wav");
    assert!(failed.holds("a.wav"));
    assert!(!failed.holds("b.wav"), "one failure does not mute the page");

    // Re-adding is not double-counted.
    failed.add("a.wav");
    assert!(failed.retry("a.wav"));
    assert!(!failed.holds("a.wav"));
    assert!(!failed.retry("a.wav"), "there was nothing left to clear");

    // 1-based row numbers: row 2 is line 3.
    assert_eq!(
        view::sticky_failed(2),
        "line 3 failed to synthesize \u{2014} see log; its \u{25b6} retries"
    );
    assert_eq!(
        view::failed_playing_on(2),
        "line 3 failed -- see log; playing on without it"
    );

    // Keyed on the wav: a re-edited line is a different take.
    let before = narration::tts_key(&line(1.0, 9.0, 0.0, "as written"), None, None);
    let after = narration::tts_key(&line(1.0, 9.0, 0.0, "re-written"), None, None);
    assert_ne!(before, after);
    let mut once = view::Failed::default();
    once.add(&narration::tts_file(&before));
    assert!(once.holds(&narration::tts_file(&before)));
    assert!(!once.holds(&narration::tts_file(&after)));
}

/// The picker's first row is the id every step that could speak checks.
#[test]
fn sec_07_narrate_5_rules_s9_a_captions_only_voice_speaks_nothing() {
    assert_eq!(page::CAPTIONS, "captions");
    assert!(rules::voice_is_captions(page::CAPTIONS));
    assert!(!rules::voice_is_captions("aria"));

    let options = page::voice_options(0, &[]);
    assert_eq!(options[0].id, page::CAPTIONS);
}

#[test]
fn sec_07_narrate_5_rules_s10_the_run_bar_belongs_to_the_preview_once_it_started() {
    // Nothing started: ▶ is the step, and ⏹ has nothing to end.
    let idle = Transport::default();
    assert!(!(idle).started);
    assert!(!run::controls(&None, Some(idle)).stop_sensitive);

    // Playing: the transport's, and paused mid-preview it still is — ⏸ has to be able to resume what is parked.
    let playing = Transport {
        playing: true,
        started: true,
    };
    let cued = Transport {
        playing: false,
        started: true,
    };
    assert!((playing).started);
    assert!((cued).started);
    assert!(cued.cued(), "started and paused is what ⏹ still has to end");
    assert!(run::controls(&None, Some(cued)).stop_sensitive);

    assert_eq!(run::transport_for(Page::Narrate, playing), Some(playing));
    assert_eq!(run::transport_for(Page::Cut, cued), Some(cued));
    assert!(run::transport_for(Page::Prepare, playing).is_none());
    assert!(run::transport_for(Page::Produce, playing).is_none());
}

/// No row is shown rather than row one, and the two ways it happened are named apart.
#[test]
fn sec_07_narrate_5_rules_s13_a_voice_not_on_offer_leaves_the_picker_empty() {
    assert_eq!(rules::narrator_slot("own"), Some(1));
    assert_eq!(rules::narrator_slot("narrator3"), Some(3));
    assert_eq!(
        rules::narrator_slot("narrator5"),
        None,
        "only four slots exist"
    );
    assert_eq!(rules::narrator_slot("aria"), None);
    assert_eq!(rules::narrator_slot(""), None);

    let options = page::voice_options(2, &["aria"]);
    let ids: Vec<&str> = options.iter().map(|option| option.id.as_str()).collect();
    // Slot 1 is spelled `own` (inventory §voice ids, frozen); 2..4 are `narratorN`.
    assert_eq!(ids, vec!["captions", "own", "narrator2", "aria"]);

    assert_eq!(rules::picker_row(&options, "aria"), Some(3));
    assert_eq!(rules::picker_row(&options, "narrator1"), Some(1));
    // `own` names the same recording slot 1 holds.
    assert_eq!(rules::picker_row(&options, "own"), Some(1));
    assert_eq!(rules::picker_row(&options, "gone"), None);

    // Which sentence: Prepare's tagging or the folder.
    assert_eq!(
        rules::missing_voice("narrator3", "/voices"),
        "narrator 3 is not tagged on the Prepare step \u{2014} tag a recording, or pick another voice"
    );
    assert_eq!(
        rules::missing_voice("gone", "/voices"),
        "voice \"gone\" is no longer in /voices \u{2014} pick another"
    );
    assert_ne!(
        rules::missing_voice("narrator3", "/voices"),
        rules::missing_voice("gone", "/voices")
    );
}
