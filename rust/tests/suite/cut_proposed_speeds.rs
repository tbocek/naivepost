//! F3.10 Speeds proposed by the model (after the cut) — 06-effects F3.10 S1–S5: everything the model does not decide.
//! Clips are ten seconds each so every expected float is derived by hand and compared through a tolerance.

use crate::common::params;
use naivepost::cut::Fx;
use naivepost::cut_captions;
use naivepost::cut_speed_pass::{self as pass, Answer, Call};
use naivepost::tools::clips::Clips;

use crate::common;
use common::{assert_close, row};

/// Five clips of ten seconds at their session seconds; ten and its multiples are exact in binary.
fn five_clips() -> Clips {
    Clips::new(&[
        (1, 0.0, 10.0),
        (2, 10.0, 10.0),
        (3, 20.0, 10.0),
        (4, 30.0, 10.0),
        (5, 40.0, 10.0),
    ])
}

fn call(clip: u32, rate: f64) -> Call {
    Call { clip, rate }
}

fn speed(t: f64, dur: f64, rate: f64, tout: f64) -> Fx {
    Fx {
        kind: "speed".into(),
        t,
        dur,
        rate,
        tout,
        ..Default::default()
    }
}

/// S1: one message for the entire cut: footage first, then each clip, a captioned clip promising it runs at 1.
#[test]
fn f3_10_s1_one_call_over_the_whole_cut() {
    // P.policy.speedGapSeconds; params' `num` drops the `.0`, so §10's 4.0 is spelled "4".
    assert_eq!(pass::GAP_SECONDS, 4.0);
    let gap = row("P.policy.speedGapSeconds");
    assert_eq!(gap.spelled, "4");
    assert_eq!(gap.from, "cut_speed_pass::GAP_SECONDS");
    assert_eq!(
        params::family("P.policy.speedGapSeconds"),
        params::Family::Policy
    );

    let clips = five_clips();
    // The footage total is the clips' own seconds, before any rate shortens them: 5 × 10.0.
    assert_close(
        "five clips of ten seconds",
        pass::footage_total(&clips),
        50.0,
    );

    let text = crate::common::speed_brief(&clips);
    // The footage line first ("longer dull stretch → higher rate" needs a denominator), then §F3.9's clip header.
    assert!(
        text.starts_with(&format!(
            "{}\n\n",
            naivepost::clip_pass_ask::footage_line(50.0, 5)
        )),
        "{text}"
    );
    let at = text
        .find(cut_captions::CLIPS_HEADER)
        .expect("the header opens the clip list");
    let first_clip = text.find("CLIP 1:").expect("the first clip");
    assert!(at < first_clip, "{text}: a clip line precedes the header");
    let lines: Vec<&str> = text.lines().skip(2).take(6).collect();
    assert_eq!(
        lines,
        [
            cut_captions::CLIPS_HEADER,
            "CLIP 1: 10.0 s long",
            "CLIP 2: 10.0 s long",
            "CLIP 3: 10.0 s long",
            "CLIP 4: 10.0 s long",
            "CLIP 5: 10.0 s long",
        ]
    );

    let mut captioned = five_clips();
    captioned.add_caption(1, 1.0, 3.0, "first line");
    captioned.add_caption(1, 4.0, 6.0, "second line");
    let shown = crate::common::speed_brief(&captioned);
    assert!(
        shown.contains("CLIP 1: 10.0 s long, 2 caption(s) -- runs at 1"),
        "{shown}"
    );
    // The count is per clip, not a summary line.
    assert!(shown.contains("\nCLIP 2: 10.0 s long\n"), "{shown}");
}

/// S2: the refusal is about that call, not the reply: the clip keeps its speed while the rest of the answer lands.
#[test]
fn f3_10_s2_a_captioned_clip_is_refused_not_dropped() {
    let mut clips = five_clips();
    clips.add_caption(2, 1.0, 4.0, "words on screen");

    let reply = pass::place(&clips, &[call(2, 4.0)]);
    assert_eq!(
        reply.fault, None,
        "a refusal is not a fault: nothing here asks for a retry"
    );
    assert!(
        reply.effects.is_empty(),
        "a refusal places nothing: {:?}",
        reply.effects
    );
    let Answer::Refused(reason) = &reply.answers[0] else {
        panic!(
            "a fast rate over captions was not refused: {:?}",
            reply.answers[0]
        );
    };
    // §3.7's tool's own sentence, said back rather than paraphrased.
    assert!(reason.contains("cannot be sped up"), "{reason}");
    assert!(reason.contains("clip 2"), "{reason}");

    // Unlike F3.9, where a clip outside the batch throws the whole answer away.
    let mixed = pass::place(&clips, &[call(2, 4.0), call(1, 2.0)]);
    assert_eq!(mixed.fault, None);
    assert_eq!(mixed.effects.len(), 1, "{:?}", mixed.effects);
    assert_eq!(
        mixed.effects[0].t, 0.0,
        "the effect that survived is clip 1's"
    );
    assert!(matches!(mixed.answers[0], Answer::Refused(_)));
    assert!(matches!(mixed.answers[1], Answer::Placed(_)));

    // Only the fast half is refused: slow motion over words is on screen longer.
    let slow = pass::place(&clips, &[call(2, 0.5)]);
    assert!(
        matches!(slow.answers[0], Answer::Placed(_)),
        "{:?}",
        slow.answers[0]
    );
    assert_eq!(slow.effects.len(), 1);
    assert_close("the asked-for slow rate stands", slow.effects[0].rate, 0.5);

    assert!(crate::common::speed_brief(&clips)
        .contains("CLIP 2: 10.0 s long, 1 caption(s) -- runs at 1"));
}

/// S3: a rate that is the footage's own speed, or none sent, is silence: no effect, no refusal.
#[test]
fn f3_10_s3_a_rate_near_1_is_ignored() {
    // effects.neutralRateTolerance: a hundredth either side of 1 is rounding from a model that meant "leave it".
    assert_eq!(pass::NEUTRAL_TOLERANCE, 0.01);
    assert!(pass::is_neutral(1.0));
    assert!(pass::is_neutral(1.0 - 0.005), "just under");
    assert!(pass::is_neutral(1.0 + 0.005), "just over");
    assert!(!pass::is_neutral(1.02));
    assert!(!pass::is_neutral(0.98));
    assert!(!pass::is_neutral(0.0));

    let clips = five_clips();
    let reply = pass::place(&clips, &[call(1, 1.0), call(2, 1.004)]);
    assert!(reply.fault.is_none());
    assert!(reply.effects.is_empty(), "{:?}", reply.effects);
    assert!(
        reply.answers.iter().all(|a| *a == Answer::Ignored),
        "{:?}",
        reply.answers
    );

    // An omitted JSON number arrives as 0: read as a freeze it would hand a still to every reply that forgot a speed.
    let omitted = pass::place(&clips, &[call(3, 0.0)]);
    assert!(omitted.effects.is_empty(), "{:?}", omitted.effects);
    assert_eq!(omitted.answers, vec![Answer::Ignored]);
    assert!(
        !omitted.effects.iter().any(|fx| fx.rate == 0.0),
        "an omitted rate must not become a stop"
    );

    // §10 gives these no `P.` row, so they carry the bare prefix of the rule that reads them.
    let ramp = row("effects.proposedRampSeconds");
    assert_eq!(ramp.spelled, "1");
    assert_eq!(ramp.from, "cut_speed_pass::PROPOSED_RAMP_SECONDS");
    let neutral = row("effects.neutralRateTolerance");
    assert_eq!(neutral.spelled, "0.01");
    assert_eq!(neutral.from, "cut_speed_pass::NEUTRAL_TOLERANCE");
    assert_eq!(
        params::family("effects.neutralRateTolerance"),
        params::Family::Other
    );
}

/// S4: a proposed speed covers its clip's whole span, with only the ramps F3.3 can build, at the clamped rate.
#[test]
fn f3_10_s4_the_effect_is_the_clip_and_the_ramp_may_be_refused_by_arithmetic() {
    // Positions the caller supplies, not a sum of lengths.
    let clips = Clips::new(&[(1, 60.0, 10.0), (2, 70.0, 30.0)]);
    let reply = pass::place(&clips, &[call(2, 2.0)]);
    assert_eq!(reply.effects.len(), 1);
    let fx = &reply.effects[0];
    assert_eq!(fx.kind, "speed");
    assert_close("the clip's own session second", fx.t, 70.0);
    assert_close("the clip's whole span", fx.dur, 30.0);

    // d = 30 asks min(1, 7.5) = 1.0 each way; at ×2 the least stair is P.eng.rampStepSeconds · √2 ≈ 0.85 < 1.0.
    let (trans, tout) = pass::ramp(2.0, 30.0);
    assert_close("a ×2 run ramps in for a second", trans, 1.0);
    assert_close("and out for the same", tout, 1.0);
    assert_close("the placed effect carries them", fx.trans, 1.0);
    assert_close("both edges alike", fx.tout, 1.0);

    // At ×4 the least stair is 0.6 · √4 = 1.2 s > min(1, d/4), so no proposed ×4 speed gets a ramp.
    assert!((pass::ramp(4.0, 30.0)).0 == 0.0);
    assert!((pass::ramp(4.0, 30.0)).1 == 0.0);
    // d/4 = 0.5 at ×2 does not clear 0.85: a hard change of speed.
    assert!((pass::ramp(2.0, 2.0)).0 == 0.0);

    // The rate stored is the one §3.7 clamps to (P.policy.maxSpeedRate ×4): 2.5 s on screen, the seconds rendered.
    let fast = pass::place(&clips, &[call(1, 100.0)]);
    assert_eq!(fast.effects.len(), 1);
    assert_close(
        "the clamp moved it to the ceiling",
        fast.effects[0].rate,
        4.0,
    );
    // At ×4 no proposed ramp is affordable, so a clamped speed arrives with hard edges.
    assert_close("no ramp at that rate", fast.effects[0].trans, 0.0);
    assert_close("neither way", fast.effects[0].tout, 0.0);

    // The same record ⏩ Speed writes by hand (§F3.3): no box and no words.
    assert_eq!((fx.cx, fx.cy, fx.hf, fx.wf), (None, None, None, None));
    assert_eq!(fx.text, "");
    assert_eq!(fx.ease, "");
}

/// S4: the island of normal speed between two same-rate runs is a hiccup; exactly four seconds stays two runs.
#[test]
fn f3_10_s5_same_rate_stretches_nearer_than_the_gap_merge() {
    // Gap 2.0 < 4.0: one stretch from 0.0 to 22.0, with the later stretch's fade out.
    let merged = pass::merge(&[speed(0.0, 10.0, 2.0, 0.5), speed(12.0, 10.0, 2.0, 0.75)]);
    assert_eq!(merged.len(), 1, "{merged:?}");
    assert_close("the run starts at the first", merged[0].t, 0.0);
    assert_close("and ends where the later one does", merged[0].dur, 22.0);
    assert_close("the fade out is the later stretch's", merged[0].tout, 0.75);
    assert_close("one rate still", merged[0].rate, 2.0);

    // Exactly the gap does not merge: `nearer than` is `<`.
    let exact = pass::merge(&[speed(0.0, 10.0, 2.0, 0.5), speed(14.0, 10.0, 2.0, 0.5)]);
    assert_eq!(exact.len(), 2, "{exact:?}");

    let hair = pass::merge(&[
        speed(0.0, 10.0, 2.0, 0.5),
        speed(14.0000000001, 10.0, 2.0, 0.5),
    ]);
    assert_eq!(hair.len(), 2, "{hair:?}");

    // Merging two rates would silently pick one for the second stretch.
    let rates = pass::merge(&[speed(0.0, 10.0, 2.0, 0.5), speed(12.0, 10.0, 4.0, 0.5)]);
    assert_eq!(rates.len(), 2, "{rates:?}");

    // Out of order input is still one run; what is not a speed survives untouched and in its order.
    let text = Fx {
        kind: "text".into(),
        t: 5.0,
        dur: 2.0,
        text: "words".into(),
        ..Default::default()
    };
    let mixed = pass::merge(&[
        speed(12.0, 10.0, 2.0, 0.75),
        text.clone(),
        speed(0.0, 10.0, 2.0, 0.5),
    ]);
    assert_eq!(mixed.len(), 2, "{mixed:?}");
    assert_close("the two runs folded", mixed[0].dur, 22.0);
    assert_eq!(
        mixed[1], text,
        "the caption came back changed: {:?}",
        mixed[1]
    );
    assert_eq!((mixed[1].kind.as_str(), mixed[1].t), ("text", 5.0));

    assert!(pass::merge(&[]).is_empty());
}

/// S5: both lines with an em dash (U+2014), unlike F3.9's `--`; a failed pass is survivable as every clip plays at 1.
#[test]
fn f3_10_s6_the_two_lines_and_the_two_round_budget() {
    let clips = five_clips();

    // Clips 2 and 3 at ×2: 40.0 s of video from 50.0 s of footage; tools::mm_ss pads (`00:40`).
    let reply = pass::place(&clips, &[call(2, 2.0), call(3, 2.0)]);
    assert_eq!(
        reply.effects.len(),
        1,
        "the two runs are nearer than the gap, so they merge"
    );
    assert_eq!(
        pass::runs_fast(&clips, &reply.effects, pass::footage_total(&clips)),
        format!(
            ">>> speed: 2 clip(s) run fast \u{2014} {} of video from {} of footage",
            "00:40", "00:50"
        )
    );
    let line = pass::runs_fast(&clips, &reply.effects, pass::footage_total(&clips));
    assert!(line.contains('\u{2014}'), "{line}: no em dash");
    assert!(
        !line.contains("--"),
        "{line}: this line's break is an em dash, not --"
    );
    // N counts clips: the merged pair is two.
    assert!(line.starts_with(">>> speed: 2 clip(s) run fast"), "{line}");

    // A reply proposing nothing still prints its line, at zero.
    let none = pass::place(&clips, &[call(1, 1.0)]);
    assert!(none.fault.is_none(), "an empty answer is not a fault");
    assert!(none.effects.is_empty());
    assert_eq!(
        pass::runs_fast(&clips, &none.effects, pass::footage_total(&clips)),
        ">>> speed: 0 clip(s) run fast \u{2014} 00:50 of video from 00:50 of footage"
    );

    assert_eq!(
        pass::no_answer(),
        "!!! speed: no usable answer \u{2014} every clip plays at 1"
    );
    assert!(!pass::no_answer().contains("--"), "{}", pass::no_answer());

    // Two rounds, read through F3.9's budget: one attempt made owes a retry, two do not.
    assert!(cut_captions::retries(1));
    assert!(!cut_captions::retries(2));
    assert_eq!(pass::rejected("bad json"), ">>> speed rejected: bad json");

    // A clip nobody gave: unusable, retried once, then dropped with one line and the cut left at 1.
    let hopeless = [call(9, 2.0)];
    let mut log: Vec<String> = Vec::new();
    let effects: Vec<Fx>;
    let mut runs = 0u32;
    loop {
        runs += 1;
        let reply = pass::place(&clips, &hopeless);
        assert_eq!(
            reply.fault,
            Some("clip 9 is not one of the clips given (1 to 5)".to_string()),
            "the refusal names the whole cut's range"
        );
        assert!(reply.effects.is_empty(), "an unusable reply places nothing");
        // `retries` counts attempts made, so the second rejection is reported by the giving-up line.
        if cut_captions::retries(runs) {
            log.push(pass::rejected(reply.fault.as_deref().unwrap()));
            continue;
        }
        log.push(pass::no_answer());
        effects = reply.effects;
        break;
    }
    assert_eq!(runs, 2, "two rounds and no more");
    assert_eq!(
        log,
        vec![
            pass::rejected("clip 9 is not one of the clips given (1 to 5)"),
            pass::no_answer()
        ]
    );
    assert!(effects.is_empty(), "every clip plays at 1: {effects:?}");
}
