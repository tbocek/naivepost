// §06 §4, answer A (2026-11-21): when the output's shape is not the recording's (a 9:16 short cut from 16:9 footage), a
// zoom looks at a part of the PICTURE in the output's shape and that part fills the frame; it never zooms into the bars
// a letterboxed frame carries, and the preview frames it the same way. First rewrite: the render measured the zoom on
// the letterboxed frame, bars included, while the preview drew a box in the recording's shape, so the two disagreed.

use naivepost::fx_zoom::Camera;
use naivepost::render_fx::{self, Sample};
use naivepost::ui::cut_preview_frame::camera_rect_px_shaped;

const SRC: (i32, i32) = (1920, 1080);
const SHORT: (i32, i32) = (1080, 1920);

fn canvas_rect(sample: &Sample) -> (f64, f64, f64, f64) {
    let (fw, fh) = (f64::from(SHORT.0), f64::from(SHORT.1));
    let h = sample.hf * fh;
    let w = h * fw / fh;
    (sample.cx * fw - w / 2.0, sample.cy * fh - h / 2.0, w, h)
}

#[test]
fn s4_a_deep_zoom_in_a_short_is_a_short_shaped_part_of_the_picture() {
    let zoomed = render_fx::onto_picture(
        &[Sample {
            t: 0.0,
            cx: 0.5,
            cy: 0.5,
            hf: 0.5,
        }],
        SRC,
        SHORT,
    );
    let (x, y, w, h) = canvas_rect(&zoomed[0]);
    // The picture sits in the middle of the short: 1080 × 607.5, from y = 656.25.
    let (top, bottom) = (656.25, 656.25 + 607.5);
    assert!(
        y >= top - 1e-6 && y + h <= bottom + 1e-6,
        "all picture, no bar: y {y}..{}",
        y + h
    );
    assert!(
        x >= -1e-6 && x + w <= 1080.0 + 1e-6,
        "inside the width: {x}..{}",
        x + w
    );
    assert!(
        (w / h - 9.0 / 16.0).abs() < 1e-6,
        "the short's own shape: {w} × {h}"
    );
    assert!(
        (h - 0.5 * 607.5).abs() < 1e-6,
        "half the picture's height, as the zoom asked: {h}"
    );
}

#[test]
fn s4_at_rest_the_short_shows_the_whole_frame_and_a_glide_never_jumps() {
    let rest = render_fx::onto_picture(
        &[Sample {
            t: 0.0,
            cx: 0.5,
            cy: 0.5,
            hf: 1.0,
        }],
        SRC,
        SHORT,
    );
    assert_eq!(
        (rest[0].cx, rest[0].cy, rest[0].hf),
        (0.5, 0.5, 1.0),
        "the whole letterboxed frame"
    );
    let glide: Vec<Sample> = (0..=100)
        .map(|k| Sample {
            t: f64::from(k),
            cx: 0.3,
            cy: 0.4,
            hf: 1.0 - 0.6 * f64::from(k) / 100.0,
        })
        .collect();
    let moved = render_fx::onto_picture(&glide, SRC, SHORT);
    for pair in moved.windows(2) {
        assert!(
            (pair[1].hf - pair[0].hf).abs() < 0.03,
            "no jump: {:?} → {:?}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn s4_a_project_in_the_recording_s_shape_zooms_as_before() {
    let asked = [Sample {
        t: 0.0,
        cx: 0.3,
        cy: 0.6,
        hf: 0.4,
    }];
    assert_eq!(render_fx::onto_picture(&asked, SRC, SRC), asked.to_vec());
}

#[test]
fn s4_the_preview_frames_the_zoom_where_the_render_does() {
    // Deep enough that the window is wholly the short's shape.
    let camera = Camera {
        cx: 0.3,
        cy: 0.4,
        hf: 0.5,
    };
    let fit = (1600.0, 900.0);
    let (px, py, pw, ph) = camera_rect_px_shaped(&camera, fit, Some(9.0 / 16.0));
    assert!(
        (pw / ph - 9.0 / 16.0).abs() < 1e-6,
        "the preview's box is the short's shape: {pw} × {ph}"
    );
    // The render's window, back on the picture's own fractions.
    let rendered = render_fx::onto_picture(
        &[Sample {
            t: 0.0,
            cx: camera.cx,
            cy: camera.cy,
            hf: camera.hf,
        }],
        SRC,
        SHORT,
    );
    let (x, y, w, h) = canvas_rect(&rendered[0]);
    let (left, top) = (0.0, 656.25);
    let render_frac = (
        (x - left) / 1080.0,
        (y - top) / 607.5,
        w / 1080.0,
        h / 607.5,
    );
    let preview_frac = (px / fit.0, py / fit.1, pw / fit.0, ph / fit.1);
    for (a, b) in [
        (render_frac.0, preview_frac.0),
        (render_frac.1, preview_frac.1),
        (render_frac.2, preview_frac.2),
        (render_frac.3, preview_frac.3),
    ] {
        assert!(
            (a - b).abs() < 1e-6,
            "render {render_frac:?} against preview {preview_frac:?}"
        );
    }
    // In the recording's own shape the preview keeps its box as before.
    assert_eq!(
        camera_rect_px_shaped(&camera, fit, None),
        naivepost::ui::cut_preview_frame::camera_rect_px_shaped(&camera, fit, Some(16.0 / 9.0))
    );
}
