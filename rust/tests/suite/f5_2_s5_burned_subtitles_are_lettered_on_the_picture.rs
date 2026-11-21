// F5.2 S5 / §08 §1 "Subtitles: burned in", through real ffmpeg: the clip's cues are lettered onto its picture, from a
// project folder whose name has a space, a colon and a quote. First rewrite, three faults stacked: the sheets were
// written at planning and deleted by S1 before the first encode, the filter named a bare `c000.srt` that ffmpeg looked
// for in whatever folder it was started from, and the sheets were numbered over the clips with cues only. Every
// render with burned-in subtitles ended "production failed".

use std::path::Path;
use std::process::Command;

use naivepost::cut::{Cut, Seg};
use naivepost::produce_exec as exec;
use naivepost::produce_render::{self as render, Clip};
use naivepost::produce_subtitles as subs;
use naivepost::project::{Container, Preset, Produce, Resolution, Subtitles};

fn ffmpeg(args: &[&str]) {
    let out = Command::new("ffmpeg")
        .args(["-y", "-v", "error"])
        .args(args)
        .output()
        .expect("ffmpeg runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn light_pixels(video: &Path, at: f64, bottom: bool) -> usize {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", &format!("{at}"), "-i"])
        .arg(video)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=320:180,format=gray",
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .expect("ffmpeg reads the frame");
    let pixels = out.stdout;
    let half = pixels.len() / 2;
    let part = if bottom {
        &pixels[half..]
    } else {
        &pixels[..half]
    };
    part.iter().filter(|value| **value > 128).count()
}

#[test]
fn f5_2_s5_burned_in_subtitles_are_on_the_picture() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("no ffmpeg here: the burn is not checked");
        return;
    }
    let root = crate::common::temp_dir("burn").join("proj: it's here");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).unwrap();
    let tree = naivepost::layout::Tree::new(&session).unwrap();
    let src = root.join("cam.mkv");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=640x360:r=30:d=4",
        "-f",
        "lavfi",
        "-i",
        "anullsrc=r=48000:cl=mono",
        "-t",
        "4",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "pcm_s16le",
        src.to_str().unwrap(),
    ]);
    let cut = Cut {
        segs: vec![Seg {
            s: 0.5,
            e: 3.5,
            ..Default::default()
        }],
        ..Default::default()
    };
    let settings = Produce {
        container: Container::Mp4,
        preset: Preset::Ultrafast,
        resolution: Resolution::P720,
        subtitles: Subtitles::BurnedIn,
        ..Default::default()
    };
    let project = naivepost::project::Project::default();
    let run = naivepost::produce_flow::snapshot(
        Some(cut),
        &tree,
        Vec::new(),
        settings,
        &project,
        None,
        "1".to_string(),
    );
    let source = src.display().to_string();
    let source_file = |clip: &Clip| Some((source.clone(), clip.seg_s));
    let refuse: &'static naivepost::produce_translate::Ask =
        Box::leak(Box::new(|_m: &str, _n: &[usize]| {
            Err("no translation here".to_string())
        }));
    let sources = Vec::new;
    let spoken = vec![
        subs::Word {
            text: "HELLO".into(),
            s: 0.6,
            e: 3.0,
        },
        subs::Word {
            text: "WORLD".into(),
            s: 1.0,
            e: 3.2,
        },
    ];
    let mats = exec::Materials {
        exists: &|_f| true,
        fx_for: &|_s: &Seg| Vec::new(),
        lanes: &[] as &[naivepost::cut::Lane],
        src_shape: (640, 360),
        wav_of: &|_e| None,
        wav_seconds: &|_e| None,
        footage_left: &render::unknown_footage,
        source_file: &source_file,
        on_recording: true,
        cues: exec::Cues::default(),
        sources: &sources,
        words: &|_c| spoken.clone(),
        translate: refuse,
        probe: &|_f| None,
        filmed_runs: naivepost::produce_plan_logs::NO_TAPE,
        base_of: &|_s| "cam".to_string(),
    };
    let plan = exec::plan(&run, &tree, &mats);
    let ran = exec::walk(
        &plan,
        &mats,
        |_l| {},
        |_s| Ok(()),
        |_a, _w| true,
        |command: &exec::Command| {
            let out = Command::new(&command.argv[0])
                .args(&command.argv[1..])
                .output()
                .map_err(|e| e.to_string())?;
            out.status
                .success()
                .then_some(())
                .ok_or_else(|| String::from_utf8_lossy(&out.stderr).into_owned())
        },
    );
    assert!(
        ran.muxed && ran.failed.is_none(),
        "the render finished: {:?}",
        ran.failed
    );
    let lit = light_pixels(&plan.video, 1.2, true);
    assert!(
        lit > 20,
        "the cue is lettered on the black picture's lower half ({lit} light pixels)"
    );
    assert_eq!(
        light_pixels(&plan.video, 1.2, false),
        0,
        "and nothing else is"
    );
}
