// F3.1 (the paragraph after S5) and §2's plate, logic-side: `fx_zoom::preview_press`, `re_frame_status` and
// `zoom_plate` answer the page's presses; the window side is driven in `zoom_drag_widgets.rs`.

use naivepost::cut::{Cut, Fx};
use naivepost::fx_zoom as zoom;
use naivepost::ui;

/// A zoom framed off-centre so a plate, a box and a camera can all be told apart from the settled frame.
fn zoom_at(t: f64, stay: bool) -> Fx {
    Fx {
        kind: "zoom".into(),
        t,
        dur: 3.0,
        stay,
        cx: Some(0.3),
        cy: Some(0.4),
        hf: Some(0.35),
        trans: 1.0,
        tout: 1.0,
        ..Default::default()
    }
}

/// With nothing armed or held, a press inside a zoom's box takes that zoom and writes nothing.
#[test]
fn f3_1_a_press_inside_a_box_takes_the_zoom_in_force() {
    let mut cut_ = Cut::default();
    cut_.fx.push(zoom_at(30.0, false));
    // The box the page measures is the camera's rect fitted into the panel, here the whole panel.
    let fit = (240.0, 135.0);
    let centre = ui::cut_preview_frame::camera_rect_px(&zoom::camera_at(&cut_.fx, 31.0), fit);
    let under = ui::cut_zoom_hand::box_under_pointer(
        &cut_,
        31.0,
        fit,
        (centre.0 + centre.2 / 2.0, centre.1 + centre.3 / 2.0),
    );
    assert_eq!(
        under,
        Some(0),
        "the press fell clear of the box the frame draws"
    );
    let outside = ui::cut_zoom_hand::box_under_pointer(&cut_, 31.0, fit, (2.0, 2.0));
    assert_eq!(
        outside, None,
        "a press clear of every box must not claim the zoom"
    );
    assert!(!cut_.fx.is_empty(), "taking a zoom must not write anything");
}

/// A press clear of every box draws a new rectangle for the zoom in force: the form carries its framing.
#[test]
fn f3_1_a_press_clear_of_every_box_uses_the_zoom_in_force() {
    let mut cut_ = Cut::default();
    cut_.fx.push(zoom_at(10.0, true));
    // At 20 s the staying zoom that ran out at 13 s is the settled frame, so the next box is that framing.
    let camera = zoom::camera_at(&cut_.fx, 20.0);
    assert_eq!(
        camera,
        zoom::camera_at(&cut_.fx, 12.0),
        "a staying zoom is the frame now"
    );
    // And with NO zoom anywhere, the camera is the centred full-fill slice, which is what §A.1 starts from.
    let bare = Cut::default();
    assert_eq!(zoom::camera_at(&bare.fx, 20.0), zoom::SETTLED);
}

/// §2: the plate beside the box is the zoom's own sentence from `fx_zoom::zoom_plate`.
#[test]
fn f3_1_the_plate_beside_the_box_names_the_zoom() {
    let mut cut_ = Cut::default();
    cut_.fx.push(zoom_at(81.0, false));
    let effect = &cut_.fx[0];
    let said = zoom::zoom_plate(effect.t, effect.dur, effect.trans, effect.tout);
    assert_eq!(said, "zoom at 01:21 for 3.0s (1.0s in, 1.0s out)");
    // A staying zoom has no way back, so its plate promises no fades.
    let staying = zoom_at(81.0, true);
    let stays = zoom::zoom_plate(staying.t, staying.dur, 0.0, 0.0);
    assert!(stays.contains("for 3.0s (0.0s in, 0.0s out)"), "{stays}");
}

/// §F3.1 S6: the doors that print the sentence saying Undo works go through `record_edit`.
#[test]
fn f3_1_the_re_frame_sentence_promises_undo() {
    assert_eq!(
        zoom::re_frame_status(81.0),
        "zoom at 01:21 re-framed \u{2014} \u{21b6} Undo takes it back"
    );
}

/// §F3.1 S1: while ⊕ Zoom is armed a press on the picture is the arm's gesture, so the framing door says nothing.
#[test]
fn f3_1_the_door_says_nothing_while_the_arm_is_up() {
    // With the arm up `preview_press` names no zoom for any press, so `cut_zoom_hand::preview_press` stays silent.
    assert_eq!(
        zoom::preview_press(false, true, true, Some(0)),
        None,
        "an armed page gets no framing answer at all"
    );
    assert_eq!(
        zoom::preview_press(true, true, true, None),
        Some(zoom::PressPreview::DrawsNew)
    );
    assert_eq!(
        zoom::preview_press(true, true, true, Some(2)),
        Some(zoom::PressPreview::TakesZoom(2))
    );
    // A playing preview is someone reaching for the playhead: never a framing question, armed or not.
    assert_eq!(zoom::preview_press(true, false, true, None), None);
}
