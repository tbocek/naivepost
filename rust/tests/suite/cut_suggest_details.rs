// §05-cut#8 — details confirmed against the code, bullet 3 (Suggest): everything around the call, with log lines
// compared whole.

use naivepost::cut::EffectKind;
use naivepost::cut_suggest as suggest;
use naivepost::preview;
use naivepost::roles::{self, Job};
use naivepost::timeline;

/// Nothing before 10 and nothing between 40 and 60 was filmed.
fn runs() -> Vec<(f64, f64)> {
    timeline::filmed_runs(&[
        timeline::Recording {
            base: "a".into(),
            start: 10.0,
            end: 40.0,
        },
        timeline::Recording {
            base: "b".into(),
            start: 60.0,
            end: 120.0,
        },
    ])
}

/// `thinking on for the first attempt, off after an all-reasoning reply`, and the log line that says so.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_thinking_stops_after_an_empty_reply(
) {
    assert_eq!(
        suggest::THINKING_RETRY_LOG,
        ">>> suggest: the model spent the whole call thinking and wrote nothing \u{2014} asking again with thinking off"
    );
    // P.eng.llmAttempts
    assert_eq!(roles::LLM_ATTEMPTS, 3);
    assert!(
        suggest::thinking_after_empty_reply(false, 1),
        "the first attempt thinks"
    );
    assert!(
        suggest::thinking_after_empty_reply(true, 1),
        "even more so with nothing behind it"
    );
    assert!(!suggest::thinking_after_empty_reply(true, 2));
    // Any other failure (bad seconds, a rejected segment) keeps thinking.
    assert!(
        suggest::thinking_after_empty_reply(false, 2),
        "a wrong answer is not an empty one"
    );
    assert!(suggest::thinking_after_empty_reply(false, 3));
    assert_eq!(
        suggest::thinking_after_empty_reply(false, 1),
        naivepost::prompts::thinking("cut")
    );
}

/// `web tools withdrawn on the first rejection`, and the log line for it.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_web_tools_go_after_one_rejection(
) {
    assert_eq!(
        suggest::WEB_TOOLS_WITHDRAWN_LOG,
        ">>> suggest: asking again without the web tools"
    );
    assert!(
        suggest::offers_web(0),
        "nothing rejected yet, so the model may look things up"
    );
    assert!(!suggest::offers_web(1), "one rejection is enough");
    assert!(!suggest::offers_web(2));

    // The same rule as roles::cut_attempt_web, read from rejections instead of attempt numbers.
    for rejections in 0..roles::LLM_ATTEMPTS {
        assert_eq!(
            suggest::offers_web(rejections),
            roles::cut_attempt_web(rejections + 1)
        );
    }
    // §2 marks the cut model `(+ web tools)`.
    assert!(roles::web_tools(Job::ModelCut));
}

/// `progress "N moments, at m:ss of m:ss"` placed by the last closed segment's end, never below 0.02 nor backwards,
/// pulsing under "thinking over the whole session" until the first segment closes.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_progress_never_goes_backwards(
) {
    assert_eq!(suggest::THINKING_STATUS, "thinking over the whole session");
    assert_eq!(
        suggest::progress(3, 125.0, 600.0),
        format!(
            "3 moments, at {} of {}",
            naivepost::tools::mm_ss(125.0),
            naivepost::tools::mm_ss(600.0)
        )
    );

    assert_eq!(suggest::place_progress(42.0, 10.0), 42.0);
    // A bar at exactly 0% looks like one that never started. suggest.progressFloorSeconds
    assert_eq!(suggest::PROGRESS_FLOOR_SECONDS, 0.02);
    assert_eq!(suggest::place_progress(0.0, 0.0), 0.02);
    assert_eq!(suggest::place_progress(5.0, 30.0), 30.0);
    assert_eq!(
        suggest::place_progress(30.0, 30.0),
        30.0,
        "standing still is allowed"
    );

    assert!(suggest::pulses(0.0, 0));
    assert!(suggest::pulses(suggest::PROGRESS_FLOOR_SECONDS, 0));
    assert!(
        !suggest::pulses(42.0, 1),
        "one closed segment is a position"
    );
    assert!(
        !suggest::pulses(42.0, 0),
        "a placed line does not pulse either"
    );

    assert!(!suggest::THINKING_STATUS.contains(':'));
    // Not the mute log's prefix: two different `>>>` streams on one page.
    let mute_log = preview::sound_change(false, true, preview::MuteReason::NotHeard).unwrap();
    assert_ne!(mute_log.trim(), suggest::THINKING_STATUS);
}

/// `segments with no recording at either end dropped before the length is judged`, and the log line.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_unfilmed_segments_go_first()
{
    let filmed = runs();
    // Both ends inside recordings; one end in the hole; both ends in it; one past every recording.
    let answer = vec![(20.0, 30.0), (35.0, 45.0), (45.0, 55.0), (200.0, 210.0)];
    let (kept, dropped) = suggest::drop_unfilmed(answer.clone(), &filmed);
    assert_eq!(
        kept,
        vec![(20.0, 30.0)],
        "only the segment filmed at both ends survives"
    );
    assert_eq!(dropped, answer.len() - kept.len());

    assert_eq!(
        suggest::dropped_log(2, dropped),
        ">>> suggest attempt 2: 3 segment(s) dropped for having no footage"
    );
    assert_eq!(
        suggest::dropped_log(1, 0),
        ">>> suggest attempt 1: 0 segment(s) dropped for having no footage"
    );

    let (all_kept, none) = suggest::drop_unfilmed(vec![(70.0, 80.0)], &filmed);
    assert_eq!(all_kept.len(), 1);
    assert_eq!(none, 0);
    // Half-open: a recording's first second is filmed, its last one is not.
    let (edge, _) = suggest::drop_unfilmed(vec![(120.0, 130.0)], &filmed);
    assert!(edge.is_empty(), "the run ends at 120");
}

/// `the checks answer with every fault at once, worst first, joined by "; "`; past the end shows the conversion.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_every_fault_at_once_worst_first(
) {
    // §8's example: 2804 read as a stamp is 28*60+04.
    assert_eq!(
        suggest::past_end_fault(2804),
        "2804 is not a second: a stamp [28:04] is mm*60+ss, 1684"
    );
    assert_eq!(
        suggest::past_end_fault(905),
        "905 is not a second: a stamp [9:05] is mm*60+ss, 545"
    );

    // As the loop hands them over (`Fault::Quoted` of `cut_problems`), the number past the end in front.
    use naivepost::tools::cutpass;
    let problems = cutpass::cut_problems(&cutpass::Status {
        footage: 600.0,
        window: cutpass::footage_window(600.0),
        segments: 60,
        min_segments: 60,
        max_segments: 59,
        marks_pending: 0.0,
        dead_air_pending: 0.0,
        short_scenes: vec![(12.0, 0.5)],
    });
    let mut faults: Vec<suggest::Fault> = problems
        .iter()
        .cloned()
        .map(suggest::Fault::Quoted)
        .collect();
    faults.push(suggest::Fault::PastEnd(2804));
    let ordered = suggest::worst_first(faults.clone());
    assert_eq!(
        ordered[0],
        suggest::Fault::PastEnd(2804),
        "out of range leads"
    );
    assert_eq!(
        ordered[1..],
        problems
            .iter()
            .cloned()
            .map(suggest::Fault::Quoted)
            .collect::<Vec<_>>(),
        "then the check's own, in its order: a count, then a length"
    );

    let said = suggest::answer(&faults);
    assert!(said.contains("is not a second: a stamp"), "{said}");
    assert!(said.contains("over the 59 this cut allows"), "{said}");
    assert!(
        said.contains("under the shortest stretch this cut keeps"),
        "{said}"
    );
    assert_eq!(said.matches("; ").count(), faults.len() - 1, "{said}");
    assert!(
        said.starts_with("2804 is not a second"),
        "worst first: {said}"
    );

    assert_eq!(
        suggest::answer(&[suggest::Fault::PastEnd(705)]),
        suggest::past_end_fault(705)
    );
    assert_eq!(suggest::answer(&[]), "");
}

/// `a speed/rate on a segment is a speed effect over it, exempt from any decorations cap`.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_a_rate_is_not_a_decoration()
{
    assert!(suggest::is_speed_effect(EffectKind::Speed));
    for other in [
        EffectKind::Zoom,
        EffectKind::Text,
        EffectKind::Svg,
        EffectKind::Volume,
        EffectKind::Label,
    ] {
        assert!(
            !suggest::is_speed_effect(other),
            "{other:?} is a decoration"
        );
    }
    // The cap counts what the decoration pass adds, not how long the cut decided to run.
    assert!(suggest::is_speed_effect(EffectKind::Speed));
    assert!(!suggest::is_speed_effect(EffectKind::Text));
    assert!(!suggest::is_speed_effect(EffectKind::Volume));

    // Read through cut.rs: `speed`, and a stop, the same kind at rate 0.
    let speed = naivepost::cut::Fx {
        kind: "speed".into(),
        t: 5.0,
        ..Default::default()
    };
    let stop = naivepost::cut::Fx {
        kind: "stop".into(),
        t: 5.0,
        ..Default::default()
    };
    assert!(suggest::is_speed_effect(
        speed.effect_kind().expect("speed is a kind")
    ));
    assert!(suggest::is_speed_effect(
        stop.effect_kind().expect("a stop is a speed")
    ));
    let caption = naivepost::cut::Fx {
        kind: "text".into(),
        t: 5.0,
        ..Default::default()
    };
    assert!(!suggest::is_speed_effect(
        caption.effect_kind().expect("text is a kind")
    ));
}

/// `Streamed progress = objects closed inside the text's last "<key>": [ (braces inside strings ignored)`.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_streamed_counts_closed_objects(
) {
    let whole = r#"{"segments": [{"start": 0.0, "end": 12.5}, {"start": 20.0, "end": 31.0}]}"#;
    assert_eq!(suggest::streamed(whole, "segments"), Some((2, Some(31.0))));

    let half = r#"{"segments": [{"start": 0.0, "end": 12.5}, {"start": 20.0, "end": 31.0}, {"start": 40.0"#;
    assert_eq!(suggest::streamed(half, "segments"), Some((2, Some(31.0))));

    let tricky =
        r#"{"segments": [{"start": 0.0, "end": 5.0, "why": "he said \"then }\" twice {"}]}"#;
    assert_eq!(suggest::streamed(tricky, "segments"), Some((1, Some(5.0))));

    // The last `"<key>": [` counts: a re-issued answer replaces what came before it.
    let twice = r#"{"segments": [{"start": 0.0, "end": 9.0}], "why": "first try",
        "segments": [{"start": 1.0, "end": 2.0}, {"start": 3.0, "end": 44.0}]}"#;
    assert_eq!(suggest::streamed(twice, "segments"), Some((2, Some(44.0))));

    let no_end = r#"{"segments": [{"start": 0.0, "end": 7.0}, {"start": 9.0, "end": 80.5}]}"#;
    assert_eq!(suggest::streamed(no_end, "segments"), Some((2, Some(80.5))));
    let no_ends = r#"{"segments": [{"start": 0.0}, {"start": 9.0}]}"#;
    assert_eq!(suggest::streamed(no_ends, "segments"), Some((2, None)));

    // Opened, nothing closed: still thinking, so the page keeps pulsing under THINKING_STATUS.
    assert_eq!(
        suggest::streamed(
            r#"{"thinking": "reading the session", "segments": ["#,
            "segments"
        ),
        Some((0, None))
    );
    assert_eq!(
        suggest::streamed(
            r#"{"thinking": "looked it over", "segments": []}"#,
            "segments"
        ),
        None
    );
    assert_eq!(suggest::streamed("still thinking", "segments"), None);
}
