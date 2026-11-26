//! §06-effects#4-render and 08 F5.2 S5: the camera frames the picture first, then burned cues are printed on the
//! finished frame, then titles and images over them, so a zoom never magnifies or crops the cues.

use naivepost::cut::Fx;
use naivepost::produce_render as render;
use naivepost::produce_render::Clip;
use naivepost::project::Produce;

use crate::common;

/// A clip of 640 × 360 footage held closer by a parked zoom on the picture's middle past its whole length.
fn zoomed_clip(scratch: &std::path::Path, fps: f64) -> Clip {
    Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 2.0,
        rate: 1.0,
        frame: (640, 360),
        src: (640, 360),
        fps,
        on_recording: true,
        scratch: scratch.to_path_buf(),
        fx: vec![Fx {
            kind: "zoom".into(),
            t: 0.0,
            dur: 5.0,
            cx: Some(0.5),
            cy: Some(0.5),
            hf: Some(0.5),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn sec_06_effects_4_render_the_burned_cues_come_after_the_camera_in_the_chain() {
    let scratch = common::temp_root("burned-order");
    for (fps, what) in [(0.0, "a parked camera"), (30.0, "on a frame grid")] {
        let mut clip = zoomed_clip(&scratch, fps);
        if fps > 0.0 {
            // A moving camera too: the same zoom gliding in over its first half second.
            clip.fx[0].trans = 0.5;
        }
        let chain = render::video_chain(&clip, &Produce::default(), Some("c001.srt"));
        let camera = chain
            .iter()
            .position(|filter| {
                filter.starts_with("crop=")
                    || filter.starts_with("perspective=")
                    || filter.starts_with("zoompan=")
            })
            .unwrap_or_else(|| panic!("{what}: the zoom is in the chain: {chain:?}"));
        let cues = chain
            .iter()
            .position(|filter| filter.starts_with("subtitles="))
            .unwrap_or_else(|| panic!("{what}: the cues are burned: {chain:?}"));
        assert!(
            camera < cues,
            "{what}: the camera frames the picture before the cues are printed on it: {chain:?}"
        );
    }
}

/// Through ffmpeg: a bottom cue under a close-up on the middle is still in the finished frame.
#[test]
fn sec_06_effects_4_render_a_close_up_does_not_crop_the_burned_cue_away() {
    let scratch = common::temp_root("burned-pixels");
    std::fs::write(
        scratch.join("c001.srt"),
        "1\n00:00:00,000 --> 00:00:05,000\nMMMMMMMMMMMM\n",
    )
    .expect("the cue sheet is written");
    let clip = zoomed_clip(&scratch, 0.0);
    let chain = render::video_chain(&clip, &Produce::default(), Some("c001.srt")).join(",");
    let out = std::process::Command::new("ffmpeg")
        .current_dir(&scratch)
        .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i"])
        .arg("color=black:s=640x360:r=30:d=1")
        .arg("-filter_complex")
        .arg(format!("[0:v]{chain},format=gray[v]"))
        .args(["-map", "[v]", "-frames:v", "1", "-f", "rawvideo", "-"])
        .output()
        .expect("ffmpeg runs");
    assert!(
        out.status.success(),
        "the graph runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        out.stdout.len(),
        640 * 360,
        "one grey frame at the clip's size"
    );
    let lit = out.stdout.iter().filter(|level| **level > 160).count();
    assert!(
        lit > 200,
        "the cue is printed on the finished frame ({lit} light pixels)"
    );
    // At the bottom where the cue stands, not magnified into the middle.
    let top_half = out.stdout[..640 * 180]
        .iter()
        .filter(|level| **level > 160)
        .count();
    assert_eq!(top_half, 0, "nothing of the cue reaches the upper half");
}
