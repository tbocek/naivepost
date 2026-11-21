//! F3.2 / §06-effects#4-render (`the camera at each sample is the preview's`): picking a shape puts a staying zoom
//! at 0:00 holding the whole frame, and every zoom drawn after it is a passing close-up. First rewrite: the render
//! replaced every camera sample at or after ANY staying zoom's start with that zoom's rect, so on a 9:16 cut a zoom
//! drawn at 1:00 showed in the preview and rendered as the plain frame, and a staying zoom's own glide in never
//! reached the render either. The render's camera must be `fx_zoom::camera_at` at every sample it takes.

use naivepost::cut::{Cut, Fx};
use naivepost::fx_aspect;
use naivepost::fx_zoom::{self, camera_at, Rect};
use naivepost::produce_fx_chain;
use naivepost::produce_render::Clip;
use naivepost::render_fx;

use crate::common;

/// A box drawn on a 1920 × 1080 picture around its upper left, at `at`, through the form the drag opens.
fn drawn(cut: &Cut, at: f64) -> Fx {
    let form = fx_zoom::form_from_drag(
        Rect {
            x: 200.0,
            y: 150.0,
            w: 600.0,
            h: 340.0,
        },
        1920.0,
        1080.0,
        at,
        None,
        &cut.fx,
        fx_zoom::aspect_is_set(cut),
        0,
    );
    fx_zoom::apply(&form).expect("a 3 s camera move clears the floor")
}

/// The render's samples against the preview's walk, second by second of what the render samples.
fn render_is_the_preview(fx: &[Fx], from: f64, span: f64, what: &str) {
    let samples = render_fx::camera_samples(fx, from, span);
    assert!(samples.len() > 2, "{what}: the zooms are sampled");
    for sample in samples {
        let seen = camera_at(fx, sample.t);
        assert!(
            (sample.cx - seen.cx).abs() < 1e-9
                && (sample.cy - seen.cy).abs() < 1e-9
                && (sample.hf - seen.hf).abs() < 1e-9,
            "{what}: at {:.3} s the render's camera is {sample:?}, the preview's {seen:?}",
            sample.t
        );
    }
}

#[test]
fn f3_2_the_render_s_camera_is_the_preview_s_with_and_without_a_staying_zoom() {
    // No staying zoom: two passing close-ups.
    let mut plain = Cut::default();
    let first = drawn(&plain, 10.0);
    plain.fx.push(first);
    let second = drawn(&plain, 40.0);
    plain.fx.push(second);
    render_is_the_preview(&plain.fx, 0.0, 60.0, "no staying zoom");

    // The shape's staying zoom at 0:00, then a close-up at 1:00 (the scenario that rendered the plain frame).
    let mut shaped = Cut::default();
    fx_aspect::apply(&mut shaped, "9:16");
    assert!(
        fx_zoom::a_staying_zoom_exists(&shaped.fx),
        "the shape placed its staying zoom"
    );
    let close_up = drawn(&shaped, 60.0);
    assert!(
        !close_up.stay,
        "with a staying zoom there, a drawn zoom pulls back"
    );
    shaped.fx.push(close_up);
    render_is_the_preview(
        &shaped.fx,
        0.0,
        120.0,
        "the shape's staying zoom, then a zoom at 1:00",
    );

    // A staying reframe that glides in (a hand-edited or proposed record), then a close-up drawn after it.
    let mut reframed = shaped.clone();
    reframed.fx.push(Fx {
        kind: "zoom".into(),
        t: 30.0,
        dur: 4.0,
        trans: 1.5,
        stay: true,
        cx: Some(0.6),
        cy: Some(0.45),
        hf: Some(0.5),
        ease: fx_zoom::EASE_IN_OUT.into(),
        ..Default::default()
    });
    render_is_the_preview(&reframed.fx, 0.0, 120.0, "a staying zoom's own glide in");
}

#[test]
fn f3_2_a_zoom_drawn_after_the_shape_s_staying_zoom_reaches_the_encode() {
    let mut cut = Cut::default();
    fx_aspect::apply(&mut cut, "9:16");
    let close_up = drawn(&cut, 60.0);
    cut.fx.push(close_up.clone());
    // The preview holds the region from 1:01 to 1:02.
    let held = camera_at(&cut.fx, 61.5);
    assert!(
        (held.hf - close_up.hf.unwrap()).abs() < 1e-9,
        "the preview holds the drawn box: {held:?}"
    );
    // The clip over 0:58–1:08 on its frame grid: the camera moves in it, so its chain is not empty.
    let scratch = common::temp_root("f3-2-scratch");
    let clip = Clip {
        no: 1,
        seg_s: 58.0,
        on_screen: 10.0,
        rate: 1.0,
        frame: (1920, 1080),
        src: (1920, 1080),
        fps: 30.0,
        frames: 300,
        on_recording: true,
        scratch: scratch.clone(),
        ..Default::default()
    };
    let built = produce_fx_chain::for_clip(&clip, &cut.fx, clip.src, &scratch);
    let chain = built.video.join(",");
    assert!(
        chain.contains("perspective="),
        "the zoom drawn at 1:00 is in the clip's picture chain: {chain:?}"
    );
}
