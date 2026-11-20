// §06 §4 (2026-11-20, the person: "The zoom is actually crap, I can see the picture going left right / shaking
// horizontally, which I cannot see in the preview. It only happens during zoom … why is it going slowly up/down like
// staircases? why not smooth?"). A gliding zoom is drawn by `perspective` on the clip's frame grid, between pixels;
// `zoompan` placed its window on whole source pixels, so the glide stalled on every fifth frame and jumped.

use naivepost::cut::Fx;
use naivepost::produce_render::{self as render, Clip};
use naivepost::project::Produce;
use naivepost::render_fx::{self, Sample};

use crate::common;

/// The interview's push-in: 1.3 closer, the centre to 0.56, the top kept, gliding 1 s → 3 s, then held.
fn push_in() -> Vec<Sample> {
    let at = |t: f64, cx: f64, cy: f64, hf: f64| Sample { t, cx, cy, hf };
    vec![
        at(0.0, 0.5, 0.5, 1.0),
        at(1.0, 0.5, 0.5, 1.0),
        at(3.0, 0.56, 0.5 / 1.3, 1.0 / 1.3),
        at(4.0, 0.56, 0.5 / 1.3, 1.0 / 1.3),
    ]
}

#[test]
fn f3_1_a_gliding_zoom_on_a_known_grid_is_one_perspective_warp() {
    let mut clip = Clip {
        no: 1,
        on_screen: 30.0,
        rate: 1.0,
        frame: (1920, 1080),
        src: (1920, 1080),
        fps: 30.0,
        scratch: common::temp_root("f31-smooth"),
        ..Default::default()
    };
    clip.fx = vec![Fx {
        kind: "zoom".into(),
        t: 5.0,
        dur: 20.0,
        trans: 2.0,
        cx: Some(0.56),
        cy: Some(0.5 / 1.3),
        hf: Some(1.0 / 1.3),
        ..Default::default()
    }];
    let video = render::video_chain(&clip, &Produce::default(), None).join(",");
    assert!(video.contains("perspective="), "{video}");
    assert!(
        video.contains("interpolation=cubic") && video.contains("eval=frame"),
        "{video}"
    );
    assert!(
        video.contains("((in-1)/30)"),
        "on the clip's 30-a-second grid: {video}"
    );
    assert!(!video.contains("zoompan"), "{video}");
    // Off the picture's edge the black padding stays, with the old window.
    let off = render_fx::camera_chain_on(
        &[
            Sample {
                t: 0.0,
                cx: 0.5,
                cy: 0.5,
                hf: 1.0,
            },
            Sample {
                t: 1.0,
                cx: 0.05,
                cy: 0.05,
                hf: 0.6,
            },
        ],
        (1920, 1080),
        (1920, 1080),
        30.0,
    )
    .join(",");
    assert!(
        off.contains("color=black") && off.contains("zoompan"),
        "{off}"
    );
    // A grid not known: as before.
    assert!(
        render_fx::camera_chain_on(&push_in(), (1920, 1080), (1920, 1080), 0.0)
            .join(",")
            .contains("zoompan")
    );
}

/// Measured through ffmpeg: a black line on white, through the push-in. Its position, frame by frame, moves by an
/// even amount that changes only slowly (no stalls, no jumps), arrives where the rectangle says, and holds.
#[test]
fn f3_1_the_push_in_moves_the_picture_smoothly() {
    let chain = render_fx::camera_chain_on(&push_in(), (1920, 1080), (1920, 1080), 30.0).join(",");
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i",
            "color=white:s=1920x1080:r=30:d=4,drawbox=x=957:y=0:w=6:h=1080:color=black:t=fill,format=yuv420p",
            "-vf"])
        .arg(format!("fps=30,{chain},crop=1920:8:0:600,format=gray"))
        .args(["-f", "rawvideo", "-"])
        .output()
        .expect("ffmpeg runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (wide, rows) = (1920usize, 8usize);
    let xs: Vec<f64> = out
        .stdout
        .chunks_exact(wide * rows)
        .map(|frame| {
            let (mut sum, mut weight) = (0.0, 0.0);
            for col in 0..wide {
                let dark: f64 = (0..rows)
                    .map(|row| 255.0 - f64::from(frame[row * wide + col]))
                    .sum();
                if dark > 200.0 {
                    sum += dark * col as f64;
                    weight += dark;
                }
            }
            sum / weight
        })
        .collect();
    assert_eq!(xs.len(), 120);
    let steps: Vec<f64> = (31..89).map(|k| xs[k + 1] - xs[k]).collect();
    let worst = steps
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f64::max);
    assert!(
        worst < 0.5,
        "each frame moves about as much as the last (worst change {worst:.2} px): {steps:.2?}"
    );
    assert!(
        steps.iter().all(|step| *step < -1.0),
        "never a stall: {steps:.2?}"
    );
    // Where the rectangle puts the line: (960 − left) / width × 1920 with left = 0.56·1920 − width/2.
    let width = 1920.0 / 1.3;
    let expected = (960.0 - (0.56 * 1920.0 - width / 2.0)) / width * 1920.0;
    assert!(
        (xs[100] - expected).abs() < 1.5,
        "arrived at {expected:.1}: {:.1}",
        xs[100]
    );
    assert!(
        (xs[119] - xs[95]).abs() < 0.2,
        "and holds: {:.2} → {:.2}",
        xs[95],
        xs[119]
    );
}

/// A box stored to six places, the top kept (the interview's `cy` 0.384615, `hf` 0.769231), reaches 0.0005 px above
/// the picture: that is inside it, and the zoom is the smooth warp, not the padded `zoompan` (2026-11-20: every such
/// push-in in the interview fell back to the path that shakes).
#[test]
fn f3_1_a_box_on_the_edge_to_six_places_is_inside_the_picture() {
    let at = |t: f64, cx: f64, cy: f64, hf: f64| Sample { t, cx, cy, hf };
    let stored = [
        at(0.0, 0.5, 0.5, 1.0),
        at(1.5, 0.56, 0.384615, 0.769231),
        at(30.0, 0.56, 0.384615, 0.769231),
    ];
    let chain = render_fx::camera_chain_on(&stored, (1920, 1080), (1920, 1080), 30.0).join(",");
    assert!(
        chain.contains("perspective=") && !chain.contains("zoompan"),
        "{chain}"
    );
}
