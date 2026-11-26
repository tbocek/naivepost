//! F5.4 Subtitles: S1 cues per clip, S2 the produced clock, S3 translation (and 02-services §3.10's round trip).
//! Each P.policy.subtitle* and P.machine.translateBatch id is asserted against its §10 row.

use std::collections::BTreeMap;

use crate::common;
use common::entry_span_default as entry;
use common::produce_row as row;
use naivepost::narration::Entry;
use naivepost::produce_subtitles as sub;

fn word(text: &str, s: f64, e: f64) -> sub::Word {
    sub::Word {
        text: text.to_string(),
        s,
        e,
    }
}

fn cue(s: f64, e: f64, text: &str) -> sub::Cue {
    sub::Cue {
        s,
        e,
        text: text.to_string(),
        pos: String::new(),
    }
}

fn entry_at(s: f64, e: f64, text: &str, pos: &str) -> Entry {
    let mut line = entry(s, e, text);
    line.pos = pos.to_string();
    line
}

/// A short word at a natural rhythm: no break, well under two rows.
fn steady(count: usize) -> Vec<sub::Word> {
    (0..count)
        .map(|i| word(&format!("w{i}"), i as f64 * 0.3, i as f64 * 0.3 + 0.2))
        .collect()
}

#[test]
fn f5_4_s1_narration_lines_beat_their_own_speech() {
    // A line over the clip is the caption; the footage's own words are not shown beside it.
    let lines = vec![entry_at(1.0, 3.0, "what you wrote", "top")];
    let words = steady(4);
    let cues = sub::cues(sub::Source::Footage, &lines, &words, 1.0);
    assert_eq!(cues.len(), 1);
    assert_eq!(
        (cues[0].s, cues[0].e, cues[0].text.as_str()),
        (1.0, 3.0, "what you wrote")
    );
    assert_eq!(
        cues[0].pos, "top",
        "the placement the line asked for travels with it"
    );

    let spoken = sub::cues(sub::Source::Footage, &[], &words, 1.0);
    assert!(!spoken.is_empty());
    assert_eq!(spoken[0].text, "w0 w1 w2 w3");

    // A blank line is not a caption: the clip falls back to its own speech.
    let blank = vec![entry(0.0, 5.0, "   ")];
    assert_eq!(sub::cues(sub::Source::Footage, &blank, &words, 1.0), spoken);

    // A line wins over an insert's speech too: S1 asks about lines before what the clip is.
    let over_insert = sub::cues(sub::Source::Insert, &lines, &words, 1.0);
    assert_eq!(over_insert.len(), 1);
    assert_eq!(over_insert[0].text, "what you wrote");
}

#[test]
fn f5_4_s1_inserts_and_silent_video_give_no_cues() {
    let words = steady(6);
    for source in [sub::Source::Insert, sub::Source::NoVideo] {
        assert!(
            sub::cues(source, &[], &words, 1.0).is_empty(),
            "{source:?} contributes no cues however many words it carries"
        );
    }
    assert!(!sub::cues(sub::Source::Footage, &[], &words, 1.0).is_empty());
}

#[test]
fn f5_4_s1_a_break_of_six_tenths_ends_a_cue() {
    assert_eq!(row("P.policy.subtitleBreakSeconds"), "0.6");
    assert_eq!(sub::SUBBREAK_SECONDS, 0.6);

    let under = vec![word("one", 0.0, 1.0), word("two", 1.59, 2.0)];
    let cues = sub::word_cues(&under, 1.0);
    assert_eq!(cues.len(), 1, "{cues:?}");
    assert_eq!(cues[0].text, "one two");

    let exact = vec![word("one", 0.0, 1.0), word("two", 1.6, 2.0)];
    let cues = sub::word_cues(&exact, 1.0);
    assert_eq!(cues.len(), 2, "{cues:?}");
    assert_eq!(
        (cues[0].text.as_str(), cues[1].text.as_str()),
        ("one", "two")
    );

    // The break is measured from the previous word's end, not its start.
    let slow = vec![word("long", 0.0, 1.5), word("word", 2.0, 2.2)];
    assert_eq!(sub::word_cues(&slow, 1.0).len(), 1);
}

#[test]
fn f5_4_s1_two_rows_of_42_characters_end_a_cue() {
    // P.policy.subtitleRowChars: a cue carries at most two rows' characters.
    assert_eq!(row("P.policy.subtitleRowChars"), "42");
    assert_eq!(sub::ROW_CHARS, 42);

    // 42 + 1 + 41 = 84 fits one cue.
    let first = "c".repeat(42);
    let second = "d".repeat(41);
    let cues = sub::word_cues(&[word(&first, 0.0, 0.2), word(&second, 0.3, 0.5)], 1.0);
    assert_eq!(cues.len(), 1, "84 characters still fit: {cues:?}");

    let over = "e".repeat(42);
    let cues = sub::word_cues(&[word(&first, 0.0, 0.2), word(&over, 0.3, 0.5)], 1.0);
    assert_eq!(cues.len(), 2, "{cues:?}");
    assert_eq!(cues[0].text.chars().count(), 42);

    for cue in sub::word_cues(&steady(200), 1.0) {
        assert!(
            cue.text.lines().count() <= 2 || !cue.text.contains('\n'),
            "{}",
            cue.text
        );
        assert!(
            sub::wrap(&cue.text).lines().count() <= 2,
            "\n{}",
            sub::wrap(&cue.text)
        );
    }
}

#[test]
fn f5_4_s1_six_seconds_on_screen_end_a_cue() {
    // P.policy.subtitleMaxSeconds, counted on the produced clock (hence rate).
    assert_eq!(row("P.policy.subtitleMaxSeconds"), "6");
    assert_eq!(sub::MAX_SECONDS, 6.0);

    let words = steady(40);
    let cues = sub::word_cues(&words, 1.0);
    assert!(cues.len() > 1, "a run of 40 words cannot be one cue");
    for cue in &cues {
        assert!(
            cue.e - cue.s <= sub::MAX_SECONDS + 1e-9,
            "cue up for {} s",
            cue.e - cue.s
        );
    }

    // Eighty words at a steady rhythm run twenty seconds: the ceiling, not the breath, cuts them.
    let cues = sub::word_cues(&steady(80), 1.0);
    assert!(
        cues.len() > 2,
        "{:?}",
        cues.iter().map(|c| c.e - c.s).collect::<Vec<f64>>()
    );
    for cue in &cues {
        assert!(
            cue.e - cue.s <= sub::MAX_SECONDS + 1e-9,
            "up for {} s",
            cue.e - cue.s
        );
    }

    // At 2× the same words are ten seconds of video, so more words fit per cue.
    let sped = sub::word_cues(&steady(80), 2.0);
    assert!(sped[0].text.split_whitespace().count() > cues[0].text.split_whitespace().count());
    for cue in &sped {
        assert!(
            cue.e - cue.s <= 2.0 * sub::MAX_SECONDS + 1e-9,
            "clip seconds at 2x: {}",
            cue.e - cue.s
        );
    }

    // Rate 0 is not a clock: a stopped clip runs on at 1×.
    let stopped = vec![word("one", 0.0, 1.0), word("two", 11.9, 12.0)];
    assert_eq!(
        sub::word_cues(&stopped, 0.0).len(),
        sub::word_cues(&stopped, 1.0).len()
    );
}

#[test]
fn f5_4_s1_an_empty_cue_extends_the_previous() {
    // An empty cue (a folded word, a deleted line) lengthens the cue before it instead of flashing blank.
    let mut cues = vec![
        cue(0.0, 1.0, "the words"),
        cue(0.0, 3.0, ""),
        cue(0.0, 4.0, "   "),
    ];
    sub::extend_previous(&mut cues);
    assert_eq!(cues.len(), 1, "{cues:?}");
    assert_eq!((cues[0].s, cues[0].e), (0.0, 4.0));

    // An endless silence must not buy an endless caption.
    let mut long = vec![cue(0.0, 1.0, "a word"), cue(0.0, 99.0, "")];
    sub::extend_previous(&mut long);
    assert_eq!(long[0].e - long[0].s, sub::MAX_SECONDS);

    let mut leading = vec![cue(0.0, 2.0, ""), cue(2.0, 3.0, "first words")];
    sub::extend_previous(&mut leading);
    assert_eq!(leading.len(), 1);
    assert_eq!(leading[0].text, "first words");

    let mut none: Vec<sub::Cue> = Vec::new();
    sub::extend_previous(&mut none);
    assert!(none.is_empty());

    let cues = sub::word_cues(&[word("said", 0.0, 0.4), word("", 0.5, 3.0)], 1.0);
    assert_eq!(cues.len(), 1, "{cues:?}");
    assert_eq!(cues[0].text, "said");
    assert!(
        cues[0].e > 0.4,
        "the folded word's seconds are held: {:?}",
        cues[0]
    );
}

#[test]
fn f5_4_s2_the_produced_clock_moves_every_cue() {
    let cues = [cue(0.0, 1.0, "first"), cue(2.0, 3.0, "second")];

    // The second clip's cues start where the first's produced length ended (`produced_clocks`' offset).
    let on_clock = cues
        .iter()
        .map(|cue| sub::cue_on_clock(cue, 20.0, 1.0))
        .collect::<Vec<_>>();
    assert_eq!((on_clock[0].s, on_clock[1].s), (20.0, 22.0));

    // At 2× recording second 2 is a second into the clip.
    let sped = cues
        .iter()
        .map(|cue| sub::cue_on_clock(cue, 10.0, 2.0))
        .collect::<Vec<_>>();
    assert_eq!((sped[0].s, sped[0].e), (10.0, 10.5));
    assert_eq!((sped[1].s, sped[1].e), (11.0, 11.5));

    let last = cues
        .iter()
        .map(|cue| sub::cue_on_clock(cue, 61.5, 1.0))
        .collect::<Vec<_>>();
    assert_eq!(last[1].s, 63.5);
    assert_eq!(last[1].text, "second");
    let placed = sub::Cue {
        s: 0.0,
        e: 1.0,
        text: "top line".into(),
        pos: "top".into(),
    };
    assert_eq!(sub::cue_on_clock(&placed, 5.0, 1.0).pos, "top");
}

#[test]
fn f5_4_s2_no_two_cues_are_on_screen_at_once() {
    let tidy = sub::tidy(&[cue(0.0, 10.0, "first"), cue(9.0, 20.0, "second")]);
    assert_eq!((tidy[0].s, tidy[0].e), (0.0, 9.0));
    assert_eq!((tidy[1].s, tidy[1].e), (9.0, 20.0));

    let broken = sub::tidy(&[cue(30.0, 20.0, "backwards"), cue(40.0, 45.0, "next")]);
    assert!(broken[0].e >= broken[0].s, "{:?}", broken[0]);

    let cues = [cue(0.0, 1.0, "a"), cue(5.0, 6.0, "b")];
    assert_eq!(sub::tidy(&cues), sub::tidy(&cues));
}

#[test]
fn f5_4_s2_a_gap_under_1_2_s_is_held() {
    // P.policy.subtitleHoldSeconds: a breath between two lines is not a blank screen.
    assert_eq!(row("P.policy.subtitleHoldSeconds"), "1.2");
    assert_eq!(sub::HOLD_SECONDS, 1.2);

    let held = sub::tidy(&[cue(0.0, 5.0, "first"), cue(6.0, 12.0, "second")]);
    assert_eq!(
        held[0].e, 6.0,
        "the caption already up is held across the gap"
    );

    let broken = sub::tidy(&[cue(0.0, 5.0, "first"), cue(9.0, 12.0, "second")]);
    assert_eq!(broken[0].e, 5.0);

    // Held only up to where the next caption begins.
    let tight = sub::tidy(&[cue(0.0, 5.0, "first"), cue(5.4, 12.0, "second")]);
    assert_eq!((tight[0].e, tight[1].s), (5.4, 5.4));
}

#[test]
fn f5_4_s2_a_cue_under_0_8_s_folds_into_the_next() {
    // P.policy.subtitleMinSeconds: under this a reader sees a flash rather than words.
    assert_eq!(row("P.policy.subtitleMinSeconds"), "0.8");
    assert_eq!(sub::MIN_SECONDS, 0.8);

    // Folded into what follows: its words join with a newline and its start is taken.
    let folded = sub::tidy(&[
        cue(2.0, 10.0, "first"),
        cue(10.4, 10.7, "brief"),
        cue(20.0, 30.0, "next"),
    ]);
    assert_eq!(folded.len(), 2, "{folded:?}");
    assert_eq!(
        (folded[1].s, folded[1].text.as_str()),
        (10.4, "brief\nnext")
    );

    // The last cue has nothing to fold into, so it is lengthened instead.
    let last = sub::tidy(&[cue(0.0, 10.0, "first"), cue(20.0, 20.3, "brief")]);
    assert_eq!(
        last.last().unwrap().text,
        "brief",
        "the last cue keeps its own words: {:?}",
        last.last()
    );
    let tail = last.last().unwrap();
    assert!(
        tail.e - tail.s >= sub::MIN_SECONDS - 1e-9,
        "lengthened to the floor: {tail:?}"
    );

    let only = sub::tidy(&[cue(0.0, 0.2, "hi")]);
    assert_eq!(only.len(), 1);
    assert!(
        (only[0].e - only[0].s - sub::MIN_SECONDS).abs() < 1e-9,
        "{:?}",
        only[0]
    );
}

#[test]
fn f5_4_s2_wrapped_at_42_and_never_more_than_2_rows() {
    assert_eq!(sub::wrap("one two three"), "one two three");
    assert_eq!(
        sub::wrap("the first row\nthe second"),
        "the first row\nthe second"
    );
    assert_eq!(sub::wrap("short\nrow\nrows"), "short\nrow\nrows");

    // Long text breaks at word boundaries, every row inside the width, at most two rows.
    let long = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma";
    assert!(long
        .split_whitespace()
        .all(|w| w.chars().count() <= sub::ROW_CHARS));
    let wrapped = sub::wrap(long);
    assert_eq!(wrapped.lines().count(), 2, "{wrapped}");
    let rows: Vec<&str> = wrapped.lines().collect();
    assert_eq!(rows.len(), 2);
    for line in &rows {
        assert!(!line.ends_with(' '), "no trailing space: {line:?}");
        assert!(!line.starts_with(' '), "{line:?}");
    }
    for word in long.split_whitespace() {
        assert!(
            wrapped.split_whitespace().any(|part| part == word),
            "{word} was broken"
        );
    }

    // A word longer than a row gets its own row rather than being cut in half.
    let giant = "z".repeat(60);
    let wrapped = sub::wrap(&format!("aa {giant} bb"));
    assert!(wrapped.lines().count() <= 2, "{wrapped}");
    assert!(
        wrapped.split_whitespace().any(|part| part == giant),
        "{wrapped}"
    );
}

#[test]
fn f5_4_s2_top_and_centre_carry_their_tag() {
    // The accepted spellings are narrate_pass's.
    assert_eq!(sub::placement("top"), Some(r"{\an8}"));
    for centre in ["center", "centre", "middle", "Centre", " TOP "] {
        let want = if centre.trim().eq_ignore_ascii_case("top") {
            r"{\an8}"
        } else {
            r"{\an5}"
        };
        assert_eq!(sub::placement(centre), Some(want), "{centre}");
    }
    for bottom in ["", "bottom", "somewhere else"] {
        assert_eq!(
            sub::placement(bottom),
            None,
            "{bottom} is where a caption sits anyway"
        );
    }

    let cues = [sub::Cue {
        s: 1.5,
        e: 3.25,
        text: "the words".into(),
        pos: "top".into(),
    }];
    let srt = sub::srt_text(&cues);
    assert!(srt.contains("00:00:01,500 --> 00:00:03,250"), "{srt}");
    assert!(
        srt.contains(r"{\an8}the words"),
        "the tag leads the text line: {srt}"
    );
    assert!(srt.starts_with("1\n"), "SubRip numbers its cues: {srt}");

    let vtt = sub::vtt_text(&cues);
    assert!(vtt.starts_with("WEBVTT\n\n"), "{vtt}");
    assert!(
        vtt.contains("00:00:01.500 --> 00:00:03.250"),
        "a vtt timecode uses a dot: {vtt}"
    );
    assert!(!vtt.contains(','), "{vtt}");

    let plain = sub::srt_text(&[cue(0.0, 1.0, "plain")]);
    assert!(!plain.contains(r"{\an"), "{plain}");
    assert_eq!(sub::vtt_text(&[]), "WEBVTT\n\n");
    assert_eq!(sub::srt_text(&[]), "");
}

fn original(from: usize, to: usize) -> Vec<(usize, String)> {
    (from..=to).map(|n| (n, format!("line {n}"))).collect()
}

#[test]
fn f5_4_s3_one_request_per_150_lines() {
    assert_eq!(row("P.machine.translateBatch"), "150");
    assert_eq!(sub::BATCH, 150);

    assert_eq!(sub::batches(150), vec![(0, 150)]);
    assert_eq!(sub::batches(151), vec![(0, 150), (150, 151)]);
    assert_eq!(sub::batches(300), vec![(0, 150), (150, 300)]);
    assert_eq!(sub::batches(301).len(), 3);
    assert_eq!(sub::batches(301)[2], (300, 301));

    assert!(sub::batches(0).is_empty());
    let ranges = sub::batches(400);
    assert_eq!(ranges[0].0, 0);
    assert_eq!(ranges.last().unwrap().1, 400);
    for pair in ranges.windows(2) {
        assert_eq!(pair[0].1, pair[1].0);
    }
}

#[test]
fn f5_4_s3_the_message_and_its_tools() {
    // §F5.4's sentence, verbatim: the numbers are the whole contract.
    assert_eq!(
        sub::message(3, "German"),
        "TRANSLATE THESE 3 LINES INTO German. Answer with 3 lines, numbered as they are here:"
    );

    let list = sub::numbered(&original(1, 3));
    assert_eq!(list, "1\tline 1\n2\tline 2\n3\tline 3");
    let whole = format!("{}\n{}", sub::message(3, "German"), list);
    assert!(whole.contains("here:\n1\tline 1"), "{whole}");

    // A two-row cue is still one numbered line: a newline would end the entry and fake a missing number.
    let wrapped = sub::numbered(&[(1, "the first row\nthe second".to_string())]);
    assert_eq!(wrapped.lines().count(), 1, "{wrapped}");
    assert!(wrapped.contains("the first row / the second"), "{wrapped}");

    // §3.10: one tool call per line rather than an answer to be parsed.
    let offered: Vec<&str> = naivepost::produce_translate_ask::translate_tools()
        .iter()
        .map(|tool| tool.name())
        .collect();
    assert_eq!(
        offered,
        ["finish", "translate_line"],
        "in the catalogue's order"
    );
}

#[test]
fn f5_4_s3_translate_line_accepts_a_numbered_answer_and_refuses_two_kinds() {
    let mut batch = sub::Batch::new((0, 3));
    assert!(batch.translate_line(2, "zeile 2").is_ok());
    assert_eq!(batch.answers()[&2], "zeile 2");

    let outside = batch.translate_line(4, "viertens").unwrap_err();
    assert_eq!(outside, "no such line number in this batch: 4");

    let empty = batch.translate_line(1, "   ").unwrap_err();
    assert_eq!(empty, "line 1 came back empty");

    // Refusals file nothing, so both lines ship their originals.
    assert_eq!(batch.missing(), vec![1, 3]);

    // Zero is no line number, and the range is half-open: this batch holds 151 and 152 only.
    let mut second = sub::Batch::new((150, 152));
    assert!(second.translate_line(0, "nought").is_err());
    assert!(second.translate_line(150, "einhundertfunfzig").is_err());
    assert_eq!(
        second.translate_line(151, "eins einundfunfzig").ok(),
        Some(())
    );
    assert_eq!(second.missing(), vec![152]);
}

#[test]
fn f5_4_s3_missing_numbers_are_asked_once_more_with_their_original_numbers() {
    // A second batch's lines are numbered 151.., and the re-ask must use that.
    let range = (150, 153);
    let track = original(151, 153);
    let mut batch = sub::Batch::new(range);
    batch.translate_line(152, "zeile 152").unwrap();

    assert_eq!(batch.missing(), vec![151, 153]);
    assert!(!batch.complete());

    let ask = batch.ask_again_text(&track);
    assert!(ask.starts_with("TRANSLATE THESE 2 LINES."), "{ask}");
    // The re-ask keeps the original numbers, not renumbered 1 and 2.
    assert!(ask.contains("151\tline 151"), "{ask}");
    assert!(ask.contains("153\tline 153"), "{ask}");
    assert!(
        !ask.contains("152"),
        "the line that answered is not asked for again: {ask}"
    );
    assert!(ask.contains("their numbers do not start at 1"), "{ask}");

    batch.translate_line(151, "eins").unwrap();
    batch.translate_line(153, "drei").unwrap();
    assert!(batch.missing().is_empty());
    assert!(batch.complete());
}

#[test]
fn f5_4_s3_a_line_still_missing_ships_the_original_with_a_warning() {
    let track = original(1, 4);
    let mut got = BTreeMap::new();
    got.insert(1, "eins".to_string());
    got.insert(3, "drei".to_string());
    // Line 2 never arrived; line 4 was refused and is absent too.
    let merge = sub::merge("German", &track, &got);

    assert_eq!(merge.lines[0], "eins");
    assert_eq!(merge.lines[2], "drei");
    assert_eq!(merge.lines[1], "line 2");
    assert_eq!(merge.lines[3], "line 4");
    assert_eq!(merge.still_missing, vec![2, 4]);

    let warning = merge
        .warning
        .expect("the log names the lines still in the other language");
    assert!(warning.starts_with("!!!"), "{warning}");
    assert!(warning.contains("German"), "{warning}");
    assert!(warning.contains("2") && warning.contains("4"), "{warning}");

    let mut all = got.clone();
    all.insert(2, "zwei".to_string());
    all.insert(4, "vier".to_string());
    let done = sub::merge("German", &track, &all);
    assert!(done.warning.is_none() && done.still_missing.is_empty());
    assert_eq!(done.lines, vec!["eins", "zwei", "drei", "vier"]);

    let wrapped = vec![(1, "the first row\nthe second".to_string())];
    let kept = sub::merge("German", &wrapped, &BTreeMap::new());
    assert_eq!(kept.lines[0], "the first row\nthe second");
}

#[test]
fn f5_4_s3_only_a_complete_answer_is_cached() {
    assert!(sub::cached(true));
    assert!(
        !sub::cached(false),
        "a partial answer cached is a partial answer forever"
    );

    // One line out of three is not worth keeping: the next run must be free to ask again.
    let mut batch = sub::Batch::new((0, 3));
    batch.translate_line(1, "eins").unwrap();
    assert!(!sub::cached(batch.complete()));
    batch.translate_line(2, "zwei").unwrap();
    batch.translate_line(3, "drei").unwrap();
    assert!(sub::cached(batch.complete()));
}

#[test]
fn f5_4_s3_the_sessions_own_language_is_track_0() {
    // The session's own language is never a translation; its track is written anyway, unnamed by a code.
    let ticked = ["de".to_string(), "en".to_string(), "sv".to_string()];
    assert_eq!(sub::track_languages("en", &ticked), vec!["de", "sv"]);

    let other = ["sv".to_string(), "de".to_string()];
    assert_eq!(sub::track_languages("en", &other), vec!["sv", "de"]);
    assert!(sub::track_languages("en", &["en".to_string()]).is_empty());
    assert!(sub::track_languages("en", &[]).is_empty());

    // A profile ticks languages by name: a German video with English and German ticked translates to English.
    let both = ["English".to_string(), "German".to_string()];
    assert_eq!(sub::track_languages("de", &both), vec!["en"]);
    assert_eq!(sub::track_languages("en", &both), vec!["de"]);
    assert_eq!(
        naivepost::ui::produce_page_layout::translate_label(&both, "German"),
        "English"
    );
    assert_eq!(
        naivepost::ui::produce_page_layout::translate_label(&both, "en"),
        "German"
    );
}

#[test]
fn f5_4_s3_the_placement_tag_never_travels_and_never_comes_back() {
    // §3.10's two must-fixes: the placement tag never goes to the model and is put back after.
    let top = sub::Cue {
        s: 0.0,
        e: 1.0,
        text: "the words".into(),
        pos: "top".into(),
    };
    let sent = sub::sent_text(&top);
    assert!(!sent.contains('{'), "{sent}");
    assert_eq!(sent, "the words");

    // A tag left in the text by an older file goes too.
    let tagged = sub::Cue {
        s: 0.0,
        e: 1.0,
        text: format!("{}the words", r"{\an8}"),
        pos: "top".into(),
    };
    assert_eq!(sub::sent_text(&tagged), "the words");

    let (text, carried) = sub::keep_placement(&top, "die worte");
    assert_eq!(text, format!("{}die worte", r"{\an8}"));
    assert!(!carried);

    // A tag handed back is stripped and reported, never trusted.
    let (text, carried) = sub::keep_placement(&top, &format!("{}die worte", r"{\an5}"));
    assert_eq!(
        text,
        format!("{}die worte", r"{\an8}"),
        "the original placement wins"
    );
    assert!(carried);

    let bottom = cue(0.0, 1.0, "the words");
    let (text, carried) = sub::keep_placement(&bottom, &format!("{}die worte", r"{\an8}"));
    assert_eq!(text, "die worte");
    assert!(carried);

    let list = sub::numbered(&[(1, sub::sent_text(&tagged)), (2, "next".to_string())]);
    assert!(!list.contains('{'), "{list}");
}

#[test]
fn f5_4_s3_the_models_own_line_breaks_survive() {
    // The model's own wrapping is kept: re-wrapping at 42 would move a break it chose.
    let translated = "der erste satz\nder zweite";
    assert_eq!(sub::keep_breaks(translated), translated);
    assert!(
        translated.contains('\n'),
        "the answer is two rows: {translated}"
    );

    let track = vec![(1, "the first row\nthe second".to_string())];
    let mut got = BTreeMap::new();
    got.insert(1, translated.to_string());
    assert_eq!(sub::merge("German", &track, &got).lines[0], translated);

    let mut batch = sub::Batch::new((0, 1));
    batch.translate_line(1, translated).unwrap();
    assert_eq!(batch.answers()[&1], translated);
    assert!(
        sub::wrap(translated) == translated,
        "a wrapped cue is never re-wrapped"
    );

    // The source text going the other way is wrapped once, by S2.
    assert_eq!(sub::wrap("one two three four").lines().count(), 1);
}

#[test]
fn f5_4_s2_the_cues_follow_the_clock_the_join_made() {
    use naivepost::produce_subtitles::{onto_measured, Cue};
    let cue = |s: f64, e: f64| Cue {
        s,
        e,
        text: "worte".to_string(),
        pos: String::new(),
    };
    let planned = [(0.0, 10.0), (10.0, 20.0), (30.0, 5.0)];
    let actual = [10.1, 20.05, 5.0];
    let moved = onto_measured(
        &[cue(1.0, 2.0), cue(12.0, 13.0), cue(31.0, 32.0)],
        &planned,
        &actual,
    );
    assert!(
        (moved[0].s - 1.0).abs() < 1e-9,
        "the first clip starts where planned"
    );
    assert!(
        (moved[1].s - 12.1).abs() < 1e-9,
        "the second after the first's real length"
    );
    assert!((moved[2].e - 32.15).abs() < 1e-9, "and the drift adds up");
    // A clip nobody could measure keeps the planned clock.
    assert_eq!(
        onto_measured(&[cue(12.0, 13.0)], &planned, &actual[..2])[0].s,
        12.0
    );
}
