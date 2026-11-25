// §06-effects#2-the-lane-and-the-preview — §2's lane and preview rules, each a number or a yes/no pinned against
// the function that answers it.

use naivepost::cut::{EffectKind, Fx};
use naivepost::fx_lane as lane;
use naivepost::fx_record;

const KINDS: [EffectKind; 6] = [
    EffectKind::Zoom,
    EffectKind::Speed,
    EffectKind::Text,
    EffectKind::Svg,
    EffectKind::Volume,
    EffectKind::Label,
];

fn fx(kind: EffectKind, t: f64, dur: f64) -> Fx {
    Fx {
        kind: name(kind).into(),
        t,
        dur,
        ..Default::default()
    }
}

/// The file's key for a kind: the record stores a string and §06#1 types it.
fn name(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::Zoom => "zoom",
        EffectKind::Speed => "speed",
        EffectKind::Text => "text",
        EffectKind::Svg => "svg",
        EffectKind::Volume => "volume",
        EffectKind::Label => "label",
        EffectKind::AudioShift => "audioshift",
    }
}

/// `Colours`: every kind's bar colour, the staying zoom's own colour, and that staying changes nothing else.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s1_colours() {
    assert_eq!(
        lane::bar_colour(EffectKind::Zoom, false),
        (0.25, 0.72, 0.82)
    );
    assert_eq!(lane::bar_colour(EffectKind::Zoom, true), (0.95, 0.62, 0.15));
    assert_eq!(
        lane::bar_colour(EffectKind::Speed, false),
        (0.92, 0.42, 0.6)
    );
    assert_eq!(lane::bar_colour(EffectKind::Text, false), (0.6, 0.55, 0.95));
    assert_eq!(lane::bar_colour(EffectKind::Svg, false), (0.4, 0.8, 0.5));
    assert_eq!(
        lane::bar_colour(EffectKind::Volume, false),
        (0.95, 0.85, 0.2)
    );
    // "grey-white": §2 gives no number; this near-white only has to separate from the lane.
    let label = lane::bar_colour(EffectKind::Label, false);
    assert_eq!(label, (0.92, 0.92, 0.92));
    assert!(
        label.0 > 0.8 && label.0 > label.2 * 0.9,
        "grey-white, not blue-grey: {label:?}"
    );

    // Staying is a zoom's question (§06#1), so no other colour moves.
    for kind in KINDS {
        let changes = lane::staying_is_a_different_effect(kind);
        assert_eq!(changes, matches!(kind, EffectKind::Zoom), "{kind:?}");
        assert_eq!(
            lane::bar_colour(kind, true) != lane::bar_colour(kind, false),
            changes,
            "{kind:?}'s staying form must match its own answer"
        );
    }
    // A stop shares the speed's colour: §2 lists them together as one entry.
    let mut stop = fx(EffectKind::Speed, 4.0, 2.0);
    stop.rate = 0.0;
    assert!(fx_record::is_stop(&stop));
    assert_eq!(
        lane::bar_colour(EffectKind::Speed, false),
        (0.92, 0.42, 0.6)
    );
}

/// `spec/img/06-effect-menu.png` is normative for the menu's order, which is not `EffectKind`'s order.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_menu_order() {
    assert_eq!(
        lane::MENU_ORDER[0],
        EffectKind::Zoom,
        "the image opens with ⊕ Zoom"
    );
    assert_eq!(
        lane::MENU_ORDER[lane::MENU_ORDER.len() - 2],
        EffectKind::Label,
        "the image ends with 🏷 Label, and F3.13's ⇆ Audio shift (new) comes under it"
    );
    for kind in KINDS {
        assert_eq!(
            lane::MENU_ORDER
                .iter()
                .filter(|offered| **offered == kind)
                .count(),
            1,
            "{kind:?} appears exactly once"
        );
    }
    // A menu built by iterating EffectKind would put Speed third.
    assert_ne!(lane::MENU_ORDER.to_vec(), KINDS.to_vec());
    assert_eq!(
        lane::MENU_ORDER,
        [
            EffectKind::Zoom,
            EffectKind::Text,
            EffectKind::Svg,
            EffectKind::Speed,
            EffectKind::Volume,
            EffectKind::Label,
            EffectKind::AudioShift
        ]
    );
}

/// `Rows: first-fit by seconds (span floor 0.4 s)`: a bar under the floor is drawn without claiming a row.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s3_rows_pack_by_seconds() {
    let overlap = vec![
        fx(EffectKind::Zoom, 0.0, 5.0),
        fx(EffectKind::Text, 2.0, 5.0),
    ];
    assert_eq!(lane::rows_for_effects(&overlap), vec![0, 1]);
    assert_eq!(lane::row_count(&overlap), 2);

    let queue = vec![
        fx(EffectKind::Text, 0.0, 3.0),
        fx(EffectKind::Text, 3.0, 3.0),
        fx(EffectKind::Svg, 6.0, 3.0),
    ];
    assert_eq!(lane::rows_for_effects(&queue), vec![0, 0, 0]);
    assert_eq!(lane::row_count(&queue), 1);

    // First fit, not "next row": the third effect fits the gap the second left on row 0.
    let fits = vec![
        fx(EffectKind::Zoom, 0.0, 3.0),
        fx(EffectKind::Text, 2.0, 3.0),
        fx(EffectKind::Svg, 8.0, 3.0),
    ];
    assert_eq!(lane::rows_for_effects(&fits), vec![0, 1, 0]);

    // effects.packMinSeconds
    assert_eq!(lane::PACK_MIN_SECONDS, 0.4);
    let short = vec![
        fx(EffectKind::Label, 0.0, 0.39),
        fx(EffectKind::Label, 0.1, 0.3),
    ];
    assert_eq!(lane::rows_for_effects(&short), vec![0, 0], "both are drawn");
    assert_eq!(lane::row_count(&short), 1, "and neither grew the lane");
    let at_floor = vec![
        fx(EffectKind::Label, 0.0, lane::PACK_MIN_SECONDS),
        fx(EffectKind::Label, 0.1, 1.0),
    ];
    assert_eq!(lane::rows_for_effects(&at_floor), vec![0, 1]);

    // Packed by seconds, so zooming the timeline cannot change it.
    assert_eq!(lane::row_count(&fits), 2);
}

/// `lane one row deep even when empty`, at the timeline's own row height.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s4_lane_is_never_empty() {
    assert_eq!(lane::row_count(&[]), 1, "an emptied lane keeps its row");
    // layout.effectRowPx
    assert_eq!(lane::lane_height_px(0), 26.0);
    assert_eq!(lane::lane_height_px(1), 26.0);
    assert_eq!(lane::lane_height_px(3), 78.0);

    let one = vec![fx(EffectKind::Text, 0.0, 2.0)];
    assert_eq!(
        lane::row_count(&one),
        lane::rows_for_effects(&one).iter().max().unwrap() + 1
    );
    assert!(lane::lane_height_px(lane::row_count(&[])) > 0.0);
}

/// The paused preview: the dim, the rect's stroke, the held overlay full with a dashed violet outline, a box in the
/// hand dashed, and every overlay at its real alpha.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s5_paused_preview() {
    assert_eq!(
        lane::DIM_ALPHA,
        0.45,
        "outside the camera rect dimmed black 0.45"
    );
    assert_eq!(lane::RECT_STROKE_PX, 1.5);
    let violet = lane::HELD_OUTLINE;
    assert_eq!(violet.len(), 3);
    assert!(
        violet[0] > violet[1] && violet[2] > violet[1],
        "a violet, not a blue: {violet:?}"
    );

    for kind in KINDS {
        assert_eq!(
            lane::drawn_paused(kind),
            matches!(kind, EffectKind::Text | EffectKind::Svg | EffectKind::Label),
            "{kind:?}"
        );
    }

    assert!(lane::held_drawn_full(true));
    assert!(!lane::held_drawn_full(false));
    assert!(lane::held_outline_dashed(true));
    assert!(!lane::held_outline_dashed(false));
    assert!(lane::box_being_drawn_dashed(true));
    assert!(!lane::box_being_drawn_dashed(false));

    // Real alpha = the fades: nought outside, ramping in and out, full between.
    let caption = Fx {
        trans: 1.0,
        tout: 2.0,
        ..fx(EffectKind::Text, 10.0, 10.0)
    };
    assert_eq!(lane::visibility_at(&caption, 9.9), 0.0);
    assert_eq!(
        lane::visibility_at(&caption, 20.0),
        0.0,
        "the end second is outside — half-open"
    );
    assert!(
        (lane::visibility_at(&caption, 10.5) - 0.5).abs() < 1e-9,
        "half way through the fade in"
    );
    assert_eq!(lane::visibility_at(&caption, 13.0), 1.0);
    assert!(
        (lane::visibility_at(&caption, 19.0) - 0.5).abs() < 1e-9,
        "half way through the fade out"
    );
    let hard = fx(EffectKind::Text, 10.0, 4.0);
    assert_eq!(lane::visibility_at(&hard, 10.0), 1.0);
    assert_eq!(lane::visibility_at(&hard, 13.9), 1.0);
    // A label has no fades to read (§06#1's table).
    let marked = Fx {
        trans: 1.0,
        tout: 1.0,
        ..fx(EffectKind::Label, 4.0, 2.0)
    };
    assert_eq!(
        lane::visibility_at(&marked, 4.5),
        1.0,
        "a label's fades are never read"
    );
    assert_eq!(lane::visibility_at(&marked, 6.0), 0.0);
}

/// The playing preview: only the black mask and the titles, the camera layer on the smoothed live clock, and a
/// stop's still borrowed from the scene's own camera.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s6_playing_preview() {
    // The mask is what the finished frame hides (a zoom's, from its camera: `playing_mask_px`).
    for kind in KINDS {
        assert_eq!(
            lane::drawn_while_playing(kind),
            matches!(kind, EffectKind::Text | EffectKind::Svg),
            "{kind:?}"
        );
    }
    // A label is a marker for the narration brief and never rendered.
    assert!(!lane::drawn_while_playing(EffectKind::Label));
    assert!(
        !lane::drawn_while_playing(EffectKind::Volume),
        "a volume has no visual"
    );

    assert!(lane::camera_clock_is_smoothed());
    let tick = naivepost::preview::TICK_MS;
    assert!(tick >= 10, "the tick is slow enough that this matters");

    let mut stop = fx(EffectKind::Speed, 6.0, 2.0);
    stop.rate = 0.0;
    assert!(fx_record::is_stop(&stop));
    let mut own = fx(EffectKind::Speed, 6.0, 2.0);
    own.rate = 1.0;
    assert!(!fx_record::is_stop(&own), "rate 1 is not a still");
    for kind in [
        EffectKind::Zoom,
        EffectKind::Text,
        EffectKind::Svg,
        EffectKind::Volume,
        EffectKind::Label,
    ] {
        assert!(
            !fx_record::is_stop(&fx(kind, 6.0, 2.0)),
            "{kind:?} is not a stop"
        );
    }
}

/// `the two 1× sound answers cannot be previewed`, and `mute` can.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s8_two_one_x_answers_cannot_be_previewed() {
    for answer in ["pitch", "own", "scene", "mute"] {
        let can = lane::previewable_sound(answer);
        assert_eq!(can, !matches!(answer, "own" | "scene"), "{answer}");
    }
    // The empty answer is the clip's own sound at the new rate: one clock, so it previews.
    assert!(lane::previewable_sound(""));
    assert!(lane::mute_silences_the_preview("mute"));
    for answer in ["", "pitch", "own", "scene"] {
        assert!(!lane::mute_silences_the_preview(answer), "{answer}");
    }
}

/// Only `scene` draws a tail, only past 0.05 s of debt and while the scene runs on; the plate waits for 60 px.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s9_debt_tail_and_plate() {
    // Debt = dur − Σ on-screen seconds, positive when the sound is behind.
    assert_eq!(lane::debt(5.0, 3.0), 2.0);
    assert_eq!(lane::debt(3.0, 5.0), -2.0);
    assert_eq!(lane::debt(4.0, 4.0), 0.0);

    // effects.debtTailMinSeconds
    assert_eq!(lane::DEBT_TAIL_MIN_SECONDS, 0.05);
    assert!(lane::draws_debt_tail("scene", 2.0, true));
    assert!(
        !lane::draws_debt_tail("own", 2.0, true),
        "1× to the effect's end closes its gap on its last frame"
    );
    assert!(!lane::draws_debt_tail("", 2.0, true), "no answer, no tail");
    assert!(
        !lane::draws_debt_tail("scene", 0.04, true),
        "under the floor is a rounding difference"
    );
    assert!(
        lane::draws_debt_tail("scene", -0.05, true),
        "the floor is the size of the debt, not its side"
    );
    assert!(
        !lane::draws_debt_tail("scene", 2.0, false),
        "a tail past the cut points at nothing"
    );

    assert_eq!(lane::plate_text(2.0), "sound 2.0 s behind");
    assert_eq!(lane::plate_text(-1.5), "sound 1.5 s ahead");
    assert_eq!(
        lane::plate_text(0.0),
        "",
        "a plate saying nothing is no plate"
    );

    // effects.plateMinPx — §2 says "once wider than 60 px" (the inventory "≥ 60"), so the edge is above.
    assert_eq!(lane::PLATE_MIN_PX, 60.0);
    assert!(!lane::plate_shown(59.9));
    assert!(!lane::plate_shown(60.0), "wider than, not as wide as");
    assert!(lane::plate_shown(60.1));
}

/// The debt is measured at the red line: the covering record's length less the seconds it has run by then.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s11_plate_debt_at_the_line() {
    let held = Fx {
        snd: "scene".into(),
        ..fx(EffectKind::Speed, 10.0, 5.0)
    };

    let held_one = std::slice::from_ref(&held);
    assert_eq!(lane::plate_debt_at(held_one, 13.0), 2.0);
    assert_eq!(
        lane::plate_text(lane::plate_debt_at(held_one, 13.0)),
        "sound 2.0 s behind"
    );

    assert_eq!(lane::plate_debt_at(held_one, 9.0), 0.0);
    assert!(lane::plate_for(lane::plate_debt_at(held_one, 9.0), 100.0).is_none());

    // At 14.9 s of a 5.0 s bar only 0.1 s is still owed; compared with a tolerance for the float subtraction.
    let near_end = lane::plate_debt_at(std::slice::from_ref(&held), 14.9);
    assert!(
        (near_end - 0.1).abs() < 1e-6,
        "0.1 s still owed at 14.9 of a 5.0 s bar, got {near_end}"
    );
    assert_eq!(
        lane::plate_debt_at(std::slice::from_ref(&held), 15.0),
        0.0,
        "the bar ended; nothing under the line"
    );
    assert_eq!(lane::plate_debt_at(std::slice::from_ref(&held), 20.0), 0.0);
    assert_eq!(
        lane::plate_debt_at(std::slice::from_ref(&held), 10.0),
        5.0,
        "at its start, all of it is owed"
    );

    // The earlier covering record answers (s10's ordering rule), not whichever has the bigger debt.
    let later = Fx {
        snd: "pitch".into(),
        ..fx(EffectKind::Speed, 12.0, 9.0)
    };
    assert_eq!(
        lane::plate_debt_at(&[later.clone(), held.clone()], 13.0),
        2.0
    );

    // A kind with no `snd` in §06#1's table says nothing about sound even with the field filled in.
    let caption = Fx {
        snd: "mute".into(),
        ..fx(EffectKind::Text, 12.0, 4.0)
    };
    assert_eq!(lane::plate_debt_at(&[caption], 13.0), 0.0);

    assert_eq!(lane::plate_debt_at(&[], 13.0), 0.0);
}

/// An unrealized panel reports width 0, "not measured yet": the width it asked for stands in.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s12_room_px_before_allocation() {
    assert_eq!(lane::room_px(0.0, 240.0), 240.0);
    assert_eq!(lane::room_px(900.0, 240.0), 900.0);
    assert_eq!(lane::room_px(70.0, 60.0), 70.0);

    // So the plate is provable headless.
    assert!(lane::plate_shown(lane::room_px(0.0, 240.0)));
    assert!(!lane::plate_shown(lane::room_px(0.0, 40.0)));
    assert!(lane::plate_for(2.0, lane::room_px(0.0, 240.0)).is_some());
    assert!(lane::plate_for(2.0, lane::room_px(0.0, 40.0)).is_none());
}
