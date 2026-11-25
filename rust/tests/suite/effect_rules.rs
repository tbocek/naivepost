// §06-effects#7-rules — the effects page's standing rules, one test per clause in §7's order.

use naivepost::cut::{Cut, Fx, Seg};
use naivepost::cut_clamp;
use naivepost::cut_hear;
use naivepost::cut_select;
use naivepost::cut_speed;
use naivepost::cut_speed_pass;
use naivepost::effect_rules;
use naivepost::fx_record::{self, Field};
use naivepost::fx_text;
use naivepost::fx_zoom;
use naivepost::render_fx;
use naivepost::tools::clips::Clips;
use naivepost::tools::cutpass;
use naivepost::{cut as cut_mod, cut_cards, fx_lane};

fn assert_close(asked: &str, got: f64, want: f64) {
    assert!((got - want).abs() < 1e-9, "{asked}: got {got}, want {want}");
}

fn one_of_each() -> Vec<Fx> {
    ["zoom", "text", "svg", "speed", "volume", "label"]
        .iter()
        .enumerate()
        .map(|(i, kind)| Fx {
            kind: (*kind).to_string(),
            t: i as f64 * 10.0,
            dur: 2.0,
            ..Default::default()
        })
        .collect()
}

fn speed(t: f64, dur: f64, rate: f64) -> Fx {
    Fx {
        kind: "speed".into(),
        t,
        dur,
        rate,
        ..Default::default()
    }
}

fn speed_snd(t: f64, dur: f64, rate: f64, snd: &str) -> Fx {
    Fx {
        kind: "speed".into(),
        t,
        dur,
        rate,
        snd: snd.into(),
        ..Default::default()
    }
}

fn volume(t: f64, dur: f64, gain: f64) -> Fx {
    Fx {
        kind: "volume".into(),
        t,
        dur,
        gain,
        ..Default::default()
    }
}

fn json(reply: &str) -> serde_json::Value {
    serde_json::from_str(reply).expect("a tool always answers JSON")
}

#[test]
fn sec_06_effects_7_rules_s1_one_list_one_owner() {
    let order = fx_lane::MENU_ORDER;
    // The six menu kinds plus F3.13's audio shift.
    assert_eq!(order.len(), 7);
    for kind in order {
        assert_eq!(
            order.iter().filter(|other| **other == kind).count(),
            1,
            "{kind:?} twice"
        );
    }

    let fx = one_of_each();
    let rows = fx_lane::rows_for_effects(&fx);
    assert_eq!(rows.len(), fx.len(), "every effect is placed on a row");
    // The depth is the deepest row used (§2's min one row).
    assert_eq!(fx_lane::row_count(&fx), 1 + rows.iter().max().unwrap());

    for kind in order {
        assert!(
            fx_record::uses(kind, Field::Dur),
            "{kind:?} is a kind with a length"
        );
    }
}

/// Stated as equality with the no-effect answer, not as a literal.
#[test]
fn sec_06_effects_7_rules_s2_nothing_reaches_backwards() {
    let zoom = Fx {
        kind: "zoom".into(),
        t: 10.0,
        dur: 3.0,
        hf: Some(0.5),
        ..Default::default()
    };
    let later = zoom.clone();
    assert_eq!(
        fx_zoom::camera_at(&[zoom], 5.0),
        fx_zoom::camera_at(&[], 5.0),
        "a zoom at 10 s has not begun to move the camera at 5"
    );
    assert_ne!(
        fx_zoom::camera_at(&[later], 11.0),
        fx_zoom::camera_at(&[], 11.0),
        "and it does move it inside its own seconds"
    );

    assert_eq!(cut_speed::rate_at(&[speed(10.0, 3.0, 2.0)], 5.0), 1.0);
    assert_eq!(cut_speed::rate_at(&[speed(10.0, 3.0, 2.0)], 11.0), 2.0);
    assert_eq!(cut_hear::gain_under(&[volume(10.0, 3.0, 4.0)], 5.0), 1.0);
}

/// Length is the one field no kind drops; another kind's picture fields are false.
#[test]
fn sec_06_effects_7_rules_s3_dur_is_the_bar_for_every_kind() {
    for kind in fx_lane::MENU_ORDER {
        assert!(
            fx_record::uses(kind, Field::Dur),
            "{kind:?} has no length to be a band by"
        );
    }
    for kind in fx_lane::MENU_ORDER {
        let rate = fx_record::uses(kind, Field::Rate);
        let gain = fx_record::uses(kind, Field::Gain);
        assert_eq!(
            rate,
            kind == cut_mod::EffectKind::Speed,
            "{kind:?}'s rate field"
        );
        assert_eq!(
            gain,
            kind == cut_mod::EffectKind::Volume,
            "{kind:?}'s gain field"
        );
    }
}

/// Both fades ≥ 0, together ≤ dur, trimmed proportionally: one `clamp_fades` behind every form.
#[test]
fn sec_06_effects_7_rules_s4_one_fade_rule_for_every_kind() {
    assert_eq!(cut_speed::clamp_fades(-1.0, 0.3, 2.0), (0.0, 0.3));
    assert_eq!(cut_speed::clamp_fades(0.3, -1.0, 2.0), (0.3, 0.0));

    let (fin, fout) = cut_speed::clamp_fades(4.0, 2.0, 3.0);
    assert_close("the longer fade keeps its share", fin / fout, 4.0 / 2.0);
    assert!(fin + fout <= 3.0 + 1e-9, "{} + {} overran 3 s", fin, fout);

    assert_eq!(cut_speed::clamp_fades(0.3, 0.3, 2.0), (0.3, 0.3));

    let form = fx_text::Form {
        t: 4.0,
        dur: 1.0,
        trans: 0.8,
        tout: 0.6,
        curve: "Linear".into(),
        words: "hello".into(),
        on: fx_text::LOWER_THIRD,
    };
    let fx = fx_text::apply(&form).expect("words and a length");
    assert!(
        fx.trans + fx.tout <= fx.dur + 1e-9,
        "{fx:?} fades overran the band"
    );
}

#[test]
fn sec_06_effects_7_rules_s5_rates_average_gains_multiply_sound_answers_do_not_merge() {
    let spans = cut_speed::rate_spans(&[speed(0.0, 10.0, 2.0), speed(0.0, 20.0, 4.0)]);
    let overlap = spans
        .iter()
        .find(|s| s.from < 10.0)
        .expect("the shared seconds");
    assert_close("two rates average", overlap.rate, (2.0 + 4.0) / 2.0);

    // Gains multiply, capped at P.eng.maxGain.
    let fx = [volume(0.0, 10.0, 2.0), volume(0.0, 10.0, 3.0)];
    assert_close(
        "two gains multiply",
        cut_hear::gain_under(&fx, 5.0),
        2.0 * 3.0,
    );
    let loud = [volume(0.0, 10.0, 6.0), volume(0.0, 10.0, 4.0)];
    assert_eq!(cut_hear::gain_under(&loud, 5.0), cut_hear::MAX_GAIN);

    // Same rate, different sound answers: two decisions (P.policy.speedGapSeconds would otherwise fold them).
    let apart = cut_speed_pass::merge(&[
        speed_snd(0.0, 10.0, 2.0, ""),
        speed_snd(12.0, 10.0, 2.0, "own"),
    ]);
    assert_eq!(
        apart.len(),
        2,
        "{apart:?}: one pitch and one 1× read do not merge"
    );
    let together = cut_speed_pass::merge(&[speed(0.0, 10.0, 2.0), speed(12.0, 10.0, 2.0)]);
    assert_eq!(
        together.len(),
        1,
        "{together:?}: the same decision nearer than the gap is one stretch"
    );
}

/// Rate 0 is a held frame: never a division by zero, never folded into a neighbour.
#[test]
fn sec_06_effects_7_rules_s6_a_stop_is_not_a_rate() {
    let stop = speed(3.0, 2.0, 0.0);
    assert!(fx_record::is_stop(&stop));
    assert!(
        !fx_record::is_stop(&speed(3.0, 2.0, 1.0)),
        "as filmed is not a stop"
    );
    assert!(
        !fx_record::is_stop(&volume(3.0, 2.0, 0.0)),
        "only a speed's 0 is one"
    );

    // A held frame costs its seconds at 1×.
    assert_eq!(cut_speed::applied_rate(0.0), 1.0);
    assert_eq!(
        render_fx::setpts(cut_speed::applied_rate(0.0)),
        None,
        "a stop writes no setpts"
    );

    let merged = cut_speed_pass::merge(&[speed(0.0, 10.0, 2.0), stop]);
    assert_eq!(
        merged.len(),
        2,
        "{merged:?}: a stop is never folded into a stretch"
    );
}

/// Every stair must pay P.eng.minClipSeconds on screen, else (0, 0): no staircase at all.
#[test]
fn sec_06_effects_7_rules_s7_staircases_are_built_whole_or_not_at_all() {
    assert_eq!(cut_speed::ramps(2.0, 10.0, 1.0, 1.0), (1.0, 1.0));
    // Derived from the render's shortest-clip floor, not a magic duration.
    let too_short = cutpass::MIN_CLIP_SECONDS;
    assert_eq!(cut_speed::ramps(4.0, too_short, 1.0, 1.0), (0.0, 0.0));
    assert_eq!(cut_speed::ramps(4.0, 2.0, 1.0, 1.0), (0.0, 0.0));
}

/// A sliver goes to its longer neighbour; a lone short stretch stands.
#[test]
fn sec_06_effects_7_rules_s8_slivers_are_healed_not_dropped() {
    // The boundary leaves 0.1 s at the slower rate: 0.05 s on screen.
    let spans = cut_speed::rate_spans(&[speed(0.0, 1.0, 2.0), speed(0.95, 3.0, 4.0)]);
    let healed = cut_speed::heal(spans.clone());
    assert!(!healed.is_empty(), "nothing was dropped");
    for span in &healed {
        let on_screen = (span.to - span.from) / cut_speed::applied_rate(span.rate);
        assert!(
            on_screen >= cutpass::MIN_CLIP_SECONDS - 1e-9,
            "{span:?} is still a sliver"
        );
    }
    let covered =
        |list: &[cut_speed::Span]| -> f64 { list.iter().map(|s| s.to - s.from).sum::<f64>() };
    assert!(
        covered(&healed) + 1e-9 >= covered(&spans),
        "{healed:?} lost seconds from {spans:?}"
    );

    let alone = cut_speed::rate_spans(&[speed(4.0, 0.2, 0.0)]);
    assert_eq!(cut_speed::heal(alone.clone()), alone);
}

/// Other kinds land on the lane and leave the clip's rate alone; ⏩ is the one verb that writes a rate.
#[test]
fn sec_06_effects_7_rules_s9_only_speed_touches_the_clip_list() {
    let mut batch = Clips::new(&[(1, 0.0, 10.0)]);
    for kind in ["zoom", "stop", "volume"] {
        let gain = (kind == "volume").then_some(2.0);
        let reply = json(&batch.add_effect(1, kind, 1.0, 3.0, gain, None));
        assert!(reply["error"].is_null(), "{kind}: {reply}");
    }
    assert_eq!(
        batch.clips()[0].rate,
        1.0,
        "no effect of another kind moved the clip's rate"
    );

    let reply = json(&batch.set_clip_speed(1, 2.0));
    assert_eq!(batch.clips()[0].rate, 2.0);
    assert_close(
        "on screen",
        reply["on_screen"].as_f64().unwrap(),
        10.0 / 2.0,
    );
}

/// A box is held inside the frame and above the floors; clamping an inside box changes nothing.
#[test]
fn sec_06_effects_7_rules_s11_the_box_belongs_to_the_picture_not_the_form() {
    let outside = fx_text::Box_ {
        cx: 2.0,
        cy: -1.0,
        wf: 0.4,
        hf: 0.2,
    };
    let inside = outside.clamp();
    assert!(
        inside.cx - inside.wf / 2.0 >= -1e-9 && inside.cx + inside.wf / 2.0 <= 1.0 + 1e-9,
        "{inside:?}"
    );
    assert!(
        inside.cy - inside.hf / 2.0 >= -1e-9 && inside.cy + inside.hf / 2.0 <= 1.0 + 1e-9,
        "{inside:?}"
    );

    let huge = fx_text::Box_ {
        cx: 0.5,
        cy: 0.5,
        wf: 4.0,
        hf: 4.0,
    }
    .clamp();
    assert_eq!((huge.wf, huge.hf), (1.0, 1.0));
    let tiny = fx_text::Box_ {
        cx: 0.5,
        cy: 0.5,
        wf: 0.001,
        hf: 0.001,
    }
    .clamp();
    assert_eq!(
        (tiny.wf, tiny.hf),
        (fx_text::MIN_WIDTH_FRACTION, fx_text::MIN_HEIGHT_FRACTION)
    );

    assert_eq!(inside.clamp(), inside);
}

/// ✎ Edit re-finds its effect by kind and start within a millisecond, and says so when it cannot.
#[test]
fn sec_06_effects_7_rules_s12_forms_find_effects_by_value() {
    let fx = [
        Fx {
            kind: "zoom".into(),
            t: 10.0,
            dur: 2.0,
            ..Default::default()
        },
        speed(10.0, 2.0, 2.0),
    ];
    assert_eq!(effect_rules::find_by_value(&fx, "zoom", 10.0), Some(0));
    assert_eq!(
        effect_rules::find_by_value(&fx, "zoom", 10.0 + effect_rules::REACH_SECONDS / 2.0),
        Some(0)
    );
    assert_eq!(
        effect_rules::find_by_value(&fx, "speed", 10.0),
        Some(1),
        "the second is not enough on its own"
    );

    assert_eq!(effect_rules::find_by_value(&fx, "text", 10.0), None);
    assert_eq!(
        effect_rules::find_by_value(&fx, "zoom", 10.5),
        None,
        "a nudge has moved it out from under us"
    );

    assert!(
        effect_rules::GONE.contains('\u{2014}'),
        "{}",
        effect_rules::GONE
    );
    assert!(
        effect_rules::GONE.ends_with("nothing was changed"),
        "{}",
        effect_rules::GONE
    );
}

/// Framing only while nothing is armed and the clock is stopped; the hit order is the page's, through real presses.
#[test]
fn sec_06_effects_7_rules_s14_framing_is_done_paused_and_hit_order() {
    assert_eq!(
        fx_zoom::preview_press(true, true, true, Some(2)),
        Some(fx_zoom::PressPreview::TakesZoom(2))
    );
    assert_eq!(
        fx_zoom::preview_press(false, true, true, Some(0)),
        None,
        "armed"
    );
    assert_eq!(
        fx_zoom::preview_press(true, false, true, Some(0)),
        None,
        "playing"
    );
}

/// A drag asks in pixels, so the answer is the same at any zoom; a nudge asks in seconds and gets them.
#[test]
fn sec_06_effects_7_rules_s15_snapping_is_pixel_constant_and_nudging_is_unsnapped() {
    let lines = fx_text::frame_lines(800.0);
    assert_eq!(fx_text::snap_to(397.0, &lines, fx_text::SNAP_PX), 400.0);
    assert_eq!(
        fx_text::snap_to(397.0, &lines, fx_text::SNAP_PX / 2.0),
        400.0
    );
    assert_eq!(
        fx_text::snap_to(300.0, &lines, fx_text::SNAP_PX),
        300.0,
        "out of reach: where the hand left it"
    );
    assert_eq!(cut_select::SNAP_PX, 8.0);

    // A nudge offers no marks, so a mark under it does not pull it.
    let marks = [12.0];
    assert_eq!(effect_rules::nudge(11.96, 0.04), 12.0 - 0.0);
    assert_close(
        "a nudge lands where it was aimed",
        effect_rules::nudge(11.9, 0.05),
        11.95,
    );
    let band = cut_select::Selection {
        start: 11.9,
        end: 13.9,
        scope: cut_select::Scope::Footage { row: 0 },
    };
    let dragged = cut_select::move_band(&band, 11.96, &marks, 100.0);
    assert_eq!(
        dragged.start, 12.0,
        "the same second, dragged, is snapped onto the mark"
    );
}

/// A span is clamped into what exists; one that clamps to nothing is refused, naming the length.
#[test]
fn sec_06_effects_7_rules_s16_effects_cannot_leave_the_timeline() {
    let mut batch = Clips::new(&[(1, 0.0, 10.0)]);
    let reply = json(&batch.add_effect(1, "zoom", -3.0, 25.0, None, None));
    assert_eq!(reply["clamped"], serde_json::json!(true), "{reply}");
    assert_eq!(reply["span"], serde_json::json!([0.0, 10.0]), "{reply}");

    let gone = json(&batch.add_effect(1, "zoom", 20.0, 30.0, None, None));
    let reason = gone["error"].as_str().expect("a refusal names a reason");
    assert!(reason.contains("10.00 s"), "{reason}");

    let band = cut_select::Selection {
        start: 1.0,
        end: 3.0,
        scope: cut_select::Scope::Footage { row: 0 },
    };
    assert_eq!(cut_select::move_band(&band, -50.0, &[], 100.0).start, 0.0);
}

/// The fades the form wrote are the fades the render's filters carry.
#[test]
fn sec_06_effects_7_rules_s17_the_lane_draws_what_the_render_does() {
    let form = fx_text::Form {
        t: 4.0,
        dur: 1.0,
        trans: 0.8,
        tout: 0.6,
        curve: "Linear".into(),
        words: "hello".into(),
        on: fx_text::LOWER_THIRD,
    };
    let record = fx_text::apply(&form).expect("a caption");
    let end = record.t + record.dur;
    let chain = render_fx::overlay(
        (record.t, end),
        (record.trans, record.tout),
        (0, 0, 640, 128),
    )
    .prep;

    let expected_out = format!(
        "fade=t=out:st={}:d={}:alpha=1",
        end - record.tout,
        record.tout
    );
    assert!(
        chain.contains(&expected_out),
        "{chain:?} should carry {expected_out}"
    );
}

/// A card's query is its declared inputs, split off before the path resolves and escaped on the way in.
#[test]
fn sec_06_effects_7_rules_s19_a_path_with_a_question_mark_is_not_a_file() {
    let seg = Seg {
        ins: "project:assets/tier.svg?title=Hi%3F".into(),
        ..Default::default()
    };
    let asset = seg
        .insert_asset(
            std::path::Path::new("/root"),
            std::path::Path::new("/root/p.naivepost"),
        )
        .expect("an insert names an asset");
    assert!(
        asset.to_string_lossy().ends_with("tier.svg"),
        "{asset:?}: the query is not part of the file"
    );

    let pairs = cut_cards::split_path(&seg.ins).args;
    assert_eq!(pairs, vec![("title".to_string(), "Hi?".to_string())]);

    let escaped = cut_cards::esc("A?B&C=D");
    assert!(
        !escaped.contains('?') && !escaped.contains('&') && !escaped.contains('='),
        "{escaped}"
    );
    assert!(
        escaped.starts_with('A') && escaped.ends_with('D'),
        "{escaped}"
    );
}

/// Trimmed to the kept footage; nothing left under it is dropped and counted (P.eng.effectMinSurvivingSeconds).
#[test]
fn sec_06_effects_7_rules_s20_suggested_effects_are_clamped_against_the_cut_as_applied() {
    let scene = |s: f64, e: f64| Seg {
        s,
        e,
        ..Default::default()
    };
    let card = Seg {
        ins: "project:assets/tier.svg".into(),
        dur: 5.0,
        ..Default::default()
    };

    let cut = Cut {
        segs: vec![scene(0.0, 10.0), card, scene(20.0, 30.0)],
        fx: vec![
            Fx {
                kind: "zoom".into(),
                t: 8.0,
                dur: 9.0,
                ..Default::default()
            },
            Fx {
                kind: "text".into(),
                t: 12.0,
                dur: 1.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let clamped = cut_clamp::clamp_to_cut(&cut);
    assert_eq!(clamped.kept.len(), 1, "{:?}", clamped.kept);
    let kept = &clamped.kept[0];
    assert_eq!((kept.t, kept.dur), (8.0, 2.0), "{kept:?}");
    assert_eq!(clamped.dropped, 1);
    assert_eq!(
        cut_clamp::log_line(clamped.dropped),
        ">>> 1 effect(s) pointed at footage the final cut does not keep \u{2014} dropped"
    );
}
