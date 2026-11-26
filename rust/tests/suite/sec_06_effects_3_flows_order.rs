//! §06-effects §3 Flows: the three post-cut passes run after the cut in §3's order, only where the policy says,
//! and each answer reaches the app as a tool round or as the one JSON reply. No window, no socket.

use naivepost::clip_rules_tools_leg::{self, Run};
use naivepost::cut_suggest_passes;
use naivepost::policy::Pass;
use naivepost::project::{Field, Origin, Policy};
use naivepost::roles::Job;
use naivepost::tool_loop::{self, Turn};
use naivepost::tools::clips::Clips;
use naivepost::tools::Tool;
use naivepost::{captions_ask, cut_speed_pass, effects_ask, speeds_ask, tools};

use crate::common;

/// A policy with the three pass switches set as named. Everything else keeps its default.
fn policy(captions: bool, speeds: bool, decorations: bool) -> Policy {
    let field = |value: bool| Field {
        value,
        origin: Origin::Default,
        because: None,
    };
    Policy {
        captions_pass: field(captions),
        speed_pass: field(speeds),
        decorations_pass: field(decorations),
        ..Policy::default()
    }
}

/// Three 10 s clips starting at zero: a caption is an offset inside its clip (§F3.9).
fn batch() -> Clips {
    clip_rules_tools_leg::batch_of(&[(1, 10.0), (2, 10.0), (3, 10.0)])
}

/// The three §3.7 job tools, exactly as the catalogue offers them.
fn offered() -> Vec<Tool> {
    tools::offered(Job::ClipRules)
}

/// Run one ask through the program's own loop with its answer already in hand.
fn run_with(first: Turn, batch: &mut Clips) -> Run {
    clip_rules_tools_leg::run_over_batch_from(
        "captions",
        &first,
        Vec::new(),
        &offered(),
        batch,
        &mut |_, _| {
            Ok(Turn {
                content: String::new(),
                calls: vec![],
                finish: true,
            })
        },
    )
}

/// §3's order (F3.9 captions, F3.10 speeds, F3.11 decorations), between a passing `finish_cut` and the walk-back.
#[test]
fn sec_06_effects_3_flows_s1_the_three_passes_run_after_the_cut_in_the_spec_order() {
    let all_on = policy(true, true, true);
    assert_eq!(
        cut_suggest_passes::order(&all_on),
        vec![Pass::Captions, Pass::Speeds, Pass::Decorations],
        "§3's own order: captions, then speeds, then decorations"
    );
    assert!(naivepost::policy::pass_runs(&all_on, Pass::Captions));
    assert!(naivepost::policy::pass_runs(&all_on, Pass::Speeds));
    assert!(naivepost::policy::pass_runs(&all_on, Pass::Decorations));
}

/// All eight switch combinations: an off pass is absent from the order, never present-and-refused (F2.14).
#[test]
fn sec_06_effects_3_flows_s1_a_pass_the_policy_switched_off_is_never_dialed() {
    for (captions, speeds, decorations) in all_threes() {
        let order = cut_suggest_passes::order(&policy(captions, speeds, decorations));
        let expected = [
            (captions, Pass::Captions),
            (speeds, Pass::Speeds),
            (decorations, Pass::Decorations),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, pass)| pass)
        .collect::<Vec<_>>();
        assert_eq!(
            order, expected,
            "switches ({captions}, {speeds}, {decorations}) must dial exactly {expected:?}"
        );
        for (on, pass) in [
            (captions, Pass::Captions),
            (speeds, Pass::Speeds),
            (decorations, Pass::Decorations),
        ] {
            if !on {
                assert!(
                    !order.contains(&pass),
                    "{pass:?} is off but was ordered anyway"
                );
            }
        }
    }
    // Nothing on: an empty order, for which `run_after_cut` logs nothing.
    assert!(cut_suggest_passes::order(&policy(false, false, false)).is_empty());
}

fn all_threes() -> Vec<(bool, bool, bool)> {
    let mut out = Vec::new();
    for a in [true, false] {
        for b in [true, false] {
            for c in [true, false] {
                out.push((a, b, c));
            }
        }
    }
    out
}

/// `order`, not the doors' grey-out predicate, decides whether a pass's endpoint is dialled at all.
#[test]
fn sec_06_effects_3_flows_s1_the_order_filter_is_not_the_buttons_grey_out() {
    let no_captions = policy(false, true, true);
    assert!(
        !cut_suggest_passes::order(&no_captions).contains(&Pass::Captions),
        "the captions pass is not asked, whatever the widget does"
    );
    assert!(!naivepost::policy::pass_runs(&no_captions, Pass::Captions));
    assert!(naivepost::policy::pass_runs(&no_captions, Pass::Speeds));
    // Dropping one pass keeps the other two in their order.
    assert_eq!(
        cut_suggest_passes::order(&no_captions),
        vec![Pass::Speeds, Pass::Decorations]
    );
}

/// §3: the one JSON reply and the rewrite's tool shapes give one verdict, written into the same `Clips` batch.
#[test]
fn sec_06_effects_3_flows_s2_a_tool_call_round_and_one_json_reply_place_the_same_captions() {
    let args = r#"{"clip":1,"start":0.4,"end":2.2,"text":"a caption said once"}"#;
    // Shape 1, the rewrite's tool round: add_caption, then finish.
    let mut via_tools = batch();
    let run = run_with(
        Turn {
            content: String::new(),
            calls: vec![
                common::call("add_caption", args),
                common::call("finish", "{}"),
            ],
            finish: false,
        },
        &mut via_tools,
    );
    assert!(
        run.run.outcome != naivepost::tool_loop::Outcome::Exhausted,
        "an answer that called finish is a finished run"
    );
    let placed = via_tools.captions_of(1).to_vec();
    assert_eq!(placed.len(), 1, "the call placed one caption");
    assert_eq!(
        placed[0].span,
        (0.4, 2.2),
        "offsets inside the clip, as sent"
    );
    assert_eq!(placed[0].text, "a caption said once");

    // Shape 2, the one JSON reply.
    let prose =
        r#"{"clips":[{"i":1,"fx":[{"start":0.4,"end":2.2,"text":"a caption said once"}]}]}"#;
    let calls = captions_ask::parse_captions(prose).expect("the prose document parses");
    assert_eq!(calls.len(), 1);
    let mut via_prose = batch();
    let read = captions_ask::call_of_args(&serde_json::json!({
        "clip": calls[0].clip, "start": calls[0].start, "end": calls[0].end, "text": calls[0].text
    }))
    .expect("the parsed entry reads back as a call");
    via_prose.add_caption(read.clip, read.start, read.end, &read.text);
    assert_eq!(
        via_prose.captions_of(1).to_vec(),
        placed,
        "one answer, two shapes: the caption is identical either way"
    );
    let direct =
        captions_ask::call_of_args(&serde_json::from_str::<serde_json::Value>(args).unwrap())
            .expect("the call's args read as a caption");
    assert_eq!(
        (direct.clip, direct.start, direct.end, direct.text.as_str()),
        (1, 0.4, 2.2, "a caption said once")
    );
}

/// The speed and decoration tools answer through the dispatcher; a malformed call is a correctable `{"error": …}`.
#[test]
fn sec_06_effects_3_flows_s2_the_speed_and_decoration_tools_answer_their_own_work() {
    let mut via_tools = batch();
    run_with(
        Turn {
            content: String::new(),
            calls: vec![
                common::call("set_clip_speed", r#"{"clip":2,"rate":2.0}"#),
                common::call("finish", "{}"),
            ],
            finish: false,
        },
        &mut via_tools,
    );
    let speeds = speeds_ask::parse_speeds(r#"{"speeds":[{"clip":2,"rate":2.0}]}"#);
    assert_eq!(speeds.len(), 1, "the prose shape parses one rate");
    assert_eq!(speeds[0], cut_speed_pass::Call { clip: 2, rate: 2.0 });
    let mut via_prose = batch();
    via_prose.set_clip_speed(speeds[0].clip, speeds[0].rate);
    let applied = |clips: &Clips| {
        clips
            .clips()
            .iter()
            .map(|c| (c.n, c.rate))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        applied(&via_prose),
        applied(&via_tools),
        "one rate, two shapes, one batch state"
    );

    let mut fx_tools = batch();
    run_with(
        Turn {
            content: String::new(),
            calls: vec![
                common::call(
                    "add_effect",
                    r#"{"clip":1,"kind":"zoom","start":1.0,"end":3.0}"#,
                ),
                common::call(
                    "add_effect",
                    r#"{"clip":3,"kind":"volume","start":0.0,"end":4.0,"gain":0.5}"#,
                ),
                common::call("finish", "{}"),
            ],
            finish: false,
        },
        &mut fx_tools,
    );
    let prose_fx = r#"{"fx":[{"clip":1,"kind":"zoom","start":1.0,"end":3.0},{"clip":3,"kind":"volume","start":0.0,"end":4.0,"gain":0.5}]}"#;
    let calls = effects_ask::parse_effects(prose_fx);
    assert_eq!(calls.len(), 2, "both prose entries parse");
    let direct = effects_ask::call_of_args(
        &serde_json::from_str::<serde_json::Value>(
            r#"{"clip":1,"kind":"zoom","start":1.0,"end":3.0}"#,
        )
        .unwrap(),
    )
    .expect("the call's args read as a decoration");
    assert_eq!(
        direct, calls[0],
        "the tool shape and the prose shape decide one way"
    );

    // A call with no arguments is refused in words (§2 S6 sends this back to the model).
    for bare in ["add_caption", "set_clip_speed", "add_effect"] {
        let answer = clip_rules_tools_leg::answer(&common::call(bare, "{}"), &mut batch());
        assert!(
            answer.starts_with("{\"error\""),
            "{bare} with no arguments must answer with the tool's error shape: {answer}"
        );
    }
    let unknown =
        clip_rules_tools_leg::answer(&common::call("paint_the_picture", "{}"), &mut batch());
    assert!(
        unknown.contains("is not one of this job's tools"),
        "{unknown}"
    );
}

/// The round lines come from a real loop, and an answer that parsed needs no second ask.
#[test]
fn sec_06_effects_3_flows_s2_a_prose_answer_is_not_asked_again_as_a_tool_round() {
    // The first turn answers in prose and calls `finish`: one request, no second dial.
    let asked = std::cell::Cell::new(0usize);
    let mut clips = batch();
    let run = clip_rules_tools_leg::run_over_batch_from(
        "captions",
        &Turn {
            content: r#"{"clips":[]}"#.to_string(),
            calls: vec![common::call("finish", "{}")],
            finish: true,
        },
        Vec::new(),
        &offered(),
        &mut clips,
        &mut |_, _| {
            asked.set(asked.get() + 1);
            Ok(tool_loop::Turn {
                content: String::new(),
                calls: vec![],
                finish: true,
            })
        },
    );
    assert_eq!(
        asked.get(),
        0,
        "a finished prose answer is the whole answer: no second request went out"
    );
    assert_eq!(run.rounds.len(), 1, "one request, one §7 section");
    assert_eq!(
        run.rounds
            .iter()
            .flat_map(|round| round.turn.calls.iter())
            .filter(|call| offered().iter().any(|tool| tool.name() == call.name))
            .map(|c| c.name.clone())
            .collect::<Vec<_>>(),
        vec!["finish".to_string()],
        "the only call was `finish`, which is the end of the flow, not the pass's work"
    );

    // A prose answer that never called `finish` gets one nudge, not a re-ask.
    let mut nudged = 0usize;
    let mut nudged_batch = batch();
    let nudge_run = clip_rules_tools_leg::run_over_batch_from(
        "captions",
        &Turn {
            content: r#"{"clips":[]}"#.to_string(),
            calls: vec![],
            finish: false,
        },
        Vec::new(),
        &offered(),
        &mut nudged_batch,
        &mut |_, _| {
            nudged += 1;
            Ok(Turn {
                content: String::new(),
                calls: vec![common::call("finish", "{}")],
                finish: true,
            })
        },
    );
    assert_eq!(
        nudged, 1,
        "an unfinished prose answer costs one nudge round, no more: {nudged}"
    );
    assert!(
        nudge_run
            .run
            .logs
            .iter()
            .any(|line| line.contains("Call finish when you are done")),
        "the nudge is said, not silently assumed: {:?}",
        nudge_run.run.logs
    );

    // A round that called a tool costs exactly one further ask, and its round line is said.
    let mut asked2 = 0usize;
    let mut fx_batch = batch();
    let run2 = clip_rules_tools_leg::run_over_batch_from(
        "captions",
        &Turn {
            content: String::new(),
            calls: vec![common::call(
                "add_caption",
                r#"{"clip":1,"start":0.5,"end":3.0,"text":"one"}"#,
            )],
            finish: false,
        },
        Vec::new(),
        &offered(),
        &mut fx_batch,
        &mut |_, _| {
            asked2 += 1;
            Ok(Turn {
                content: String::new(),
                calls: vec![],
                finish: true,
            })
        },
    );
    assert_eq!(asked2, 1, "the call needed one more round to be finished");
    assert!(
        run2.run.logs.iter().any(|line| line.contains("round 1 of")),
        "the round that called is logged with its number: {:?}",
        run2.run.logs
    );
    assert_eq!(
        fx_batch.captions_of(1).len(),
        1,
        "and its caption is in the batch"
    );
}

/// The three passes share one answering door, so a call and a prose answer cannot drift.
#[test]
fn sec_06_effects_3_flows_s2_one_door_answers_both_shapes() {
    // A call for a clip outside the batch is §3.1's error naming the batch size.
    let outside = clip_rules_tools_leg::answer(
        &common::call(
            "add_caption",
            r#"{"clip":9,"start":0.0,"end":2.0,"text":"x"}"#,
        ),
        &mut batch(),
    );
    assert!(outside.contains("clip 9 is not in this batch"), "{outside}");
    assert!(
        outside.contains("3 clip(s)"),
        "and it says how big the batch was: {outside}"
    );
}
