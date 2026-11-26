//! F3.4 Text (caption) by hand — 06-effects F3.4 S1–S5: strings against the spec's wording, numbers it gives;
//! nothing here draws or re-derives what [`crate::cut_speed`], [`crate::fx_lane`] or [`crate::fx_record`] own.

use naivepost::cut::Fx;
use naivepost::fx_text::{self, BoxChoice, Form, LOWER_THIRD};
use naivepost::fx_zoom;
use naivepost::tools;

/// The box's fractions are of the finished frame (§06#1) while the hand drags in preview pixels.
const FRAME: (f64, f64) = (640.0, 360.0);

fn lower_third_box() -> naivepost::fx_text::Box_ {
    LOWER_THIRD
}

/// A fifth of the frame wide: the lower third's clamp leaves only 0…128 px of legal x, so a snap past it would
/// measure the clamp. Here the legal range is 0…384 in x and 0…302.4 in y.
const NARROW: naivepost::fx_text::Box_ = naivepost::fx_text::Box_ {
    cx: 0.5,
    cy: 0.78,
    wf: 0.4,
    hf: 0.16,
};

/// S1: arming says this flow's own words, then ⊕ Zoom's shared tail ([`fx_zoom::arm_tail`]).
#[test]
fn f3_4_s1_pressing_text_arms_the_gesture() {
    assert_eq!(fx_text::arm(false), fx_text::Press::Armed);
    // The em dash and the two spaces either side of it are in the spec's text.
    assert_eq!(
        fx_text::ARM_WORDS,
        "Drag the box the words go in \u{2014} anywhere on the picture, any shape. \
         A click puts one across the lower third. "
    );
    // With no marked stretch the tail offers 3 s from the red line, and names the stretch when there is one.
    assert_eq!(
        fx_text::arm_words(None),
        format!("{}{}", fx_text::ARM_WORDS, fx_zoom::arm_tail(None))
    );
    let marked = fx_text::arm_words(Some((12.0, 42.0)));
    assert!(marked.starts_with(fx_text::ARM_WORDS), "{marked}");
    // §A.4 quotes the arm in full.
    assert!(marked.contains("00:12 \u{2013} 00:42, 30.0 s"), "{marked}");

    // The dropdown entry is a toggle, so a second press puts the arm down.
    assert_eq!(fx_text::arm(true), fx_text::Press::Disarmed);
}

/// S2: a press that did not travel gets §06#1's no-box default `{0.5, 0.78, 0.8, 0.16}`, written into the record;
/// length from the selection, else 3 s (P.policy.effectDefaultSeconds), fades 0.3 (P.policy.effectDefaultFades).
#[test]
fn f3_4_s2_a_click_takes_the_lower_third() {
    let fx = fx_text::place(BoxChoice::Click, Some(12.0), None, FRAME).expect("a line is enough");
    assert_eq!(fx.kind, "text");
    assert_eq!((fx.t, fx.dur), (12.0, 3.0));
    assert_eq!((fx.trans, fx.tout), (0.3, 0.3));
    let box_ = naivepost::fx_text::Box_ {
        cx: fx.cx.unwrap(),
        cy: fx.cy.unwrap(),
        wf: fx.wf.unwrap(),
        hf: fx.hf.unwrap(),
    };
    assert_eq!(box_, LOWER_THIRD);
    assert_eq!(
        (
            LOWER_THIRD.cx,
            LOWER_THIRD.cy,
            LOWER_THIRD.wf,
            LOWER_THIRD.hf
        ),
        (0.5, 0.78, 0.8, 0.16)
    );

    let stretched =
        fx_text::place(BoxChoice::Click, Some(12.0), Some((30.0, 47.5)), FRAME).unwrap();
    assert_eq!((stretched.t, stretched.dur), (30.0, 17.5));
    assert_eq!(stretched.wf, Some(0.8));

    // `Fx::centre` answers {0.5, 0.78} for a text that stored nothing: a caption from before the box lands there.
    let bare = Fx {
        kind: "text".into(),
        ..Default::default()
    };
    assert_eq!(bare.centre(), (LOWER_THIRD.cx, LOWER_THIRD.cy));
}

/// S2: preview pixels become fractions of the finished frame; under the tiny-drag floor (§F's 12) it is a click.
#[test]
fn f3_4_s2_a_drag_keeps_the_box_and_tiny_drag_is_a_click() {
    // From (64, 240), 512 × 60 on a 640 × 360 preview: centre (0.5, 0.75), size (0.8, 0.166…).
    let dragged = fx_text::place(
        BoxChoice::Dragged {
            x: 64.0,
            y: 240.0,
            w: 512.0,
            h: 60.0,
        },
        Some(4.0),
        None,
        FRAME,
    )
    .unwrap();
    assert_eq!((dragged.cx.unwrap(), dragged.wf.unwrap()), (0.5, 0.8));
    assert_eq!(dragged.cy.unwrap(), (240.0 + 30.0) / 360.0);
    assert_eq!(dragged.hf.unwrap(), 60.0 / 360.0);

    // On a 1920 × 1080 preview the frame cancels out.
    let bigger = fx_text::place(
        BoxChoice::Dragged {
            x: 192.0,
            y: 720.0,
            w: 1536.0,
            h: 180.0,
        },
        Some(4.0),
        None,
        (1920.0, 1080.0),
    )
    .unwrap();
    assert_eq!(
        (bigger.cx.unwrap(), bigger.cy.unwrap()),
        (dragged.cx.unwrap(), dragged.cy.unwrap())
    );
    assert_eq!(
        (bigger.wf.unwrap(), bigger.hf.unwrap()),
        (dragged.wf.unwrap(), dragged.hf.unwrap())
    );

    let tiny = fx_text::place(
        BoxChoice::Dragged {
            x: 300.0,
            y: 40.0,
            w: fx_zoom::DRAG_MIN_PX - 1.0,
            h: 200.0,
        },
        Some(4.0),
        None,
        FRAME,
    )
    .unwrap();
    assert_eq!(tiny.wf.unwrap(), LOWER_THIRD.wf);
    assert_eq!(tiny.cy.unwrap(), LOWER_THIRD.cy);

    assert_eq!(fx_text::place(BoxChoice::Click, None, None, FRAME), None);
}

#[test]
fn f3_4_s3_the_form_is_titled_by_its_second() {
    assert_eq!(
        fx_text::form_title(75.0),
        format!("Text at {}", tools::mm_ss(75.0))
    );
    assert!(
        fx_text::form_title(0.0).starts_with("Text at "),
        "Text at 0:00"
    );
    assert!(fx_text::form_title(75.0).ends_with(&tools::mm_ss(75.0)));
}

/// S3: the fields and their order, the words first as they are what the caption is, plus §S3's two help sentences.
#[test]
fn f3_4_s3_the_form_asks_for_the_words_first() {
    assert_eq!(
        fx_text::FORM_FIELDS,
        [
            "Words",
            "Length (s)",
            "Fade in (s)",
            "Fade out (s)",
            "Curve"
        ]
    );
    assert_eq!(fx_text::WORDS_ROWS, 3);
    assert_eq!(
        fx_text::WORDS_HELP,
        "what is written over the picture. The words are fitted to the box you drew \u{2014} a longer line comes out \
         smaller, and Enter starts a new line."
    );
    assert_eq!(fx_text::FADES_HELP, "0 cuts them straight on|off");
}

/// S3: empty words are refused with §S3's sentence, a length under 0.3 s names its bound, and a valid form writes
/// the box, the typed newlines and the curve.
#[test]
fn f3_4_s3_empty_words_are_not_placed() {
    let base = Form {
        t: 6.0,
        dur: 2.0,
        trans: 0.3,
        tout: 0.3,
        curve: "Linear".into(),
        words: "hello".into(),
        on: lower_third_box(),
    };

    for blank in ["", "   ", "\n"] {
        let empty = Form {
            words: blank.into(),
            ..base.clone()
        };
        assert_eq!(
            fx_text::apply(&empty),
            Err(fx_text::NO_WORDS.to_string()),
            "{blank:?} is not a caption"
        );
    }
    assert_eq!(
        fx_text::NO_WORDS,
        "type the words and they go on the picture \u{2014} the form applies as you type it"
    );

    // length ≥ 0.3
    assert!(fx_text::apply(&Form {
        dur: 0.3,
        ..base.clone()
    })
    .is_ok());
    let short = fx_text::apply(&Form {
        dur: 0.29,
        ..base.clone()
    })
    .unwrap_err();
    assert!(short.contains("0.3 s"), "{short}");

    let written = fx_text::apply(&Form {
        words: "one\ntwo".into(),
        curve: "Glide".into(),
        ..base.clone()
    })
    .unwrap();
    assert_eq!(written.kind, "text");
    // §S4 breaks on typed newlines rather than re-deciding where the lines fall.
    assert_eq!(written.text, "one\ntwo");
    assert_eq!(
        (
            written.cx.unwrap(),
            written.cy.unwrap(),
            written.wf.unwrap(),
            written.hf.unwrap()
        ),
        (0.5, 0.78, 0.8, 0.16)
    );
    // Linear stays unwritten (§06#1: byte-identical re-save), Glide is named.
    assert_eq!(written.ease, fx_zoom::curve_stored("Glide"));
    assert_eq!(
        fx_text::apply(&Form {
            curve: "Linear".into(),
            ..base
        })
        .unwrap()
        .ease,
        ""
    );
}

/// S3's fades go through §A.2's `clampFades`, the function zoom and speed use, on this form's 0.3 s defaults.
#[test]
fn f3_4_s3_two_overrunning_fades_are_shared_once() {
    let base = Form {
        t: 0.0,
        dur: 0.3,
        trans: 0.3,
        tout: 0.3,
        curve: "Linear".into(),
        words: "hi".into(),
        on: lower_third_box(),
    };
    let fx = fx_text::apply(&base).unwrap();
    assert!(fx.trans + fx.tout <= fx.dur);
    // Equal asks share equally (§A.2's `share`).
    assert_eq!((fx.trans, fx.tout), (0.15, 0.15));

    // 3.0 + 0.5 over a 1 s band shares it in that 6:1 ratio, and neither goes negative.
    let one_sided = fx_text::apply(&Form {
        dur: 1.0,
        trans: 3.0,
        tout: 0.5,
        ..base
    })
    .unwrap();
    assert!(one_sided.trans > one_sided.tout);
    assert!(one_sided.trans + one_sided.tout <= 1.0 + 1e-12);
    assert_eq!((one_sided.trans, one_sided.tout), (6.0 / 7.0, 1.0 / 7.0));
}

/// S4: `≤ 12 lines of 0.58 em per character (min 7 pt)` with `lines·size·1.25 ≤ boxH`: wrap between words, hard-split
/// a long word, break on newlines, and past twelve lines the floor holds so the box overflows visibly.
#[test]
fn f3_4_s4_the_words_are_fitted_to_the_box() {
    // One short word in a wide box: height is the limit, one line of 1.25 sizes in a 60-unit box.
    let (size, lines) = fx_text::fit("hi", 400.0, 60.0);
    assert_eq!(lines, vec!["hi".to_string()]);
    assert_eq!(size, 60.0 / fx_text::LINE_HEIGHT_EM);

    let (wider, _) = fx_text::fit("hi", 800.0, 60.0);
    assert_eq!(wider, size);
    let (taller, taller_lines) = fx_text::fit("hi", 400.0, 120.0);
    assert_eq!(taller, 120.0 / fx_text::LINE_HEIGHT_EM);
    assert_eq!(taller_lines.len(), 1);

    let (small, wrapped) = fx_text::fit("one two three four five six seven", 200.0, 60.0);
    assert!(small < size, "{small} vs {size}");
    assert!(wrapped.len() > 1, "{wrapped:?}");
    let per_line = (200.0 / (small * fx_text::CHAR_ADVANCE_EM)).floor() as usize;
    assert!(per_line >= 2);
    for line in &wrapped {
        assert!(line.chars().count() <= per_line, "{line} of {per_line}");
    }

    // A blank typed line survives as an empty line.
    let (own_size, own) = fx_text::fit("a\n\nb", 400.0, 200.0);
    assert!(own_size > 0.0);
    assert_eq!(own, vec!["a".to_string(), String::new(), "b".to_string()]);

    let (_, split) = fx_text::fit("supercalifragilisticexpialidocious", 40.0, 200.0);
    assert!(split.len() > 1, "{split:?}");
    let longest = split.iter().map(|l| l.chars().count()).max().unwrap();
    let room = (40.0 / (fx_text::MIN_POINTS * fx_text::CHAR_ADVANCE_EM)).floor() as usize;
    assert!(longest <= room.max(1), "{split:?} against {room}");

    let paragraph = "word ".repeat(400);
    let (floored, many) = fx_text::fit(&paragraph, 200.0, 60.0);
    assert_eq!(floored, fx_text::MIN_POINTS);
    assert!(many.len() > fx_text::MAX_LINES, "{} lines", many.len());
    assert_eq!(fx_text::MAX_LINES, 12);
    assert_eq!(fx_text::CHAR_ADVANCE_EM, 0.58);
    assert_eq!(fx_text::LINE_HEIGHT_EM, 1.25);

    // No size and no lines, so no drawer has to guard against a zero-sized draw.
    assert_eq!(fx_text::fit("   ", 400.0, 60.0), (0.0, Vec::new()));
}

/// S4 (`baselines from 0.95`, `block centred`): a block taller than the box starts at the top, not above it.
#[test]
fn f3_4_s4_the_baselines_are_centred() {
    let y = 100.0;
    let (size, n) = (20.0, 2);
    let lines = fx_text::baselines(y, 100.0, size, n);
    // block = 2 × 20 × 1.25 = 50 in a 100-high box: 25 of air above, first baseline 19 below that.
    assert_eq!(lines, vec![y + 44.0, y + 69.0]);

    let filled = fx_text::baselines(y, 75.0, size, 3);
    assert_eq!(filled[0], y + size * fx_text::ASCENT_EM);
    let step = filled[1] - filled[0];
    assert_eq!(step, size * fx_text::LINE_HEIGHT_EM);

    let over = fx_text::baselines(y, 10.0, size, 4);
    assert_eq!(over[0], y + size * fx_text::ASCENT_EM);
    assert_eq!(fx_text::ASCENT_EM, 0.95);

    assert_eq!(fx_text::baselines(y, 100.0, size, 0), Vec::<f64>::new());
}

/// S4: the halo's three numbers; the render strokes at twice the preview's radius as a stroke straddles its path,
/// and never under a pixel.
#[test]
fn f3_4_s4_the_edge_is_a_dark_dilation() {
    assert_eq!(fx_text::EDGE_RADIUS_EM, 0.08);
    assert_eq!(fx_text::EDGE_ALPHA, 0.85);
    assert_eq!(fx_text::EDGE_STEPS, 16);

    assert_eq!(fx_text::edge_radius(50.0), 4.0);
    assert_eq!(fx_text::render_stroke_width(50.0), 8.0);
    assert_eq!(fx_text::edge_radius(fx_text::MIN_POINTS), 1.0);
    assert_eq!(fx_text::render_stroke_width(fx_text::MIN_POINTS), 2.0);
}

/// S5: a moved box snaps within 10 px to the frame's three lines on either axis, whichever of its own three is near.
#[test]
fn f3_4_s5_a_moved_box_snaps_to_the_frame_lines() {
    assert_eq!(fx_text::SNAP_PX, 10.0);
    assert_eq!(fx_text::frame_lines(640.0), [0.0, 320.0, 640.0]);
    assert_eq!(fx_text::move_lines(100.0, 200.0), [100.0, 200.0, 300.0]);

    let box_ = lower_third_box();
    let (x, _y, _w, _h) = box_.to_px(FRAME.0, FRAME.1);
    assert_eq!(x, 64.0);

    // Its left edge (327) is 7 px off the centre line, the only line in reach: lands with left on 320, 256 wide.
    let left_on_centre = fx_text::move_box(NARROW, (135.0, 0.0), FRAME);
    let (lx, _, lw, _) = left_on_centre.to_px(FRAME.0, FRAME.1);
    assert!((lx - 320.0).abs() < 1e-9, "{lx}");
    assert!((lw - 256.0).abs() < 1e-9, "{lw}");

    // Only its right edge (636) is in reach of 640: it slides to x=384, and a move never resizes.
    let right_on_frame = fx_text::move_box(NARROW, (188.0, 0.0), FRAME);
    let (rx, _, rw, rh) = right_on_frame.to_px(FRAME.0, FRAME.1);
    assert!((rx - 384.0).abs() < 1e-9, "{rx}");
    assert!((rx + rw - FRAME.0).abs() < 1e-9, "{}", rx + rw);
    assert!((rw - 256.0).abs() < 1e-9, "{rw}");
    assert!((rh - 57.6).abs() < 1e-9, "{rh}");

    // At 292, 420 and 548 nothing is within 10, so the hand's 292 stands.
    let free = fx_text::move_box(NARROW, (100.0, 0.0), FRAME);
    assert!((free.to_px(FRAME.0, FRAME.1).0 - 292.0).abs() < 1e-9);

    // Down: only the bottom (357.6) is in reach of 360, landing at y=302.4.
    let low = fx_text::move_box(NARROW, (0.0, 48.0), FRAME);
    let (_, ly, _, lh) = low.to_px(FRAME.0, FRAME.1);
    assert!((ly - 302.4).abs() < 1e-9, "{ly}");
    assert!((ly + lh - FRAME.1).abs() < 1e-9, "{}", ly + lh);

    // Thrown off the picture, no line is in reach: [`fx_text::Box_::clamp`] holds the box on the frame.
    let off_screen = fx_text::move_box(NARROW, (0.0, 400.0), FRAME);
    let (_, oy, _, oh) = off_screen.to_px(FRAME.0, FRAME.1);
    assert!((oy + oh - FRAME.1).abs() < 1e-9, "{}", oy + oh);

    // The bound is inclusive (`<=`): 310 snaps, 309 does not.
    assert_eq!(
        fx_text::snap_to(324.0, &fx_text::frame_lines(640.0), fx_text::SNAP_PX),
        320.0
    );
    assert_eq!(
        fx_text::snap_to(315.0, &fx_text::frame_lines(640.0), fx_text::SNAP_PX),
        320.0
    );
    assert_eq!(
        fx_text::snap_to(310.0, &fx_text::frame_lines(640.0), fx_text::SNAP_PX),
        320.0
    );
    assert_eq!(
        fx_text::snap_to(309.0, &fx_text::frame_lines(640.0), fx_text::SNAP_PX),
        309.0
    );
}
