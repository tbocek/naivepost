//! §06-effects#9 (`A zoom carries cam, the row it was framed on, and the render draws it only on clips shown from
//! that camera, never over an insert`), the preview's half. A two-camera interview: a zoom framed on one camera, then
//! the scene's lens switched to the other, or a zoom running past its scene into a scene shown from the other camera.
//! First rewrite: the preview walked every zoom whatever its `cam`, so it kept zooming the other camera's picture
//! where the render shows it whole. The paused frame, the playing mask, a stop's still, the box a press can take and
//! the zoom's plate all read the zooms the scene under that second carries, as the render's clip there does.

use naivepost::cut::{Cut, Fx, Seg};
use naivepost::fx_zoom::{camera_at, Camera, SETTLED};
use naivepost::produce_render as render;
use naivepost::render_fx;
use naivepost::ui::cut_preview_frame as preview;
use naivepost::ui::cut_zoom_hand;

const FIT: (f64, f64) = (640.0, 360.0);

fn scene(s: f64, e: f64, cam: i32) -> Seg {
    Seg {
        s,
        e,
        cam,
        ..Default::default()
    }
}

/// A close-up gliding in and out, framed on camera row `cam`.
fn zoom(t: f64, dur: f64, cam: i32) -> Fx {
    Fx {
        kind: "zoom".into(),
        t,
        dur,
        trans: 0.5,
        tout: 0.5,
        cx: Some(0.3),
        cy: Some(0.35),
        hf: Some(0.4),
        cam,
        ease: "inout".into(),
        ..Default::default()
    }
}

fn stop(t: f64, dur: f64) -> Fx {
    Fx {
        kind: "speed".into(),
        t,
        dur,
        rate: 0.0,
        snd: "mute".into(),
        ..Default::default()
    }
}

/// The interview: 0–10 s shown from camera 1, 10–20 s from camera 0.
fn interview(fx: Vec<Fx>) -> Cut {
    Cut {
        segs: vec![scene(0.0, 10.0, 1), scene(10.0, 20.0, 0)],
        fx,
        ..Default::default()
    }
}

/// The camera the painted frame uses: paused at `line`, or playing on the live clock `live`.
fn seen(cut: &Cut, line: f64, live: Option<f64>) -> Camera {
    let frame = preview::describe_at(
        cut,
        line,
        live.is_some(),
        false,
        FIT,
        &preview::Held::default(),
    );
    preview::observe(&frame, live).camera
}

fn same(a: Camera, b: Camera) -> bool {
    (a.cx - b.cx).abs() < 1e-9 && (a.cy - b.cy).abs() < 1e-9 && (a.hf - b.hf).abs() < 1e-9
}

#[test]
fn sec_06_effects_9_s_a_lens_switched_off_the_zoom_s_camera_takes_the_zoom_off_the_preview() {
    // Framed on camera 0 at 0:02, then the scene's lens was switched to camera 1.
    let fx = vec![zoom(2.0, 4.0, 0), stop(3.0, 1.0)];
    let cut = interview(fx.clone());
    assert!(
        !same(camera_at(&fx, 3.5), SETTLED),
        "the zoom does hold a region at 3.5 s on its own camera"
    );
    assert!(
        same(seen(&cut, 3.5, None), SETTLED),
        "paused: camera 1's picture is shown whole, as the render shows it: {:?}",
        seen(&cut, 3.5, None)
    );
    assert!(
        same(seen(&cut, 1.0, Some(3.5)), SETTLED),
        "playing: the mask on the live clock reads the same zooms"
    );
    assert_eq!(
        preview::stop_box(&cut, 3.5, FIT),
        Some((0.0, 0.0, FIT.0, FIT.1)),
        "a stop's still borrows that same camera: the whole picture"
    );
    assert!(
        cut_zoom_hand::framed_boxes(&cut, 3.5, FIT).is_empty(),
        "no box of a zoom the picture does not show is offered to a press"
    );

    // The lens back on camera 0: the zoom is the preview's again.
    let mut back = cut.clone();
    back.segs[0].cam = 0;
    assert!(
        same(seen(&back, 3.5, None), camera_at(&fx, 3.5)),
        "shown from its own camera the zoom frames the picture"
    );
    assert_eq!(
        cut_zoom_hand::framed_boxes(&back, 3.5, FIT).len(),
        1,
        "and its box can be taken"
    );
}

#[test]
fn sec_06_effects_9_s_a_zoom_running_into_another_camera_s_scene_stops_on_the_preview_there() {
    // Framed on camera 1 at 0:08 for 5 s: it runs past its scene's end at 0:10 into camera 0's scene.
    let fx = vec![zoom(8.0, 5.0, 1)];
    let cut = interview(fx.clone());
    assert!(
        same(seen(&cut, 9.0, None), camera_at(&fx, 9.0)),
        "inside its own camera's scene the zoom holds"
    );
    assert!(
        same(seen(&cut, 11.5, None), SETTLED),
        "past the cut to camera 0 the picture is whole: {:?}",
        seen(&cut, 11.5, None)
    );
    assert!(
        same(seen(&cut, 9.0, Some(11.5)), SETTLED),
        "and so is the playing mask there"
    );
}

/// The render's own door: `plan_clips` filters each clip's effects, `camera_samples` walks them. At every sample
/// a clip takes, the preview frames what that clip renders.
#[test]
fn sec_06_effects_9_s_the_preview_frames_what_the_render_frames() {
    let mut fx = vec![zoom(2.0, 4.0, 0), zoom(8.0, 5.0, 1), zoom(14.0, 3.0, 0)];
    // A staying reframe on camera 0 earlier still settles camera 0's later scenes, in both.
    fx.push(Fx {
        stay: true,
        trans: 0.0,
        tout: 0.0,
        cx: Some(0.6),
        cy: Some(0.5),
        hf: Some(0.7),
        ..zoom(1.0, 1.0, 0)
    });
    let cut = interview(fx);
    let (clips, _) = render::plan_clips(
        &cut.segs,
        |_| cut.fx.clone(),
        "",
        |_| true,
        &[],
        &[],
        (1920, 1080),
        true,
        render::unknown_footage,
    );
    assert_eq!(clips.len(), 2, "one clip per scene");
    let mut checked = 0;
    for clip in &clips {
        for sample in render_fx::camera_samples(&clip.fx, clip.seg_s, clip.on_screen) {
            // A clip's last sample is the next scene's first second, which that scene answers.
            if sample.t >= clip.seg_s + clip.on_screen - 1e-6 {
                continue;
            }
            let rendered = Camera {
                cx: sample.cx,
                cy: sample.cy,
                hf: sample.hf,
            };
            let shown = seen(&cut, sample.t, None);
            assert!(
                same(rendered, shown),
                "clip {} at {:.3} s: the render frames {rendered:?}, the preview {shown:?}",
                clip.no,
                sample.t
            );
            checked += 1;
        }
    }
    assert!(checked > 20, "the zooms were walked ({checked} samples)");
}
