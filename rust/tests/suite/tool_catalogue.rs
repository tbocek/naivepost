//! §02-services §3 directive B: the cut pass's five tools (§3.6) and the clips pass's four (§3.7), checked on the
//! JSON they answer. Fixtures use target 0 (no window, count floor one) unless the test is about the target.

use naivepost::tools::clips::{Clips, CAPTION_MIN_SECONDS, DEFAULT_ZOOM_BOX, FADE_SECONDS, KINDS};
use naivepost::tools::cutpass::{
    self, Plan, MAX_RATE, MIN_CLIP_SECONDS, MIN_SCENE_SECONDS, SHORT_TARGET_SECONDS,
};

fn error(reply: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(reply).expect("a tool always answers JSON");
    value["error"]
        .as_str()
        .expect("a refusal is an error, never a silent ok")
        .to_string()
}

/// `tools::ok` serialises it bare — no `{"ok": …}` wrapper on the wire.
fn ok(reply: &str) -> serde_json::Value {
    let value: serde_json::Value = serde_json::from_str(reply).expect("a tool always answers JSON");
    assert!(value["error"].is_null(), "refused: {reply}");
    value
}

/// Compared as floats: `Value` has no `PartialEq<f64>`.
fn pair(value: &serde_json::Value) -> (f64, f64) {
    (
        value[0].as_f64().expect("a pair"),
        value[1].as_f64().expect("a pair"),
    )
}

fn num(value: &serde_json::Value, key: &str) -> f64 {
    value[key]
        .as_f64()
        .unwrap_or_else(|| panic!("{key} is not a number in {value}"))
}

const SESSION: f64 = 720.0;
const TARGET: f64 = 360.0;

/// Not `plan`: most tests bind a variable called `plan`, which would shadow this function.
fn a_plan() -> Plan {
    Plan::new(SESSION, 0.0)
}

/// Under `MIN_CLIP_SECONDS` on screen even at `MAX_RATE`, yet over the minimum scene `add_segment` reports on.
fn clampable() -> f64 {
    (MIN_SCENE_SECONDS + MIN_CLIP_SECONDS * MAX_RATE) / 2.0
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_add_segment_reports_what_the_segment_became(
) {
    let mut plan = a_plan();
    let placed = ok(&plan.add_segment(60.0, 150.0, "the demo starts here"));
    assert_eq!(pair(&placed["span"]), (60.0, 150.0));
    assert_eq!(pair(&placed["moved"]), (0.0, 0.0));
    assert_eq!(num(&placed, "seconds"), 90.0);
    assert_eq!(num(&placed, "mark_seconds"), 0.0);
    assert_eq!(placed["survives_min_scene"], serde_json::json!(true));

    // The model chooses one segment at a time and cannot add up what it already asked for.
    assert_eq!(num(&placed, "footage"), 90.0);
    assert_eq!(pair(&placed["window"]), (0.0, 0.0));

    // Kept in timeline order, not arrival order: `remove_segment` names segments by their start.
    ok(&plan.add_segment(0.0, 45.0, "cold open"));
    let starts: Vec<f64> = plan.segments().iter().map(|s| s.start).collect();
    assert_eq!(starts, vec![0.0, 60.0]);
    assert_eq!(plan.segments()[1].why, "the demo starts here");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s2_add_segment_refuses_a_range_with_no_footage(
) {
    let mut plan = Plan::new(100.0, 0.0);
    let problem = error(&plan.add_segment(90.0, 120.0, "later"));
    assert!(problem.contains("02:00 is past the end"), "{problem}");
    assert!(problem.contains("runs to 01:40"), "{problem}");

    let problem = error(&plan.add_segment(80.0, 20.0, "backwards"));
    assert!(
        problem.contains("ends at 00:20 and starts at 01:20"),
        "{problem}"
    );
    assert!(plan.segments().is_empty(), "a refusal adds nothing");

    // No footage under an edge: no segment's length is spent on seconds nobody filmed.
    let mut gapped = a_plan().with_gaps(vec![(200.0, 400.0)], vec![]);
    let problem = error(&gapped.add_segment(190.0, 260.0, "across the gap"));
    assert!(problem.contains("no footage under it"), "{problem}");
    assert!(problem.contains("a gap from 03:20 to 06:40"), "{problem}");
    assert!(!gapped
        .add_segment(400.0, 500.0, "after")
        .contains("\"error\""));
    let problem = error(&gapped.add_segment(100.0, 700.0, "all of it"));
    assert!(problem.contains("no footage under it"), "{problem}");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s3_a_refusal_quotes_the_model_s_own_seconds(
) {
    let mut plan = a_plan();
    ok(&plan.add_segment(100.0, 200.0, "first"));
    let problem = error(&plan.add_segment(150.0, 260.0, "second"));
    assert!(problem.contains("overlaps"), "{problem}");
    assert!(
        problem.contains("already added at 01:40 to 03:20"),
        "{problem}"
    );

    // Touching is not overlapping: this pass joins takes, and a cut lands on a frame.
    assert!(!plan
        .add_segment(200.0, 300.0, "third")
        .contains("\"error\""));
    assert_eq!(plan.segments().len(), 2);

    // Past an hour the minutes keep counting: 02:05 would not say where the second hour is.
    assert_eq!(naivepost::tools::mm_ss(3725.0), "62:05");
    let problem = error(&Plan::new(100.0, 0.0).add_segment(400.0, 500.0, "past the end"));
    assert!(problem.contains("08:20 is past the end"), "{problem}");
    assert_eq!(naivepost::tools::mm_ss(-3.0), "00:00");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s4_a_short_segment_is_accepted_and_reported(
) {
    let mut plan = a_plan();
    // Refused by `finish_cut`, not `add_segment`: being told it is short teaches more than a rejection.
    let short = MIN_SCENE_SECONDS / 2.0;
    let placed = ok(&plan.add_segment(10.0, 10.0 + short, "a flicker"));
    assert_eq!(pair(&placed["span"]), (10.0, 10.0 + short));
    assert_eq!(placed["survives_min_scene"], serde_json::json!(false));

    // Exactly at the bound survives: it is a floor.
    let placed = ok(&plan.add_segment(100.0, 100.0 + MIN_SCENE_SECONDS, "one beat"));
    assert_eq!(placed["survives_min_scene"], serde_json::json!(true));

    let problem = error(&plan.finish_cut());
    assert!(problem.contains("runs 0.5 s on screen"), "{problem}");
    assert!(
        problem.contains("shortest stretch this cut keeps"),
        "{problem}"
    );
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s5_set_speed_clamps_and_always_says_why() {
    let mut plan = a_plan();
    ok(&plan.add_segment(0.0, 120.0, "a beat"));
    // P.policy.maxSpeedRate.
    let reply = ok(&plan.set_speed(0.0, MAX_RATE * 2.0));
    assert_eq!(num(&reply, "applied"), MAX_RATE);
    assert!(
        reply["reason"].as_str().unwrap().contains("fastest"),
        "{}",
        reply["reason"]
    );

    let seconds = clampable();
    assert!(
        seconds >= MIN_SCENE_SECONDS && seconds / MAX_RATE < MIN_CLIP_SECONDS,
        "fixture must survive the scene and trip the clamp: {seconds}"
    );
    let mut brief = a_plan();
    ok(&brief.add_segment(0.0, seconds, "short"));
    let reply = ok(&brief.set_speed(0.0, MAX_RATE));
    assert!(
        (num(&reply, "applied") - seconds / MIN_CLIP_SECONDS).abs() < 1e-9,
        "{reply}"
    );
    assert!(num(&reply, "on_screen") >= MIN_CLIP_SECONDS - 1e-9);
    assert!(
        reply["reason"].as_str().unwrap().contains("shortest clip"),
        "{}",
        reply["reason"]
    );

    // Slowing down lengthens footage, so the shortest-clip floor cannot bite.
    for rate in [1.0, 0.9, 0.5] {
        let reply = ok(&plan.set_speed(0.0, rate));
        assert_eq!(num(&reply, "applied"), rate);
        assert!(reply["reason"].is_null(), "{reply}");
    }

    let problem = error(&plan.set_speed(SESSION - 60.0, 2.0));
    assert!(problem.contains("no segment starting at"), "{problem}");
    assert!(problem.contains("the cut holds 1 segment(s)"), "{problem}");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s6_remove_segment_names_a_segment_by_its_start(
) {
    // A minute apart, so starts matched within the snap tolerance cannot be confused.
    let six = |mut plan: Plan| -> Plan {
        for index in 0..6u32 {
            let start = index as f64 * 60.0;
            ok(&plan.add_segment(start, start + 50.0, "a beat"));
        }
        plan
    };
    let mut plan = six(a_plan());
    let removed = ok(&plan.remove_segment(120.0));
    assert_eq!(
        (num(&removed, "start"), num(&removed, "end")),
        (120.0, 170.0)
    );
    assert_eq!(removed["segments_left"], 5);

    let problem = error(&plan.remove_segment(120.0));
    assert!(problem.contains("no segment starting at"), "{problem}");
    assert!(problem.contains("the cut holds 5 segment(s)"), "{problem}");

    // Farthest-first, so no earlier start is asked for twice.
    let mut empty = six(a_plan());
    for index in (0..6u32).rev() {
        ok(&empty.remove_segment(index as f64 * 60.0));
    }
    let problem = error(&empty.remove_segment(0.0));
    assert!(problem.contains("nothing yet"), "{problem}");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s7_cut_status_and_finish_cut_are_one_reading(
) {
    let mut built = a_plan();
    for index in 0..6u32 {
        let start = index as f64 * 100.0;
        ok(&built.add_segment(start, start + 90.0, "a beat"));
    }
    let reading = built.status();
    assert_eq!(reading.segments, 6);
    assert!((reading.footage - 6.0 * 90.0).abs() < 1e-9);

    let status = ok(&built.status_json());
    assert_eq!(num(&status, "footage"), reading.footage);
    assert_eq!(pair(&status["window"]), reading.window);
    assert_eq!(status["segments"], reading.segments as u64);
    assert_eq!(status["min_segments"], reading.min_segments as u64);
    assert_eq!(status["max_segments"], reading.max_segments as u64);

    let finished = ok(&built.finish_cut());
    assert_eq!(num(&finished, "footage"), reading.footage);

    let problem = error(&a_plan().finish_cut());
    assert!(problem.contains("0 segments is under the"), "{problem}");
    // With nothing kept there is nothing still to come out.
    let status = ok(&a_plan().status_json());
    assert_eq!(num(&status, "marks_pending"), 0.0);
    assert_eq!(num(&status, "dead_air_pending"), 0.0);
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s8_the_window_and_the_counts_follow_the_parameters(
) {
    // P.machine.footageWindow: ×[0.6, 1.2] up to a short target, else ×[0.6, 1.5]; the ceiling × maxSpeedRate.
    let (low, high) = cutpass::footage_window(SHORT_TARGET_SECONDS);
    assert_eq!(
        (low, high),
        (
            SHORT_TARGET_SECONDS * 0.6,
            SHORT_TARGET_SECONDS * 1.2 * MAX_RATE
        )
    );
    let (low, high) = cutpass::footage_window(TARGET);
    assert_eq!((low, high), (TARGET * 0.6, TARGET * 1.5 * MAX_RATE));
    assert_eq!(cutpass::footage_window(0.0), (0.0, 0.0));

    // P.machine.suggestMinSegments = min(1 + ⌊target/30⌋, 4).
    assert_eq!(cutpass::min_segments(25.0), 1);
    assert_eq!(cutpass::min_segments(90.0), 4);
    assert_eq!(cutpass::min_segments(TARGET), 4);

    // P.machine.suggestMaxSegments = max(⌊target/5⌋, 40): catches a runaway answer, not many short moments.
    assert_eq!(cutpass::max_segments(TARGET), 72);
    assert_eq!(cutpass::max_segments(60.0), 40);

    // Right count, barely any footage: exactly one problem, the length one.
    let mut thin = Plan::new(SESSION, TARGET);
    for index in 0..cutpass::min_segments(TARGET) as u32 {
        let start = index as f64 * 60.0;
        ok(&thin.add_segment(start, start + MIN_SCENE_SECONDS * 2.0, "brief"));
    }
    let status = thin.status();
    assert_eq!(status.segments, status.min_segments);
    let problems = cutpass::cut_problems(&status);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("kept is under"), "{problems:?}");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s9_too_much_footage_is_a_problem_too() {
    // The ceiling already assumes every second at MAX_RATE: six quarter-ceiling segments are double it, four sit
    // exactly on it. The session is sized from the segments, and the step is wider than one, so none overlap.
    let (low, high) = cutpass::footage_window(TARGET);
    let each = high * MAX_RATE / 4.0;
    assert!(
        low > 0.0 && six_at_max(each) > high && four_at_max(each) <= high,
        "fixture must be over with six and inside with four: {}",
        six_at_max(each)
    );
    let step = each * 1.5;
    let mut over = Plan::new(step * 6.0 + each, TARGET);
    for index in 0..6u32 {
        ok(&over.add_segment(
            index as f64 * step,
            index as f64 * step + each,
            "a long take",
        ));
    }
    let status = over.status();
    assert!(status.footage > high, "{status:?}");
    let problems = cutpass::cut_problems(&status);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("is over the"), "{problems:?}");
    assert!(problems[0].contains("drop some footage"), "{problems:?}");

    let starts: Vec<f64> = over.segments().iter().map(|s| s.start).collect();
    for start in &starts {
        ok(&over.set_speed(*start, MAX_RATE));
    }
    assert!(
        over.finish_cut().contains("is over the"),
        "{}",
        over.finish_cut()
    );

    // Four are under the ceiling and past the count's floor, so dropping stops complaining there.
    for start in starts.iter().take(2) {
        ok(&over.remove_segment(*start));
    }
    let status = over.status();
    assert!(status.segments >= status.min_segments, "{status:?}");
    assert!(
        !over.finish_cut().contains("\"error\""),
        "{}",
        over.finish_cut()
    );
}

fn six_at_max(each: f64) -> f64 {
    6.0 * each / MAX_RATE
}

fn four_at_max(each: f64) -> f64 {
    4.0 * each / MAX_RATE
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s10_edges_snap_and_report_how_far_they_moved(
) {
    // P.policy.snapToleranceSeconds.
    let mut plan = a_plan().with_snap_points(vec![100.0, 200.0, 300.0]);
    let placed = ok(&plan.add_segment(98.0, 204.0, "near enough"));
    assert_eq!(pair(&placed["span"]), (100.0, 200.0));
    // A model that cannot see the move will send the same edges again next round.
    assert_eq!(pair(&placed["moved"]), (2.0, -4.0));

    let placed = ok(&plan.add_segment(310.0, 420.0, "far from any point"));
    assert_eq!(pair(&placed["span"]), (310.0, 420.0));
    assert_eq!(pair(&placed["moved"]), (0.0, 0.0));

    // A snap may move an edge, not reverse the segment.
    let mut tight = a_plan().with_snap_points(vec![100.0]);
    let placed = ok(&tight.add_segment(98.0, 102.0, "both ends on one word"));
    assert_eq!(pair(&placed["span"]), (98.0, 102.0));

    let mut marked = a_plan().with_gaps(vec![], vec![(120.0, 135.0)]);
    let placed = ok(&marked.add_segment(100.0, 200.0, "over a mark"));
    assert_eq!(num(&placed, "mark_seconds"), 15.0);
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s11_add_caption_places_and_reports_the_fade(
) {
    let mut clips = Clips::new(&[(1, 0.0, 30.0)]);
    let placed = ok(&clips.add_caption(1, 5.0, 8.0, "  hello world  "));
    assert_eq!(pair(&placed["span"]), (5.0, 8.0));
    assert_eq!(num(&placed, "seconds"), 8.0 - 5.0);
    assert_eq!(num(&placed, "fade"), FADE_SECONDS);
    assert_eq!(placed["text"], "hello world");
    assert_eq!(placed["clamped"], serde_json::json!(false));

    let problem = error(&clips.add_caption(7, 0.0, 3.0, "later"));
    assert!(problem.contains("not in this batch"), "{problem}");
    assert!(problem.contains("1 clip"), "{problem}");
    let problem = error(&clips.add_caption(1, 1.0, 4.0, "   "));
    assert!(problem.contains("no words"), "{problem}");
    assert_eq!(clips.captions_of(1).len(), 1, "a refusal adds nothing");

    let problem = error(&clips.add_caption(1, 29.9, 30.0, "too late"));
    assert!(problem.contains("leaves 0.10 s"), "{problem}");
    assert!(
        problem.contains(&CAPTION_MIN_SECONDS.to_string()),
        "{problem}"
    );
    assert!(
        problem.contains("0..30.00"),
        "the clip's own space: {problem}"
    );

    // Exactly at the floor is placed, with a fade that cannot eat a third of it.
    let placed = ok(&clips.add_caption(1, 0.0, CAPTION_MIN_SECONDS, "at the floor"));
    assert_eq!(
        num(&placed, "fade"),
        (CAPTION_MIN_SECONDS / 2.0).min(FADE_SECONDS)
    );
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s12_a_caption_at_the_edge_is_clamped_not_dropped(
) {
    let mut clips = Clips::new(&[(1, 0.0, 30.0)]);
    // The part inside is kept and said so, rather than thrown away.
    let placed = ok(&clips.add_caption(1, 25.0, 40.0, "still talking"));
    assert_eq!(pair(&placed["span"]), (25.0, 30.0));
    assert_eq!(placed["clamped"], serde_json::json!(true));

    let placed = ok(&clips.add_caption(1, -5.0, 3.0, "before the start"));
    assert_eq!(pair(&placed["span"]), (0.0, 3.0));
    assert_eq!(placed["clamped"], serde_json::json!(true));

    let problem = error(&clips.add_caption(1, 40.0, 45.0, "outside"));
    assert!(problem.contains("leaves 0.00 s"), "{problem}");
    assert_eq!(clips.captions_of(1).len(), 2);
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s13_a_captioned_clip_is_never_spd_up_invisibly(
) {
    let mut clips = Clips::new(&[(1, 0.0, 30.0), (2, 30.0, 30.0)]);
    // The model must see that its speed did not happen, or it believes it is in the cut.
    ok(&clips.add_caption(1, 1.0, 4.0, "captioned"));
    let problem = error(&clips.set_clip_speed(1, 1.2));
    assert!(problem.contains("has a caption"), "{problem}");
    assert!(problem.contains("cannot be sped up"), "{problem}");
    assert_eq!(clips.clips()[0].rate, 1.0, "a refusal changes nothing");

    assert_eq!(num(&ok(&clips.set_clip_speed(1, 0.9)), "applied"), 0.9);

    let reply = ok(&clips.set_clip_speed(2, MAX_RATE));
    assert_eq!(num(&reply, "applied"), MAX_RATE);
    assert!((num(&reply, "on_screen") - 30.0 / MAX_RATE).abs() < 1e-9);
    assert!(reply["reason"].is_null(), "{reply}");

    let reply = ok(&clips.set_clip_speed(2, MAX_RATE * 3.0));
    assert_eq!(num(&reply, "applied"), MAX_RATE);
    assert!(reply["reason"].as_str().unwrap().contains("fastest"));
    let problem = error(&clips.set_clip_speed(9, 1.2));
    assert!(problem.contains("not in this batch"), "{problem}");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s14_add_effect_places_the_three_kinds() {
    let mut clips = Clips::new(&[(1, 0.0, 30.0)]);
    let placed = ok(&clips.add_effect(1, "zoom", 5.0, 8.0, None, Some((0.4, 0.3))));
    assert_eq!(placed["kind"], "zoom");
    assert_eq!(pair(&placed["span"]), (5.0, 8.0));
    assert_eq!(placed["box"], serde_json::json!([0.4, 0.3]));
    assert_eq!(num(&placed, "fade"), FADE_SECONDS);

    // A zoom aimed nowhere in particular is visible in the reply rather than discovered in the render.
    let placed = ok(&clips.add_effect(1, "zoom", 10.0, 12.0, None, None));
    assert_eq!(
        pair(&placed["box"]),
        (DEFAULT_ZOOM_BOX.0, DEFAULT_ZOOM_BOX.1)
    );

    assert_eq!(
        num(
            &ok(&clips.add_effect(1, "stop", 20.0, 21.0, None, None)),
            "gain"
        ),
        0.0
    );
    let placed = ok(&clips.add_effect(1, "volume", 0.0, 30.0, Some(0.2), None));
    assert_eq!(num(&placed, "gain"), 0.2);
    assert!(placed["box"].is_null(), "only a zoom has a box");

    let problem = error(&clips.add_effect(1, "volume", 0.0, 5.0, Some(1.0), None));
    assert!(problem.contains("changes nothing"), "{problem}");

    // Never quietly mapped onto another kind.
    let problem = error(&clips.add_effect(1, "blur", 0.0, 5.0, None, None));
    assert!(
        problem.contains("not an effect this pass places"),
        "{problem}"
    );
    for kind in KINDS {
        assert!(problem.contains(kind), "{kind} is listed: {problem}");
    }

    let problem = error(&clips.add_effect(1, "zoom", 40.0, 50.0, None, None));
    assert!(problem.contains("empty"), "{problem}");
    assert!(problem.contains("0..30.00"), "{problem}");
    let placed = ok(&clips.add_effect(1, "stop", 28.0, 40.0, None, None));
    assert_eq!(pair(&placed["span"]), (28.0, 30.0));
    assert_eq!(placed["clamped"], serde_json::json!(true));
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s15_get_frames_walks_the_clip_s_own_seconds(
) {
    let clips = Clips::new(&[(1, 120.0, 5.0), (2, 200.0, 30.0)]);
    let step = naivepost::prepare::MODEL_FRAME_STEP;

    // In the clip's own seconds, the space every other number of this pass is in.
    let frames = clips.clip_frames(1, None);
    assert_eq!(frames.len(), (5.0 / step) as usize + 1);
    assert_eq!(
        (frames[0].clip, frames[0].at, frames[0].start),
        (1, 0.0, 120.0)
    );
    assert_eq!(frames.last().unwrap().at, 5.0);

    let frames = clips.clip_frames(2, Some(12.4));
    assert_eq!(frames.len(), 1);
    assert_eq!((frames[0].clip, frames[0].at), (2, 12.0));

    assert!(clips.clip_frames(9, None).is_empty());
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s16_both_passes_share_one_rate_rule() {
    // A cut and its clips cannot disagree about what a rate means.
    assert_eq!(cutpass::apply_rate(MAX_RATE * 2.0, 60.0), MAX_RATE);
    assert_eq!(cutpass::apply_rate(0.9, 2.0), 0.9);

    // The clip floor wins, since it is the render's own limit.
    let seconds = clampable();
    let applied = cutpass::apply_rate(MAX_RATE, seconds);
    assert!(applied < MAX_RATE && seconds / applied <= MIN_CLIP_SECONDS + 1e-9);

    let mut clips = Clips::new(&[(1, 0.0, seconds)]);
    let reply = ok(&clips.set_clip_speed(1, MAX_RATE));
    assert_eq!(num(&reply, "applied"), applied);

    let mut plan = a_plan();
    ok(&plan.add_segment(0.0, seconds, "short"));
    let reply = ok(&plan.set_speed(0.0, MAX_RATE));
    assert_eq!(num(&reply, "applied"), applied);
}
