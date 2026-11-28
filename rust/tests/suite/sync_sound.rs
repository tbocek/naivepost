//! 04-prepare F1.14: line the recordings up by sound. Measured on made talk (noise in syllable-sized bursts), so
//! every offset is known to the sample; the door runs real FLAC files through ffmpeg.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;
use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::sync_sound::{self, Move, Verdict, RATE};

/// Its own generator, so a seed is the same talk on every machine.
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32 / (1u64 << 31) as f32) * 2.0 - 1.0
    }
}

/// Loudness 100 times a second: bursts of a fifth to half a second, some of them pauses.
fn loudness(seconds: f64, seed: u64) -> Vec<f32> {
    let mut dice = Dice(seed);
    let mut curve = Vec::new();
    while (curve.len() as f64) < seconds * 100.0 {
        let hold = 20 + ((dice.next() + 1.0) * 15.0) as usize;
        let level = if dice.next() > 0.4 {
            0.02
        } else {
            0.2 + (dice.next() + 1.0) * 0.3
        };
        curve.extend(std::iter::repeat_n(level, hold));
    }
    curve.truncate((seconds * 100.0) as usize);
    curve
}

/// Noise through a gentle low-pass, as loud as `curve` says.
fn voiced(curve: &[f32], seed: u64) -> Vec<f32> {
    let mut dice = Dice(seed);
    let mut held = 0.0f32;
    let mut out = Vec::with_capacity(curve.len() * RATE / 100);
    for level in curve {
        for _ in 0..RATE / 100 {
            held = 0.7 * held + 0.3 * dice.next();
            out.push(held * level);
        }
    }
    out
}

fn talk(seconds: f64, seed: u64) -> Vec<f32> {
    voiced(&loudness(seconds, seed), seed ^ 0xabcdef)
}

fn samples(seconds: f64) -> usize {
    (seconds * RATE as f64).round() as usize
}

/// With a search these short recordings can afford in an unoptimised test build.
fn measured(reference: &[f32], other: &[f32]) -> Verdict {
    let rough = sync_sound::coarse(
        &sync_sound::envelope(reference),
        &sync_sound::envelope(other),
        0.0,
        20.0,
    )
    .map(|(offset, _)| offset)
    .expect("the two share sound");
    sync_sound::verdict(&sync_sound::windows(reference, other, rough))
}

/// S3/S4: 4.4375 s late.
#[test]
fn f1_14_s4_a_recording_started_later_is_found_to_the_sample() {
    let camera = talk(90.0, 7);
    let recorder = camera[samples(4.4375)..].to_vec();
    let Verdict::Found {
        offset,
        jumps,
        drift_ms_per_minute,
    } = measured(&camera, &recorder)
    else {
        panic!("the same talk is found");
    };
    assert!(
        (offset - 4.4375).abs() < 0.0005,
        "started 4.4375 s later: {offset}"
    );
    assert!(jumps.is_empty(), "nothing slips: {jumps:?}");
    assert_eq!(drift_ms_per_minute, None, "and nothing drifts");
}

#[test]
fn f1_14_s4_a_recording_started_earlier_is_negative() {
    let camera = talk(90.0, 11);
    let mut recorder = talk(2.5, 99);
    recorder.extend_from_slice(&camera);
    let Verdict::Found { offset, .. } = measured(&camera, &recorder) else {
        panic!("the same talk is found");
    };
    assert!(
        (offset + 2.5).abs() < 0.0005,
        "started 2.5 s earlier: {offset}"
    );
}

/// Where the camera loses a tenth of a second, the offset stays the start's and the jump is named.
#[test]
fn f1_14_s4_a_jump_in_the_cameras_sound_is_said_and_the_start_decides() {
    let whole = talk(120.0, 23);
    let recorder = whole[samples(3.0)..].to_vec();
    // The camera drops 0.1 s of sound at 60 s and keeps counting.
    let mut camera = whole[..samples(60.0)].to_vec();
    camera.extend_from_slice(&whole[samples(60.1)..]);
    let Verdict::Found { offset, jumps, .. } = measured(&camera, &recorder) else {
        panic!("the same talk is found");
    };
    assert!(
        (offset - 3.0).abs() < 0.0005,
        "the start's offset stands: {offset}"
    );
    assert_eq!(jumps.len(), 1, "one jump: {jumps:?}");
    assert!(
        (jumps[0].at - 60.0).abs() <= 10.0,
        "near the minute: {:?}",
        jumps[0]
    );
    assert!(
        (jumps[0].by + 0.1).abs() < 0.002,
        "a tenth of a second lost: {:?}",
        jumps[0]
    );
}

#[test]
fn f1_14_s4_two_microphones_are_lined_up_on_the_loudness() {
    let curve = loudness(90.0, 31);
    let camera = voiced(&curve, 1);
    let lavalier = voiced(&curve[150..], 2);
    let found = sync_sound::windows(&camera, &lavalier, 1.5);
    assert!(
        found.iter().all(|window| !window.fine),
        "no sample agrees between two microphones"
    );
    let Verdict::Found { offset, .. } = sync_sound::verdict(&found) else {
        panic!("the loudness is enough");
    };
    assert!((offset - 1.5).abs() < 0.01, "within a hundredth: {offset}");
}

#[test]
fn f1_14_s4_unrelated_sound_is_not_found() {
    assert_eq!(measured(&talk(60.0, 1), &talk(60.0, 2)), Verdict::NotFound);
}

#[test]
fn f1_14_s5_what_is_moved_and_how() {
    let sources = Path::new("/p/talk.naivepost/sources");
    let at = |name: &str| sources.join(name);
    assert_eq!(
        sync_sound::decide(&at("mic.flac"), sources, 0.004),
        Move::Aligned
    );
    assert_eq!(
        sync_sound::decide(&at("mic.flac"), sources, 4.4),
        Move::Sound
    );
    assert_eq!(
        sync_sound::decide(&at("mic.wav"), sources, -1.0),
        Move::Sound
    );
    assert_eq!(
        sync_sound::decide(&at("mic.mp3"), sources, 1.0),
        Move::LossySound
    );
    assert_eq!(
        sync_sound::decide(&at("cam.mkv"), sources, 0.015),
        Move::Aligned,
        "under half a frame"
    );
    assert_eq!(
        sync_sound::decide(&at("cam.mkv"), sources, 0.5),
        Move::Picture
    );
    assert_eq!(
        sync_sound::decide(Path::new("/card/mic.flac"), sources, 4.4),
        Move::Outside,
        "a file an older project references where it lies is never written"
    );

    let later = sync_sound::sound_args(
        &at("mic.flac"),
        &at("mic.flac.part.flac"),
        4.4373,
        44100,
        "flac",
    );
    assert!(
        later.contains(&"adelay=195685S:all=1".to_string()),
        "silence by whole samples: {later:?}"
    );
    let earlier = sync_sound::sound_args(&at("mic.wav"), &at("x.wav"), -2.0, 48000, "pcm_s24le");
    assert!(earlier.contains(&"atrim=start_sample=96000,asetpts=PTS-STARTPTS".to_string()));
    assert!(
        earlier.contains(&"pcm_s24le".to_string()),
        "a WAV keeps its samples' width"
    );

    let picture = sync_sound::picture_args(&at("cam.mkv"), &at("cam.mkv.part.mkv"), 0.5);
    assert!(picture.contains(&"tpad=start_duration=0.500000:color=black".to_string()));
    assert!(
        picture.contains(&"passthrough".to_string()),
        "its own frame times are kept"
    );
    assert!(picture.contains(&"16".to_string()), "CRF 16");

    assert_eq!(
        sync_sound::moved_line("final", "cam2", 4.4373, &Move::Sound),
        ">>> sync: final started 4.437 s after cam2 -- that much silence is put in front of the copy in sources/"
    );
}

fn write_flac(at: &Path, talk: &[f32]) {
    let raw: Vec<u8> = talk
        .iter()
        .flat_map(|x| ((x * 32767.0) as i16).to_le_bytes())
        .collect();
    let pcm = at.with_extension("s16");
    fs::write(&pcm, raw).unwrap();
    let ok = std::process::Command::new("ffmpeg")
        .args([
            "-v", "error", "-y", "-f", "s16le", "-ar", "8000", "-ac", "1", "-i",
        ])
        .arg(&pcm)
        .arg(at)
        .status()
        .expect("ffmpeg runs")
        .success();
    assert!(ok, "ffmpeg wrote {}", at.display());
    fs::remove_file(pcm).unwrap();
}

fn seconds_of(path: &Path) -> f64 {
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=nw=1:nk=1",
        ])
        .arg(path)
        .output()
        .expect("ffprobe runs");
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("a length")
}

fn project_of(names: &[&str]) -> Project {
    Project {
        sources: names
            .iter()
            .map(|name| Source {
                path: format!("project:sources/{name}"),
                narrator: 1,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn tools() -> sync_sound::Tools {
    sync_sound::Tools {
        ffmpeg: "ffmpeg".to_string(),
        ffprobe: "ffprobe".to_string(),
    }
}

fn session(tag: &str) -> (PathBuf, Tree) {
    let dir = common::temp_dir_created(tag).join("talk.naivepost");
    fs::create_dir_all(dir.join("sources")).unwrap();
    let tree = Tree::new(&dir).expect("a project folder");
    (dir, tree)
}

/// S5/S6: the later recording gets its silence in front and its old transcript cleared.
#[test]
fn f1_14_s5_the_copy_is_written_again_and_a_second_pass_leaves_it() {
    let (dir, tree) = session("sync_sound_door");
    let whole = talk(70.0, 5);
    write_flac(&dir.join("sources/cam.flac"), &whole);
    write_flac(&dir.join("sources/mic.flac"), &whole[samples(2.25)..]);
    let project = project_of(&["cam.flac", "mic.flac"]);
    // A transcript timed on the old start.
    let stale = tree.input_dir("mic");
    fs::create_dir_all(&stale).unwrap();
    fs::write(stale.join("words.json"), "[]").unwrap();
    let before = seconds_of(&dir.join("sources/mic.flac"));

    let mut said = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        said.push(line.to_string())
    })
    .expect("the pass runs");
    let after = seconds_of(&dir.join("sources/mic.flac"));
    assert!(
        (after - before - 2.25).abs() < 0.001,
        "2.25 s of silence in front: {before} -> {after}"
    );
    assert!(
        said.iter().any(|line| line
            == ">>> sync: mic started 2.250 s after cam -- that much silence is put in front of the copy in sources/"),
        "said: {said:#?}"
    );
    assert!(
        !stale.exists(),
        "the transcript timed on the old start is gone"
    );
    assert!(said
        .iter()
        .any(|line| line.contains("mic's transcript and frames are made again")));
    assert!(
        (seconds_of(&dir.join("sources/cam.flac")) - 70.0).abs() < 0.001,
        "the reference is untouched"
    );
    let left: Vec<_> = fs::read_dir(dir.join("sources"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(left.len(), 2, "nothing in flight is left behind: {left:?}");

    let mut again = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        again.push(line.to_string())
    })
    .expect("the second pass runs");
    assert!(
        again
            .iter()
            .any(|line| line == ">>> sync: mic already lines up with cam"),
        "said: {again:#?}"
    );
    assert!(
        (seconds_of(&dir.join("sources/mic.flac")) - after).abs() < 1e-6,
        "and nothing is written"
    );
}

/// S1: nothing is measured and nothing is said.
#[test]
fn f1_14_s1_takes_one_after_another_are_left_alone() {
    let (dir, tree) = session("sync_sound_takes");
    write_flac(
        &dir.join("sources/2026-11-08 10-00-00.flac"),
        &talk(20.0, 1),
    );
    write_flac(
        &dir.join("sources/2026-11-08 10-05-00.flac"),
        &talk(20.0, 2),
    );
    let project = project_of(&["2026-11-08 10-00-00.flac", "2026-11-08 10-05-00.flac"]);
    // An ffmpeg that writes down each call: nothing is decoded for takes that share no seconds.
    let calls = dir.join("ffmpeg-calls.txt");
    let wrapper = dir.join("ffmpeg-wrapper.sh");
    common::write_script(
        &wrapper,
        format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\nexec ffmpeg \"$@\"\n",
            calls.display()
        ),
    )
    .expect("the wrapper");
    let counting = sync_sound::Tools {
        ffmpeg: wrapper.display().to_string(),
        ffprobe: "ffprobe".to_string(),
    };
    let mut said = Vec::new();
    sync_sound::pass(&tree, &project, &counting, &mut |line: &str| {
        said.push(line.to_string())
    })
    .expect("the pass runs");
    assert!(
        said.iter().all(|line| !line.contains("sync:")),
        "nothing to line up, nothing said: {said:#?}"
    );
    assert!(
        !calls.exists(),
        "nothing decoded: {}",
        fs::read_to_string(&calls).unwrap_or_default()
    );
}

/// One row before the frames whenever two sources could share seconds, none for one recording.
#[test]
fn f1_14_s1_the_stage_is_first_in_prepares_plan() {
    let two = project_of(&["cam.flac", "mic.flac"]);
    let plan = naivepost::run_stages::plan(naivepost::run::Step::Prepare, &two);
    assert_eq!(plan.first().map(|stage| stage.name), Some("sync"));
    assert_eq!(plan[0].tasks.len(), 1);
    let one = project_of(&["cam.flac"]);
    let plan = naivepost::run_stages::plan(naivepost::run::Step::Prepare, &one);
    assert!(plan.iter().all(|stage| stage.name != "sync"));
}

/// S3: a picture with no sound, or a file ffmpeg refuses, stays where its name puts it.
#[test]
fn f1_14_s3_a_file_with_no_readable_sound_does_not_stop_the_run() {
    let (dir, tree) = session("sync_sound_unreadable");
    write_flac(&dir.join("sources/cam.flac"), &talk(20.0, 3));
    fs::write(dir.join("sources/junk.flac"), b"not a recording").unwrap();
    let project = project_of(&["cam.flac", "junk.flac"]);
    let mut said = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        said.push(line.to_string())
    })
    .expect("the pass goes on");
    assert!(
        said.iter()
            .any(|line| line.starts_with(">>> sync: junk has no sound to line it up by")),
        "said: {said:#?}"
    );
}

/// A small picture with `sound` under it as its own (lossy) sound.
fn write_camera(at: &Path, seconds: u32, sound: &Path) {
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc=size=64x48:rate=10:duration={seconds}"))
        .arg("-i")
        .arg(sound)
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
            "-ar",
            "48000",
            "-shortest",
        ])
        .arg(at)
        .status()
        .expect("ffmpeg runs")
        .success();
    assert!(ok, "ffmpeg wrote {}", at.display());
}

fn md5_of(path: &Path, stream: &str) -> String {
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", stream, "-c", "copy", "-f", "md5", "-"])
        .output()
        .expect("ffmpeg runs");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn tag_of(path: &Path) -> String {
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format_tags",
            "-of",
            "default=nw=1",
        ])
        .arg(path)
        .output()
        .expect("ffprobe runs");
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// Cameras and a recording in no group: both cameras hear it, the second camera and the recording are listed as the
/// same sound, so the words are transcribed once; a second pass writes nothing.
#[test]
fn f1_15_cameras_in_no_group_hear_the_recording_in_no_group() {
    let (dir, tree) = session("sync_sound_lend");
    // Both cameras recorded the room's talk as their own sound; the recorder has it clean.
    write_flac(&dir.join("sources/final.flac"), &talk(60.0, 9));
    write_camera(
        &dir.join("sources/cam2.mkv"),
        60,
        &dir.join("sources/final.flac"),
    );
    write_camera(
        &dir.join("sources/cam1.mkv"),
        60,
        &dir.join("sources/final.flac"),
    );
    let mut project = project_of(&["cam2.mkv", "cam1.mkv", "final.flac"]);
    for camera in &mut project.sources[..2] {
        camera.footage = true;
    }
    let pictures = md5_of(&dir.join("sources/cam2.mkv"), "0:v");
    // A transcript of the camera's own sound, from before the recording was added.
    fs::create_dir_all(tree.input_dir("cam2")).unwrap();
    fs::write(tree.words_json("cam2"), "{}").unwrap();

    let mut said = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        said.push(line.to_string())
    })
    .expect("the pass runs");
    let lines: Vec<&String> = said
        .iter()
        .filter(|line| line.starts_with(">>> sound:"))
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with(">>> sound: cam2 now carries final's sound")),
        "said: {said:#?}"
    );
    assert!(lines
        .iter()
        .any(|line| line.starts_with(">>> sound: cam1 now carries final's sound")));
    assert_eq!(
        md5_of(&dir.join("sources/cam2.mkv"), "0:v"),
        pictures,
        "the pictures are as they were"
    );
    assert!(
        tag_of(&dir.join("sources/cam2.mkv")).contains("=final"),
        "the copy says whose sound it carries"
    );
    assert!(
        !tree.words_json("cam2").exists(),
        "the transcript of its old sound is gone"
    );

    assert_eq!(
        sync_sound::same_as(&tree, "cam2"),
        None,
        "the first camera carries the words"
    );
    assert_eq!(sync_sound::same_as(&tree, "cam1").as_deref(), Some("cam2"));
    assert_eq!(sync_sound::same_as(&tree, "final").as_deref(), Some("cam2"));

    let written = fs::metadata(dir.join("sources/cam2.mkv"))
        .unwrap()
        .modified()
        .unwrap();
    let mut again = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        again.push(line.to_string())
    })
    .expect("the second pass runs");
    assert!(
        again.iter().all(|line| !line.contains("now carries")),
        "nothing is written twice: {again:#?}"
    );
    assert_eq!(
        fs::metadata(dir.join("sources/cam2.mkv"))
            .unwrap()
            .modified()
            .unwrap(),
        written
    );
    assert!(
        again
            .iter()
            .any(|line| line == ">>> sync: final already lines up with cam2"),
        "and the camera's new sound is the recording's, to the sample: {again:#?}"
    );

    // In a group no camera is in, the recording is nobody's: no camera's words are its.
    project.sources[2].groups = vec!["desk".into()];
    sync_sound::pass(&tree, &project, &tools(), &mut |_: &str| {}).expect("the third pass runs");
    assert_eq!(sync_sound::same_as(&tree, "final"), None);
    assert!(!sync_sound::carried_path(&tree).exists());
}

/// F1.15 S5: a camera whose recording runs at another time keeps its own sound, said once.
#[test]
fn f1_15_s5_a_camera_with_nothing_over_it_keeps_its_own_sound() {
    let (dir, tree) = session("sync_sound_alone");
    let own = dir.join("own.flac");
    write_flac(&own, &talk(5.0, 4));
    write_camera(&dir.join("sources/2026-11-05 10-00-00.mkv"), 5, &own);
    write_flac(&dir.join("sources/2026-11-05 11-00-00.flac"), &talk(5.0, 6));
    let mut project = project_of(&["2026-11-05 10-00-00.mkv", "2026-11-05 11-00-00.flac"]);
    project.sources[0].footage = true;
    let before = fs::read(dir.join("sources/2026-11-05 10-00-00.mkv")).unwrap();
    let mut said = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        said.push(line.to_string())
    })
    .expect("the pass runs");
    assert!(
        said.iter().any(|line| line
            == ">>> sound: 2026-11-05 10-00-00 keeps its own sound -- no recording it hears runs over it and was lined up by its sound"),
        "said: {said:#?}"
    );
    assert_eq!(
        fs::read(dir.join("sources/2026-11-05 10-00-00.mkv")).unwrap(),
        before
    );
}

/// RMS over the decoded samples of the first sound track.
fn rms_of(path: &Path) -> f64 {
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-map", "0:a:0", "-ac", "1", "-ar", "8000", "-f", "s16le", "-",
        ])
        .output()
        .expect("ffmpeg runs");
    let samples: Vec<f64> = out
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f64::from(i16::from_le_bytes([pair[0], pair[1]])))
        .collect();
    (samples.iter().map(|x| x * x).sum::<f64>() / samples.len().max(1) as f64).sqrt()
}

/// F1.15 S2: a video hearing two recordings carries their mix, none turned down, pictures untouched, both listed as
/// the camera's sound so the talk is transcribed once from the mix, and a second pass writes nothing.
#[test]
fn f1_15_a_video_hearing_two_recordings_carries_their_mix() {
    let (dir, tree) = session("sync_sound_mix");
    // One microphone per speaker, each hearing the room's talk at a third of full level.
    let room: Vec<f32> = talk(40.0, 21).iter().map(|x| x * 0.3).collect();
    write_flac(&dir.join("sources/mic1.flac"), &room);
    write_flac(&dir.join("sources/mic2.flac"), &room);
    write_camera(
        &dir.join("sources/cam.mkv"),
        40,
        &dir.join("sources/mic1.flac"),
    );
    let mut project = project_of(&["cam.mkv", "mic1.flac", "mic2.flac"]);
    for source in &mut project.sources {
        source.groups = vec!["desk".into()];
    }
    project.sources[0].footage = true;
    let pictures = md5_of(&dir.join("sources/cam.mkv"), "0:v");
    let one = rms_of(&dir.join("sources/mic1.flac"));

    let mut said = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        said.push(line.to_string())
    })
    .expect("the pass runs");
    assert!(
        said.iter().any(|line| line
            .starts_with(">>> sound: cam now carries the mix of 2 recordings (mic1+mic2)")),
        "said: {said:#?}"
    );
    assert_eq!(md5_of(&dir.join("sources/cam.mkv"), "0:v"), pictures);
    assert!(tag_of(&dir.join("sources/cam.mkv")).contains("=mic1+mic2"));
    let mixed = rms_of(&dir.join("sources/cam.mkv"));
    assert!(
        (mixed / one - 2.0).abs() < 0.15,
        "two equal recordings mixed, none turned down, are twice one: {mixed} against {one}"
    );
    assert!((seconds_of(&dir.join("sources/cam.mkv")) - 40.0).abs() < 0.5);
    assert_eq!(sync_sound::same_as(&tree, "mic1").as_deref(), Some("cam"));
    assert_eq!(sync_sound::same_as(&tree, "mic2").as_deref(), Some("cam"));
    assert_eq!(
        sync_sound::same_as(&tree, "cam"),
        None,
        "the camera carries the words"
    );

    let carried = fs::read_to_string(sync_sound::carried_path(&tree)).unwrap();
    assert_eq!(
        sync_sound::carried_names(&carried)
            .get("cam")
            .map(String::as_str),
        Some("mic1 + mic2"),
        "what the Cut page writes on the row's plate"
    );
    assert!(
        !tree.input_dir("cam").join("voice16k.mix").exists(),
        "its words are heard from what it plays"
    );

    let mut again = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        again.push(line.to_string())
    })
    .expect("the second pass runs");
    assert!(
        again.iter().all(|line| !line.contains("now carries")),
        "nothing is written twice: {again:#?}"
    );
}

/// F1.15 S1/S3: two people, a camera and a microphone each, are two groups: each camera plays its own microphone,
/// and the conversation is transcribed once, by the first camera, from both microphones.
#[test]
fn f1_15_each_camera_plays_its_groups_microphone_and_the_talk_is_heard_once() {
    let (dir, tree) = session("sync_sound_groups");
    let host = talk(40.0, 33);
    let guest = talk(40.0, 44);
    // Each microphone hears its own person, and the other a little; the cameras hear the room.
    let mic = |near: &[f32], far: &[f32]| -> Vec<f32> {
        near.iter()
            .zip(far)
            .map(|(a, b)| 0.5 * a + 0.1 * b)
            .collect()
    };
    let room: Vec<f32> = host
        .iter()
        .zip(&guest)
        .map(|(a, b)| 0.5 * a + 0.5 * b)
        .collect();
    write_flac(&dir.join("sources/mic-a.flac"), &mic(&host, &guest));
    write_flac(&dir.join("sources/mic-b.flac"), &mic(&guest, &host));
    write_flac(&dir.join("room.flac"), &room);
    write_camera(&dir.join("sources/cam-a.mkv"), 40, &dir.join("room.flac"));
    write_camera(&dir.join("sources/cam-b.mkv"), 40, &dir.join("room.flac"));
    let mut project = project_of(&["cam-a.mkv", "mic-a.flac", "cam-b.mkv", "mic-b.flac"]);
    for (source, group) in project.sources.iter_mut().zip(["A", "A", "B", "B"]) {
        source.groups = vec![group.into()];
    }
    project.sources[0].footage = true;
    project.sources[2].footage = true;

    let mut said = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        said.push(line.to_string())
    })
    .expect("the pass runs");
    assert!(
        tag_of(&dir.join("sources/cam-a.mkv")).contains("=mic-a"),
        "said: {said:#?}"
    );
    assert!(tag_of(&dir.join("sources/cam-b.mkv")).contains("=mic-b"));
    let carried =
        sync_sound::carried_names(&fs::read_to_string(sync_sound::carried_path(&tree)).unwrap());
    assert_eq!(carried.get("cam-a").map(String::as_str), Some("mic-a"));
    assert_eq!(carried.get("cam-b").map(String::as_str), Some("mic-b"));

    // One conversation: heard once, by cam-a, from both microphones.
    assert_eq!(sync_sound::same_as(&tree, "cam-a"), None);
    for row in ["cam-b", "mic-a", "mic-b"] {
        assert_eq!(
            sync_sound::same_as(&tree, row).as_deref(),
            Some("cam-a"),
            "{row}"
        );
    }
    let words = tree.voice16k_wav("cam-a");
    assert_eq!(
        fs::read_to_string(tree.input_dir("cam-a").join("voice16k.mix")).unwrap(),
        "mic-a+mic-b"
    );
    assert!(tree.input_dir("cam-a").join("voice16k.clock").exists());
    assert!((seconds_of(&words) - 40.0).abs() < 0.5);
    assert!(
        rms_of(&words) > 1.3 * rms_of(&dir.join("sources/mic-a.flac")),
        "the words are heard from both microphones, not from the one cam-a plays"
    );
    assert!(
        said.iter().any(|line| line.starts_with(
            ">>> sound: cam-a's words are heard from the mix of mic-a+mic-b -- it plays mic-a"
        )),
        "said: {said:#?}"
    );

    let written = fs::metadata(&words).unwrap().modified().unwrap();
    let mut again = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        again.push(line.to_string())
    })
    .expect("the second pass runs");
    assert!(
        again
            .iter()
            .all(|line| !line.contains("now carries") && !line.contains("words are heard")),
        "nothing is written twice: {again:#?}"
    );
    assert_eq!(fs::metadata(&words).unwrap().modified().unwrap(), written);
}

/// F1.15 S3: two takes one after another under one long recording are two conversations, each transcribed.
#[test]
fn f1_15_takes_one_after_another_under_one_recording_are_each_transcribed() {
    let (dir, tree) = session("sync_sound_takes");
    // Takes long enough for the six windows in a row that place a recording (F1.14 S4).
    let whole = talk(110.0, 55);
    write_flac(
        &dir.join("sources/2026-11-05 10-00-00 recorder.flac"),
        &whole,
    );
    write_flac(&dir.join("first.flac"), &whole[..samples(45.0)]);
    write_flac(
        &dir.join("second.flac"),
        &whole[samples(60.0)..samples(105.0)],
    );
    write_camera(
        &dir.join("sources/2026-11-05 10-00-00.mkv"),
        45,
        &dir.join("first.flac"),
    );
    write_camera(
        &dir.join("sources/2026-11-05 10-01-00.mkv"),
        45,
        &dir.join("second.flac"),
    );
    let mut project = project_of(&[
        "2026-11-05 10-00-00.mkv",
        "2026-11-05 10-01-00.mkv",
        "2026-11-05 10-00-00 recorder.flac",
    ]);
    project.sources[0].footage = true;
    project.sources[1].footage = true;
    let mut said = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        said.push(line.to_string())
    })
    .expect("the pass runs");
    assert!(
        tag_of(&dir.join("sources/2026-11-05 10-01-00.mkv"))
            .contains("=2026-11-05 10-00-00 recorder"),
        "said: {said:#?}"
    );
    assert_eq!(sync_sound::same_as(&tree, "2026-11-05 10-00-00"), None);
    assert_eq!(
        sync_sound::same_as(&tree, "2026-11-05 10-01-00"),
        None,
        "the second take carries words of its own"
    );
}

/// F1.14 S2 / 03 §4 "Starts at": a camera and a recorder both started again for a second take, no times in the
/// names, all in one group. The group lays the takes one after another, each recording with its take; the second
/// recording, which nothing lined up runs over, is measured against the camera that hears it, and each take plays
/// its own recording.
#[test]
fn f1_14_s2_a_later_take_with_a_recording_of_its_own_is_lined_up_with_its_camera() {
    let (dir, tree) = session("sync_sound_per_take");
    let first = talk(50.0, 71);
    let second = talk(50.0, 72);
    // Each recorder file started two seconds before its camera and ran three seconds past it.
    write_flac(&dir.join("sources/ZOOM0001.flac"), &first);
    write_flac(&dir.join("sources/ZOOM0002.flac"), &second);
    write_flac(&dir.join("one.flac"), &first[samples(2.0)..samples(47.0)]);
    write_flac(&dir.join("two.flac"), &second[samples(2.0)..samples(47.0)]);
    write_camera(&dir.join("sources/C0001.mkv"), 45, &dir.join("one.flac"));
    write_camera(&dir.join("sources/C0002.mkv"), 45, &dir.join("two.flac"));
    let mut project = project_of(&["C0001.mkv", "ZOOM0001.flac", "C0002.mkv", "ZOOM0002.flac"]);
    for source in &mut project.sources {
        source.groups = vec!["A".to_string()];
    }
    project.sources[0].footage = true;
    project.sources[2].footage = true;
    let lengths: Vec<f64> = project
        .sources
        .iter()
        .map(|source| seconds_of(&dir.join(source.path.trim_start_matches("project:"))))
        .collect();
    naivepost::group_time::place(&mut project, |index| Some(Some(lengths[index])));
    assert_eq!(
        naivepost::group_time::placement(&project),
        [0.0, 0.0, 51.0, 51.0],
        "the second take starts after the first take's recording has ended"
    );
    let mut said = Vec::new();
    sync_sound::pass(&tree, &project, &tools(), &mut |line: &str| {
        said.push(line.to_string())
    })
    .expect("the pass runs");
    assert!(
        said.iter().any(|line| line
            == ">>> sync: ZOOM0002 started 2.000 s before C0002 -- that much is taken off the start of the copy in sources/"),
        "said: {said:#?}"
    );
    assert!(
        !said.iter().any(|line| line.starts_with("!!!")),
        "nothing is measured against a take it does not belong to: {said:#?}"
    );
    assert!(tag_of(&dir.join("sources/C0001.mkv")).contains("=ZOOM0001\n"));
    assert!(
        tag_of(&dir.join("sources/C0002.mkv")).contains("=ZOOM0002\n"),
        "the second take plays its own recording: {said:#?}"
    );
    assert_eq!(
        sync_sound::same_as(&tree, "C0002"),
        None,
        "and is a conversation of its own, transcribed"
    );
}
