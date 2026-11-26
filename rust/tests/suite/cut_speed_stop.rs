//! F3.3 Speed and stop by hand — 06-effects F3.3 against [`naivepost::cut_speed`]: one decision, six form fields,
//! two clamps and the arithmetic that turns overlapping rates into flat stretches.

use naivepost::cut::Fx;
use naivepost::cut_speed as speed;
use naivepost::fx_lane;
use naivepost::fx_record;
use naivepost::tools::cutpass;

/// No ramps.
fn rate_at(t: f64, dur: f64, rate: f64) -> Fx {
    Fx {
        kind: "speed".into(),
        t,
        dur,
        rate,
        ..Default::default()
    }
}

fn form(t: f64, dur: f64, rate: f64, trans: f64, tout: f64) -> speed::Form {
    speed::Form {
        t,
        dur,
        rate,
        trans,
        tout,
        curve: "Linear".into(),
        snd: "",
    }
}

/// F3.3 S1 — a marked stretch of at least 0.2 s gives its seconds and rate 0.5; only a line gives a stop.
#[test]
fn f3_3_s1_a_band_a_line_or_neither() {
    assert_eq!(speed::MIN_MARKED_SECONDS, 0.2);

    let band = speed::press(Some((30.0, 42.0)), None);
    assert_eq!(band, speed::Pressed::Stretched { t: 30.0, dur: 12.0 });
    let effect = speed::initial(band).expect("a marked stretch places something");
    assert_eq!(effect.kind, "speed");
    assert_eq!((effect.t, effect.dur), (30.0, 12.0));
    assert_eq!(effect.rate, speed::DEFAULT_RATE);
    assert_eq!(speed::DEFAULT_RATE, 0.5);
    assert_eq!((effect.trans, effect.tout), (0.0, 0.0));
    // No curve was chosen, so no `ease` key is written (§06#1: "" = linear, old files byte-identical).
    assert_eq!(effect.ease, fx_record::LINEAR_EASE);

    assert_eq!(speed::press(Some((42.0, 30.0)), None), band);

    // A fifth of a second under the pointer is a click that slipped: the line answers.
    assert_eq!(
        speed::press(Some((30.0, 30.19)), Some(50.0)),
        speed::Pressed::StopAtLine
    );
    // The floor itself counts; `30.2 - 30.0` would be a hair under it.
    let (from, to) = (30.0, 30.0 + speed::MIN_MARKED_SECONDS);
    assert_eq!(
        speed::press(Some((from, to)), None),
        speed::Pressed::Stretched {
            t: from,
            dur: to - from
        }
    );

    // P.policy.effectDefaultSeconds (stop/speed/volume/label 2) and P.policy.effectDefaultFades (stop 0.5).
    assert_eq!(speed::STOP_SECONDS, 2.0);
    assert_eq!(speed::STOP_FADE_SECONDS, 0.5);
    let stop = speed::initial(speed::Pressed::StopAtLine).expect("a line places a stop");
    assert_eq!((stop.rate, stop.dur), (0.0, 2.0));
    assert_eq!((stop.trans, stop.tout), (0.5, 0.5));
    assert!(fx_record::is_stop(&stop));

    assert_eq!(speed::press(None, None), speed::Pressed::Refused);
    assert_eq!(
        speed::press(Some((30.0, 30.1)), None),
        speed::Pressed::Refused
    );
    assert_eq!(
        speed::NO_SECONDS,
        "click a track or mark a stretch first \u{2014} speed needs seconds to work on"
    );
    assert_eq!(speed::initial(speed::Pressed::Refused), None);
}

/// F3.3 S2 — the cost note: the sound arithmetic done for whoever is choosing, and silence where there is none.
#[test]
fn f3_3_s2b_the_cost_note_is_the_arithmetic_done_for_them() {
    // A stop: four of the five answers are the same sound, as the footage under a held frame runs on at 1×.
    assert_eq!(
        speed::cost_note("", 0.0, 2.0),
        "A stop's footage runs on at 1\u{00d7} under the held frame, so every answer but Silent sounds the same here."
    );

    assert_eq!(speed::cost_note("", 4.0, 8.0), "");
    assert_eq!(speed::cost_note("pitch", 0.25, 8.0), "");
    assert_eq!(speed::cost_note("mute", 2.0, 8.0), "");

    let behind = speed::cost_note("own", 2.0, 6.0);
    assert_eq!(
        behind,
        "3 s on screen: the sound ends 3 s behind the picture, and going back in sync skips those seconds."
    );
    assert_eq!(fx_lane::debt(6.0, 3.0), 3.0);

    assert_eq!(
        speed::cost_note("scene", 0.5, 4.0),
        "8 s on screen: the sound runs 4 s ahead of the picture, and going back in sync plays those seconds again."
    );

    // Under a twentieth of a second is rounding, not something to warn about.
    assert_eq!(speed::cost_note("own", 1.0 + 1e-6, 1.0), "");
}

#[test]
fn f3_3_s4_what_the_page_says() {
    let fast = speed::apply(&form(75.0, 6.0, 2.0, 0.0, 0.0));
    let stopped = speed::apply(&form(75.0, 2.0, 0.0, 0.5, 0.5));

    assert_eq!(speed::label(&fast), "01:15 sped up \u{00d7}2 for 6.0s");
    assert_eq!(speed::label(&stopped), "stop at 01:15 for 2.0s");

    let status = speed::placed_status(&fast);
    assert!(
        status.starts_with("01:15 sped up \u{00d7}2 for 6.0s \u{2014} "),
        "{status}"
    );
    assert!(
        status.ends_with(
            "the footage plays at that rate there and the cut gets longer or shorter to match; \u{21b6} Undo takes it back"
        ),
        "{status}"
    );

    let stopped_status = speed::placed_status(&stopped);
    assert!(
        stopped_status.starts_with("stop at 01:15 for 2.0s \u{2014} "),
        "{stopped_status}"
    );
    assert!(
        stopped_status.ends_with(
            "the picture stands still there while the clock runs; \u{21b6} Undo takes it back"
        ),
        "{stopped_status}"
    );

    assert_ne!(status, stopped_status);
    assert!(!status.contains("stands still"));
    assert!(!stopped_status.contains("gets longer or shorter"));
}

/// §F3.3 (`overlapping rates average per span`): every boundary cuts the clock, and between two the rates average.
#[test]
fn f3_3_s5_overlapping_rates_average_per_span() {
    let fx = [rate_at(0.0, 10.0, 2.0), rate_at(5.0, 10.0, 4.0)];
    let spans = speed::rate_spans(&fx);
    assert_eq!(spans.len(), 3, "{spans:?}");
    assert_eq!((spans[0].from, spans[0].to, spans[0].rate), (0.0, 5.0, 2.0));
    assert_eq!(
        (spans[1].from, spans[1].to, spans[1].rate),
        (5.0, 10.0, 3.0),
        "the mean of ×2 and ×4"
    );
    assert_eq!(
        (spans[2].from, spans[2].to, spans[2].rate),
        (10.0, 15.0, 4.0)
    );
    for span in &spans {
        assert!(
            (span.to - span.from) / speed::applied_rate(span.rate)
                >= cutpass::MIN_CLIP_SECONDS - 1e-9,
            "{span:?}"
        );
    }

    assert_eq!(speed::rate_at(&fx, 2.0), 2.0);
    assert_eq!(speed::rate_at(&fx, 7.5), 3.0);
    assert_eq!(speed::rate_at(&fx, 20.0), 1.0);

    let same = [rate_at(0.0, 10.0, 2.0), rate_at(10.0, 10.0, 2.0)];
    assert_eq!(
        speed::rate_spans(&same).len(),
        1,
        "{:?}",
        speed::rate_spans(&same)
    );

    assert!(speed::rate_spans(&[]).is_empty());
    assert_eq!(speed::rate_at(&[], 5.0), 1.0);
}

/// §F3.3 (`spans rendering under 0.5 s heal into the longer neighbour`), so no footage goes missing.
#[test]
fn f3_3_s5b_a_sliver_heals_into_the_longer_neighbour() {
    let fx = [rate_at(10.0, 5.0, 2.0), rate_at(10.1, 5.0, 4.0)];
    let spans = speed::rate_spans(&fx);
    assert!(!spans.is_empty(), "{spans:?}");
    for span in &spans {
        assert!(
            (span.to - span.from) / speed::applied_rate(span.rate)
                >= cutpass::MIN_CLIP_SECONDS - 1e-9,
            "{span:?} renders under the floor"
        );
    }
    assert_eq!(spans.first().unwrap().from, 10.0, "{spans:?}");
    assert_eq!(spans.last().unwrap().to, 15.1, "{spans:?}");

    // The head [10, 10.1) at ×2 is the thinnest; its right neighbour is longer, so it takes the neighbour's rate.
    assert_eq!(spans[0].from, 10.0);
    assert!(
        spans[0].to > 10.1,
        "the sliver was taken by its longer neighbour: {:?}",
        spans[0]
    );

    // A short stop between two ×1 neighbours is left alone rather than deleting someone's still.
    let stop = [Fx {
        kind: "speed".into(),
        t: 4.0,
        dur: 0.2,
        rate: 0.0,
        ..Default::default()
    }];
    let spans = speed::rate_spans(&stop);
    assert_eq!(spans.len(), 1, "a lone stop is not healed away: {spans:?}");
    assert_eq!((spans[0].from, spans[0].to, spans[0].rate), (4.0, 4.2, 0.0));
}

/// §F3.3 (`ramps are geometric staircases, each stair ≥ P.eng.rampStepSeconds (0.6) on screen, built whole or not at
/// all`).
#[test]
fn f3_3_s5d_a_staircase_is_built_whole_or_not_at_all() {
    assert_eq!(speed::RAMP_STEP_SECONDS, 0.6); // P.eng.rampStepSeconds

    // One stair to ×4 costs 0.6·√4 = 1.2 s of ramp, so a 1 s fade is no fade at all …
    assert_eq!(speed::ramps(4.0, 20.0, 1.0, 0.0).0, 0.0);
    assert_eq!(speed::ramps(4.0, 20.0, 2.4, 0.0).0, 2.4);

    // Two stairs, judged at the fastest stair's own middle, not at the top.
    assert_eq!(speed::stair_count(8.0, 1.0, 8.0), 2);

    // A constant ratio between neighbours, each measured at its own middle, every one long enough to render.
    let steps = speed::stairs(8.0, 20.0, 8.0, 0.0);
    assert!(steps.len() >= 3, "{steps:?}");
    for pair in steps.windows(2) {
        let forward = pair[1].rate / pair[0].rate;
        assert!(
            (forward - 1.0).abs() > 1e-9,
            "two stairs at the same rate are one stair: {steps:?}"
        );
    }
    for span in &steps {
        let on_screen = (span.to - span.from) / speed::applied_rate(span.rate);
        assert!(
            on_screen >= speed::RAMP_STEP_SECONDS - 1e-9,
            "{span:?} is a stair the render would drop"
        );
    }

    // Ramps asked to cover more than the effect holds share it in proportion …
    let (inp, out) = speed::ramps(2.0, 3.0, 2.0, 2.0);
    assert!(inp > 0.0 && out > 0.0, "{inp}, {out}");
    assert!(
        inp + out <= 3.0 + 1e-9,
        "the band is the limit: {inp} + {out}"
    );
    assert!((inp - out).abs() < 1e-9, "asked equally, shared equally");

    // … and a flat middle under the floor disappears into them: 4 s at ×2 leaves exactly the 0.5 s floor.
    let (inp, out) = speed::ramps(2.0, 3.9, 1.5, 1.5);
    assert!(
        (inp + out - 3.9).abs() < 1e-9,
        "the ramps fill the band: {inp} + {out}"
    );

    let plain = speed::stairs(8.0, 0.6, 0.5, 0.5);
    assert_eq!(plain.len(), 1, "{plain:?}");
    assert_eq!((plain[0].from, plain[0].to, plain[0].rate), (0.0, 0.6, 8.0));

    assert_eq!(
        speed::stairs(2.0, 5.0, 0.0, 0.0),
        vec![speed::Span {
            from: 0.0,
            to: 5.0,
            rate: 2.0
        }]
    );
}

fn seg(s: f64, e: f64) -> naivepost::cut::Seg {
    naivepost::cut::Seg {
        s,
        e,
        ..Default::default()
    }
}

/// F3.3: the segments handed to the render are cut where the clock changes and carry the averaged rate.
#[test]
fn f3_3_s5e_the_render_splits_segments_at_rate_boundaries() {
    use naivepost::cut_speed_split as split;

    let fx = [rate_at(0.0, 10.0, 2.0), rate_at(5.0, 10.0, 4.0)];
    let pieces = split::sped_segs(&[seg(0.0, 20.0)], &fx);
    assert!(pieces.len() > 1, "one scene, several clocks: {pieces:?}");
    for piece in &pieces {
        assert!(piece.e > piece.s, "no empty piece: {pieces:?}");
    }
    // Read back through the render's own door, so the test cannot disagree with it about which second answers.
    for piece in &pieces {
        let mid = (piece.s + piece.e) / 2.0;
        assert_eq!(
            speed::applied_rate(piece.rate),
            speed::rate_at(&fx, mid),
            "piece {piece:?} disagrees with the span list"
        );
    }
    let overlap = pieces
        .iter()
        .find(|piece| piece.s >= 5.0 && piece.e <= 10.0)
        .expect("a piece inside the overlap");
    assert_eq!(speed::applied_rate(overlap.rate), 3.0, "{overlap:?}");

    let plain = [seg(0.0, 12.0), seg(12.0, 30.0)];
    assert_eq!(split::sped_segs(&plain, &[]), plain.to_vec());
    let text_only = [Fx {
        kind: "text".into(),
        t: 2.0,
        dur: 4.0,
        ..Default::default()
    }];
    assert_eq!(split::sped_segs(&plain, &text_only), plain.to_vec());
}

/// F3.3: a ramped band reaches the render as more clips, each a flat rate, none under the floor.
#[test]
fn f3_3_s5e_a_ramp_reaches_the_render_as_its_staircase() {
    use naivepost::cut_speed_split as split;

    let fx = [rate_at(0.0, 12.0, 8.0).clone()];
    let mut ramped = fx[0].clone();
    ramped.trans = 4.0;
    ramped.tout = 4.0;
    let stairs = speed::stairs(ramped.rate, ramped.dur, ramped.trans, ramped.tout);
    assert!(stairs.len() > 1, "the ramp makes stairs: {stairs:?}");

    let pieces = split::sped_segs(&[seg(0.0, 30.0)], &[ramped.clone()]);
    assert!(
        pieces.len() >= stairs.len(),
        "the render got {} pieces for {} stairs: {pieces:?}",
        pieces.len(),
        stairs.len()
    );
    // P.eng.minClipSeconds
    for piece in &pieces {
        let on_screen = (piece.e - piece.s) / speed::applied_rate(piece.rate);
        assert!(
            on_screen >= cutpass::MIN_CLIP_SECONDS - 1e-9,
            "a clip the encoder cannot make: {piece:?} = {on_screen} s on screen"
        );
    }
    let sped: Vec<f64> = pieces.iter().map(|p| p.rate).collect();
    assert!(
        sped.windows(2).any(|w| w[1] > w[0]) && sped.windows(2).any(|w| w[1] < w[0]),
        "the staircase went up and came back down: {sped:?}"
    );
}

/// F3.3 (`footage under a still runs at 1×`): a stop reaches `plan_clips` as a piece whose rate is nought.
#[test]
fn f3_3_s5e_a_stop_gives_the_render_a_rate_of_nought() {
    use naivepost::cut_speed_split as split;

    let stop = rate_at(10.0, 4.0, 0.0);
    let pieces = split::sped_segs(&[seg(0.0, 30.0)], std::slice::from_ref(&stop));
    let held = pieces
        .iter()
        .find(|piece| piece.s >= 10.0 && piece.e <= 14.0)
        .expect("a piece inside the stop");
    assert_eq!(
        held.rate, 0.0,
        "a stop must arrive as rate 0, not as 1x: {held:?}"
    );
    for piece in pieces.iter().filter(|p| p.e <= 10.0 || p.s >= 14.0) {
        assert_eq!(
            speed::applied_rate(piece.rate),
            1.0,
            "plain footage: {piece:?}"
        );
    }

    // The clip over the stop is 1× for the encoder and holds the stop's seconds (§4). A fn item, not a closure:
    // a closure borrowing `stop` is not general enough for `fx_for`'s `impl Fn(&Seg)`.
    fn held_fx(_seg: &naivepost::cut::Seg) -> Vec<Fx> {
        vec![rate_at(10.0, 4.0, 0.0)]
    }
    let exists = |_path: &str| true;
    let (clips, logs) = naivepost::produce_render::plan_clips(
        &pieces,
        held_fx,
        "16:9",
        exists,
        &[],
        (1920, 1080),
        true,
        naivepost::produce_render::unknown_footage,
    );
    assert!(logs.is_empty(), "nothing should be dropped: {logs:?}");
    let clip = clips
        .iter()
        .find(|clip| clip.seg_s >= 10.0 && clip.seg_s < 14.0)
        .expect("a clip over the stop");
    assert_eq!(
        clip.rate, 1.0,
        "the encoder gets 1x under a still: {clip:?}"
    );
    assert_eq!(clip.on_screen, 4.0, "and the still's own seconds: {clip:?}");
}

/// §06 §2: the preview averages overlapping rates too, but one second answers with one number.
#[test]
fn f3_3_s6_the_preview_runs_one_flat_rate() {
    use naivepost::cut_speed_play as play;

    let fx = [rate_at(0.0, 10.0, 2.0), rate_at(5.0, 10.0, 4.0)];
    assert_eq!(play::flat_rate_at(&fx, 7.0), 3.0);
    // Past both records the tape runs as filmed.
    assert_eq!(play::flat_rate_at(&fx, 2.0), 2.0);
    assert_eq!(play::flat_rate_at(&fx, 12.0), 4.0);
    assert_eq!(play::flat_rate_at(&fx, 99.0), 1.0);
    assert_eq!(
        play::flat_rate_at(&[], 5.0),
        1.0,
        "no speed at all is \u{d7}1"
    );

    // One tick of the line moves by that rate, so a speed is observable without a render.
    assert_eq!(
        play::advance(&fx, 2.0, 0.1),
        2.2,
        "\u{d7}2 for one tenth of a second"
    );
    assert_eq!(
        play::advance(&fx, 7.0, 0.1),
        7.3,
        "the averaged stretch advances by the average"
    );
    assert_eq!(
        play::advance(&[], 4.0, 0.1),
        4.1,
        "plain footage still walks at wall clock"
    );
}

/// §06 §2's deliberate difference: inside a ramp the render changes rate stair by stair, the preview does not.
#[test]
fn f3_3_s6_the_preview_ignores_the_staircase() {
    use naivepost::cut_speed_play as play;

    let mut ramped = rate_at(0.0, 12.0, 8.0);
    ramped.trans = 4.0;
    ramped.tout = 4.0;
    let fx = [ramped.clone()];
    let stairs = speed::stairs(ramped.rate, ramped.dur, ramped.trans, ramped.tout);
    assert!(
        stairs.len() > 1,
        "this band must be worth a staircase: {stairs:?}"
    );

    for t in [0.5, 2.0, 6.0, 10.0, 11.5] {
        assert_eq!(
            play::flat_rate_at(&fx, t),
            8.0,
            "flat over the whole band at {t}"
        );
    }
    let inside_glide = stairs[0].rate;
    assert_ne!(
        inside_glide, 8.0,
        "the first stair is not the effect's rate"
    );
    assert_eq!(speed::rate_at(&fx, 0.5), speed::applied_rate(inside_glide));
    assert!(
        speed::rate_at(&fx, 0.5) != play::flat_rate_at(&fx, 0.5),
        "the two readings have collapsed into one: §2 says they must stay apart"
    );
}

/// §F3.3 S4 (`the picture stands still there while the clock runs`).
#[test]
fn f3_3_s6_a_stop_holds_one_frame_while_the_clock_runs() {
    use naivepost::cut_speed_play as play;

    let stop = rate_at(10.0, 4.0, 0.0);
    let fx = [stop.clone()];
    assert_eq!(play::still_band_at(&fx, 10.0), Some((10.0, 14.0)));
    assert_eq!(play::still_band_at(&fx, 13.9), Some((10.0, 14.0)));
    assert_eq!(
        play::still_band_at(&fx, 14.0),
        None,
        "the stop ends with its last second"
    );
    assert_eq!(play::still_band_at(&fx, 9.9), None);

    // Inside it the panel shows the stop's first second; outside it the clock's own second.
    assert_eq!(
        play::picture_second(&fx, 12.5),
        10.0,
        "one held frame, not twelve seconds of them"
    );
    assert_eq!(play::picture_second(&fx, 9.0), 9.0);
    assert_eq!(play::picture_second(&fx, 20.0), 20.0);
    assert_eq!(
        play::picture_second(&[], 5.0),
        5.0,
        "a cut with no stop is unchanged"
    );

    // Under a still the footage runs at 1\u{d7}, so one tick is one tick.
    assert_eq!(
        play::flat_rate_at(&fx, 12.0),
        1.0,
        "\u{d7}0 is not a rate anything plays at"
    );
    assert_eq!(
        play::advance(&fx, 12.0, 0.1),
        12.1,
        "the line keeps walking across the still"
    );
    // Two stops overlapping: earliest `t` wins, the tie-break every other overlapping answer uses.
    let pair = [rate_at(12.0, 4.0, 0.0), rate_at(10.0, 4.0, 0.0)];
    assert_eq!(
        play::still_band_at(&pair, 13.0),
        Some((10.0, 14.0)),
        "earliest start decides"
    );
}
