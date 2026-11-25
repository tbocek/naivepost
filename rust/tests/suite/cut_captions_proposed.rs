//! F3.9 Captions proposed by the model (`spec/06-effects.md`), S1–S6: the batching, the clip-relative message, the
//! whole-reply refusal and its one retry, the silent floor, the fade and the skip sentence.

use crate::common::params;
use naivepost::cut::Fx;
use naivepost::cut_captions::{self as captions, Call, Reply};
use naivepost::roles::Job;
use naivepost::tools::clips::Clips;
use naivepost::tools::Tool;

use crate::common;
use common::{assert_close, row};

/// Clips 6 to 10 of ten seconds each: "clip 3" then exists in the cut but not in this batch.
fn batch() -> Vec<(u32, f64, f64)> {
    (6..=10)
        .map(|n| (n, f64::from(n - 1) * 10.0, 10.0))
        .collect()
}

/// Fifteen ten-second clips: batches (1–5), (6–10), (11–15); clip 11 sits at 100.0 exactly.
fn session() -> Vec<(u32, f64, f64)> {
    (1..=15)
        .map(|n| (n, f64::from(n - 1) * 10.0, 10.0))
        .collect()
}

fn call(clip: u32, start: f64, end: f64, text: &str) -> Call {
    Call {
        clip,
        start,
        end,
        text: text.to_string(),
    }
}

/// S1: five clips per request, a short final batch, none for nothing; ranges 1-based, inclusive, contiguous.
#[test]
fn f3_9_s1_clips_are_asked_about_at_a_time() {
    assert_eq!(captions::BATCH, 5);
    let batch_row = row("P.machine.captionBatch");
    assert_eq!(batch_row.spelled, captions::BATCH.to_string());
    assert_eq!(batch_row.from, "cut_captions::BATCH");
    assert_eq!(
        params::family("P.machine.captionBatch"),
        params::Family::Machine
    );

    // Catalogued from §3.7's tool, the one place 0.3 is written for this rule.
    let floor = row("P.policy.captionMinSeconds");
    assert_eq!(floor.spelled, "0.3");
    assert_eq!(floor.from, "tools::clips::CAPTION_MIN_SECONDS");
    assert_eq!(
        params::family("P.policy.captionMinSeconds"),
        params::Family::Policy
    );

    assert_eq!(captions::batches(0), Vec::<(u32, u32)>::new());
    assert_eq!(captions::batches(1), [(1, 1)]);
    // A full batch is one request: the boundary a `count / BATCH` off-by-one gets wrong.
    assert_eq!(captions::batches(5), [(1, 5)]);
    assert_eq!(captions::batches(6), [(1, 5), (6, 6)]);
    assert_eq!(captions::batches(12), [(1, 5), (6, 10), (11, 12)]);

    // The shape, for counts around every multiple of five: inclusive, 1-based, contiguous, covering each clip once.
    for count in [0usize, 1, 4, 5, 6, 9, 10, 11, 23, 25] {
        let ranges = captions::batches(count);
        let mut next = 1u32;
        for (first, last) in &ranges {
            assert_eq!(
                *first, next,
                "{count} clips: a gap or an overlap at {first}"
            );
            assert!(
                last >= first,
                "{count} clips: {first}–{last} is not inclusive-forward"
            );
            assert!(
                last - first < captions::BATCH as u32,
                "{count} clips: {first}–{last} is over a batch"
            );
            next = last + 1;
        }
        assert_eq!(
            next,
            count as u32 + 1,
            "{count} clips: the clips stop at {}",
            next - 1
        );
    }
}

/// S2: one request's message: context, header, then each clip with its words as offsets inside the clip.
#[test]
fn f3_9_s2_the_message_shows_clips_and_words_as_offsets() {
    // §F3.9's own example line: the number is the clip's length.
    assert_eq!(captions::clip_line(1, 14.2), "CLIP 1: 14.2 s long");
    assert_eq!(
        captions::clip_line(12, 8.0),
        "CLIP 12: 8.0 s long",
        "one decimal even on a whole length"
    );

    // The `+` says which way the offset runs; brackets and `s` are §F3.9's example exactly (`[+0.4s] …`).
    assert_eq!(captions::offset_line(0.4, "the words"), "[+0.4s] the words");

    let clips = [(1u32, 14.2f64), (2u32, 8.0f64)];
    let words = [(1u32, 0.4f64, "first line"), (2u32, 1.5, "second line")];
    let text = captions::message("the user context", &clips, &words);

    assert!(text.starts_with("the user context\n"), "{text}");
    let at = text
        .find(captions::CLIPS_HEADER)
        .expect("the header opens the clip list");
    let clips_at = text.find("CLIP 1:").expect("the first clip");
    assert!(at < clips_at, "{text}: the header comes after a clip line");
    assert_eq!(
        captions::CLIPS_HEADER,
        "THE CLIPS, AND WHAT WAS SAID OVER EACH:"
    );
    let lines: Vec<&str> = text.lines().skip(2).collect();
    assert_eq!(
        lines,
        [
            captions::CLIPS_HEADER,
            "CLIP 1: 14.2 s long",
            "[+0.4s] first line",
            "CLIP 2: 8.0 s long",
            "[+1.5s] second line",
        ]
    );

    // Offsets are clip-relative: the session second appears nowhere in the message (`spec/00-principles.md`).
    let later = [(3u32, 5.0f64)];
    let later_words = [(3u32, 0.4f64, "hello")];
    let shown = captions::message("", &later, &later_words);
    assert!(shown.contains("[+0.4s] hello"), "{shown}");
    assert!(
        !shown.contains("60.4"),
        "{shown}: a session second leaked into the request"
    );
    assert!(
        !shown.contains("+60"),
        "{shown}: an absolute second leaked into the request"
    );

    // An empty User Context adds nothing, and words for clips outside the batch are left out.
    let bare = captions::message("   ", &clips, &words);
    assert!(bare.starts_with(captions::CLIPS_HEADER), "{bare}");
    assert!(
        !bare.starts_with('\n'),
        "{bare}: a blank block opens the message"
    );
    let foreign = [(1u32, 0.4f64, "kept"), (9u32, 0.0, "not in this batch")];
    let filtered = captions::message("", &clips, &foreign);
    assert!(filtered.contains("[+0.4s] kept"), "{filtered}");
    assert!(!filtered.contains("not in this batch"), "{filtered}");
}

/// S3 (§3.7): `add_caption` calls closed by `finish`; the tool reports each caption as placed, clamped into its clip.
#[test]
fn f3_9_s3_the_answer_is_two_tools() {
    assert_eq!(Tool::AddCaption.name(), "add_caption");
    assert_eq!(Tool::Finish.name(), "finish");

    let offered = naivepost::tools::offered(Job::ClipRules);
    assert!(offered.contains(&Tool::AddCaption), "{offered:?}");
    assert!(offered.contains(&Tool::Finish), "{offered:?}");

    // Past the clip's end is clamped, not refused; the 0.15 fade is the tool's own, not S5's.
    let mut batch = Clips::new(&[(1, 60.0, 10.0)]);
    let answer = batch.add_caption(1, 8.0, 30.0, "runs past the end");
    let body: serde_json::Value = serde_json::from_str(&answer).expect("a tool answer is JSON");
    assert!(body.get("error").is_none(), "{answer}");
    assert_eq!(body["span"].as_array().unwrap()[0].as_f64(), Some(8.0));
    assert_eq!(body["span"].as_array().unwrap()[1].as_f64(), Some(10.0));
    assert_eq!(body["clamped"], serde_json::json!(true));

    // The two refusals F3.9 skips silently, in §3.7's own words.
    let short = batch.add_caption(1, 1.0, 1.2, "too short to read");
    assert!(short.contains("dropped"), "{short}");
    let empty = batch.add_caption(1, 1.0, 3.0, "   ");
    assert_eq!(empty, r#"{"error":"the caption has no words in it"}"#);

    assert_eq!(call(6, 1.0, 2.5, "words"), call(6, 1.0, 2.5, "words"));
}

/// S4: a clip outside the batch rejects the whole reply before anything is placed, and buys exactly one retry.
#[test]
fn f3_9_s4_a_clip_outside_the_batch_loses_the_whole_reply() {
    // §F3.6's wording: the clip number to correct and the range to stay inside.
    assert_eq!(captions::clip_outside(9, 6, 10), None);
    assert_eq!(
        captions::clip_outside(6, 6, 10),
        None,
        "the batch's first clip is one of them"
    );
    assert_eq!(captions::clip_outside(10, 6, 10), None, "and its last");
    assert_eq!(
        captions::clip_outside(5, 6, 10),
        Some("clip 5 is not one of the clips given (6 to 10)".to_string())
    );
    assert_eq!(
        captions::clip_outside(11, 6, 10),
        Some("clip 11 is not one of the clips given (6 to 10)".to_string())
    );

    // The good caption first, then the impossible one: nothing survives.
    let mixed = vec![
        call(6, 1.0, 3.0, "fine"),
        call(3, 1.0, 3.0, "counted from the wrong end"),
    ];
    match captions::place(&batch(), &mixed) {
        Reply::Rejected(reason) => {
            assert_eq!(reason, "clip 3 is not one of the clips given (6 to 10)");
        }
        Reply::Accepted(fxs) => panic!(
            "a reply naming clip 3 was accepted with {} caption(s): {fxs:?}",
            fxs.len()
        ),
    }

    // Order does not matter: membership is checked over the whole reply first.
    let reversed = vec![call(3, 1.0, 3.0, "wrong"), call(6, 1.0, 3.0, "fine")];
    assert!(matches!(
        captions::place(&batch(), &reversed),
        Reply::Rejected(_)
    ));

    assert!(captions::retries(1), "one attempt made, so one retry owed");
    assert!(!captions::retries(2), "two attempts made: never a third");
    assert!(
        !captions::retries(0),
        "nothing asked yet, so nothing to retry"
    );
}

/// S6: the log line for a batch rejected twice: an en dash in the range, `--` before the clause.
#[test]
fn f3_9_s6_a_batch_that_keeps_failing_is_dropped_and_said_so() {
    assert_eq!(
        captions::skipped(1, 5),
        "!!! captions: clips 1\u{2013}5 skipped -- the cut stands without them"
    );
    let line = captions::skipped(1, 5);
    assert!(line.contains("1\u{2013}5"), "{line}");
    let between = &line[line.find("clips ").unwrap() + 6..line.find(" skipped").unwrap()];
    assert!(
        !between.contains('-'),
        "{between}: an ASCII hyphen in the range"
    );
    assert!(line.starts_with("!!! captions: "), "{line}");

    // One batch fails twice and leaves one line; its neighbour answers first time and keeps its caption.

    let mut log: Vec<String> = Vec::new();

    let all = session();
    assert_eq!(captions::batches(all.len()), [(1, 5), (6, 10), (11, 15)]);

    // Batch 6–10 names clip 5 twice: in the cut, but not one of this request's clips.
    let first_batch: Vec<(u32, f64, f64)> = all[5..10].to_vec();
    let hopeless = call(5, 1.0, 3.0, "counted from the wrong end");
    for runs in 1..=2 {
        match captions::place(&first_batch, std::slice::from_ref(&hopeless)) {
            Reply::Accepted(fxs) => {
                panic!("clip 5 is not in 6\u{2013}10: {} caption(s)", fxs.len())
            }
            // The first rejection owes a retry; the second does not, and that is when S6's line is written.
            Reply::Rejected(_) if captions::retries(runs) => continue,
            Reply::Rejected(_) => log.push(captions::skipped(6, 10)),
        }
    }
    assert_eq!(log.len(), 1, "one line for a batch asked twice: {log:?}");

    // Batch 11–15 answers first time; each clip carries its own start, so the batch alone places it right.
    let second_batch: Vec<(u32, f64, f64)> = all[10..].to_vec();
    let kept: Vec<Fx> = match captions::place(&second_batch, &[call(11, 1.0, 3.0, "words")]) {
        Reply::Accepted(fxs) => fxs,
        Reply::Rejected(reason) => panic!("a reply inside its batch was rejected: {reason}"),
    };
    assert_eq!(
        second_batch.first(),
        Some(&(11, 100.0, 10.0)),
        "the batch asked about starts at clip 11"
    );
    assert_eq!(log, vec![captions::skipped(6, 10).to_string()], "{log:?}");
    assert_eq!(
        kept.len(),
        1,
        "the cut stands: one caption from the batch that answered"
    );
    assert_eq!(kept[0].text, "words");
    // Clip 11 sits at 100.0, so its 1.0 s offset is session 101.0.
    assert_close(
        "session second of the surviving caption",
        kept[0].t,
        100.0 + 1.0,
    );
}
