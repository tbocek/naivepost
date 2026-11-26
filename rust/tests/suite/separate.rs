//! F1.2 Voice separation (rows with 🗣), spec/04-prepare.md: the plan, stem names, log lines and the two rows,
//! with ffmpeg's decode and the audio server's answer handed in as arguments.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::separate::{self, CHUNK_MAX_SECONDS};

/// One row's split as ▶ runs it (`separate_run::split`), `join` writing each half where the app names it;
/// `rest` and `voice` are the stored paths of the two rows it leaves.
struct Split {
    logs: Vec<String>,
    rest: String,
    voice: String,
}

#[allow(clippy::too_many_arguments)] // the inputs `separate_run::split` reads, handed over
fn split(
    project: &mut Project,
    tree: &Tree,
    root: &Path,
    index: usize,
    seconds: f64,
    silences: &[f64],
    model: &str,
    mut join: impl FnMut(&Path) -> Result<(), String>,
    mut loudness: impl FnMut(&Path) -> String,
) -> Result<Split, String> {
    let source = project.sources[index].clone();
    let base = source
        .path
        .rsplit('/')
        .next()
        .unwrap_or(&source.path)
        .to_string();
    let stem = base
        .rsplit_once('.')
        .map_or(base.as_str(), |(stem, _)| stem)
        .to_string();
    let container = if naivepost::add_sources::is_video(Path::new(&base)) {
        "mkv"
    } else {
        "wav"
    };
    let (rest_path, voice_path) = (
        tree.split_novoice(&stem, container),
        tree.split_voice(&stem),
    );
    let stored = |path: &Path| naivepost::layout::write_path(root, tree.dir(), path);
    if let Some(done) = separate::already_split(project, tree, index) {
        return Ok(Split {
            logs: done.logs,
            rest: stored(&rest_path),
            voice: stored(&voice_path),
        });
    }
    let logs = vec![separate::start_log(
        &base,
        seconds,
        separate::chunk_plan(seconds, silences).len(),
        model,
    )];
    fs::create_dir_all(rest_path.parent().unwrap()).map_err(|why| why.to_string())?;
    join(&voice_path)?;
    join(&rest_path)?;
    let mix = loudness(&naivepost::layout::resolve(root, tree.dir(), &source.path));
    let done = separate::finish(project, tree, root, index, &logs, &mix, loudness);
    Ok(Split {
        logs: done.logs,
        rest: project.sources[index].path.clone(),
        voice: project.sources[index + 1].path.clone(),
    })
}

/// Two recordings a session might split: a video with a timestamp in its name (S5) and a plain audio file.
fn project_folder(tag: &str) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("talk.naivepost");
    fs::create_dir_all(dir.join("sources")).unwrap();
    for name in ["mic.wav", "lecture.mkv"] {
        fs::write(dir.join("sources").join(name), b"audio").unwrap();
    }
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    (root, tree)
}

fn source(path: &str, footage: bool, narrator: u32) -> Source {
    Source {
        path: path.to_string(),
        footage,
        narrator,
        sepvoice: true,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    }
}

fn project_with(sources: Vec<Source>) -> Project {
    Project {
        sources,
        ..Project::default()
    }
}

/// S4/S5's join step, as a test answers it: the bytes are ffmpeg's, so here they are a word.
fn joined(bytes: &'static [u8]) -> impl FnMut(&Path) -> Result<(), String> {
    move |path| fs::write(path, bytes).map_err(|err| format!("{}: {err}", path.display()))
}

/// S6's `volumedetect` reading: a level per file name.
fn levels(levels: Vec<(&'static str, &'static str)>) -> impl FnMut(&Path) -> String {
    move |path| {
        let name = path.to_string_lossy().to_string();
        levels
            .iter()
            .find(|(needle, _)| name.contains(needle))
            .map(|(_, level)| level.to_string())
            .unwrap_or_else(|| "-20.0 dB".to_string())
    }
}

fn stems(path: &str) -> Vec<String> {
    path.split(", ").map(str::to_string).collect()
}

/// S1: separation models are music models; the ASR's 16 kHz mono is not what they have heard.
#[test]
fn f1_2_s1_the_audio_going_up_is_44_1khz_stereo() {
    assert_eq!(separate::SAMPLE_RATE, "44100");
    assert_eq!(separate::CHANNELS, "2");

    let plan = separate::decode_plan();
    let args = plan.join(" ");
    assert!(args.contains("-ar 44100"), "the rate is set: {args}");
    assert!(args.contains("-ac 2"), "two channels: {args}");
    assert!(
        args.contains("-vn"),
        "no picture goes to an audio model: {args}"
    );
}

#[test]
fn f1_2_s2_chunks_stay_under_the_ceiling_and_are_cut_at_silences() {
    // P.machine.sepChunkMaxSeconds
    assert_eq!(CHUNK_MAX_SECONDS, 300.0);

    assert_eq!(separate::chunk_plan(40.0, &[]), vec![(0.0, 40.0)]);
    // Exactly the ceiling is one request, not two of which the second is empty.
    assert_eq!(separate::chunk_plan(300.0, &[]), vec![(0.0, 300.0)]);

    let pieces = separate::chunk_plan(640.0, &[]);
    assert_eq!(pieces.len(), 3, "640 s is three requests: {pieces:?}");
    assert!(
        pieces
            .iter()
            .all(|(from, to)| to - from <= CHUNK_MAX_SECONDS),
        "no piece goes over the ceiling: {pieces:?}"
    );
    assert_eq!(pieces.first().unwrap().0, 0.0);
    assert_eq!(pieces.last().unwrap().1, 640.0);

    let pieces = separate::chunk_plan(640.0, &[292.0]);
    assert_eq!(pieces[0].1, 292.0, "the cut moved to the silence");
    // One further than the seek window is not considered: that keeps a piece under the ceiling.
    let pieces = separate::chunk_plan(640.0, &[250.0]);
    assert_eq!(
        pieces[0].1, 300.0,
        "a far silence leaves the nominal edge: {pieces:?}"
    );
    let last = *pieces.last().unwrap();
    assert!(last.0 < last.1, "no empty tail: {pieces:?}");
}

/// S3: a RoFormer's two names, or an HTDemucs four where the rest is mixed back together first.
#[test]
fn f1_2_s3_the_voice_stem_and_the_rest_are_picked() {
    let (voice, rest) = separate::pick_stems(&stems("vocals, instrumental")).unwrap();
    assert_eq!(voice, "vocals");
    assert_eq!(rest, vec!["instrumental".to_string()]);

    // The names come from whichever model the server holds, so case does not matter.
    let (voice, rest) = separate::pick_stems(&stems("Voice, INSTRUMENTAL")).unwrap();
    assert_eq!(voice, "Voice");
    assert_eq!(rest, vec!["INSTRUMENTAL".to_string()]);

    let (voice, rest) = separate::pick_stems(&stems("vocals, drums, bass, other")).unwrap();
    assert_eq!(voice, "vocals");
    assert_eq!(rest, vec!["drums", "bass", "other"]);
    assert_eq!(separate::amix(rest.len()), "amix=inputs=3:normalize=0");
}

/// S3: refused here rather than at the render, minutes later.
#[test]
fn f1_2_s3_a_stem_set_with_no_voice_is_refused() {
    let err = separate::pick_stems(&stems("drums, bass, other")).unwrap_err();
    assert!(err.contains("none of them is the voice"), "{err}");
    assert!(
        err.contains("drums, bass, other"),
        "the names are quoted: {err}"
    );
}

#[test]
fn f1_2_s3_a_voice_with_no_other_half_is_refused() {
    let err = separate::pick_stems(&stems("vocals")).unwrap_err();
    assert!(err.contains("there is no other half"), "{err}");
    assert!(
        err.contains("\"vocals\""),
        "the stem that came back alone: {err}"
    );
}

/// S4/S5: the halves land under `stems/`, named after the source with its timestamp intact.
#[test]
fn f1_2_s4_a_videos_rest_is_muxed_as_mkv_and_an_audio_keeps_wav() {
    let (root, tree) = project_folder("container");
    let mut project = project_with(vec![source("project:sources/lecture.mkv", true, 0)]);

    let outcome = split(
        &mut project,
        &tree,
        &root,
        0,
        40.0,
        &[],
        "bs-roformer",
        joined(b"pcm"),
        levels(vec![]),
    )
    .expect("the split runs");
    assert!(
        outcome.rest.ends_with(".split-novoice.mkv"),
        "{}",
        outcome.rest
    );

    let mut project = project_with(vec![source("project:sources/mic.wav", false, 1)]);
    let outcome = split(
        &mut project,
        &tree,
        &root,
        0,
        40.0,
        &[],
        "bs-roformer",
        joined(b"pcm"),
        levels(vec![]),
    )
    .expect("the split runs");
    assert!(
        outcome.rest.ends_with(".split-novoice.wav"),
        "{}",
        outcome.rest
    );
    // The voice half is always a wav: it is what Narrate reads.
    assert!(
        outcome.voice.ends_with(".split-voice.wav"),
        "{}",
        outcome.voice
    );
}

/// S5: what "both halves already there?" asks about on the next run.
#[test]
fn f1_2_s5_both_halves_land_in_stems_with_the_timestamp_kept() {
    let (root, tree) = project_folder("stamps");
    let name = "lecture_2024-06-01_10-11-12.mkv";
    fs::write(tree.dir().join("sources").join(name), b"audio").unwrap();
    let mut project = project_with(vec![source(&format!("project:sources/{name}"), true, 0)]);

    let outcome = split(
        &mut project,
        &tree,
        &root,
        0,
        40.0,
        &[],
        "bs-roformer",
        joined(b"pcm"),
        levels(vec![]),
    )
    .expect("the split runs");

    let voice = tree.split_voice(name.trim_end_matches(".mkv"));
    let rest = tree.split_novoice(name.trim_end_matches(".mkv"), "mkv");
    assert!(voice.to_string_lossy().ends_with(".split-voice.wav"));
    assert!(rest.to_string_lossy().ends_with(".split-novoice.mkv"));
    assert!(voice.exists(), "{} was not written", voice.display());
    assert!(rest.exists(), "{} was not written", rest.display());
    assert_eq!(
        outcome.voice,
        "project:stems/lecture_2024-06-01_10-11-12.split-voice.wav"
    );
}

/// S6: minutes of GPU with nothing on screen would look like a hang.
#[test]
fn f1_2_s6_the_log_says_what_is_about_to_happen_and_what_came_back() {
    let (root, tree) = project_folder("log");
    let mut project = project_with(vec![source("project:sources/lecture.mkv", true, 0)]);

    let outcome = split(
        &mut project,
        &tree,
        &root,
        0,
        640.0,
        &[],
        "bs-roformer",
        joined(b"pcm"),
        levels(vec![
            ("split-voice.wav", "-22.0 dB"),
            ("split-novoice.mkv", "-19.0 dB"),
        ]),
    )
    .expect("the split runs");

    let start = ">>> [lecture.mkv] splitting the voice off 640.0 s in 3 part(s) (bs-roformer)";
    let index = outcome
        .logs
        .iter()
        .position(|line| line == start)
        .unwrap_or_else(|| panic!("no start line in {:?}", outcome.logs));
    let split = outcome
        .logs
        .iter()
        .position(|line| line.starts_with(">>> [lecture.mkv] split into "))
        .unwrap_or_else(|| panic!("no split line in {:?}", outcome.logs));
    assert!(index < split, "the promise comes before the result");
    let loudness = outcome
        .logs
        .iter()
        .find(|line| line.contains("the mix averaged"))
        .expect("a loudness report");
    assert!(loudness.contains("the voice half -22.0 dB"), "{loudness}");
    assert!(loudness.contains("the rest -19.0 dB"), "{loudness}");

    let split = &outcome.logs[split];
    assert!(split.contains(".split-novoice.mkv"), "{split}");
    assert!(split.contains(".split-voice.wav"), "{split}");
}

/// S6: a rest 13 dB under the mix means the model heard voice end to end and the room half is near empty.
#[test]
fn f1_2_s6_a_rest_far_under_the_mix_warns() {
    let warning = separate::lopsided("-20.0 dB", "-31.0 dB").expect("11 dB down is worth saying");
    assert!(warning.contains("11 dB under the mix"), "{warning}");
    assert!(
        warning.contains("cut from the original instead of the split"),
        "{warning}"
    );

    assert!(
        separate::lopsided("-20.0 dB", "-25.0 dB").is_none(),
        "5 dB is a normal split"
    );
    // Exactly at the bound (">= 10 dB") it is said.
    assert!(separate::lopsided("-20.0 dB", "-30.0 dB").is_some());
    // An unmeasured level says nothing: a missing number is not evidence.
    assert!(separate::lopsided("", "-31.0 dB").is_none());
    assert!(separate::lopsided("-20.0 dB", "n/a").is_none());

    let report = separate::loudness_report("lecture.mkv", "-20.0 dB", "-21.0 dB", "-35.0 dB");
    assert!(
        report.starts_with(">>> [lecture.mkv] the mix averaged -20.0 dB"),
        "{report}"
    );
    assert!(
        report.ends_with("cut from the original instead of the split."),
        "{report}"
    );
}

/// S6/S7: a split that ran twice would put a voice through the model again.
#[test]
fn f1_2_s6_both_halves_there_is_a_line_and_no_work() {
    let (root, tree) = project_folder("already");
    fs::create_dir_all(tree.stems_dir()).unwrap();
    fs::write(tree.split_voice("lecture"), b"voice").unwrap();
    fs::write(tree.split_novoice("lecture", "mkv"), b"rest").unwrap();
    let mut project = project_with(vec![source("project:sources/lecture.mkv", true, 1)]);

    let outcome = split(
        &mut project,
        &tree,
        &root,
        0,
        640.0,
        &[],
        "bs-roformer",
        joined(b"pcm"),
        levels(vec![]),
    )
    .expect("nothing to do is not a failure");

    assert_eq!(
        outcome.logs,
        vec![">>> lecture.mkv already split".to_string()]
    );
    assert_eq!(project.sources.len(), 1, "the row stayed one row");
    assert!(
        project.sources[0].sepvoice,
        "untouched: no wish was granted or cleared"
    );
    assert_eq!(project.sources[0].path, "project:sources/lecture.mkv");
}

/// S7: the rest stays where the file was with its 🎥, the voice gets the 🎤 slot, neither asks to be split again.
#[test]
fn f1_2_s7_one_row_becomes_two_and_the_wish_is_cleared() {
    let (root, tree) = project_folder("rows");
    let mut project = project_with(vec![source("project:sources/lecture.mkv", true, 2)]);

    split(
        &mut project,
        &tree,
        &root,
        0,
        40.0,
        &[],
        "bs-roformer",
        joined(b"pcm"),
        levels(vec![]),
    )
    .expect("the split runs");

    assert_eq!(project.sources.len(), 2);
    let rest = &project.sources[0];
    let voice = &project.sources[1];
    assert!(rest.path.ends_with(".split-novoice.mkv"), "{}", rest.path);
    assert!(voice.path.ends_with(".split-voice.wav"), "{}", voice.path);
    assert!(rest.footage, "the rest keeps the footage");
    assert!(!voice.footage, "a wav is never footage");
    // There is no "no voice" to give the rest, so both halves keep the voice the row held.
    assert_eq!(rest.narrator, 2, "the rest keeps the row's voice");
    assert_eq!(voice.narrator, 2, "the voice keeps the row's voice");
    assert!(
        !rest.sepvoice && !voice.sepvoice,
        "the wish is cleared on both"
    );
    assert!(rest.tracks.is_empty() && voice.tracks.is_empty());

    // Their names are split products, so even ticked again the stage plans no task for them.
    let mut ticked = project.clone();
    for row in &mut ticked.sources {
        row.sepvoice = true;
    }
    assert!(
        naivepost::separate_run::stage(&ticked).tasks.is_empty(),
        "a voice has no voice left to split off"
    );
    assert_eq!(project.sources.len(), 2, "and nothing was nested");
}

/// S7: so they survive F0.10's Save as.
#[test]
fn f1_2_s7_the_stored_paths_stay_inside_the_project() {
    let (root, tree) = project_folder("stored");
    let mut project = project_with(vec![source("project:sources/mic.wav", false, 1)]);

    let outcome = split(
        &mut project,
        &tree,
        &root,
        0,
        40.0,
        &[],
        "bs-roformer",
        joined(b"pcm"),
        levels(vec![]),
    )
    .expect("the split runs");

    assert!(
        outcome.rest.starts_with("project:stems/"),
        "{}",
        outcome.rest
    );
    assert!(
        outcome.voice.starts_with("project:stems/"),
        "{}",
        outcome.voice
    );
    for row in &project.sources {
        assert!(row.path.starts_with("project:stems/"), "{}", row.path);
    }
}
