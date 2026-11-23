// F2.12 S5 / F3.5 (2026-11-19) — a still in the finished video, encoded for real: laid OVER the footage it replaces the
// picture and the camera's sound plays on under it (read from the footage the clip stands on, sought to its second;
// silenced, it is silent), and an ▨ Image of a raster is composited in its box with its own shape kept, as the preview
// draws it (the box is not stretched to).
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::produce_fx_chain::for_clip;
use naivepost::produce_render::Clip;

use crate::common;

fn workspace(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("np-still-render-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Ten seconds of moving picture with a steady tone under it.
fn footage(dir: &std::path::Path) -> std::path::PathBuf {
    let source = dir.join("take.mp4");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=30:d=10",
        ])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:d=10",
            "-pix_fmt",
            "yuv420p",
            "-shortest",
        ])
        .arg(&source)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success());
    source
}

/// A solid 64 x 32 picture (aspect 2), every pixel opaque.
fn png(dir: &std::path::Path) -> std::path::PathBuf {
    let surface =
        gtk4::cairo::ImageSurface::create(gtk4::cairo::Format::ARgb32, 64, 32).expect("surface");
    {
        let cr = gtk4::cairo::Context::new(&surface).expect("context");
        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        cr.paint().expect("paint");
    }
    let path = dir.join("shot.png");
    let mut file = std::fs::File::create(&path).expect("png file");
    surface.write_to_png(&mut file).expect("png written");
    path
}

/// The loudest sample of a file's sound, in dB.
fn loudest(file: &std::path::Path) -> f64 {
    let out = std::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-i"])
        .arg(file)
        .args(["-map", "0:a", "-af", "volumedetect", "-f", "null", "-"])
        .output()
        .expect("ffmpeg runs");
    String::from_utf8_lossy(&out.stderr)
        .split("max_volume:")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|db| db.parse().ok())
        .unwrap_or(f64::NEG_INFINITY)
}

/// The clip a cut of one still laid over 0–4 s of the footage encodes to, through the planner's own door, and the
/// encode run.
fn encoded_over(
    dir: &std::path::Path,
    take: &std::path::Path,
    still: &str,
    mute: bool,
) -> std::path::PathBuf {
    let (_root, tree) = common::tree_in(&format!("still-over-{mute}"));
    let cut = Cut {
        segs: vec![Seg {
            s: 2.0,
            e: 6.0,
            ins: still.to_string(),
            mute,
            ..Default::default()
        }],
        aspect: "16:9".into(),
        ..Default::default()
    };
    let run = crate::common::produce_run(
        Some(cut),
        &tree,
        Vec::new(),
        naivepost::project::Produce {
            blurred_edges: false,
            ..Default::default()
        },
        &naivepost::project::Project::default(),
        None,
        naivepost::narrate_screen::CAPTIONS.to_string(),
    );
    let take = take.display().to_string();
    let exists = |_: &str| true;
    let fx_for = |_: &Seg| Vec::new();
    let wav_of = |_: &naivepost::narration::Entry| None;
    let wav_seconds = |_: &naivepost::narration::Entry| None;
    // The planner's picture door: an insert reads its own file, footage the take at the clip's second.
    let source_file = |clip: &Clip| {
        if clip.source.is_empty() {
            Some((take.clone(), clip.seg_s))
        } else {
            Some((clip.source.clone(), clip.ss))
        }
    };
    let base_of = |_: &Seg| String::new();
    let words = |_: &Clip| Vec::new();
    let translate =
        |_: &str, _: &[usize]| -> Result<std::collections::BTreeMap<usize, String>, String> {
            Ok(Default::default())
        };
    let sources = Vec::new;
    let probe = |_: &std::path::Path| None;
    let plan = naivepost::produce_exec::plan(
        &run,
        &tree,
        &naivepost::produce_exec::Materials {
            exists: &exists,
            fx_for: &fx_for,
            src_shape: (640, 360),
            wav_of: &wav_of,
            source_file: &source_file,
            on_recording: true,
            footage_left: &naivepost::produce_render::unknown_footage,
            filmed_runs: &[],
            base_of: &base_of,
            wav_seconds: &wav_seconds,
            cues: Default::default(),
            words: &words,
            translate: &translate,
            sources: &sources,
            probe: &probe,
        },
    );
    let encode = plan.encodes.first().expect("one clip");
    std::fs::create_dir_all(encode.file.parent().unwrap()).unwrap();
    let argv = &encode.command.argv;
    let done = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{argv:?}\n{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let out = dir.join(format!("over-{mute}.mp4"));
    std::fs::copy(&encode.file, &out).unwrap();
    out
}

#[test]
fn a_still_laid_over_the_footage_keeps_the_cameras_sound() {
    let dir = workspace("sound");
    let take = footage(&dir);
    let still = png(&dir).display().to_string();
    let heard = encoded_over(&dir, &take, &still, false);
    assert!(
        loudest(&heard) > -30.0,
        "the camera's tone plays on under the picture: {} dB",
        loudest(&heard)
    );
    // Silenced by its tick, it is silent: the rule follows the scene's own sound answer, as the preview does.
    let hushed = encoded_over(&dir, &take, &still, true);
    assert!(loudest(&hushed) < -60.0, "{} dB", loudest(&hushed));
    let _ = std::fs::remove_dir_all(&dir);
}

/// One grey frame of a clip, 640 x 360.
fn frame(file: &std::path::Path, at: f64) -> Vec<u8> {
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-ss", &format!("{at}"), "-i"])
        .arg(file)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray", "-"])
        .output()
        .expect("ffmpeg runs");
    assert_eq!(out.stdout.len(), 640 * 360, "a whole frame at {at}");
    out.stdout
}

/// How far two frames are apart over rows `rows` and columns `cols`, mean per pixel.
fn apart(a: &[u8], b: &[u8], rows: std::ops::Range<usize>, cols: std::ops::Range<usize>) -> f64 {
    let mut total = 0u64;
    let mut count = 0u64;
    for y in rows {
        for x in cols.clone() {
            total += u64::from(a[y * 640 + x].abs_diff(b[y * 640 + x]));
            count += 1;
        }
    }
    total as f64 / count as f64
}

fn encoded_with(dir: &std::path::Path, take: &std::path::Path, fx: Vec<Fx>) -> std::path::PathBuf {
    let clip = Clip {
        no: 1,
        on_screen: 4.0,
        rate: 1.0,
        frame: (640, 360),
        src: (640, 360),
        fx,
        scratch: dir.to_path_buf(),
        ..Default::default()
    };
    let built = for_clip(&clip, &clip.fx, clip.src, dir);
    let file = dir.join(format!("drawn-{}.mp4", clip.fx.len()));
    let path = take.display().to_string();
    let mut inputs: Vec<(&str, Option<&str>)> = vec![("video", Some(path.as_str()))];
    inputs.extend(built.inputs.iter().map(|(k, p)| (k.as_str(), p.as_deref())));
    let settings = naivepost::project::Produce {
        blurred_edges: false,
        ..Default::default()
    };
    let argv = naivepost::produce_render::encode_command_with(
        &clip,
        &settings,
        &inputs,
        None,
        &file,
        false,
        (clip).seg_s,
    );
    let done = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{argv:?}\n{}",
        String::from_utf8_lossy(&done.stderr)
    );
    file
}

#[test]
fn an_image_overlay_of_a_raster_keeps_its_shape_inside_its_box() {
    let dir = workspace("shape");
    let take = footage(&dir);
    let still = png(&dir);
    // The box is half the frame each way, centred: 320 x 180 at (160, 90). The picture is twice as wide as it is tall,
    // so it fills 320 x 160 at (160, 100): the 10 rows above and below it inside the box stay the footage's.
    let image = Fx {
        kind: "svg".into(),
        t: 0.0,
        dur: 4.0,
        cx: Some(0.5),
        cy: Some(0.5),
        wf: Some(0.5),
        hf: Some(0.5),
        src: still.display().to_string(),
        ..Default::default()
    };
    let plain = frame(&encoded_with(&dir, &take, Vec::new()), 2.0);
    let drawn = frame(&encoded_with(&dir, &take, vec![image]), 2.0);
    assert!(
        apart(&plain, &drawn, 170..190, 200..440) > 30.0,
        "the picture is there in the middle of its box"
    );
    assert!(
        apart(&plain, &drawn, 92..97, 200..440) < 6.0,
        "and not stretched into the box's top rows: {}",
        apart(&plain, &drawn, 92..97, 200..440)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// One frame of a clip in colour, 640 x 360 RGB.
fn colour_frame(file: &std::path::Path, at: f64) -> Vec<u8> {
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-ss", &format!("{at}"), "-i"])
        .arg(file)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .expect("ffmpeg runs");
    assert_eq!(out.stdout.len(), 640 * 360 * 3, "a whole frame at {at}");
    out.stdout
}

/// F2.12 S5 (2026-11-19, second rewrite): an opaque still FILLS the frame — the full-frame ▨ Image record Insert
/// writes, encoded for real. The still keeps its shape (64 x 32 on 640 x 360: 640 x 320 from row 20), and the rows
/// above and below it are BLACK, not the camera's moving picture; the camera's sound plays on under it.
#[test]
fn a_full_frame_still_is_black_around_its_own_shape_and_hides_the_camera() {
    let dir = workspace("full");
    let take = footage(&dir);
    let still = png(&dir);
    let full =
        naivepost::cut_still_frame::full_frame_effect(&still.display().to_string(), 0.0, 4.0)
            .expect("a record");
    let file = encoded_with(&dir, &take, vec![full]);
    let shot = colour_frame(&file, 2.0);
    let at = |x: usize, y: usize| {
        let i = (y * 640 + x) * 3;
        (shot[i], shot[i + 1], shot[i + 2])
    };
    for (x, y) in [(320, 4), (40, 10), (600, 352), (320, 356)] {
        let (r, g, b) = at(x, y);
        assert!(
            r < 24 && g < 24 && b < 24,
            "black around the still at ({x}, {y}), not the camera: {:?}",
            (r, g, b)
        );
    }
    for (x, y) in [(320, 180), (20, 40), (620, 330)] {
        let (r, g, b) = at(x, y);
        assert!(
            r > 230 && g > 230 && b > 230,
            "the white still at ({x}, {y}): {:?}",
            (r, g, b)
        );
    }
    // The camera's picture where nothing is laid: testsrc2 is not black at its top rows.
    let bare = encoded_with(&dir, &take, Vec::new());
    let plain = colour_frame(&bare, 2.0);
    let lit = (0..640)
        .map(|x| u32::from(plain[(4 * 640 + x) * 3]))
        .max()
        .unwrap_or(0);
    assert!(lit > 60, "the camera shows there without the still: {lit}");
    // An effect touches no sound: the clip is heard exactly as it is without the still.
    assert_eq!(
        loudest(&file),
        loudest(&bare),
        "the sound under it is the clip's own"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
