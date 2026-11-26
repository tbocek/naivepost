// F4.2 The narration call (07-narrate F4.2, 02-services §3.8's Narration table), as plain `narrate_pass` rules.

use naivepost::cut::{Fx, Seg};
use naivepost::narrate_pass as pass;
use naivepost::narrate_screen;
use naivepost::roles;
use naivepost::textfmt::SessionLine;

use crate::common;
use common::{seg, session_row as row};

/// The transcript's own lane name: what `session.tsv` writes in the source column.
const MIC: &str = "2026-09-16 17-26-20";

fn effect(kind: &str, t: f64, dur: f64, text: &str) -> Fx {
    Fx {
        kind: kind.into(),
        t,
        dur,
        text: text.into(),
        ..Default::default()
    }
}

/// P.policy.narrationMinWords, P.policy.narrationMaxWords, P.policy.narrationWordsPerSecond.
#[test]
fn f4_2_s1_a_clip_is_offered_under_a_third_of_speaking_rate_between_the_floor_and_the_ceiling() {
    assert_eq!(pass::word_ceiling(5.0), 8);
    // The linear middle: 0.75 words per second watched, read as whole words.
    assert_eq!(pass::word_ceiling(12.0), 9);
    assert_eq!(pass::word_ceiling(40.0), 30);
    assert_eq!(pass::word_ceiling(60.0), 30);
    assert_eq!(pass::WORDS_PER_SECOND, 0.75);

    // On-screen seconds count: a clip at 2x affords half the words of its session length.
    let fast = Seg {
        s: 20.0,
        e: 38.0,
        rate: 2.0,
        ..Default::default()
    };
    assert_eq!(pass::on_screen(&fast), 9.0);
    assert_eq!(
        pass::word_ceiling(pass::on_screen(&fast)),
        8,
        "seven words round down to the floor"
    );

    let card = Seg {
        s: 40.0,
        e: 40.0,
        dur: 8.0,
        ..Default::default()
    };
    assert_eq!(pass::on_screen(&card), 8.0);
}

#[test]
fn f4_2_s2_a_heading_names_the_bounds_how_long_it_plays_and_the_word_budget() {
    // A clip at 2x prints both facts; the dash between the bounds is an en dash (U+2013).
    let fast = Seg {
        s: 20.0,
        e: 38.0,
        rate: 2.0,
        ..Default::default()
    };
    assert_eq!(
        pass::clip_heading(7, &fast),
        "CLIP 7: 20.0\u{2013}38.0 (18 s of footage at 2x, 9 s on screen, at most 8 words -- fewer is better, none is fine)"
    );

    assert_eq!(
        pass::clip_heading(1, &seg(0.0, 30.0)),
        "CLIP 1: 0.0\u{2013}30.0 (30 s, at most 22 words -- fewer is better, none is fine)"
    );

    let own = Seg {
        s: 0.0,
        e: 9.0,
        rate: 1.0,
        ..Default::default()
    };
    assert_eq!(pass::plays(&own), "9 s");
}

/// P.machine.narrationContextSeconds — the ±4 s window, and who each row is shown as.
#[test]
fn f4_2_s3_a_clip_reaches_four_seconds_each_way_for_lines_and_labels_what_it_shows() {
    let clips = [seg(100.0, 120.0)];
    // `source` is the recording's own name (basename or `project:`-relative), extension included.
    let rows = [
        // Ends 0.1 s inside the window (`end > s - 4`); the offset printed is its start, so negative.
        row(90.0, 96.1, "game.wav", "", "before the clip"),
        // Ends exactly on the edge and past it: excluded.
        row(90.0, 96.0, "game.wav", "", "on the edge"),
        row(88.0, 95.9, "game.wav", "", "outside"),
        // The narrator's own mic is named by role, an event is not a person, and nobody diarised is SPEAKER.
        row(106.0, 108.0, "project:mic.mkv", "", "my own voice"),
        row(110.0, 111.0, "game.wav", "EVENT", "an explosion"),
        row(118.0, 119.0, "game.wav", "", "unnamed speaker"),
    ];
    let brief = pass::brief(&clips, &rows, &[], "mic.mkv");

    assert!(
        brief.contains("  [-10s] SPEAKER: before the clip\n"),
        "{brief}"
    );
    assert!(!brief.contains("on the edge"), "{brief}");
    assert!(!brief.contains("outside"), "{brief}");
    assert!(
        brief.contains("  [+6s] NARRATOR: my own voice\n"),
        "{brief}"
    );
    assert!(brief.contains("  [+10s] EVENT: an explosion\n"), "{brief}");
    assert!(
        brief.contains("  [+18s] SPEAKER: unnamed speaker\n"),
        "{brief}"
    );
    assert!(
        !brief.contains(pass::NO_LINES),
        "a clip with rows over it says nothing about silence"
    );

    // The sentence appears only when nothing qualified: the row count decides.
    let quiet = pass::brief(&clips, &[], &[], MIC);
    assert!(quiet.contains(pass::NO_LINES), "{quiet}");
}

#[test]
fn f4_2_s4_an_insert_is_described_by_its_file_and_parameters_rather_than_by_the_session() {
    let card = Seg {
        s: 40.0,
        e: 40.0,
        dur: 6.0,
        ins: "project:tier.svg?S=Dust II".into(),
        ..Default::default()
    };
    let rows = [row(
        38.0,
        42.0,
        "game.wav",
        "",
        "said under what the card covers",
    )];
    let brief = pass::brief(&[card], &rows, &[], MIC);

    assert!(brief.contains("\"tier.svg?S=Dust II\""), "{brief}");
    assert!(
        brief.contains("not footage: a graphic or clip inserted here"),
        "{brief}"
    );
    assert!(brief.contains("Narrate what is ON it, or say nothing -- there is nothing from the session to describe, and inventing one would caption the wrong picture)"), "{brief}");
    // The lines around an insert describe what it covers, so none ride on its block.
    assert!(
        !brief.contains("said under what the card covers"),
        "{brief}"
    );
    assert!(!brief.contains(pass::NO_LINES), "{brief}");
}

/// F4.2 and §12 #29: labels and captions read as MARKED/CAPTION, every other kind under its own name.
#[test]
fn f4_2_s5_every_effect_kind_is_read_and_a_label_or_caption_keeps_its_word() {
    let clips = [seg(100.0, 120.0)];
    let fx = [
        effect("label", 102.0, 3.0, "boss fight"),
        effect("text", 104.0, 3.0, "a caption the viewer reads"),
        effect("zoom", 106.0, 3.0, "the reveal"),
        Fx {
            kind: "volume".into(),
            t: 108.0,
            dur: 3.0,
            gain: 0.2,
            text: "quieter".into(),
            ..Default::default()
        },
        Fx {
            kind: "speed".into(),
            t: 110.0,
            dur: 3.0,
            rate: 2.0,
            text: "faster".into(),
            ..Default::default()
        },
        effect("svg", 112.0, 3.0, "a lower-third burns in"),
        // A stop is a speed whose rate is 0, and the writer needs the difference.
        Fx {
            kind: "speed".into(),
            t: 114.0,
            dur: 3.0,
            rate: 0.0,
            text: String::new(),
            ..Default::default()
        },
        effect("label", 116.0, 3.0, "   "),
    ];
    let brief = pass::brief(&clips, &[], &fx, MIC);

    assert!(brief.contains("  [+2s] MARKED: boss fight\n"), "{brief}");
    assert!(
        brief.contains("  [+4s] CAPTION: a caption the viewer reads\n"),
        "{brief}"
    );
    assert!(brief.contains("  [+6s] ZOOM: the reveal\n"), "{brief}");
    assert!(
        brief.contains("  [+8s] VOLUME: the sound runs at 0.2x of its own level here"),
        "{brief}"
    );
    assert!(
        brief.contains("  [+10s] SPEED: the footage runs at 2x here"),
        "{brief}"
    );
    assert!(
        brief.contains("  [+12s] GRAPHIC: a lower-third burns in\n"),
        "{brief}"
    );
    assert!(
        brief.contains("  [+14s] STOP: the picture holds here\n"),
        "{brief}"
    );
    let elsewhere = [effect("label", 90.0, 3.0, "the previous scene")];
    assert!(!pass::brief(&clips, &[], &elsewhere, MIC).contains("previous scene"));
}

#[test]
fn f4_2_s6_speech_is_heard_only_when_a_scene_that_has_a_say_over_it_keeps_its_sound() {
    let spoken = [row(10.0, 12.0, "game.wav", "Ada", "said out loud")];
    let scene = seg(0.0, 20.0);

    assert!(
        pass::speech_heard(std::slice::from_ref(&scene), &spoken, ""),
        "a scene that keeps its sound plays it"
    );

    // A muted scene plays none of its camera's sound, so the line under it is not heard.
    let hushed = Seg {
        mute: true,
        ..scene.clone()
    };
    assert!(
        !pass::speech_heard(&[hushed], &spoken, ""),
        "a muted scene plays nothing"
    );

    let card = Seg {
        s: 0.0,
        e: 0.0,
        dur: 20.0,
        ins: "project:tier.svg".into(),
        ..Default::default()
    };
    assert!(
        !pass::speech_heard(&[card], &spoken, ""),
        "a card over the line plays nothing"
    );

    // The row names the mic as a path, the project by its basename: either is the same recording.
    let mine = [row(10.0, 12.0, "project:mic.mkv", "Nina", "my own voice")];
    assert!(
        !pass::speech_heard(std::slice::from_ref(&scene), &mine, "mic.mkv"),
        "the narrator's mic is not speech in the video"
    );
    assert!(
        pass::speech_heard(std::slice::from_ref(&scene), &mine, ""),
        "with no microphone named it is somebody else's"
    );

    let event = [row(10.0, 12.0, "game.wav", "EVENT", "an explosion")];
    assert!(!pass::speech_heard(&[scene], &event, ""));
}

#[test]
fn f4_2_s7_the_two_addenda_ride_on_the_prompt_each_on_its_own() {
    let both = pass::system("PROMPT", true, true);
    assert!(
        both.starts_with("PROMPT\n\n"),
        "the prompt is sent as it was given: {both}"
    );
    assert_eq!(
        both,
        format!(
            "PROMPT\n\n{}\n\n{}",
            pass::SPEECH_ADDENDUM,
            pass::CAPTIONS_ADDENDUM
        )
    );

    assert_eq!(
        pass::system("PROMPT", true, false),
        format!("PROMPT\n\n{}", pass::SPEECH_ADDENDUM)
    );
    assert_eq!(
        pass::system("PROMPT", false, true),
        format!("PROMPT\n\n{}", pass::CAPTIONS_ADDENDUM)
    );
    assert_eq!(pass::system("PROMPT", false, false), "PROMPT");

    // The sentences F4.2 quotes are in the bytes it says they are.
    assert!(pass::SPEECH_ADDENDUM.starts_with("THIS VIDEO PLAYS WHAT PEOPLE SAID OUT LOUD."));
    assert!(pass::SPEECH_ADDENDUM
        .contains("never say one back: set it up before it lands, or react after it"));
    assert!(pass::CAPTIONS_ADDENDUM.contains("- Write for the eye, not the ear."));
    assert!(
        pass::CAPTIONS_ADDENDUM.contains("\"emotion\" means nothing with no voice. Leave it \"\".")
    );
    assert!(pass::CAPTIONS_ADDENDUM.contains("a \"pos\": where the caption sits on the picture"));
}

#[test]
fn f4_2_s8_the_second_message_is_context_then_the_speech_rule_then_the_clips() {
    let clips = [seg(0.0, 9.0)];
    let rows = [row(1.0, 2.0, "game.wav", "Ada", "hello")];

    // No context: no block and no speech rule either; the message starts at the header.
    let bare = pass::user_message("   ", &clips, &rows, &[], "");
    assert!(bare.starts_with(pass::CLIPS_HEADER), "{bare}");
    assert!(!bare.contains("USER CONTEXT"), "{bare}");
    assert!(!bare.contains(pass::CTX_SPEECH), "{bare}");

    let full = pass::user_message("  keep the swearing  ", &clips, &rows, &[], "");
    assert!(
        full.starts_with("USER CONTEXT -- written by the person who made this recording"),
        "{full}"
    );
    assert!(full.contains("\nkeep the swearing\n\n"), "{full}");
    let order = [
        "USER CONTEXT",
        "keep the swearing",
        "The speech is content unless the user context above says otherwise",
        pass::CLIPS_HEADER,
        "CLIP 1: ",
        "hello",
    ];
    let mut at = 0usize;
    for needle in order {
        let found = full[at..]
            .find(needle)
            .unwrap_or_else(|| panic!("{needle:?} missing or out of order in {full}"));
        at += found + needle.len();
    }
}

/// §3.8's `write_line` refusals: one sentence per argument, each naming what was sent.
#[test]
fn f4_2_s9_write_line_refuses_a_clip_a_placement_and_an_emotion_in_that_order() {
    let clips = [seg(0.0, 10.0), seg(10.0, 38.0)];

    let outside = pass::write_line(&clips, 6, 1.0, "text", "", "");
    assert!(outside.contains("\"error\""), "{outside}");
    assert!(
        outside.contains("clip 6 is not one of the clips given (1 to 2)"),
        "{outside}"
    );

    let pos = pass::write_line(&clips, 1, 1.0, "text", "", "left");
    assert!(pos.contains("is not a placement"), "{pos}");
    // The word arrives whole; which escape layer quotes it is not pinned.
    assert!(pos.contains("left"), "{pos}");
    // One sentence per call: the refusal stops at the placement and names nothing about the emotion.
    let both = pass::write_line(&clips, 1, 1.0, "text", "banana", "left");
    assert!(both.contains("is not a placement"), "{both}");
    assert!(!both.contains("banana"), "{both}");
    assert!(!both.contains("emotion"), "{both}");
    assert!(!both.contains("melancholic"), "{both}");

    // Then the emotion; `bottom` is a known placement, so only the emotion may fail.
    let emo = pass::write_line(&clips, 1, 1.0, "text", "banana", "bottom");
    assert!(emo.contains("banana"), "{emo}");
    assert!(emo.contains("not in the vocabulary"), "{emo}");
    assert!(!emo.contains("placement"), "{emo}");

    // A good call answers the line as it will play: clamped offset, the clip's run, the ceiling (no F4.3 packing).
    let answer: serde_json::Value = serde_json::from_str(&pass::write_line(
        &clips,
        2,
        30.0,
        "one two three",
        "happy",
        "top",
    ))
    .unwrap();
    assert_eq!(answer["clip"], 2);
    // The clip runs 28 s on screen, so an offset in its last second is pulled back to where it can be spoken.
    assert_eq!(answer["at"], 27.0);
    assert_eq!(answer["seconds_on_screen"], 28.0);
    assert_eq!(answer["at_most_words"], 21);
    assert_eq!(answer["words"], 3);
    assert_eq!(answer["pos"], "top");
    for packed in ["lead", "gap", "tail", "tempo", "extend"] {
        assert!(
            !answer.to_string().contains(packed),
            "F4.3's arithmetic leaked: {answer}"
        );
    }

    // No placement at all is the default, not a refusal: `pos?` is optional in §3.8.
    let bare: serde_json::Value =
        serde_json::from_str(&pass::write_line(&clips, 1, 2.0, "one", "", "")).unwrap();
    assert_eq!(bare["pos"], "");
}

#[test]
fn f4_2_s10_an_offset_never_lands_in_the_last_second_and_a_placement_has_five_spellings() {
    assert_eq!(pass::at_offset(-2.0, 10.0), 0.0, "never negative");
    assert_eq!(pass::at_offset(9.4, 10.0), 9.0, "never in the final second");
    assert_eq!(
        pass::at_offset(0.4, 0.5),
        0.0,
        "a clip shorter than a second starts at its start"
    );
    assert_eq!(
        pass::at_offset(3.0, 10.0),
        3.0,
        "and an offset that fits is not moved"
    );

    assert_eq!(pass::normalise_pos("top"), Some("top"));
    assert_eq!(pass::normalise_pos("Center"), Some("center"));
    assert_eq!(pass::normalise_pos("CENTRE"), Some("center"));
    assert_eq!(pass::normalise_pos(" middle "), Some("center"));
    // Bottom IS the empty string: the record stores the default as nothing at all.
    assert_eq!(pass::normalise_pos("bottom"), Some(""));
    assert_eq!(pass::normalise_pos(""), None);
    assert_eq!(pass::normalise_pos("left"), None);
}

#[test]
fn f4_2_s11_an_emotion_is_a_base_or_one_of_its_kin_and_the_table_shows_both() {
    assert!(
        pass::emotion_known(""),
        "a line with no emotion is what a captions-only project writes"
    );
    for base in narrate_screen::EMOTIONS {
        assert!(pass::emotion_known(base), "{base} is one of the eight");
    }
    assert!(
        pass::emotion_known("furious"),
        "someone writing \"furious\" means angry"
    );
    assert!(
        pass::emotion_known("DEADPAN"),
        "and a spelling is not a refusal"
    );
    assert!(
        pass::emotion_known("happy=0.8"),
        "a weight rides on the name"
    );
    assert!(
        pass::emotion_known("surprised=0.4, calm=0.2"),
        "two named bases are one vector"
    );
    assert!(!pass::emotion_known("banana"));
    assert!(
        !pass::emotion_known("happy=banana"),
        "a weight that is not a number is not a weight"
    );
    assert!(
        !pass::emotion_known("happy, banana"),
        "one unknown word refuses the tag"
    );

    let bases: Vec<&str> = pass::EMOTION_KIN.iter().map(|(base, _)| *base).collect();
    assert_eq!(bases, narrate_screen::EMOTIONS.to_vec());

    let table = pass::list_emotions();
    // The eight bases first, in §1's order; wording unchanged because the prompt quotes a line of this table.
    let bases: Vec<&str> = table.lines().take(8).collect();
    assert_eq!(bases.len(), 8, "{table}");
    assert!(
        bases[0].starts_with("happy: ") && bases[0].contains("joyful"),
        "{}",
        bases[0]
    );
    assert!(
        bases[7].contains("matter-of-fact") && bases[7].contains("neutral"),
        "{}",
        bases[7]
    );
    // §3.8: the table also carries every named blend, spelled over its base names (§12 #25).
    assert!(table.contains("named blends"), "{table}");
    for blend in naivepost::narrate_tts::BLENDS.iter() {
        for name in blend.names {
            assert!(table.contains(name), "blend {name} is published");
        }
    }
    assert!(
        table.contains(
            "excited / thrilled = happy 1 + surprised 0.55"
                .replace(" / thrilled", "")
                .as_str()
        ) || table.contains("= happy 1 + surprised 0.55"),
        "{table}"
    );
}

#[test]
fn f4_2_s12_the_call_runs_three_times_with_thinking_that_stops_and_a_bar_that_only_moves_forward() {
    assert_eq!(pass::attempts(), 3);
    assert_eq!(
        pass::attempts(),
        roles::LLM_ATTEMPTS,
        "one count for every LLM job"
    );

    assert!(
        pass::thinking_after(true, true),
        "a call that wrote something may still think"
    );
    assert!(
        !pass::thinking_after(true, false),
        "a call spent entirely thinking does not get to again"
    );
    assert!(
        !pass::thinking_after(false, true),
        "and once off it stays off"
    );
    let log = pass::thinking_off_log();
    assert!(
        log.contains("wrote nothing \u{2014} asking again with thinking off"),
        "{log}"
    );
    assert!(log.starts_with(">>> narrate:"), "{log}");

    assert_eq!(
        pass::rejected_log(2, "clip 3 (20.0-30.0) got no entry"),
        ">>> narration attempt 2 rejected: clip 3 (20.0-30.0) got no entry"
    );

    assert_eq!(naivepost::narrate_run::writing(3, 9), "writing 3/9 clips");
    assert_eq!(
        pass::progress_forward(7, 1),
        7,
        "a retry that has written one clip is not work undone"
    );
    assert_eq!(pass::progress_forward(2, 5), 5);

    // Never served from the reply cache: the TTS cache is the cache.
    assert!(!pass::served_from_cache());

    assert_eq!(
        pass::no_line_fault(),
        "every clip came back with no line at all"
    );
    assert_eq!(
        pass::missing_clip_fault(3, 20.0, 30.0),
        "clip 3 (20.0-30.0) got no entry"
    );

    let silent: serde_json::Value = serde_json::from_str(&pass::leave_silent(4)).unwrap();
    assert_eq!(silent["clip"], 4);
    assert_eq!(silent.get("error"), None, "{}", silent);
}

/// §3.8's `get_lines(from, to)`: what lies outside the brief's ±4 s window, in the same `[+Ns] LABEL: text` shape.
#[test]
fn f4_2_s13_get_lines_reaches_past_the_brief_s_window() {
    // The brief reaches 96..124 for a clip at 100..120; the row at 80 appears only through this tool.
    let rows = [
        row(80.0, 84.0, "game.wav", "", "said long before the cut"),
        row(
            110.0,
            112.0,
            "game.wav",
            "",
            "inside the brief, not this read",
        ),
        row(130.0, 133.0, "game.wav", "", "said after the clip ends"),
    ];
    // Window 75..140 anchored at the clip's start: every overlapping row, offsets from the anchor.
    let answer: serde_json::Value =
        serde_json::from_str(&pass::get_lines(&rows, 100.0, 75.0, 140.0, MIC)).unwrap();
    let lines = answer["lines"].as_array().expect("a list of lines");
    assert_eq!(lines.len(), 3, "{answer}");
    assert_eq!(
        lines[0], "[-20s] SPEAKER: said long before the cut",
        "{answer}"
    );
    assert_eq!(
        lines[1], "[+10s] SPEAKER: inside the brief, not this read",
        "{answer}"
    );
    assert_eq!(
        lines[2], "[+30s] SPEAKER: said after the clip ends",
        "{answer}"
    );
    assert_eq!(answer["truncated"], false, "{answer}");

    // An empty window says so: a model cannot tell "window too small" from "nobody spoke" (§12 #9).
    let empty: serde_json::Value =
        serde_json::from_str(&pass::get_lines(&rows, 100.0, 90.0, 95.0, MIC)).unwrap();
    assert_eq!(empty["lines"].as_array().unwrap().len(), 0, "{empty}");
    assert_eq!(
        empty["note"].as_str().unwrap(),
        "nothing said between -10s and -5s of this clip",
        "{empty}"
    );

    // One read hands back at most GET_LINES_MAX_ROWS and says when it dropped the tail.
    let many: Vec<SessionLine> = (0..(pass::GET_LINES_MAX_ROWS as u32 + 7))
        .map(|i| {
            row(
                200.0 + f64::from(i),
                201.0 + f64::from(i),
                "game.wav",
                "",
                "row",
            )
        })
        .collect();
    let capped: serde_json::Value =
        serde_json::from_str(&pass::get_lines(&many, 200.0, 199.0, 300.0, MIC)).unwrap();
    assert_eq!(
        capped["lines"].as_array().unwrap().len(),
        pass::GET_LINES_MAX_ROWS,
        "one read is bounded"
    );
    assert_eq!(capped["truncated"], true, "and says so");
}

/// §3.8's `describe_insert(clip)`: the card's parameters by name and its length, not the bare file name.
#[test]
fn f4_2_s14_describe_insert_answers_with_the_card_s_parameters_and_length() {
    let card = Seg {
        s: 40.0,
        e: 40.0,
        dur: 6.0,
        ins: "project:cards/tier.svg?S=Dust%20II&K=gold".into(),
        ..Default::default()
    };
    let answer: serde_json::Value =
        serde_json::from_str(&pass::describe_insert(&[card], 1)).unwrap();
    assert_eq!(answer["insert"], "project:cards/tier.svg", "{answer}");
    let params = answer["params"].as_array().expect("named pairs");
    assert_eq!(params.len(), 2, "{answer}");
    // Unescaped on the way out: the writer reads "Dust II", not the URL form the path carries.
    assert_eq!(params[0], "S=Dust II", "{answer}");
    assert_eq!(params[1], "K=gold", "{answer}");
    assert_eq!(answer["seconds_on_screen"], 6.0, "{answer}");
    assert_eq!(answer.get("error"), None, "{}", answer);

    let footage = [seg(0.0, 10.0)];
    let wrong: serde_json::Value =
        serde_json::from_str(&pass::describe_insert(&footage, 1)).unwrap();
    let err = wrong["error"].as_str().expect("an error for a non-insert");
    assert!(err.contains("clip 1") && err.contains("footage"), "{err}");

    let none: serde_json::Value =
        serde_json::from_str(&pass::describe_insert(&footage, 9)).unwrap();
    assert!(
        none["error"].as_str().unwrap().contains("1 clips"),
        "{none}"
    );
}

#[test]
fn f4_2_s15_finish_names_the_unanswered_and_the_unfitted_and_takes_any_order() {
    let done: serde_json::Value = serde_json::from_str(&pass::finish(&[1, 2, 3], &[])).unwrap();
    assert_eq!(done["done"], true, "{done}");
    assert_eq!(done.get("error"), None, "{}", done);

    // Clips 1..=4 were asked about: 4 has no line and no silence.
    let missed: serde_json::Value = serde_json::from_str(&pass::finish(&[1, 2, 3], &[4])).unwrap();
    let err = missed["error"]
        .as_str()
        .expect("a finish that waves nothing through");
    assert!(
        err.contains("no line and no silence") && err.contains("4"),
        "{err}"
    );

    let blank: serde_json::Value =
        serde_json::from_str(&pass::finish(&[1, 2, 3, 4], &[2])).unwrap();
    let err = blank["error"].as_str().unwrap();
    assert!(
        err.contains("will not fit") && err.contains("clip(s) 2"),
        "{err}"
    );
    assert!(!err.contains("no line and no silence"), "{err}");

    let shuffled: serde_json::Value =
        serde_json::from_str(&pass::finish(&[3, 1, 5, 2], &[5, 4])).unwrap();
    let err = shuffled["error"].as_str().unwrap();
    assert!(
        !err.to_lowercase().contains("order"),
        "§12 #27: one policy, no order rejection: {err}"
    );
    let four = err.find("4").expect("clip 4 named");
    let five = err.rfind('5').expect("clip 5 named");
    assert!(four < five, "ascending in the sentence: {err}");
}
