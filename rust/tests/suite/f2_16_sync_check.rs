// 05 F2.16 Sync check (2026-11-20, the person: "can you detect … if there is a voice shift? and correct this
// automatically? … only correct if its not accurate"). A camera whose own sound is off is measured — its movement
// against the speech of the person on it — and an audio shift moving its picture is placed only where the picture is
// clearly off its sound; a shift in place that is close enough stays.

use naivepost::cut::{Cut, Fx, Seg};
use naivepost::sync_check::*;
use naivepost::textfmt::SessionLine;
use naivepost::who::Person;

fn line(start: f64, end: f64, who: &str) -> SessionLine {
    SessionLine {
        start,
        end,
        source: "cam".into(),
        who: who.into(),
        text: "words".into(),
    }
}

/// Twenty minutes of a person answering in turns of irregular length, speech and silence alternating.
fn turns(who: &str) -> Vec<SessionLine> {
    let mut out = Vec::new();
    let mut t = 2.0;
    let mut k = 0u32;
    while t < 1180.0 {
        let speak = 3.0 + f64::from((k * 7919) % 11);
        let rest = 2.0 + f64::from((k * 104_729) % 7);
        out.push(line(t, t + speak, who));
        t += speak + rest;
        k += 1;
    }
    out
}

/// Movement that rises while `said` speaks, `late` seconds later, over a jittery floor.
fn moving(said: &[SessionLine], late: f64, seconds: f64) -> Vec<f32> {
    let n = (seconds * RATE) as usize;
    (0..n)
        .map(|k| {
            let t = k as f64 / RATE - late;
            let speaking = said.iter().any(|l| t >= l.start && t < l.end);
            let jitter = ((k as u64 * 2_654_435_761) % 1000) as f32 / 1000.0;
            if speaking {
                3.0 + jitter
            } else {
                1.0 + jitter
            }
        })
        .collect()
}

fn shift(t: f64, delay: f64, cam: i32) -> Fx {
    Fx {
        kind: "audioshift".into(),
        t,
        dur: 1.0,
        delay,
        reach: "on".into(),
        cam,
        ..Default::default()
    }
}

fn two_cameras() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 600.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 600.0,
                e: 1200.0,
                cam: 1,
                split: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

#[test]
fn f2_16_a_picture_late_behind_its_sound_is_measured() {
    let said = turns("SPEAKER_01");
    let moved = moving(&said, 1.0, 1200.0);
    let found = measure(&moved, &said, 0.0, &["SPEAKER_01".to_string()]).expect("a peak");
    assert!(
        (found.lag - 1.0).abs() < 0.2,
        "the picture runs a second late: {found:?}"
    );
    assert!(sure(&found), "clear, and the thirds agree: {found:?}");
    // The person on the camera is told apart by whose words its movement follows.
    let mut both = said.clone();
    both.extend(turns("SPEAKER_00").into_iter().map(|mut l| {
        l.start += 1.3;
        l.end = l.start + 1.0;
        l
    }));
    let found = measure(
        &moved,
        &both,
        0.0,
        &["SPEAKER_00".to_string(), "SPEAKER_01".to_string()],
    )
    .expect("a peak");
    assert_eq!(found.speaker, "SPEAKER_01");
    // Movement that follows nobody's words is not acted on.
    let still: Vec<f32> = (0..(1200.0 * RATE) as usize)
        .map(|k| ((k as u64 * 2_654_435_761) % 1000) as f32)
        .collect();
    let none = measure(&still, &said, 0.0, &["SPEAKER_01".to_string()]);
    assert_eq!(
        decide(none.as_ref(), Some(0.0)),
        Verdict::Unsure {
            lag: none.as_ref().map(|f| f.lag)
        }
    );
}

#[test]
fn f2_16_only_a_shift_that_is_off_is_corrected() {
    let found = Measure {
        lag: 1.18,
        peak: 0.1,
        thirds: vec![Some(1.0), Some(1.3), Some(1.2)],
        speaker: "S".into(),
    };
    assert_eq!(
        decide(Some(&found), Some(0.0)),
        Verdict::Shift { lag: 1.2, was: 0.0 }
    );
    assert_eq!(
        decide(Some(&found), Some(1.0)),
        Verdict::InStep {
            lag: 1.2,
            kept: 1.0
        },
        "close enough: kept"
    );
    assert_eq!(
        decide(Some(&found), None),
        Verdict::Mixed { lag: 1.2 },
        "hand shifts that differ: left"
    );
    let unsure = Measure {
        thirds: vec![Some(-2.0), Some(1.2), Some(2.5)],
        ..found.clone()
    };
    assert!(
        matches!(decide(Some(&unsure), Some(0.0)), Verdict::Unsure { .. }),
        "the thirds disagree"
    );
    let faint = Measure {
        peak: 0.01,
        ..found
    };
    assert!(
        matches!(decide(Some(&faint), Some(0.0)), Verdict::Unsure { .. }),
        "too faint"
    );
}

#[test]
fn f2_16_the_shift_in_force_and_its_correction() {
    let mut cut = two_cameras();
    assert_eq!(
        in_force_over(&cut, 0, f64::NEG_INFINITY, f64::INFINITY),
        Some(0.0),
        "no shift"
    );
    cut.fx.push(shift(0.0, 1.0, 0));
    assert_eq!(
        in_force_over(&cut, 0, f64::NEG_INFINITY, f64::INFINITY),
        Some(1.0)
    );
    assert_eq!(
        in_force_over(&cut, 1, f64::NEG_INFINITY, f64::INFINITY),
        Some(0.0),
        "the other camera's own"
    );
    let mut mixed = cut.clone();
    mixed.segs.insert(
        1,
        Seg {
            s: 300.0,
            e: 400.0,
            cam: 0,
            ..Default::default()
        },
    );
    mixed.segs[0].e = 250.0;
    mixed.fx.push(shift(280.0, 0.0, 0));
    assert_eq!(
        in_force_over(&mixed, 0, f64::NEG_INFINITY, f64::INFINITY),
        None,
        "a 0 from 4:40 on: differs along the video"
    );
    let fixed = corrected_over(&mixed, 0, 1.2, 0.0, f64::INFINITY);
    let shifts: Vec<&Fx> = fixed
        .fx
        .iter()
        .filter(|fx| fx.kind == "audioshift")
        .collect();
    assert_eq!(
        shifts.len(),
        1,
        "camera 1's shifts replaced by one: {shifts:?}"
    );
    assert_eq!(
        (
            shifts[0].t,
            shifts[0].delay,
            shifts[0].reach.as_str(),
            shifts[0].cam
        ),
        (0.0, 1.2, "on", 0)
    );
    assert!(
        shifts[0].moves.is_empty(),
        "it moves the picture, the sound stays on the session clock"
    );
    let other = corrected_over(
        &{
            let mut c = cut.clone();
            c.fx.push(shift(0.0, 0.5, 1));
            c
        },
        0,
        1.2,
        0.0,
        f64::INFINITY,
    );
    assert!(
        other.fx.iter().any(|fx| fx.cam == 1 && fx.delay == 0.5),
        "another camera's shift is not touched"
    );
}

#[test]
fn f2_16_whose_words_a_camera_is_measured_against() {
    let people = vec![
        Person {
            speaker: "SPEAKER_01".into(),
            name: "Guest".into(),
            camera: "cam1".into(),
            ..Default::default()
        },
        Person {
            speaker: "SPEAKER_00".into(),
            name: "Host".into(),
            camera: "cam2".into(),
            ..Default::default()
        },
    ];
    let said = vec![
        line(0.0, 1.0, "SPEAKER_00"),
        line(1.0, 2.0, "SPEAKER_01"),
        line(2.0, 3.0, "EVENT"),
    ];
    assert_eq!(
        speakers_for("cam1.deblurred", &people, &said),
        vec!["SPEAKER_01"],
        "a copy of cam1 shows cam1's person"
    );
    assert_eq!(speakers_for("cam2", &people, &said), vec!["SPEAKER_00"]);
    assert_eq!(
        speakers_for("cam3", &people, &said),
        vec!["SPEAKER_00", "SPEAKER_01"],
        "unknown: every speaker"
    );
}

/// End to end on a real file: a small video whose picture moves only while the person speaks, one second late. The
/// check reads it with ffmpeg, keeps the series, measures, and places +1 s on that camera; asked again with the
/// shift in place, it reads the kept series and keeps the shift.
#[test]
fn f2_16_a_late_camera_is_shifted_and_a_right_one_kept() {
    let dir = std::env::temp_dir().join(format!("np-sync-{}", std::process::id()));
    let project = dir.join("demo.naivepost");
    std::fs::create_dir_all(project.join("sources")).unwrap();
    let tree = naivepost::layout::Tree::new(&project).unwrap();
    let said = turns("SPEAKER_01")
        .into_iter()
        .filter(|l| l.end < 175.0)
        .collect::<Vec<_>>();
    // Moving squares over black, shown only from a second after each line starts to a second after it ends.
    let enable: Vec<String> = said
        .iter()
        .map(|l| format!("between(t,{:.2},{:.2})", l.start + 1.0, l.end + 1.0))
        .collect();
    let file = project.join("sources/cam.mkv");
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=black:s=64x36:r=30:d=180",
            "-f",
            "lavfi",
            "-i",
            "color=gray:s=64x36:r=30:d=180",
            "-filter_complex",
        ])
        .arg(format!(
            "[1]noise=alls=80:allf=t[n];[0][n]overlay=enable='{}'",
            enable.join("+")
        ))
        .args(["-c:v", "libx264", "-preset", "ultrafast"])
        .arg(&file)
        .status()
        .expect("ffmpeg runs");
    assert!(status.success());
    let mut cut = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 180.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let cameras = vec![Camera {
        stem: "cam".into(),
        file: file.clone(),
        start: 0.0,
        row: 0,
    }];
    let (checked, lines) = check(&tree, &cut, &cameras, &[], &said, "ffmpeg", &|| false);
    let placed: Vec<&Fx> = checked
        .fx
        .iter()
        .filter(|fx| fx.kind == "audioshift")
        .collect();
    assert_eq!(placed.len(), 1, "{lines:?}");
    assert!(
        (placed[0].delay - 1.0).abs() <= 0.2,
        "about a second: {:?} {lines:?}",
        placed[0]
    );
    assert!(lines[0].contains("shifted"), "{lines:?}");
    assert!(motion_file(&tree, "cam").is_file(), "the movement is kept");
    cut.fx.push(shift(0.0, 1.0, 0));
    let (again, lines) = check(
        &tree,
        &cut,
        &cameras,
        &[],
        &said,
        "/nonexistent/ffmpeg",
        &|| false,
    );
    assert_eq!(again, cut, "a shift close enough stays: {lines:?}");
    assert!(
        lines[0].contains("kept"),
        "and read from the kept series, no ffmpeg needed: {lines:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
