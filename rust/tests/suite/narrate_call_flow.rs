// F4.2 S3–S5, the attempt loop `narrate_call::drive`: matching echoed bounds, refusals, thinking off, the bar,
// the give-up, no reply cache. No display or server: every answer comes from a closure.

use naivepost::cut::Seg;
use naivepost::narrate_call::drive;
use naivepost::narrate_pass as pass;
use naivepost::narrate_reply::{
    clip_without_entry, unmatched_entry_fault, ENTRY_MATCH_TOLERANCE_SECONDS,
};

use crate::common;
use common::seg;

/// One entry in the reply shape, with the bounds the model echoed.
fn entry(start: f64, end: f64, at: f64, text: &str, emotion: &str) -> String {
    format!(
        "{{\"start\":{start},\"end\":{end},\"at\":{at},\"text\":\"{text}\",\"emotion\":\"{emotion}\"}}"
    )
}

fn entries(list: &[String]) -> String {
    format!("{{\"entries\":[{}]}}", list.join(","))
}

fn two_clips() -> Vec<Seg> {
    vec![seg(100.0, 120.0), seg(120.0, 130.0)]
}

/// Nothing unfitted: `finish` answers on completeness alone (F4.3's fit is not under test here).
fn everything_fits(_: &[naivepost::narrate_run::Written]) -> Vec<u32> {
    Vec::new()
}

#[test]
fn f4_2_s16_an_echo_within_the_tolerance_lands_and_one_outside_it_is_refused_by_name() {
    // 0.4 is inside 0.5; both bounds shift together so only the closeness varies.
    const {
        assert!(
            0.4 <= ENTRY_MATCH_TOLERANCE_SECONDS,
            "the near miss is inside the bound"
        )
    };
    const {
        assert!(
            0.6 > ENTRY_MATCH_TOLERANCE_SECONDS,
            "the far miss is outside it"
        )
    };

    let clips = two_clips();
    let near = entries(&[
        entry(99.6, 119.6, 1.0, "close enough", "calm"),
        entry(120.0, 130.0, 0.0, "second clip", "calm"),
    ]);
    let got = drive(
        &clips,
        |_, _| Ok(near.clone()),
        |_, _| {},
        &everything_fits,
        |_| {},
    );
    let written = got.expect("a 0.4 s echo matches its clip");
    assert_eq!(written.len(), 2);
    // Stored are the clip's own bounds, not the echoed ones.
    assert_eq!((written[0].start, written[0].end), (100.0, 120.0));
    assert_eq!(written[0].at, 1.0);

    let far = entries(&[entry(99.4, 119.4, 1.0, "too far", "calm")]);
    let refused = drive(
        &clips,
        |_, _| Ok(far.clone()),
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect_err("a 0.6 s echo matches nothing");
    assert_eq!(refused, unmatched_entry_fault(99.4, 119.4));
    assert!(
        refused.contains("matches no clip (or is out of order)"),
        "the refusal names the echoed bounds, verbatim: {refused}"
    );
}

/// A replay of a passed clip is refused, not quietly re-sorted, which would speak the narration out of order.
#[test]
fn f4_2_s17_entries_are_matched_forward_only_and_a_replay_of_a_passed_clip_is_refused() {
    let clips = two_clips();
    let good = entries(&[
        entry(100.0, 120.0, 0.0, "first", "calm"),
        entry(120.0, 130.0, 2.0, "second", "happy"),
    ]);
    let written = drive(
        &clips,
        |_, _| Ok(good.clone()),
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect("in-order entries land");
    assert_eq!(
        written.iter().map(|w| w.start).collect::<Vec<_>>(),
        vec![100.0, 120.0],
        "the written order is the play order"
    );

    let walked_back = entries(&[
        entry(100.0, 120.0, 0.0, "first", "calm"),
        entry(120.0, 130.0, 2.0, "second", "happy"),
        entry(100.0, 120.0, 5.0, "again", "angry"),
    ]);
    let refused = drive(
        &clips,
        |_, _| Ok(walked_back.clone()),
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect_err("a replay of a passed clip cannot be placed");
    assert_eq!(refused, unmatched_entry_fault(100.0, 120.0));
}

/// Read through the bool the fake `reply` closure receives, which is what the next request would carry.
#[test]
fn f4_2_s18_a_reply_that_wrote_nothing_switches_thinking_off_for_the_next_attempt() {
    // Case A: attempt 1 is unparseable, so attempt 2 goes out without thinking.
    let mut seen: Vec<(u32, bool)> = Vec::new();
    let ok_two = entries(&[
        entry(100.0, 120.0, 0.0, "first", "calm"),
        entry(120.0, 130.0, 0.0, "second", "calm"),
    ]);
    let got = drive(
        &two_clips(),
        |attempt, thinking| {
            seen.push((attempt, thinking));
            if attempt == 1 {
                Ok("not json at all".to_string())
            } else {
                Ok(ok_two.clone())
            }
        },
        |_, _| {},
        &everything_fits,
        |_| {},
    );
    assert!(got.is_ok());
    assert_eq!(
        seen[0],
        (1, true),
        "the first attempt thinks (§F4.2: Thinking on)"
    );
    assert_eq!(
        seen[1],
        (2, false),
        "an attempt that wrote nothing does not get to think again"
    );

    // Case B: attempt 1 places one line but leaves clip 2 open, so thinking stays.
    let mut kept: Vec<bool> = Vec::new();
    let partial = entries(&[entry(100.0, 120.0, 0.0, "only one", "calm")]);
    let _ = drive(
        &two_clips(),
        |attempt, thinking| {
            kept.push(thinking);
            if attempt == 1 {
                Ok(partial.clone())
            } else {
                Ok(ok_two.clone())
            }
        },
        |_, _| {},
        &everything_fits,
        |_| {},
    );
    assert_eq!(
        kept,
        vec![true, true],
        "a call that wrote a line was not held back by reasoning"
    );
}

#[test]
fn f4_2_s19_three_unusable_replies_give_up_naming_the_last_problem() {
    assert_eq!(
        pass::attempts(),
        roles_attempts(),
        "one attempt count for every LLM job"
    );
    let mut calls = 0u32;
    // Each echo matches no clip; the run must end on attempt 3's `0-4`, not attempt 1's `0-2`.
    let got = drive(
        &two_clips(),
        |attempt, _| {
            calls += 1;
            Ok(entries(&[entry(
                0.0,
                1.0 + attempt as f64,
                0.0,
                "nothing",
                "calm",
            )]))
        },
        |_, _| {},
        &everything_fits,
        |_| {},
    );
    let err = got.expect_err("the run gives up with nothing written");
    assert_eq!(
        calls,
        pass::attempts(),
        "exactly the allowed number of asks, no more"
    );
    assert!(
        err.contains("0-4") && !err.contains("0-2"),
        "the error names the LAST rejection (attempt 3 echoed 0-4), not the first: {err}"
    );
}

/// A second attempt that gets further starts from where the first stopped, not from zero.
#[test]
fn f4_2_s20_progress_counts_closed_clips_and_never_goes_backwards_across_a_retry() {
    let mut ticks: Vec<(u32, u32)> = Vec::new();
    let partial = entries(&[entry(100.0, 120.0, 0.0, "one closed", "calm")]);
    let full = entries(&[
        entry(100.0, 120.0, 0.0, "one closed", "calm"),
        entry(120.0, 130.0, 0.0, "two closed", "calm"),
    ]);
    let got = drive(
        &two_clips(),
        |attempt, _| {
            Ok(if attempt == 1 {
                partial.clone()
            } else {
                full.clone()
            })
        },
        |written, total| ticks.push((written, total)),
        &everything_fits,
        |_| {},
    );
    assert!(got.is_ok());
    assert_eq!(
        ticks.iter().map(|t| t.1).collect::<Vec<_>>(),
        vec![2, 2, 2],
        "the total is always the whole batch"
    );
    let counted: Vec<u32> = ticks.iter().map(|t| t.0).collect();
    assert_eq!(
        counted,
        vec![1, 1, 2],
        "closed clips only, and the retry resumes at 1 rather than 0"
    );
    let mut previous = 0u32;
    for value in &counted {
        assert!(*value >= previous, "the bar never falls: {counted:?}");
        previous = *value;
    }
}

/// Silence must be said: an all-empty reply is a model refusing the job; a skipped clip is named with its bounds.
#[test]
fn f4_2_s21_an_all_empty_reply_and_a_reply_with_a_hole_are_both_refused() {
    let clips = two_clips();
    let empty = entries(&[
        entry(100.0, 120.0, 0.0, "", ""),
        entry(120.0, 130.0, 0.0, "   ", ""),
    ]);
    let refused = drive(
        &clips,
        |_, _| Ok(empty.clone()),
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect_err("every line empty is a refusal, not taste");
    assert_eq!(refused, pass::no_line_fault());
    assert_eq!(
        refused,
        pass::no_line_fault(),
        "one string for the fault, wherever it is asked"
    );

    let hole = entries(&[entry(120.0, 130.0, 0.0, "only the second", "calm")]);
    let refused = drive(
        &clips,
        |_, _| Ok(hole.clone()),
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect_err("a skipped clip fails the attempt");
    assert_eq!(refused, clip_without_entry(0, &clips));
    assert!(
        refused.contains("got no entry"),
        "it says so plainly: {refused}"
    );
}

/// The expensive part is the voice, not the words: the TTS cache is the cache.
#[test]
fn f4_2_s22_the_same_request_driven_twice_asks_again_and_is_never_answered_from_cache() {
    assert!(
        !pass::served_from_cache(),
        "the writer is never cached (§F4.2)"
    );
    let clips = two_clips();
    let script = entries(&[
        entry(100.0, 120.0, 0.0, "same brief", "calm"),
        entry(120.0, 130.0, 0.0, "same answer", "calm"),
    ]);
    let mut asked = 0u32;
    let first = drive(
        &clips,
        |_, _| {
            asked += 1;
            Ok(script.clone())
        },
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect("first drive writes");
    let second = drive(
        &clips,
        |_, _| {
            asked += 1;
            Ok(script.clone())
        },
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect("second drive writes too -- nothing was remembered");
    assert_eq!(
        asked, 2,
        "an identical request is asked again, not replayed from disk"
    );
    assert_eq!(first, second, "and both drives produce the same lines");
}

/// A bare array answers the same question as `{"entries":[...]}`; the lines land on the clips' own bounds.
#[test]
fn f4_2_a_bare_json_array_answer_is_used() {
    let clips = vec![seg(0.0, 10.0), seg(10.0, 20.0)];
    let answer = r#"[{"start":0,"end":10,"at":1,"text":"Proof of stake changed the cost.","emotion":"calm"},{"start":10,"end":20,"at":0,"text":"","emotion":""}]"#;
    let mut seen: Vec<(u32, u32)> = Vec::new();
    let written = drive(
        &clips,
        |_, _| Ok(answer.to_string()),
        |written, total| seen.push((written, total)),
        &everything_fits,
        |problem| panic!("a bare array is a usable answer, nothing to reject: {problem}"),
    )
    .expect("the array answer is used, not refused");
    assert_eq!(written.len(), 2, "both clips answered: {written:?}");
    assert_eq!(
        (written[0].start, written[0].end),
        (0.0, 10.0),
        "clip 1's own bounds"
    );
    assert_eq!(
        (written[1].start, written[1].end),
        (10.0, 20.0),
        "clip 2's own bounds"
    );
    assert_eq!(written[0].at, 1.0, "the offset the writer gave survives");
    assert_eq!(written[0].text, "Proof of stake changed the cost.");
    assert!(
        written[1].text.is_empty(),
        "clip 2's empty text is said silence, kept as written"
    );
    assert!(
        !seen.is_empty(),
        "streaming progress reached the caller: {seen:?}"
    );
    assert_eq!(
        seen.last().copied(),
        Some((2, 2)),
        "and ended at every clip written: {seen:?}"
    );
}

#[test]
fn f4_2_a_single_entry_object_answer_is_used() {
    let clips = vec![seg(0.0, 10.0)];
    let answer = r#"{"start":0,"end":10,"at":2,"text":"One line.","emotion":"calm"}"#;
    let written = drive(
        &clips,
        |_, _| Ok(answer.to_string()),
        |_, _| {},
        &everything_fits,
        |problem| panic!("one entry object is a usable answer: {problem}"),
    )
    .expect("a lone entry object is used, not refused");
    assert_eq!(written.len(), 1, "{written:?}");
    assert_eq!(written[0].at, 2.0, "the placement is the one it gave");
    assert_eq!(written[0].text, "One line.");
}

#[test]
fn f4_2_an_answer_that_is_not_entries_says_what_came_back() {
    let clips = two_clips();
    let prose = "the clips look fine to me";
    let mut asked = 0u32;
    let mut rejects: Vec<String> = Vec::new();
    let refused = drive(
        &clips,
        |_, _| {
            asked += 1;
            Ok(prose.to_string())
        },
        |_, _| {},
        &everything_fits,
        |problem| rejects.push(problem.to_string()),
    )
    .expect_err("prose is not an answer");
    assert_eq!(asked, pass::attempts(), "every attempt was spent: {asked}");
    assert_eq!(
        asked,
        roles_attempts(),
        "and the count is the one `roles` owns"
    );
    assert!(
        refused.contains("narration entries"),
        "it says what failed: {refused}"
    );
    assert!(
        refused.contains(prose),
        "and quotes what came instead: {refused}"
    );
    // One rejection line per unusable reply, plus the thinking-off line once (§F4.2).
    let rejections: Vec<&String> = rejects
        .iter()
        .filter(|line| line.contains("rejected"))
        .collect();
    assert_eq!(
        rejections.len(),
        pass::attempts() as usize,
        "each rejection was reported: {rejects:?}"
    );
    for (index, line) in rejections.iter().enumerate() {
        assert_eq!(
            *line,
            &pass::rejected_log(index as u32 + 1, &refused),
            "attempt {} is said in the loop's own wording",
            index + 1
        );
    }
    assert!(
        rejects.iter().any(|line| *line == pass::thinking_off_log()),
        "the first prose reply wrote nothing, so thinking went off for the next: {rejects:?}"
    );
    assert!(
        !refused.contains("written"),
        "a refusal claims no lines: {refused}"
    );
}

#[test]
fn f4_2_the_bar_is_told_every_clip_that_closes() {
    let clips = vec![seg(0.0, 10.0), seg(10.0, 20.0), seg(20.0, 30.0)];
    let answer = entries(&[
        entry(0.0, 10.0, 0.0, "first line", "calm"),
        entry(10.0, 20.0, 0.0, "second line", "calm"),
        entry(20.0, 30.0, 0.0, "third line", "calm"),
    ]);
    let mut ticks: Vec<(u32, u32)> = Vec::new();
    drive(
        &clips,
        |_, _| Ok(answer.clone()),
        |written, total| ticks.push((written, total)),
        &everything_fits,
        |problem| panic!("a complete reply has nothing to reject: {problem}"),
    )
    .expect("all three clips answered");
    assert_eq!(
        ticks,
        vec![(1, 3), (2, 3), (3, 3)],
        "one step per closed clip, total always the batch"
    );
}

fn roles_attempts() -> u32 {
    naivepost::roles::LLM_ATTEMPTS
}
