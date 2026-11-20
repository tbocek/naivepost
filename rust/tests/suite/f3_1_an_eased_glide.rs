// F3.1 / §06 §4 (2026-11-20, the person: "and why zoom so slow? … do all 3"). A zoom's glide eases in and out
// (Ease in-out, the default for a new zoom), comes closer evenly (the window's size geometric, its centre in step so
// the top it keeps stays kept), goes back out the right way round, and the render follows the same curve.

use naivepost::cut::Fx;
use naivepost::fx_zoom::{self as zoom, camera_at, eased, EASE_IN_OUT};
use naivepost::render_fx;

/// The interview's push-in: from the whole frame to 1.3 closer, the top kept, gliding in over `glide` seconds from 10 s,
/// held to 20 s, then gliding back out over a second.
fn push_in(ease: &str, glide: f64) -> Fx {
    Fx {
        kind: "zoom".into(),
        t: 10.0,
        dur: 10.0,
        trans: glide,
        tout: 1.0,
        cx: Some(0.56),
        cy: Some(0.5 / 1.3),
        hf: Some(1.0 / 1.3),
        ease: ease.into(),
        ..Default::default()
    }
}

#[test]
fn f3_1_ease_in_out_starts_and_lands_gently() {
    assert_eq!(
        (
            eased(0.0, EASE_IN_OUT),
            eased(0.5, EASE_IN_OUT),
            eased(1.0, EASE_IN_OUT)
        ),
        (0.0, 0.5, 1.0)
    );
    assert!(eased(0.02, EASE_IN_OUT) < 0.002, "no speed at the start");
    assert!(1.0 - eased(0.98, EASE_IN_OUT) < 0.002, "nor at the end");
    let middle = (eased(0.51, EASE_IN_OUT) - eased(0.49, EASE_IN_OUT)) / 0.02;
    assert!(
        (middle - 1.5).abs() < 0.01,
        "half again as fast as the straight line in the middle: {middle}"
    );
    assert_eq!(eased(0.3, ""), 0.3, "Linear is the straight line");
    assert_eq!(zoom::curve_stored("Ease in-out"), EASE_IN_OUT);
    assert_eq!(zoom::curve_stored("Linear"), "");
    assert_eq!(
        (zoom::curve_shown(EASE_IN_OUT), zoom::curve_shown("")),
        ("Ease in-out", "Linear")
    );
}

#[test]
fn f3_1_the_glide_comes_closer_evenly_and_keeps_the_top() {
    let fx = [push_in(EASE_IN_OUT, 1.5)];
    // Halfway through the glide's time the picture is halfway closer in ratio: 1/√1.3, not the straight line's 1.15.
    let halfway = camera_at(&fx, 10.75);
    assert!(
        (halfway.hf - 1.0 / 1.3f64.sqrt()).abs() < 1e-6,
        "{halfway:?}"
    );
    for k in 0..=30 {
        let camera = camera_at(&fx, 10.0 + 1.5 * f64::from(k) / 30.0);
        assert!(
            (camera.cy - camera.hf / 2.0).abs() < 1e-9,
            "the top stays the top at every frame: {camera:?}"
        );
    }
    // Even: each step of the glide's curve brings the same share closer (geometric), so with a straight time the
    // closeness ratio between equal steps is constant.
    let linear = [push_in("", 1.5)];
    let at = |s: f64| camera_at(&linear, 10.0 + 1.5 * s).hf;
    let (first, last) = (at(0.1) / at(0.0), at(1.0) / at(0.9));
    assert!(
        (first - last).abs() < 1e-9,
        "the same share closer at the start as at the end: {first} {last}"
    );
}

#[test]
fn f3_1_the_glide_out_goes_from_the_region_back_to_the_frame() {
    let fx = [push_in(EASE_IN_OUT, 1.5)];
    // Out from 19 s to 20 s: still close just after it starts, wide just before it ends, and never jumping.
    let early = camera_at(&fx, 19.05);
    let late = camera_at(&fx, 19.95);
    assert!(
        early.hf < 0.78,
        "just after the glide out starts the picture is still close: {early:?}"
    );
    assert!(
        late.hf > 0.99,
        "and just before it ends it is wide again: {late:?}"
    );
    let mut before = camera_at(&fx, 19.0).hf;
    for k in 1..=30 {
        let now = camera_at(&fx, 19.0 + f64::from(k) / 30.0).hf;
        assert!(
            now >= before - 1e-12 && now - before < 0.02,
            "out, a little each frame: {before} -> {now}"
        );
        before = now;
    }
}

/// Measured through ffmpeg, as the render draws it: the frame's bottom edge (the top is kept) travels as the eased
/// curve says — slowly at first, quickest in the middle, slowly at the end — never jumping, and it holds once in.
#[test]
fn f3_1_the_render_follows_the_eased_curve() {
    let fx = vec![Fx {
        t: 1.0,
        dur: 3.0,
        tout: 0.0,
        stay: false,
        ..push_in(EASE_IN_OUT, 1.5)
    }];
    let samples = render_fx::camera_samples(&fx, 0.0, 4.0);
    assert!(
        samples.len() > 40,
        "the glide is sampled densely: {} samples",
        samples.len()
    );
    let chain = render_fx::camera_chain_on(&samples, (1920, 1080), (1920, 1080), 30.0).join(",");
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i",
            "color=white:s=1920x1080:r=30:d=4,drawbox=x=0:y=800:w=1920:h=6:color=black:t=fill,format=yuv420p",
            "-vf"])
        .arg(format!("fps=30,{chain},crop=8:1080:300:0,format=gray"))
        .args(["-f", "rawvideo", "-"])
        .output()
        .expect("ffmpeg runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (high, wide) = (1080usize, 8usize);
    let ys: Vec<f64> = out
        .stdout
        .chunks_exact(high * wide)
        .map(|frame| {
            let (mut sum, mut weight) = (0.0, 0.0);
            for row in 0..high {
                let dark: f64 = (0..wide)
                    .map(|col| 255.0 - f64::from(frame[row * wide + col]))
                    .sum();
                if dark > 200.0 {
                    sum += dark * row as f64;
                    weight += dark;
                }
            }
            sum / weight
        })
        .collect();
    let steps: Vec<f64> = (30..75).map(|k| ys[k + 1] - ys[k]).collect();
    let fastest = steps.iter().cloned().fold(0.0, f64::max);
    assert!(
        steps[0] < fastest / 4.0 && steps[steps.len() - 1].abs() < fastest / 4.0,
        "gentle at both ends: {steps:.2?}"
    );
    let peak = steps.iter().position(|step| *step == fastest).unwrap();
    assert!(
        (15..30).contains(&peak),
        "quickest in the middle: {steps:.2?}"
    );
    let jump = steps
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f64::max);
    assert!(
        jump < 1.0,
        "no frame jumps against the next (worst {jump:.2} px): {steps:.2?}"
    );
    // The line's middle at y 802.5 of the frame (6 px from 800), with the window 1/1.3 of the height from the top.
    assert!(
        (ys[100] - 802.5 * 1.3).abs() < 1.0,
        "arrived: {:.1}",
        ys[100]
    );
    // And holds to the zoom's end, which is the clip's: a zoom held to its end with no glide out is wide only AFTER it
    // (2026-11-20: the render drew a straight line from "in" to the wide frame at the end second, creeping back out).
    assert!(
        (ys[119] - ys[80]).abs() < 0.2,
        "and holds to the end: {:.2} → {:.2}",
        ys[80],
        ys[119]
    );
}
