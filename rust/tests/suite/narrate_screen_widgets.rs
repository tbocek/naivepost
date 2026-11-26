//! §07-narrate#1-screen: the Narrate page's rules in [`naivepost::narrate_screen`], checked without a window.

use crate::common;
use common::seg as clip;
use naivepost::narrate_edit;
use naivepost::narrate_screen::{self as page, Fit, RowStatus};
use naivepost::narration::{self, Entry};
use naivepost::tools;

/// A line on the clip `s..e`, starting `at` seconds into it.
fn line(s: f64, e: f64, at: f64, words: &str) -> Entry {
    Entry {
        s,
        e,
        at,
        text: words.to_string(),
        ..Default::default()
    }
}

#[test]
fn sec_07_narrate_1_screen_s2_the_clock_reads_two_places_and_the_outputs_name_three_things() {
    // Session second, then cut position over its length, both in `tools::mm_ss`'s face.
    let line = page::clock_line(65.0, 30.0, 300.0);
    assert_eq!(
        line,
        format!(
            "{} \u{b7} {}/{}",
            tools::mm_ss(65.0),
            tools::mm_ss(30.0),
            tools::mm_ss(300.0)
        )
    );
    assert_eq!(line, "01:05 \u{b7} 00:30/05:00");

    let middle = page::clock_line(200.0, 40.0, 300.0);
    assert!(middle.starts_with("03:20 \u{b7} "), "{middle}");

    assert_eq!(
        page::outputs_readout(),
        "narrate/ \u{2014} narration.json, the voice reference and the synthesis cache"
    );
}

/// The `@N` tag is write-only: the time field owns the number (P.policy.narrationEmotionTag).
#[test]
fn sec_07_narrate_1_screen_s4_the_box_reads_a_tag_and_never_writes_the_second_back() {
    let parsed = narrate_edit::parsed_text("[happy @65] Weee", "");
    assert_eq!(parsed.emotion, "happy");
    assert_eq!(parsed.moves_to, Some(65.0));
    assert_eq!(parsed.words, "Weee");

    for spelling in ["top", "center", "bottom"] {
        let caption = narrate_edit::parsed_text(&format!("[{spelling}] words"), "");
        assert_eq!(caption.pos, spelling);
        assert_eq!(
            caption.emotion, "",
            "{spelling}: the placement is not an emotion"
        );
        assert_eq!(caption.words, "words");
    }

    // A weighted mix stays one tag: the weights belong to the names, not to a second.
    let weighted = narrate_edit::parsed_text("[happy=0.8, surprised=0.4] words", "");
    assert_eq!(
        (weighted.emotion.as_str(), weighted.moves_to),
        ("happy=0.8, surprised=0.4", None)
    );

    let bare = narrate_edit::parsed_text("just words", "");
    assert_eq!(
        (
            bare.emotion.as_str(),
            bare.pos.as_str(),
            bare.moves_to,
            bare.words.as_str()
        ),
        ("", "", None, "just words")
    );

    let moved = Entry {
        s: 0.0,
        e: 90.0,
        at: 65.0,
        text: "Weee".into(),
        emotion: "excited".into(),
        ..Default::default()
    };
    assert_eq!(page::write_box(&moved), "[excited] Weee");
    assert!(
        !page::write_box(&moved).contains('@'),
        "the time field owns the number"
    );

    // A caption writes its placement, and a silent clip's box stays empty rather than showing a bare tag.
    let caption = Entry {
        text: "words".into(),
        pos: "top".into(),
        ..Default::default()
    };
    assert_eq!(page::write_box(&caption), "[top] words");
    assert_eq!(page::write_box(&Entry::default()), "");
}

#[test]
fn sec_07_narrate_1_screen_s5_the_tag_second_moves_the_line_but_not_into_the_last_second() {
    assert_eq!(page::tag_moves_line(60.0, 90.0, 65.0, 61.0), (5.0, false));

    // The last second never holds a line start (§5), so a tag naming it is refused and the line stays.
    assert_eq!(page::tag_moves_line(60.0, 90.0, 89.7, 61.0), (61.0, true));

    assert_eq!(page::tag_moves_line(60.0, 90.0, 120.0, 61.0), (61.0, true));
    assert_eq!(page::tag_moves_line(60.0, 90.0, 12.0, 61.0), (61.0, true));

    assert_eq!(page::tag_moves_line(60.0, 90.0, 60.0, 61.0), (0.0, false));
}

#[test]
fn sec_07_narrate_1_screen_s6_the_row_says_where_the_line_ends_and_whether_that_is_a_guess() {
    // Estimated until the take exists, asked of `narration::tts_file` as the speaker asks it.
    let spoken = line(60.0, 90.0, 4.0, "words");
    let key = narration::tts_key(&spoken, None, None);
    assert!(
        !narration::tts_file(&key).is_empty(),
        "the take's name always exists; the file need not"
    );

    // The end is the line's start plus its speaking length (estimate, then the take's), as a session second.
    assert_eq!(
        page::status(&spoken, false, 2.5),
        RowStatus::Estimated(66.5)
    );
    assert_eq!(
        page::status_line(page::status(&spoken, false, 2.5)),
        "\u{2013} 01:06.5 (~)"
    );
    assert_eq!(
        page::status_line(page::status(&spoken, true, 3.2)),
        "\u{2013} 01:07.2"
    );

    // A deliberate silence and a caption answer before the take question: neither will ever have one.
    let silent = line(60.0, 90.0, 0.0, "");
    assert_eq!(page::status(&silent, false, 0.0), RowStatus::Silent);
    assert_eq!(
        page::status_line(RowStatus::Silent),
        "(no line \u{2014} this clip plays on its own audio)"
    );
    let caption = Entry {
        pos: "top".into(),
        ..line(60.0, 90.0, 0.0, "words")
    };
    assert_eq!(page::status(&caption, false, 1.0), RowStatus::Caption);
    assert_eq!(
        page::status_line(RowStatus::Caption),
        "(caption \u{2014} the viewer reads it; never spoken)"
    );
}

#[test]
fn sec_07_narrate_1_screen_s7_both_warnings_are_said_and_both_mark_the_row_red() {
    let before_end = page::fit_warning(Fit::Tight {
        speech: 6.0,
        before: 4.0,
        next_line: false,
    })
    .unwrap();
    assert_eq!(
        before_end,
        "\u{26a0} ~6 s of speech, 4 s before the clip ends"
    );
    let before_next = page::fit_warning(Fit::Tight {
        speech: 6.0,
        before: 4.0,
        next_line: true,
    })
    .unwrap();
    assert_eq!(
        before_next,
        "\u{26a0} ~6 s of speech, 4 s before the next line"
    );

    let moved = page::fit_warning(Fit::Overruns {
        past: 3.0,
        sped_up: false,
    })
    .unwrap();
    assert_eq!(
        moved,
        "\u{26a0} this clip's lines run 3 s past it \u{2014} the render will have them moved earlier"
    );
    let sped = page::fit_warning(Fit::Overruns {
        past: 3.0,
        sped_up: true,
    })
    .unwrap();
    assert!(sped.ends_with("moved earlier and sped up"), "{sped}");

    assert_eq!(page::fit_warning(Fit::Fits), None);
    assert!(!page::row_is_red(Fit::Fits));
    assert!(page::row_is_red(Fit::Tight {
        speech: 6.0,
        before: 4.0,
        next_line: false
    }));
    assert!(page::row_is_red(Fit::Overruns {
        past: 3.0,
        sped_up: false
    }));
}

#[test]
fn sec_07_narrate_1_screen_s9_a_line_is_added_where_the_cut_can_carry_it() {
    let clips = [clip(0.0, 30.0), clip(40.0, 60.0)];

    let between = page::add_at_playhead(35.0, &clips, &[]).unwrap_err();
    assert_eq!(
        between,
        "the playhead is between clips \u{2014} the cut has nothing to narrate here"
    );

    // Within a second of an existing line: not a new line, the same one, and the page jumps to it.
    let near = page::add_at_playhead(12.0, &clips, &[line(0.0, 30.0, 11.5, "words")]).unwrap_err();
    assert!(
        near.starts_with("a line already starts here \u{2014}"),
        "{near}"
    );
    assert_eq!(page::ADD_NEAR_SECONDS, 1.0); // F4.7's "within 1 s of a line"

    // Inside a speaking line it names the second to add after; with no take that end is §C.2's estimate (15 chars/s
    // plus the tail), so 100 characters run from 15 s to 21.87 s.
    let long = "w".repeat(100);
    let busy = page::add_at_playhead(20.0, &clips, &[line(0.0, 30.0, 15.0, &long)]).unwrap_err();
    assert_eq!(
        busy,
        "a line is speaking here until 00:21.8 \u{2014} add after it"
    );
    assert_eq!(page::SPEECH_CHARS_PER_SECOND, 15.0); // §C.2's default rate
    assert_eq!(page::SPEECH_TAIL_SECONDS, 0.2); // P.eng.narrationTailSeconds

    // Five characters are spoken by 15.5 s, so ＋ takes the seconds after: an estimate must expire.
    assert_eq!(
        page::add_at_playhead(20.0, &clips, &[line(0.0, 30.0, 15.0, "words")]),
        Ok(20.0)
    );

    // Before a line has started speaking is free ground too: its window begins at its own second.
    assert_eq!(
        page::add_at_playhead(12.0, &clips, &[line(0.0, 30.0, 15.0, &long)]),
        Ok(12.0)
    );

    assert_eq!(
        page::add_at_playhead(12.0, &clips, &[line(40.0, 60.0, 2.0, "words")]),
        Ok(12.0)
    );

    // §F4.7's free add is "a line here": the pressed second, not the clip's head.
    assert_eq!(
        page::add_at_playhead(25.0, &clips, &[line(0.0, 30.0, 2.0, "words")]),
        Ok(25.0)
    );
    assert_eq!(
        page::add_at_playhead(45.0, &clips, &[line(0.0, 30.0, 2.0, "words")]),
        Ok(45.0)
    );

    // ...bounded by the clip's last second, which never holds a line start (§F4.7), so it lands a second earlier.
    assert_eq!(page::add_at_playhead(59.8, &clips, &[]), Ok(59.0));

    // The next line's start bounds the estimate, and is named as the second to add after.
    let capped = page::add_at_playhead(
        16.4,
        &clips,
        &[line(0.0, 30.0, 15.0, &long), line(0.0, 30.0, 20.0, "more")],
    )
    .unwrap_err();
    assert_eq!(
        capped,
        "a line is speaking here until 00:20.0 \u{2014} add after it"
    );

    // The row's ＋ (`narrate_edit::add_below`): half a second after a line with words, refused when the clip ends.
    use naivepost::narrate_edit as edit;
    assert_eq!(
        edit::add_below(8.0, 20.0, edit::BELOW_WORDED_SECONDS),
        Ok(8.5)
    );
    assert_eq!(edit::BELOW_WORDED_SECONDS, 0.5);
    assert_eq!(
        edit::add_below(8.6, 10.0, edit::BELOW_WORDED_SECONDS),
        Err("no room after this line \u{2014} the clip ends first".to_string())
    );
}

#[test]
fn sec_07_narrate_1_screen_s10_re_roll_and_removal_say_what_happened_to_the_clip() {
    assert_eq!(
        page::re_roll_refusal(3, false),
        Some("clip 3 has no line to re-roll".to_string())
    );
    assert_eq!(page::re_roll_refusal(3, true), None);

    // Bare "line removed" while the clip still speaks; the longer sentence only for its last line.
    assert_eq!(page::remove_line(true, 65.0), "line removed");
    assert_eq!(
        page::remove_line(false, 65.0),
        "line removed \u{2014} the clip at 1:05 plays its own audio"
    );

    // The field's face is the preview clock's, so a row and the transport cannot disagree about a tenth.
    assert_eq!(page::time_field(65.0), "01:05.0");

    let refused = page::time_refused(35.0, 0.0, 30.0, 12.0);
    assert_eq!(
        refused,
        "00:35 is outside the cut \u{2014} this line stays in its clip (00:00\u{2013}00:30), at 00:12.0"
    );
}

/// Every `params::narrate()` row spells its owner constant's value and names it, so §10 and the page can't drift.
#[test]
fn sec_07_narrate_1_screen_s14_the_numbers_the_page_draws_with_are_catalogued() {
    let row = |id: &str| {
        crate::common::params_narrate::rows()
            .into_iter()
            .find(|param| param.id == id)
            .unwrap_or_else(|| panic!("no catalogue row for {id}"))
    };

    assert_eq!(row("P.eng.takeMinSeconds").spelled, "0.4");
    assert_eq!(
        row("P.eng.takeMinSeconds").from,
        "narrate_screen::TAKE_MIN_SECONDS"
    );

    // One row for the whole range: both ends and the step.
    let pitch = row("P.eng.pitchRangeSemitones");
    assert_eq!(pitch.spelled, "-6..+6, step 0.5");
    assert_eq!(
        pitch.from,
        "narrate_screen::PITCH_MIN_SEMITONES + PITCH_MAX_SEMITONES + PITCH_STEP"
    );

    assert_eq!(row("P.eng.narrationTailSeconds").spelled, "0.2");
    assert_eq!(
        row("P.eng.narrationTailSeconds").from,
        "narrate_screen::SPEECH_TAIL_SECONDS"
    );

    // Rows §10 lists by area carry no `P.` prefix and name the constant they read.
    for (id, from) in [
        ("narrate.bandRulerPx", "narrate_screen::BAND_RULER_PX"),
        ("narrate.bandLanePx", "narrate_screen::BAND_LANE_PX"),
        ("narrate.bandMaxPps", "narrate_screen::BAND_MAX_PPS"),
        ("narrate.clickSlopPx", "narrate_screen::CLICK_SLOP_PX"),
        ("narrate.takeLabelPx", "narrate_screen::TAKE_LABEL_MIN_PX"),
        ("narrate.tickMs", "narrate_screen::TICK_MS"),
        ("narrate.seekDebounceMs", "narrate_screen::SEEK_DEBOUNCE_MS"),
        (
            "narrate.speechCharsPerSecond",
            "narrate_screen::SPEECH_CHARS_PER_SECOND + CHAR_RATE_MIN + CHAR_RATE_MAX",
        ),
        ("narrate.addNearSeconds", "narrate_screen::ADD_NEAR_SECONDS"),
    ] {
        assert_eq!(row(id).from, from, "{id}");
    }

    let spelled = |id: &str| row(id).spelled;
    assert_eq!(spelled("narrate.bandRulerPx"), "12");
    assert_eq!(spelled("narrate.bandLanePx"), "56");
    assert_eq!(spelled("narrate.bandMaxPps"), "200");
    assert_eq!(spelled("narrate.clickSlopPx"), "3");
    assert_eq!(spelled("narrate.takeLabelPx"), "34");
    assert_eq!(spelled("narrate.tickMs"), "100");
    assert_eq!(spelled("narrate.seekDebounceMs"), "120");
    // The autosave is the shell's timer, so its row spells the duration rather than a copy of it.
    assert_eq!(spelled("narrate.autosaveMs"), "400");
    assert_eq!(row("narrate.autosaveMs").from, "shell::NARRATION_AUTOSAVE");

    // The ＋'s half-second gap is F4.7's and has no §10 id, so it stays absent rather than invented.
    let ids: Vec<&str> = crate::common::params_narrate::rows()
        .iter()
        .map(|param| param.id)
        .collect();
    assert!(!ids.contains(&"narrate.addGapSeconds"), "{ids:?}");
    for fitted in [
        "P.eng.narrationLeadSeconds",
        "P.eng.narrationGapSeconds",
        "P.eng.narrationMaxTempo",
    ] {
        assert!(
            ids.contains(&fitted),
            "{fitted} is read by the render's ladder: {ids:?}"
        );
    }
    // The page's own rows are `P.eng.` or `narrate.`; the others are the narration flow's (§10's §1 and §2 tables).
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
            // F4.1 S4's toggle, named in §07's flow diagram rather than its §4 list.
            "P.policy.narrationRewrite",
            // The automatic reference's two aim values, which §10 files in §1's machine table.
            "P.machine.refWantSeconds",
            "P.machine.refTakeMax"
        ],
        "{foreign:?}"
    );
}

#[test]
fn sec_07_narrate_1_screen_s15_the_empty_lines_column_says_so_and_names_the_button_that_fills_it() {
    let note = page::no_lines_note();
    assert!(
        note.starts_with("no narration lines yet"),
        "the empty state must open by saying there are no lines, got {note:?}"
    );
    assert!(
        note.contains('\u{ff0b}'),
        "the note must name the \u{ff0b} that puts a line at the playhead, got {note:?}"
    );
    assert!(
        note.contains("playhead"),
        "the note must say where the new line lands, got {note:?}"
    );
}
