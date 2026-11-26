//! §07-narrate#4-parameters-used: every id §4 names has one catalogue row built from the constant its rule
//! reads, and is exercised through that rule.

use crate::common;
use crate::common::params;
use common::seg;
use naivepost::narrate_data::{self, Take};
use naivepost::narrate_pass as pass;
use naivepost::narrate_preview as preview;
use naivepost::narrate_screen as screen;
use naivepost::narrate_tts as tts;
use naivepost::narration::{self, Entry};
use naivepost::shell;
use naivepost::textfmt::SessionLine;
use naivepost::voice_ref;

fn narrate_rows() -> Vec<params::Param> {
    crate::common::params_narrate::rows()
}

/// Every id the catalogue carries, from all four sections.
fn all_sections() -> Vec<String> {
    params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .chain(crate::common::params_narrate::rows())
        .map(|param| param.id.to_string())
        .collect()
}

fn row(id: &str) -> params::Param {
    narrate_rows()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| {
            let ids: Vec<&str> = narrate_rows().iter().map(|param| param.id).collect();
            panic!("{id} is in §07-narrate §4's list and so must be catalogued; this section holds {ids:?}")
        })
}

/// Compared as a number: `params::num` trims the trailing zero.
fn number(id: &str) -> f64 {
    row(id)
        .spelled
        .parse()
        .unwrap_or_else(|_| panic!("{id} spells a number"))
}

fn line(at: f64, text: &str) -> Entry {
    Entry {
        s: 10.0,
        e: 20.0,
        at,
        text: text.into(),
        ..Default::default()
    }
}

fn row_at(start: f64, end: f64, text: &str) -> SessionLine {
    SessionLine {
        start,
        end,
        source: "2026-09-16 17-26-20".into(),
        who: "ANN".into(),
        text: text.into(),
    }
}

#[test]
fn sec_07_narrate_4_parameters_used_s1_the_word_budget_the_narration_call_prints() {
    // P.policy.narrationMinWords: the floor, so a two-second clip still gets a sentence.
    assert_eq!(pass::word_ceiling(2.0), 8);
    assert_eq!(
        pass::word_ceiling(0.0),
        8,
        "a clip with no seconds still gets the floor"
    );

    // P.policy.narrationWordsPerSecond 0.75, truncated: 13.3 s affords 9.99 words, which is nine.
    assert_eq!(pass::word_ceiling(13.333), 9);
    assert_eq!(pass::word_ceiling(14.0), 10);
    assert_eq!(pass::word_ceiling(20.0), 15);

    // P.policy.narrationMaxWords: the ceiling.
    assert_eq!(pass::word_ceiling(100.0), 30);
    assert_eq!(
        pass::word_ceiling(10_000.0),
        30,
        "the ceiling holds however long the clip is"
    );

    assert_eq!(row("P.policy.narrationMinWords").spelled, "8");
    assert_eq!(
        row("P.policy.narrationMinWords").from,
        "narrate_pass::MIN_WORDS"
    );
    assert_eq!(row("P.policy.narrationMaxWords").spelled, "30");
    assert_eq!(
        row("P.policy.narrationMaxWords").from,
        "narrate_pass::MAX_WORDS"
    );
    assert_eq!(number("P.policy.narrationWordsPerSecond"), 0.75);
    assert_eq!(
        row("P.policy.narrationWordsPerSecond").from,
        "narrate_pass::WORDS_PER_SECOND"
    );

    let short = pass::clip_heading(1, &seg(0.0, 2.0));
    assert!(short.contains("at most 8 words"), "{short}");
    let long = pass::clip_heading(1, &seg(0.0, 600.0));
    assert!(long.contains("at most 30 words"), "{long}");
}

#[test]
fn sec_07_narrate_4_parameters_used_s2_how_far_the_call_looks_and_what_language_it_speaks() {
    // P.machine.narrationContextSeconds: "±4 s", read by the brief.
    assert_eq!(number("P.machine.narrationContextSeconds"), 4.0);
    assert_eq!(
        row("P.machine.narrationContextSeconds").from,
        "narrate_pass::CONTEXT_SECONDS"
    );

    let clips = [seg(20.0, 30.0)];
    let rows = [
        row_at(24.0, 26.0, "inside the clip"),
        // Ending 3 s before the clip is inside ±4 s; ending 5 s before is outside it.
        row_at(15.0, 17.0, "three seconds ahead of it"),
        row_at(13.0, 15.0, "five seconds ahead of it"),
    ];
    let brief = pass::brief(&clips, &rows, &[], "own");
    assert!(brief.contains("inside the clip"), "{brief}");
    assert!(
        brief.contains("three seconds ahead of it"),
        "a row ending 3 s before a clip is within ±4 s: {brief}"
    );
    assert!(
        !brief.contains("five seconds ahead of it"),
        "a row ending 5 s before a clip is outside ±4 s: {brief}"
    );
    // Half-open: `row.end <= seg.s - 4` drops the row, so one ending exactly four seconds out is gone.
    let edge = [row_at(14.0, 16.0, "exactly at the edge")];
    assert!(
        !pass::brief(&clips, &edge, &[], "own").contains("exactly at the edge"),
        "the window excludes its own far edge"
    );
    let user = pass::user_message("context", &clips, &rows, &[], "own");
    assert!(user.contains("three seconds ahead of it"));
    assert!(!user.contains("five seconds ahead of it"));

    // P.policy.ttsLanguage: the project's language, falling back to "en" when it names none.
    assert_eq!(tts::language(""), tts::LANGUAGE_FALLBACK);
    assert_eq!(tts::LANGUAGE_FALLBACK, "en");
    assert_eq!(
        tts::language("  pl  "),
        "pl",
        "a real language is never overridden"
    );
    assert_eq!(row("P.policy.ttsLanguage").spelled, "project language");
    assert_eq!(
        row("P.policy.ttsLanguage").from,
        "narrate_tts::LANGUAGE_FALLBACK"
    );
}

#[test]
fn sec_07_narrate_4_parameters_used_s3_the_seconds_the_page_and_preview_wait_with() {
    // P.eng.narrationTailSeconds, P.eng.narrationMaxExtendSeconds, P.eng.narrationRunInSeconds.
    assert_eq!(number("P.eng.narrationTailSeconds"), 0.2);
    assert_eq!(
        row("P.eng.narrationTailSeconds").from,
        "narrate_screen::SPEECH_TAIL_SECONDS"
    );
    assert_eq!(number("P.eng.narrationMaxExtendSeconds"), 4.0);
    assert_eq!(
        row("P.eng.narrationMaxExtendSeconds").from,
        "narrate_preview::MAX_EXTEND_SECONDS"
    );
    assert_eq!(number("P.eng.narrationRunInSeconds"), 3.0);
    assert_eq!(
        row("P.eng.narrationRunInSeconds").from,
        "narrate_screen::AUDITION_LEAD_SECONDS"
    );

    // P.eng.speechCharsPerSecond sits under §07-narrate#1-screen's id: the default and its clamp band.
    assert_eq!(row("narrate.speechCharsPerSecond").spelled, "15 (8..28)");
    assert_eq!(
        row("narrate.speechCharsPerSecond").from,
        "narrate_screen::SPEECH_CHARS_PER_SECOND + CHAR_RATE_MIN + CHAR_RATE_MAX"
    );

    // The lead-in: three seconds before the line, never back past the clip's start.
    let entries = [line(10.0, "a line ten seconds into its clip")];
    assert_eq!(preview::lead_in(0, &entries), 17.0);
    let early = [line(1.0, "a line at the clip's head")];
    assert_eq!(
        preview::lead_in(0, &early),
        10.0,
        "the clip's start rather than a second before it"
    );

    // No take to measure yet: 30 chars at 15/s is 2 s plus the tail, and ＋ inside those seconds is refused.
    let clips = [seg(10.0, 20.0)];
    let spoken = [line(0.0, &"x".repeat(30))];
    let refused = screen::add_at_playhead(11.5, &clips, &spoken);
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.contains("a line is speaking here until")),
        "＋ 1.5 s into a 2.2 s line has to be refused: {refused:?}"
    );
    let accepted = screen::add_at_playhead(12.5, &clips, &spoken);
    assert_eq!(
        accepted,
        Ok(12.5),
        "past the estimate the clip is free again, at the pressed second"
    );
}

/// P.eng.refPadSeconds: the clearance `plan_reference` keeps another speaker outside of.
#[test]
fn sec_07_narrate_4_parameters_used_ref_pad_seconds_is_a_row_and_is_read() {
    assert_eq!(number("P.eng.refPadSeconds"), 2.0);
    assert_eq!(
        row("P.eng.refPadSeconds").from,
        "voice_ref::REF_PAD_SECONDS",
        "the row must name the constant the solo test reads"
    );
    // A neighbour 1.9 s away is inside the pad, one at exactly 2.0 s is not; the turns fill edge to edge.
    let words = |_, _| Some((0.0, 6.0));
    let crowded = voice_ref::plan_reference(
        &[],
        &[(0.0, 6.0, 1u32), (7.9, 9.0, 2)],
        &|_, _| 30,
        &words,
        1,
    );
    assert!(
        matches!(crowded, voice_ref::ReferencePlan::Unavailable(_)),
        "1.9 s of clearance is inside P.eng.refPadSeconds: {crowded:?}"
    );
    let clear = voice_ref::plan_reference(
        &[],
        &[(0.0, 6.0, 1u32), (8.0, 9.0, 2)],
        &|_, _| 30,
        &words,
        1,
    );
    assert_eq!(
        clear,
        voice_ref::ReferencePlan::Automatic(vec![voice_ref::Piece {
            start: 0.0,
            end: 6.0
        }]),
        "at the pad's own value the neighbour is outside the guard"
    );
}

#[test]
fn sec_07_narrate_4_parameters_used_s3_speech_rate_band_clamps_a_measurement() {
    assert_eq!(screen::measured_char_rate(60, 4.0), Some(15.0));
    assert_eq!(
        screen::measured_char_rate(200, 2.0),
        Some(screen::CHAR_RATE_MAX)
    );
    assert_eq!(screen::measured_char_rate(200, 2.0), Some(28.0));
    assert_eq!(screen::measured_char_rate(10, 4.0), Some(8.0));
    // Nothing to measure: no words, no seconds, or a header that made no sense.
    assert_eq!(screen::measured_char_rate(0, 4.0), None);
    assert_eq!(screen::measured_char_rate(60, 0.0), None);
    assert_eq!(screen::measured_char_rate(60, f64::NAN), None);
    assert_eq!(screen::measured_char_rate(60, -1.0), None);

    // The clamp bites through the estimate too.
    assert_eq!(
        screen::page_speech_seconds(280, 100.0),
        10.0,
        "280 chars at the 28 chars/s ceiling"
    );
    assert_eq!(
        screen::page_speech_seconds(80, 0.5),
        10.0,
        "80 chars at the 8 chars/s floor"
    );

    assert_eq!(row("narrate.speechCharsPerSecond").spelled, "15 (8..28)");
}

#[test]
fn sec_07_narrate_4_parameters_used_s4_the_take_floor_and_the_alpha_that_rides_with_a_take() {
    // P.eng.takeMinSeconds — asked before the take is made, and again by the clean-up that stores it.
    assert!(screen::can_make_take((0.0, 0.4)));
    assert!(!screen::can_make_take((0.0, 0.39)));
    let kept = narrate_data::clean_takes(&[Take { s: 0.0, e: 5.0 }, Take { s: 8.0, e: 8.3 }]);
    assert_eq!(
        kept,
        vec![Take { s: 0.0, e: 5.0 }],
        "the short one never reaches disk"
    );
    assert_eq!(number("P.eng.takeMinSeconds"), 0.4);
    assert_eq!(
        row("P.eng.takeMinSeconds").from,
        "narrate_screen::TAKE_MIN_SECONDS"
    );

    // P.eng.emotionAlpha rides with a named emotion; an exact vector is not diluted, so it sends 1.
    assert_eq!(tts::options("", 9)["emotion_alpha"], "0.85");
    assert_eq!(
        tts::options("wonderful", 9)["emotion_alpha"],
        tts::EMOTION_ALPHA
    );
    assert_eq!(
        tts::options("angry=1", 9)["emotion_alpha"],
        tts::VECTOR_ALPHA,
        "an exact weight is not diluted"
    );
    assert_eq!(row("P.eng.emotionAlpha").spelled, "0.85");
    assert_eq!(row("P.eng.emotionAlpha").from, "narrate_tts::EMOTION_ALPHA");
}

/// The timers and band geometry carry no `P.` prefix; the cache key format is frozen.
#[test]
fn sec_07_narrate_4_parameters_used_s5_the_engineering_sentence_tick_debounce_autosave_and_geometry(
) {
    assert_eq!(row("narrate.tickMs").spelled, "100");
    assert_eq!(row("narrate.tickMs").from, "narrate_screen::TICK_MS");
    assert_eq!(row("narrate.seekDebounceMs").spelled, "120");
    assert_eq!(
        row("narrate.seekDebounceMs").from,
        "narrate_screen::SEEK_DEBOUNCE_MS"
    );
    assert_eq!(row("narrate.autosaveMs").spelled, "400");
    assert_eq!(row("narrate.autosaveMs").from, "shell::NARRATION_AUTOSAVE");
    assert_eq!(shell::NARRATION_AUTOSAVE.as_millis().to_string(), "400");

    for (id, spelled, from) in [
        ("narrate.bandRulerPx", "12", "narrate_screen::BAND_RULER_PX"),
        ("narrate.bandLanePx", "56", "narrate_screen::BAND_LANE_PX"),
        ("narrate.bandMaxPps", "200", "narrate_screen::BAND_MAX_PPS"),
        ("narrate.clickSlopPx", "3", "narrate_screen::CLICK_SLOP_PX"),
        (
            "narrate.takeLabelPx",
            "34",
            "narrate_screen::TAKE_LABEL_MIN_PX",
        ),
    ] {
        assert_eq!(row(id).spelled, spelled, "{id}");
        assert_eq!(row(id).from, from, "{id}");
    }

    // Frozen: changing it re-speaks every project, so the whole string is pinned.
    let entry = Entry {
        s: 1.5,
        e: 34.7,
        text: "We start with …".to_string(),
        emotion: "calm".to_string(),
        ..Default::default()
    };
    let key = narration::tts_key(&entry, None, None);
    assert_eq!(key, "25e0.85|We start with …|calm");
    assert!(key.starts_with("25e0.85|"), "{key}");

    // One filename and one seed, both cut from the same digest (§01 §4).
    let file = narration::tts_file(&key);
    assert_eq!(file.len(), 16, "{file}");
    assert!(
        file.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "{file} is not lowercase hex"
    );
    let rolled = narration::tts_key(&Entry { roll: 2, ..entry }, None, None);
    // §01 §4's key: `[<roll>#]` sits in front of everything but the prefix.
    assert_eq!(rolled, "25e0.85|2#We start with …|calm");
    assert_ne!(narration::tts_file(&key), narration::tts_file(&rolled));
    assert_ne!(narration::tts_seed(&key), narration::tts_seed(&rolled));
}

/// The Cut page's loop and the narration preview's loop ask `glib` for the same interval.
#[test]
fn sec_07_narrate_4_parameters_used_s5_one_tick_rate_for_both_pages() {
    assert_eq!(
        screen::TICK_MS,
        naivepost::preview::TICK_MS,
        "one rate, two names"
    );
    assert_eq!(naivepost::preview::TICK_MS, 100);
    assert_eq!(row("narrate.tickMs").spelled, "100");
    assert_eq!(row("narrate.tickMs").from, "narrate_screen::TICK_MS");
    assert!(params::cut()
        .iter()
        .any(|param| param.id == "preview.playTickMs"));
}

/// Each home counted across the whole catalogue, including ids §10 files in another chapter's table.
#[test]
fn sec_07_narrate_4_parameters_used_s6_every_id_has_exactly_one_row() {
    let listed = all_sections();

    // F4.3's fitting arithmetic, read by `produce_render::fit`.
    for id in [
        "P.eng.narrationLeadSeconds",
        "P.eng.narrationGapSeconds",
        "P.eng.narrationMaxTempo",
    ] {
        assert_eq!(
            listed.iter().filter(|seen| *seen == id).count(),
            1,
            "{id} must have exactly one row -- §F4.3's fitting reads it once"
        );
    }

    // F4.6/F4.7's automatic voice reference: `voice_ref::plan_reference` reads all five.
    for id in [
        "P.eng.refMinTakeSeconds",
        "P.eng.refPadSeconds",
        "P.machine.refWantSeconds",
        "P.machine.refTakeMax",
        "P.eng.refMinWordsPerSecond",
    ] {
        assert_eq!(
            listed.iter().filter(|seen| *seen == id).count(),
            1,
            "{id} is read by the automatic reference pick and belongs in the catalogue exactly once"
        );
    }

    // One row carries speechCharsPerSecond's default and band, so no separate floor or ceiling id.
    assert_eq!(
        listed
            .iter()
            .filter(|id| *id == "narrate.speechCharsPerSecond")
            .count(),
        1
    );
    for bound in [
        "speechRateFloor",
        "speechRateCeiling",
        "speechCharsPerSecondFloor",
    ] {
        assert!(
            !listed.iter().any(|id| id.contains(bound)),
            "{bound} would be a second row for a bound §10 spells inside the one row"
        );
    }

    // The ids §10 keeps outside §5's engineering table have one home each, in this section.
    for id in [
        "P.machine.narrationContextSeconds",
        "P.policy.narrationMinWords",
        "P.policy.narrationMaxWords",
        "P.policy.narrationWordsPerSecond",
        "P.policy.ttsLanguage",
        "P.eng.emotionAlpha",
    ] {
        let homes = listed.iter().filter(|seen| *seen == id).count();
        assert_eq!(
            homes, 1,
            "{id} would have {homes} homes; one bound lives in one row"
        );
    }
}

/// Every id is this page's own (`P.eng.`/`narrate.`) or one §10 puts in another chapter's table.
#[test]
fn sec_07_narrate_4_parameters_used_s7_every_row_names_where_its_value_lives() {
    let rows = narrate_rows();
    assert!(rows.len() >= 27, "{:?} rows", rows.len());

    for param in &rows {
        assert!(
            param.from.contains("::"),
            "{} names {} rather than a module::CONSTANT",
            param.id,
            param.from
        );
        assert!(!param.spelled.is_empty(), "{} spells nothing", param.id);
    }

    let ids: Vec<&str> = rows.iter().map(|param| param.id).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(ids.len(), sorted.len(), "one row repeated itself: {ids:?}");

    let foreign: Vec<&str> = ids
        .iter()
        .filter(|id| !id.starts_with("P.eng.") && !id.starts_with("narrate."))
        .copied()
        .collect();
    assert_eq!(
        foreign,
        [
            "P.machine.narrationContextSeconds",
            "P.policy.narrationMinWords",
            "P.policy.narrationMaxWords",
            "P.policy.narrationWordsPerSecond",
            "P.policy.ttsLanguage",
            // F4.1 S4's toggle: named in §07's flow diagram, not its §4 list.
            "P.policy.narrationRewrite",
            // The automatic reference's aim values, filed in §10's §1 machine table.
            "P.machine.refWantSeconds",
            "P.machine.refTakeMax"
        ],
        "{foreign:?} — anything else this section carries belongs in another chapter's table"
    );
}
