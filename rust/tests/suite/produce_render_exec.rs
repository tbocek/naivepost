//! §08-produce F5.2 The render — the walk through `naivepost::produce_exec`: steps in order, each subprocess by
//! its own argv, a stop between them. No ffmpeg: the spawner records argv and writes the file each command names.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::LazyLock;

use naivepost::cut::{Cut, Fx, Seg};
use naivepost::layout::Tree;
use naivepost::narration::Entry;
use naivepost::produce_exec as exec;
use naivepost::produce_flow as flow;
use naivepost::produce_render as render;
use naivepost::produce_screen as screen;
use naivepost::produce_subtitles as subs;
use naivepost::project::{Container, Produce, Publish, Source, Subtitles};

fn entry(s: f64, e: f64, at: f64, text: &str) -> Entry {
    Entry {
        s,
        e,
        at,
        text: text.to_string(),
        ..Default::default()
    }
}

fn cut_of(segs: Vec<Seg>) -> Cut {
    Cut {
        segs,
        aspect: "16:9".into(),
        ..Default::default()
    }
}

use crate::common;
use common::produce_project as project;
/// A take from an earlier run; the test that uses it creates the file, since `speech_plan` checks it exists.
static SYNTHESIZED: LazyLock<PathBuf> =
    LazyLock::new(|| std::env::temp_dir().join("np-f52w-synthesized.wav"));

/// S3's `exists`: every asset present except one named "gone".
fn missing_is_gone(file: &str) -> bool {
    !file.contains("gone")
}

fn no_fx(_: &Seg) -> Vec<Fx> {
    Vec::new()
}

/// A take that measures 2.5 s: enough for the audio chain to duck the bed under it.
fn seconds_2_5(_entry: &Entry) -> Option<f64> {
    Some(2.5)
}

fn no_wav(_: &Entry) -> Option<PathBuf> {
    None
}

/// One line already has its take and the other does not: the state S2 asks over.
fn has_one_wav(line: &Entry) -> Option<PathBuf> {
    if line.text == "already synthesized" {
        Some(SYNTHESIZED.clone())
    } else {
        None
    }
}

/// Every clip reads the same recording, as in a single-camera session.
fn any_source(clip: &render::Clip) -> Option<(String, f64)> {
    Some(("/media/take.mp4".to_string(), clip.seg_s))
}

fn no_words(_: &render::Clip) -> Vec<subs::Word> {
    Vec::new()
}

/// A model that answers every number it is given, in a language of its own.
fn answer_every_number(
    _message: &str,
    numbers: &[usize],
) -> Result<std::collections::BTreeMap<usize, String>, String> {
    Ok(numbers
        .iter()
        .map(|n| (*n, format!("uebersetzt {n}")))
        .collect::<std::collections::BTreeMap<usize, String>>())
}

/// The one Materials constructor; never build one inline in a test.
fn mats<'a>(
    cues: exec::Cues,
    wav_of: &'a dyn Fn(&Entry) -> Option<PathBuf>,
    wav_seconds: &'a dyn Fn(&Entry) -> Option<f64>,
) -> exec::Materials<'a> {
    exec::Materials {
        exists: &missing_is_gone,
        fx_for: &no_fx,
        src_shape: (1920, 1080),
        wav_of,
        source_file: &any_source,
        on_recording: true,
        footage_left: &naivepost::produce_render::unknown_footage,
        filmed_runs: &[],
        base_of: &|_seg| String::new(),
        wav_seconds,
        cues,
        words: &no_words,
        translate: &answer_every_number,
        sources: &project_sources,
        // No ffprobe claim here; the size check has its own tests.
        probe: &|_file| None,
    }
}

fn project_sources() -> Vec<Source> {
    project().sources
}

type Spawned = (String, Vec<String>);

#[derive(Clone, Default)]
struct Spy {
    argv: Rc<RefCell<Vec<Spawned>>>,
    logs: Rc<RefCell<Vec<String>>>,
    spoken: Rc<RefCell<Vec<String>>>,
    /// Every `-i` the mux named that was not on disk when it ran: ffmpeg opens them all before it writes.
    mux_missing: Rc<RefCell<Vec<String>>>,
}

impl Spy {
    fn new() -> Spy {
        Spy::default()
    }

    /// Runs the walk; `stops_at = Some(n)` makes the n-th checkpoint answer "stopped".
    fn run(
        &self,
        run: &flow::Run,
        tree: &Tree,
        materials: &exec::Materials,
        stops_at: Option<usize>,
    ) -> flow::Rendered {
        let argv = self.argv.clone();
        let logs = self.logs.clone();
        let spoken = self.spoken.clone();
        let mux_missing = self.mux_missing.clone();
        let asked = Rc::new(RefCell::new(0usize));
        exec::run_render(
            run,
            tree,
            materials,
            |line| logs.borrow_mut().push(line.to_string()),
            |line| {
                spoken.borrow_mut().push(line.text.clone());
                Ok(())
            },
            move |_at, _which| match stops_at {
                Some(n) => {
                    let mut count = asked.borrow_mut();
                    *count += 1;
                    *count < n
                }
                None => true,
            },
            |command: &exec::Command| {
                argv.borrow_mut()
                    .push((command.step.to_string(), command.argv.clone()));
                if command.step == "muxing" {
                    for pair in command.argv.windows(2) {
                        if pair[0] == "-i" && !Path::new(&pair[1]).exists() {
                            mux_missing.borrow_mut().push(pair[1].clone());
                        }
                    }
                }
                // The tool "writes" the file its last argument names, so size and existence are real.
                if let Some(out) = command.argv.last() {
                    let path = Path::new(out);
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(path, b"a rendered file of some length");
                }
                Ok(())
            },
        )
    }

    fn steps(&self) -> Vec<String> {
        self.argv
            .borrow()
            .iter()
            .map(|(step, _)| step.clone())
            .collect()
    }

    fn count_step(&self, step: &str) -> usize {
        self.argv.borrow().iter().filter(|(s, _)| s == step).count()
    }

    fn last_with(&self, needle: &str) -> Vec<String> {
        self.argv
            .borrow()
            .iter()
            .rev()
            .find(|(_, args)| args.iter().any(|a| a.contains(needle)))
            .map(|(_, args)| args.clone())
            .unwrap_or_default()
    }

    fn joined(&self) -> String {
        self.argv
            .borrow()
            .iter()
            .map(|(_, args)| args.join(" "))
            .collect::<Vec<String>>()
            .join("\n")
    }

    fn logs_vec(&self) -> Vec<String> {
        self.logs.borrow().clone()
    }

    fn spoken_vec(&self) -> Vec<String> {
        self.spoken.borrow().clone()
    }
}

fn run_over(
    tag: &str,
    segs: Vec<Seg>,
    lines: Vec<Entry>,
    settings: Produce,
    voice: &str,
) -> (Tree, flow::Run) {
    let (_root, tree) = common::tree_in(tag);
    let run = crate::common::produce_run(
        Some(cut_of(segs)),
        &tree,
        lines,
        settings,
        &project(),
        Some(Publish::default()),
        voice.to_string(),
    );
    (tree, run)
}

#[test]
fn f5_2_s1_the_run_clears_the_scratch_folder() {
    let (_root, tree) = common::tree_in("s1");
    let scratch = tree.clips_dir();
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::write(scratch.join("old-a.mp4"), b"x").unwrap();
    std::fs::write(scratch.join("old-b.mp4"), b"y").unwrap();
    assert_eq!(
        naivepost::produce_render::clear_scratch(&scratch),
        Ok(2),
        "both files are removed"
    );
    assert!(
        scratch.is_dir(),
        "the folder stays: the render writes into it seconds later"
    );
    assert_eq!(
        naivepost::produce_render::clear_scratch(&scratch),
        Ok(0),
        "an empty folder has nothing to clear"
    );
}

#[test]
fn f5_2_s2_captions_only_speaks_nothing_and_warns_when_no_track() {
    let captions = naivepost::narrate_screen::CAPTIONS;
    // Captions only + "none in the video": the words exist nowhere but the sheet beside it.
    let (tree, run) = run_over(
        "s2-none",
        vec![common::seg(0.0, 10.0)],
        vec![entry(0.0, 5.0, 0.0, "a line")],
        Produce {
            subtitles: Subtitles::None,
            ..Default::default()
        },
        captions,
    );
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        None,
    );
    assert!(
        spy.spoken_vec().is_empty(),
        "captions only speaks NOTHING: {:?}",
        spy.spoken_vec()
    );
    assert!(
        spy.logs_vec()
            .iter()
            .any(|l| l.contains("captions only and nothing in the video")),
        "and the spec's warning is logged: {:?}",
        spy.logs_vec()
    );

    // Same voice, a tracked subtitle: the words are in the file, so no warning.
    let (tree2, run2) = run_over(
        "s2-track",
        vec![common::seg(0.0, 10.0)],
        vec![entry(0.0, 5.0, 0.0, "a line")],
        Produce {
            subtitles: Subtitles::TrackInFile,
            ..Default::default()
        },
        captions,
    );
    let spy2 = Spy::new();
    spy2.run(
        &run2,
        &tree2,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        None,
    );
    assert!(
        !spy2
            .logs_vec()
            .iter()
            .any(|l| l.contains("nothing in the video")),
        "a tracked subtitle needs no warning: {:?}",
        spy2.logs_vec()
    );
}

#[test]
fn f5_2_s2_a_line_with_no_wav_is_spoken_and_the_job_line_counts_up() {
    std::fs::write(&*SYNTHESIZED, b"a take from an earlier run").unwrap();
    let (tree, run) = run_over(
        "s2-speak",
        vec![common::seg(0.0, 10.0)],
        vec![
            entry(0.0, 4.0, 0.0, "already synthesized"),
            entry(5.0, 9.0, 0.0, "needs a voice"),
        ],
        Default::default(),
        "",
    );
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &has_one_wav, &seconds_2_5),
        None,
    );
    let spoken = spy.spoken_vec();
    assert_eq!(
        spoken,
        vec!["needs a voice".to_string()],
        "only the line with no wav is spoken"
    );
    // The job total is what had to be spoken, not the rows on the page.
    assert!(
        spy.logs_vec().iter().any(|l| l == "speaking 1/1"),
        "the speaking job counts up in the render's own shape: {:?}",
        spy.logs_vec()
    );
}

#[test]
fn f5_2_s3_a_missing_insert_is_skipped_and_named() {
    let mut gone = common::seg(10.0, 20.0);
    gone.ins = "media/gone.mp4".into();
    gone.dur = 10.0;
    let (tree, run) = run_over(
        "s3",
        vec![common::seg(0.0, 10.0), gone, common::seg(20.0, 30.0)],
        vec![],
        Default::default(),
        "",
    );
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        None,
    );
    assert!(
        spy.logs_vec()
            .iter()
            .any(|l| l.contains("clip 2: media/gone.mp4 is not there any more")),
        "the missing insert is named with its clip number: {:?}",
        spy.logs_vec()
    );
    // Counted by step, not by extension: the mux's output is a .mp4 too.
    assert_eq!(
        spy.count_step("clip"),
        2,
        "the two live clips encode: {:?}",
        spy.steps()
    );
    assert!(
        !spy.joined().contains("gone"),
        "no command was asked for the file that is not there"
    );
}

#[test]
fn f5_2_s4_final_srt_lands_in_the_scratch_folder() {
    let (tree, run) = run_over(
        "s4",
        vec![common::seg(0.0, 10.0)],
        vec![entry(0.0, 8.0, 0.0, "words worth reading")],
        Default::default(),
        "",
    );
    let scratch = tree.clips_dir();
    std::fs::create_dir_all(&scratch).unwrap();
    // The foreign file goes beside the video: S1 clears `produce/clips/` whole, so a stranger there proves nothing.
    let produce = tree.final_video("mp4").parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&produce).unwrap();
    let foreign = produce.join("someone-else.txt");
    std::fs::write(&foreign, b"not mine").unwrap();
    let stale = scratch.join(render::final_srt_name());
    std::fs::write(&stale, b"an old sheet").unwrap();
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        None,
    );
    let written = std::fs::read_to_string(&stale).expect("final.srt is written in produce/clips");
    assert!(
        written.contains("-->"),
        "and it is a cue sheet, not leftovers: {written}"
    );
    assert!(
        !written.contains("an old sheet"),
        "the stale sheet was replaced, not appended to"
    );
    assert!(
        foreign.exists(),
        "a file whose name the run does not list survives: deleted by exact name only"
    );
}

#[test]
fn f5_2_s5_every_clip_gets_its_own_encode_command_logged_before_it_runs() {
    let (tree, run) = run_over(
        "s5",
        vec![
            common::seg(0.0, 10.0),
            common::seg(10.0, 20.0),
            common::seg(20.0, 30.0),
        ],
        vec![],
        Default::default(),
        "",
    );
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        None,
    );
    let held = spy.argv.clone();
    let guard = held.borrow();
    let encodes: Vec<&Vec<String>> = guard
        .iter()
        .filter(|(step, _)| step == "clip")
        .map(|(_, args)| args)
        .collect();
    assert_eq!(
        encodes.len(),
        3,
        "three segments, three encode commands: {:?}",
        spy.steps()
    );
    for (index, args) in encodes.iter().enumerate() {
        let stem = format!("c{index:03}");
        let out = args.last().unwrap();
        assert!(
            out.contains(&stem),
            "{stem} should be in the output name: {out}"
        );
        let first_input = args.iter().position(|a| a == "-i");
        let ss = args.iter().position(|a| a == "-ss");
        match (ss, first_input) {
            // Clip 0 starts at 0 and `encode_command` omits `-ss` there, which is right.
            (None, _) if index == 0 => {}
            (Some(at), Some(input)) => assert!(
                at < input,
                "S5: -ss must come BEFORE -i, got {at} vs {input} in {stem}"
            ),
            (Some(_), None) => panic!("S5: a clip was encoded with no input at all: {args:?}"),
            (None, Some(_)) => {
                panic!("S5: clip {index} has an input but no seek where one is due: {args:?}")
            }
            (None, None) => {
                panic!("S5: clip {index} was encoded with no input file at all: {args:?}")
            }
        }
    }
    let logs = spy.logs_vec();
    for args in &encodes {
        let out = args.last().unwrap();
        assert!(
            logs.iter().any(|l| l.contains(out)),
            "each command is logged before it runs: {out}"
        );
    }
}

#[test]
fn f5_2_s5_the_narration_sits_at_the_game_volume() {
    let game_volume = Produce::default().game_volume;
    assert_eq!(game_volume, 0.22, "P.policy.gameVolume is 0.22 (§10)");
    let row = crate::common::params::produce()
        .into_iter()
        .find(|r| r.id == "P.policy.gameVolume")
        .expect("P.policy.gameVolume is catalogued");
    assert_eq!(row.spelled, "0.22");
    let (tree, run) = run_over(
        "s5-vol",
        vec![common::seg(0.0, 12.0)],
        vec![entry(0.0, 8.0, 0.0, "spoken over the bed")],
        Default::default(),
        "",
    );
    // The line's take is on disk, so it is an encode input joined to the clip's sound by its label.
    let take = tree.dir().join("take.wav");
    std::fs::write(&take, b"a take").unwrap();
    let take_of = |_: &Entry| Some(take.clone());
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &take_of, &seconds_2_5),
        None,
    );
    let held = spy.argv.borrow();
    let (_, encode) = held
        .iter()
        .find(|(step, _)| step == "clip")
        .expect("the clip's encode");
    let input = encode
        .iter()
        .position(|a| a == &take.display().to_string())
        .expect("the take is one of the encode's inputs");
    assert_eq!(encode[input - 1], "-i", "{encode:?}");
    let index = encode[..input - 1].iter().filter(|a| *a == "-i").count();
    let graph = encode
        .iter()
        .skip_while(|a| *a != "-filter_complex")
        .nth(1)
        .expect("a filter graph");
    assert!(
        graph.contains(&format!("[{index}:a]atempo=")) && graph.contains("adelay="),
        "the take is read from its own input, delayed into place: {graph}"
    );
    assert!(
        graph.contains(&format!(
            "volume={game_volume:.2}[bg];[bg][nr0]amix=inputs=2"
        )),
        "the bed is turned down to P.policy.gameVolume and the narration mixed over it: {graph}"
    );
    assert!(
        encode.windows(2).any(|w| w == ["-map", "[a]"]),
        "and the mixed sound is the clip's: {encode:?}"
    );
}

#[test]
fn f5_2_s6_join_is_a_stream_copy() {
    let (tree, run) = run_over(
        "s6",
        vec![common::seg(0.0, 10.0), common::seg(10.0, 20.0)],
        vec![],
        Default::default(),
        "",
    );
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        None,
    );
    assert_eq!(
        spy.count_step(render::JOINING),
        1,
        "one join for the whole run: {:?}",
        spy.steps()
    );
    let join = spy.last_with("concat");
    let pairs: Vec<String> = join
        .windows(2)
        .map(|w| format!("{} {}", w[0], w[1]))
        .collect();
    assert!(
        pairs.iter().any(|p| p == "-c copy"),
        "S6: the join is `-c copy`, a stream copy with no re-encode: {join:?}"
    );
    assert!(
        spy.logs_vec().iter().any(|l| l.contains(render::JOINING)),
        "'joining' is said"
    );
}

/// A fake ffprobe answering in `csv=p=0` shape by the probed file's name (`sizes` by stem pattern, else `base`);
/// it records each file it was asked about in its own per-case folder.
fn fake_ffprobe(tag: &str, sizes: &[(&str, (i32, i32))], base: (i32, i32)) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let script = std::env::temp_dir().join(format!("np-f52-{tag}-ffprobe.sh"));
    let asked = std::env::temp_dir().join(format!("np-f52-{tag}-asked.log"));
    let _ = std::fs::remove_file(&asked);
    // One `case` arm per prefix; the probed file is the last argument, found by walking the args, not `$NF`.
    let arms: Vec<String> = sizes
        .iter()
        .map(|(prefix, (w, h))| format!("  {prefix}*) echo \"{w},{h}\";;"))
        .collect();
    common::write_script(
        &script,
        format!(
            "#!/bin/sh\nlast=\"\"\nfor a in \"$@\"; do last=\"$a\"; done\necho \"$last\" >> {}\ncase \"$(basename \"$last\")\" in\n{}\n  *) echo \"{},{}\";;\nesac\n",
            asked.display(),
            arms.join("\n"),
            base.0,
            base.1
        ),
    )
    .expect("the ffprobe stub");
    std::fs::set_permissions(&script, PermissionsExt::from_mode(0o755)).expect("it runs");
    script
}

/// What a fake ffprobe was asked about, one path per line.
fn asked_of(tag: &str) -> String {
    std::fs::read_to_string(std::env::temp_dir().join(format!("np-f52-{tag}-asked.log")))
        .unwrap_or_default()
}

/// The probe cases share one process-wide `NAIVEPOST_FFPROBE` and tests run in parallel: they take turns.
fn serialise_probes() -> &'static std::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
}

/// §S5's size question through the real leg: the stream-copy join breaks exactly at a clip of another size.
#[test]
fn f5_2_s5_a_probed_clip_at_another_size_is_named() {
    let _guard = serialise_probes().lock().unwrap_or_else(|e| e.into_inner());
    let (tree, run) = run_over(
        "s5-probe",
        vec![common::seg(0.0, 10.0), common::seg(10.0, 20.0)],
        vec![],
        Default::default(),
        "",
    );
    // `clip_stem` spells `c000_<stamp>`, so the arm matches `c001_*`: that clip came back 1280x720, the rest 1920x1080.
    let script = fake_ffprobe("mismatch", &[("c001_*", (1280, 720))], (1920, 1080));
    std::env::set_var("NAIVEPOST_FFPROBE", &script);
    let spy = Spy::new();
    let mut materials = mats(exec::Cues::default(), &no_wav, &seconds_2_5);
    // The program's own probe door, so the walk really spawns ffprobe.
    materials.probe = &naivepost::produce_probe::size_of;
    spy.run(&run, &tree, &materials, None);
    let logs = spy.logs_vec();
    // The fake must have been asked about both encoded clips, so the reply is about this run's files.
    let asked = asked_of("mismatch");
    assert!(
        asked.contains("c000_") && asked.contains("c001_"),
        "every encoded clip was probed: {asked}"
    );
    let named = logs
        .iter()
        .find(|l| l.contains(render::JOIN_MISMATCH))
        .expect("the mismatched clip is said with the spec's sentence");
    assert!(
        named.starts_with("c001"),
        "and it names the CLIP, not the first one: {named}"
    );
    assert!(
        !logs
            .iter()
            .any(|l| l.starts_with("c000") && l.contains(render::JOIN_MISMATCH)),
        "the clip at the base size says nothing: {logs:?}"
    );
    // Un-point the seam for whatever runs next in this process.
    std::env::set_var("NAIVEPOST_FFPROBE", "");
}

/// With nothing to probe, the run claims nothing about sizes: never a false all-clear nor a false alarm.
#[test]
fn f5_2_s5_a_clip_that_cannot_be_probed_claims_nothing() {
    let _guard = serialise_probes().lock().unwrap_or_else(|e| e.into_inner());
    let (tree, run) = run_over(
        "s5-noprobe",
        vec![common::seg(0.0, 10.0), common::seg(10.0, 20.0)],
        vec![],
        Default::default(),
        "",
    );
    // A ffprobe that answers nothing and fails: the real leg reads that as "no claim" for every clip.
    use std::os::unix::fs::PermissionsExt;
    let dead = std::env::temp_dir().join("np-f52-dead-ffprobe.sh");
    common::write_script(&dead, "#!/bin/sh\nexit 1\n").expect("the failing stub");
    std::fs::set_permissions(&dead, PermissionsExt::from_mode(0o755)).expect("it runs");
    std::env::set_var("NAIVEPOST_FFPROBE", &dead);
    let spy = Spy::new();
    let mut materials = mats(exec::Cues::default(), &no_wav, &seconds_2_5);
    // The program's own door again, set here since a parallel test cannot inherit another case's pointing.
    materials.probe = &naivepost::produce_probe::size_of;
    spy.run(&run, &tree, &materials, None);
    std::env::set_var("NAIVEPOST_FFPROBE", "");
    assert!(
        !spy.logs_vec()
            .iter()
            .any(|l| l.contains(render::JOIN_MISMATCH)),
        "no probe, no claim: {:?}",
        spy.logs_vec()
    );
}

#[test]
fn f5_2_s7_translation_is_asked_after_every_encode() {
    let settings = Produce {
        translate: vec!["German".to_string()],
        ..Default::default()
    };
    let cues = common::produce_cues_for_test(vec!["German".to_string()]);
    let (tree, run) = run_over(
        "s7",
        vec![common::seg(0.0, 10.0), common::seg(10.0, 20.0)],
        vec![entry(0.0, 8.0, 0.0, "a line")],
        settings,
        "",
    );
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(cues.clone(), &no_wav, &seconds_2_5),
        None,
    );
    let steps = spy.steps();
    let logs = spy.logs_vec();
    let last_encode = steps
        .iter()
        .rposition(|s| s == "clip")
        .expect("the encodes ran before anything else could be translated");
    let first_translate = logs
        .iter()
        .position(|l| l.contains("translating"))
        .expect("S7: the translation was asked for");
    assert!(last_encode < steps.len(), "both halves of the order exist");
    // The translation is logged after every encode, so the encoder never idles behind the model gate.
    let last_encode_log = logs
        .iter()
        .rposition(|l| l.starts_with(">>> clip"))
        .expect("every encode logged");
    assert!(
        last_encode_log < first_translate,
        "S7: every encode came BEFORE the translation: {logs:?}"
    );
}

/// A zoom on the first segment as the Cut page stores it (F3.6), enough for a real `zoompan`.
fn zoom_fx(t: f64, dur: f64) -> Fx {
    Fx {
        kind: "zoom".into(),
        t,
        dur,
        trans: 0.5,
        tout: 0.5,
        cx: Some(0.5),
        cy: Some(0.6),
        stay: true,
        ..Default::default()
    }
}

/// Materials with a real cut's `fx` list; leaked, since a local cannot outlive the borrow `Materials` holds.
fn mats_with_fx<'a>(cues: exec::Cues, fx: Vec<Fx>) -> exec::Materials<'a> {
    let boxed: &'static Vec<Fx> = Box::leak(Box::new(fx));
    let fx_for: &'static dyn Fn(&Seg) -> Vec<Fx> =
        Box::leak(Box::new(move |_seg: &Seg| boxed.clone()));
    let wav_of: &'static dyn Fn(&Entry) -> Option<PathBuf> = Box::leak(Box::new(no_wav));
    let wav_seconds: &'static dyn Fn(&Entry) -> Option<f64> = Box::leak(Box::new(seconds_2_5));
    exec::Materials {
        exists: &missing_is_gone,
        fx_for,
        src_shape: (1920, 1080),
        wav_of,
        source_file: &any_source,
        on_recording: true,
        footage_left: &naivepost::produce_render::unknown_footage,
        filmed_runs: &[],
        base_of: &|_seg| String::new(),
        wav_seconds,
        cues,
        words: &no_words,
        translate: &answer_every_number,
        sources: &project_sources,
        probe: &|_file| None,
    }
}

/// A press: a session tree with the pages' own files on disk, plus the `Run` the press hands F5.2.
struct Press {
    root: PathBuf,
    tree: Tree,
    run: flow::Run,
    settings: Produce,
    /// The video's stem, spelled as `exec::video_stem` does, so a planted stale sheet is one §S4's sweep names.
    stem: String,
}

/// The session's own sheet, built from the narration lines the way §S4 builds it.
fn press_cues(lines: &[Entry]) -> Vec<subs::Cue> {
    lines
        .iter()
        .filter(|l| !l.text.trim().is_empty())
        .map(|l| subs::Cue {
            s: l.at,
            e: l.at + (l.e - l.s).max(0.4),
            text: l.text.clone(),
            pos: String::new(),
        })
        .collect()
}

impl Press {
    /// Writes the cut, narration and settings the way the pages do and builds the `Run` through `flow::snapshot`;
    /// `answers` maps a translated language to its model's lines, read back by S7's merge.
    fn new(
        tag: &str,
        segs: Vec<Seg>,
        fx: Vec<Fx>,
        lines: Vec<Entry>,
        settings: Produce,
        translated: Vec<&str>,
    ) -> Press {
        let (root, tree) = common::tree_in(tag);
        naivepost::project::save(&project(), tree.dir()).expect("project");
        let settings = Produce {
            translate: translated.iter().map(|c| c.to_string()).collect(),
            ..settings
        };
        // Through the Cut page's own save: §S1 reads the tree's own file.
        naivepost::cut::save(
            &Cut {
                segs,
                fx,
                aspect: "16:9".into(),
                ..Default::default()
            },
            &tree,
        )
        .expect("cut");
        // The Narrate page's own file: clip-relative windows (§07-narrate §2).
        naivepost::textfmt::write_session(
            &lines
                .iter()
                .map(|l| naivepost::textfmt::SessionLine {
                    start: l.at,
                    end: l.at + (l.e - l.s).max(0.4),
                    source: "clip 1".into(),
                    who: "You".into(),
                    text: l.text.clone(),
                })
                .collect::<Vec<_>>(),
            &tree.narration_json(),
        )
        .expect("narration.json");
        let run = crate::common::produce_run(
            None,
            &tree,
            naivepost::narration::lines_to_speak(&lines),
            settings.clone(),
            &project(),
            Some(Publish::default()),
            "Old Man".into(),
        );
        Press {
            root,
            tree,
            run,
            settings,
            stem: exec::video_stem().to_string(),
        }
    }

    /// The page's render half over this tree, with the spy spawner and the page's speak leg.
    fn render(&self, spy: &Spy, refusals: &[&str]) -> flow::Rendered {
        let cues = exec::Cues {
            all: press_cues(&self.run.lines),
            languages: self.settings.translate.clone(),
            ..Default::default()
        };
        exec::run_render(
            &self.run,
            &self.tree,
            &mats_with_fx(cues, self.run.cut.fx.clone()),
            |line| spy.logs.borrow_mut().push(line.to_string()),
            |line| {
                if refusals.contains(&line.text.as_str()) {
                    return Err(format!("voice 'Old Man' would not speak {:?}", line.text));
                }
                Ok(())
            },
            |_, _| true,
            |command: &exec::Command| {
                spy.argv
                    .borrow_mut()
                    .push((command.step.to_string(), command.argv.clone()));
                if let Some(out) = command.argv.last() {
                    let path = Path::new(out);
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(path, b"a rendered file of some length");
                }
                Ok(())
            },
        )
    }

    /// Where the produced file and its sidecars stand, derived from where the run writes.
    fn produce_dir(&self) -> PathBuf {
        self.tree.final_video("mp4").parent().unwrap().to_path_buf()
    }
}

/// §S1 + §S3: a press reads the cut, effects and narration off the tree; only the zoomed first clip gets `zoompan`.
#[test]
fn f5_2_gap_s1_and_s3_a_press_reads_the_tree_and_draws_its_effects() {
    let press = Press::new(
        "gap-s1",
        vec![common::seg(2.0, 12.0), common::seg(20.0, 28.0)],
        vec![zoom_fx(3.0, 4.0)],
        vec![
            Entry {
                s: 0.0,
                e: 10.0,
                at: 0.5,
                text: "first clip's line".into(),
                ..Default::default()
            },
            Entry {
                s: 0.0,
                e: 8.0,
                at: 1.0,
                text: "second clip's line".into(),
                ..Default::default()
            },
        ],
        Produce {
            subtitles: Subtitles::TrackInFile,
            ..Default::default()
        },
        vec![],
    );
    let spy = Spy::new();
    let made = press.render(&spy, &[]);
    assert!(made.ok, "the press came back clean: {made:?}");
    let sheet =
        std::fs::read_to_string(press.tree.clips_dir().join("final.srt")).expect("the run's sheet");
    assert!(
        sheet.contains("first clip's line") && sheet.contains("second clip's line"),
        "the cue sheet is the tree's lines, both of them: {sheet}"
    );
    let joined = spy.joined();
    assert!(
        joined.contains("zoompan"),
        "the zoom's camera chain reached an ffmpeg command: {joined}"
    );
    let clip_cmds: Vec<String> = spy
        .argv
        .borrow()
        .iter()
        .filter(|(step, _)| step == "clip")
        .map(|(_, args)| args.join(" "))
        .collect();
    assert_eq!(
        clip_cmds.len(),
        2,
        "two kept segments, two encodes: {clip_cmds:?}"
    );
    assert!(
        clip_cmds[0].contains("zoompan"),
        "the FIRST clip carries the zoom: {}",
        clip_cmds[0]
    );
    assert!(
        !clip_cmds[1].contains("zoompan"),
        "the second clip, which carries no effect, draws no camera: {}",
        clip_cmds[1]
    );
    // The sheet rode into the mux, the only place a viewer sees it.
    let mux = spy.last_with("loudnorm");
    assert!(
        mux.iter().any(|a| a.contains("mov_text")),
        "the tracked sheet was muxed in: {mux:?}"
    );
    assert!(
        mux.iter().any(|a| a.ends_with("final.srt")),
        "and the mux reads the sheet this run wrote: {mux:?}"
    );
    let _ = press.root;
}

/// §S7 + §S4: a press writes its sidecars and deletes the stale sheet it can name, leaving one it cannot.
#[test]
fn f5_2_gap_s7_and_s4_a_press_writes_its_sidecars_and_deletes_the_named_stale() {
    let press = Press::new(
        "gap-s7",
        vec![common::seg(0.0, 10.0)],
        vec![],
        vec![Entry {
            s: 0.0,
            e: 5.0,
            at: 0.0,
            text: "what this run says".into(),
            ..Default::default()
        }],
        Produce {
            subtitles: Subtitles::TrackInFile,
            ..Default::default()
        },
        vec!["German"],
    );
    // Stale sheets go beside the produced file: the sweep only looks there and never deletes the scratch sheet.
    let produce = press.produce_dir();
    std::fs::create_dir_all(&produce).expect("produce dir");
    // The sweep names this one and S9 rewrites it, so the old text being gone proves the delete.
    let stale = produce.join(format!("{}.de.srt", press.stem));
    std::fs::write(&stale, "1\n00:00:00,000 --> 00:00:01,000\nALTE ZEILE\n").expect("stale");
    // A sheet no language this run named: the sweep must leave it standing.
    let keep = produce.join(format!("{}.other.srt", press.stem));
    std::fs::write(&keep, "1\n00:00:00,000 --> 00:00:01,000\nOTHER\n").expect("keep");
    let spy = Spy::new();
    let made = press.render(&spy, &[]);
    assert!(made.ok, "the press came back clean: {made:?}");
    let srt = std::fs::read_to_string(produce.join("final.srt")).expect("final.srt");
    assert!(
        srt.contains("what this run says"),
        "the sidecar carries this run's cue text, not the old run's: {srt}"
    );
    assert!(
        produce.join("final.vtt").is_file(),
        "the .vtt stands beside the .srt"
    );
    // The named file now holds this run's German line (§S9), not the old text nor a copy of the session track.
    let german_now = std::fs::read_to_string(&stale).unwrap_or_default();
    assert!(
        !german_now.contains("ALTE ZEILE"),
        "the stale sidecar named by the sweep no longer carries its old text: {german_now}"
    );
    assert!(
        german_now.contains("uebersetzt 1"),
        "and what stands in its place is this run's translated cue: {german_now}"
    );
    assert!(
        keep.exists(),
        "a sheet the sweep did not name was left alone: {:?}",
        produce
    );
    let _ = press.root;
}

/// §S2: a line that will not speak is logged and skipped; the render goes on and ends DONE.
#[test]
fn f5_2_gap_s2_a_refused_line_is_said_and_the_render_goes_on() {
    std::fs::write(SYNTHESIZED.as_path(), b"a take of some length").expect("synthesize a take");
    let press = Press::new(
        "gap-s2",
        vec![common::seg(0.0, 10.0)],
        vec![],
        vec![
            Entry {
                s: 0.0,
                e: 4.0,
                at: 0.0,
                text: "already synthesized".into(),
                ..Default::default()
            },
            Entry {
                s: 0.0,
                e: 4.0,
                at: 4.0,
                text: "owes a take".into(),
                ..Default::default()
            },
        ],
        Produce {
            subtitles: Subtitles::TrackInFile,
            ..Default::default()
        },
        vec![],
    );
    let spy = Spy::new();
    let made = press.render(&spy, &["owes a take"]);
    assert!(made.ok, "a refused line does not fail the render: {made:?}");
    let logs = spy.logs_vec();
    // The line that had its take is not asked for at all.
    assert!(
        !logs
            .iter()
            .any(|l| l.contains("already synthesized") && l.contains("synthesis")),
        "a line with its take is never asked for again: {logs:?}"
    );
    assert!(
        logs.iter()
            .any(|l| l.contains("owes a take") && l.contains("Old Man")),
        "the refusal is logged with its reason and the voice: {logs:?}"
    );
    assert!(
        spy.last_with("loudnorm")
            .iter()
            .any(|a| a.contains("loudnorm")),
        "the mux ran anyway"
    );
    // S6's verdict: DONE, not a cancel.
    let ending = flow::finish(&flow::Halves {
        words_ok: true,
        words_reason: None,
        render_ok: made.ok,
        tag_ok: made.tag_ok,
        stopped: made.stopped,
        seconds: made.seconds,
        size: made.size.clone(),
    });
    assert_eq!(
        ending.status,
        render::STAGE_DONE,
        "the press ends DONE: {ending:?}"
    );
    let _ = press.root;
}

#[test]
fn f5_2_s8_the_mux_carries_the_loudnorm_and_the_container_tracks() {
    let tracked = Produce {
        subtitles: Subtitles::TrackInFile,
        ..Default::default()
    };
    let cues = common::produce_cues_for_test(Vec::new());
    let (tree, run) = run_over(
        "s8",
        vec![common::seg(0.0, 10.0)],
        vec![entry(0.0, 8.0, 0.0, "a line")],
        tracked,
        "",
    );
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(cues.clone(), &no_wav, &seconds_2_5),
        None,
    );
    let mux = spy.last_with("loudnorm");
    let joined = mux.join(" ");
    assert!(
        joined.contains(render::LOUDNORM),
        "the loudness filter is the spec's own string"
    );
    assert!(joined.contains("48000"), "resampled to 48 kHz");
    assert!(
        joined.contains("+faststart"),
        "mp4 gets the faststart flags"
    );
    assert!(
        joined.contains("mov_text"),
        "mp4's subtitle codec is mov_text"
    );

    // webm forces both halves of §A's rule: vp9, and no text track at all.
    let webm = Produce {
        container: Container::Webm,
        subtitles: Subtitles::TrackInFile,
        ..Default::default()
    };
    let (codec, choice) = screen::apply_container_rules(webm.container, webm.codec, webm.subtitles);
    assert_eq!(codec, naivepost::project::Codec::Vp9, "webm forces vp9");
    assert_eq!(choice, Subtitles::None, "webm forces 'none in the video'");
    let (tree2, run2) = run_over(
        "s8-webm",
        vec![common::seg(0.0, 10.0)],
        vec![entry(0.0, 8.0, 0.0, "a line")],
        webm,
        "",
    );
    let spy2 = Spy::new();
    spy2.run(
        &run2,
        &tree2,
        &mats(cues.clone(), &no_wav, &seconds_2_5),
        None,
    );
    let mux2 = spy2.last_with("loudnorm");
    assert!(!mux2.is_empty(), "the webm mux ran");
    assert!(
        !mux2.iter().any(|a| a == "-c:s"),
        "webm carries no subtitle track: {:?}",
        mux2.last().unwrap_or(&String::new())
    );
}

/// S7 + S8: a translated sheet lands in scratch when it is back and the mux reads it there (the sidecar comes later).
#[test]
fn f5_2_s8_the_mux_reads_every_track_sheet_it_names() {
    let settings = Produce {
        translate: vec!["German".to_string()],
        subtitles: Subtitles::TrackInFile,
        ..Default::default()
    };
    let mut cues = common::produce_cues_for_test(vec!["German".to_string()]);
    // The session is spoken in English, so the original track is tagged English.
    cues.session_language = "en".to_string();
    let (tree, run) = run_over(
        "s8-tracks",
        vec![common::seg(0.0, 10.0)],
        vec![entry(0.0, 8.0, 0.0, "words for the sheet")],
        settings,
        "",
    );
    let spy = Spy::new();
    let made = spy.run(
        &run,
        &tree,
        &mats(cues.clone(), &no_wav, &seconds_2_5),
        None,
    );
    assert!(made.ok, "{made:?}");
    let mux = spy.last_with("loudnorm");
    let sheet = tree.clips_dir().join("final.de.srt");
    assert!(
        mux.windows(2)
            .any(|w| w[0] == "-i" && w[1] == sheet.display().to_string()),
        "the German track is read from the scratch folder: {mux:?}"
    );
    assert!(
        spy.mux_missing.borrow().is_empty(),
        "every file the mux opens is there when it runs: {:?}",
        spy.mux_missing.borrow()
    );
    assert!(
        mux.windows(2)
            .any(|w| w == ["-metadata:s:s:1", "language=deu"]),
        "and tagged as German: {mux:?}"
    );
    assert!(
        mux.windows(2)
            .any(|w| w == ["-metadata:s:s:0", "language=eng"]),
        "the original track is tagged with the session's own language: {mux:?}"
    );
}

#[test]
fn f5_2_s9_sidecars_exist_per_language_and_each_is_logged() {
    let settings = Produce {
        translate: vec!["German".to_string()],
        ..Default::default()
    };
    let cues = common::produce_cues_for_test(vec!["German".to_string()]);
    let (tree, run) = run_over(
        "s9",
        vec![common::seg(0.0, 10.0)],
        vec![entry(0.0, 8.0, 0.0, "words for the sheet")],
        settings,
        "",
    );
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(cues.clone(), &no_wav, &seconds_2_5),
        None,
    );
    assert!(
        tree.final_srt(None).exists(),
        "the session's own .srt beside the video"
    );
    assert!(tree.final_vtt(None).exists(), "…and its .vtt");
    assert!(
        tree.final_srt(Some("de")).exists(),
        "the ticked language's .srt"
    );
    assert!(tree.final_vtt(Some("de")).exists(), "…and its .vtt");
    let logs = spy.logs_vec();
    let lines: Vec<&String> = logs
        .iter()
        .filter(|l| l.starts_with(">>> subtitles:") && l.contains(".vtt"))
        .collect();
    assert_eq!(lines.len(), 2, "one line per language: {lines:?}");
}

#[test]
fn f5_2_s10_a_stop_at_any_checkpoint_ends_the_run_without_the_stamp() {
    let (tree, run) = run_over(
        "s10",
        vec![common::seg(0.0, 10.0), common::seg(10.0, 20.0)],
        vec![],
        Default::default(),
        "",
    );
    let stamp = tree.final_stamp();
    // A stop between the two clips: one encoded, the other never started.
    let between = Spy::new();
    let made = between.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        Some(2),
    );
    assert!(made.stopped);
    assert_eq!(between.count_step("clip"), 1, "{:?}", between.steps());
    assert!(!stamp.exists());

    // One checkpoint per clip, then the one before the join.
    let spy = Spy::new();
    let made = spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        Some(3),
    );
    assert!(made.stopped, "the report says stopped");
    assert!(!made.ok, "and not ok");
    assert_eq!(
        spy.count_step("clip"),
        2,
        "the encodes had already run: {:?}",
        spy.steps()
    );
    assert_eq!(spy.count_step(render::JOINING), 0, "the join never started");
    assert!(!stamp.exists(), "a stopped run writes no stamp");

    // Stopped one checkpoint later: the join ran, the mux did not, still no stamp.
    let spy2 = Spy::new();
    let made2 = spy2.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        Some(4),
    );
    assert!(made2.stopped, "stopped again, later in the run");
    assert_eq!(
        spy2.count_step(render::JOINING),
        1,
        "two encodes plus the join"
    );
    assert_eq!(spy2.count_step("muxing"), 0, "no mux: {:?}", spy2.steps());
    assert!(
        !stamp.exists(),
        "still no stamp: what stands there was never finished"
    );
}

#[test]
fn f5_2_a_clean_run_reports_its_file_seconds_and_size() {
    let (tree, run) = run_over(
        "clean",
        vec![common::seg(0.0, 10.0), common::seg(10.0, 20.0)],
        vec![],
        Default::default(),
        "",
    );
    let spy = Spy::new();
    let made = spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        None,
    );
    assert!(made.ok, "a run whose mux finished is ok: {:?}", made);
    assert!(!made.stopped);
    assert!(
        made.seconds > 0.0,
        "the run reports how long it took: {}",
        made.seconds
    );
    assert_ne!(
        made.size, "0 B",
        "and what the produced file weighs: {}",
        made.size
    );
    assert!(
        tree.final_video("mp4").exists(),
        "produce/final.mp4 is there"
    );
    assert!(
        tree.final_stamp().exists(),
        "and the stamp was written by the run that made it"
    );
    // The same numbers feed the run's closing line and the bar's progress text.
    let ending = flow::ending_for(
        "produce/final.mp4",
        &flow::Halves {
            words_ok: true,
            words_reason: None,
            render_ok: made.ok,
            tag_ok: made.tag_ok,
            stopped: made.stopped,
            seconds: made.seconds,
            size: made.size.clone(),
        },
    );
    assert_eq!(ending.status, render::STAGE_DONE);
    assert_eq!(
        ending.progress,
        flow::progress_text("produce/final.mp4", made.seconds, &made.size)
    );
}

/// A Run over these narration lines, built through `snapshot` like the page builds it.
fn run_with_lines(tag: &str, lines: Vec<Entry>) -> (Tree, flow::Run) {
    let (_root, tree) = common::tree_in(tag);
    let run = crate::common::produce_run(
        Some(cut_of(vec![common::seg(0.0, 10.0)])),
        &tree,
        lines,
        Produce::default(),
        &project(),
        Some(Publish::default()),
        String::new(),
    );
    (tree, run)
}

/// No narration switch (§07 §1): worded lines are spoken, wordless ones not, both via `narration::lines_to_speak`.
#[test]
fn f5_2_s2_the_render_speaks_the_lines_that_exist() {
    let (tree, run) = run_with_lines(
        "f51-silent",
        vec![entry(0.0, 4.0, 0.0, "  "), entry(5.0, 9.0, 0.0, "")],
    );
    let plan = exec::speech_plan(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        true,
    );
    assert!(
        plan.is_empty(),
        "a narration with no words renders without a voice: {plan:?}"
    );

    let (tree, run) = run_with_lines(
        "f51-worded",
        vec![
            entry(0.0, 4.0, 0.0, "first line"),
            entry(5.0, 9.0, 0.0, "second line"),
        ],
    );
    let plan = exec::speech_plan(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        true,
    );
    let asked: Vec<&str> = plan.iter().map(|to| to.text.as_str()).collect();
    assert_eq!(
        asked,
        vec!["first line", "second line"],
        "the lines that exist are spoken, with no switch to hold them back"
    );
}

/// A row of spaces is a deliberate silence (§F4.7's 🗑 leaves one): only the worded rows owe takes, in order.
#[test]
fn f5_2_s2_a_blank_line_is_never_spoken() {
    std::fs::write(&*SYNTHESIZED, b"a take from an earlier run").unwrap();
    let (tree, run) = run_with_lines(
        "f48-blank",
        vec![
            entry(0.0, 3.0, 0.0, "worded before"),
            entry(4.0, 5.0, 0.0, "   "),
            entry(6.0, 9.0, 0.0, "worded after"),
        ],
    );
    let plan = exec::speech_plan(
        &run,
        &tree,
        &mats(exec::Cues::default(), &has_one_wav, &seconds_2_5),
        true,
    );
    let asked: Vec<&str> = plan.iter().map(|to| to.text.as_str()).collect();
    assert_eq!(
        asked,
        vec!["worded before", "worded after"],
        "the silent middle row is dropped by the seam; the survivors are the worded ones, in order"
    );
}

/// §S5's picture input: each clip opens the recording holding its session second, resolved against the project,
/// and seeks inside that file; the audio chain uses `aformat` (`format` is the video filter).
#[test]
fn f5_2_s5_a_footage_clip_is_cut_from_its_own_recording() {
    let (_root, tree) = common::tree_in("s5-own-recording");
    let first = "2026-10-25 10-00-00";
    let second = "2026-10-25 10-10-00";
    let project = naivepost::project::Project {
        sources: [first, second]
            .iter()
            .map(|name| Source {
                path: format!("project:sources/{name}.mkv"),
                footage: true,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    // The second clip runs 5 s past its recording's end, so §6's line about it has to name that recording.
    let mut cut = cut_of(vec![common::seg(10.0, 20.0), common::seg(630.0, 705.0)]);
    cut.shift.insert(second.to_string(), 1.5);
    let recordings = vec![
        naivepost::timeline::Recording {
            base: first.into(),
            start: 0.0,
            end: 100.0,
        },
        naivepost::timeline::Recording {
            base: second.into(),
            start: 600.0,
            end: 700.0,
        },
    ];
    let snap = naivepost::ui::produce_snapshot::gather(
        &tree,
        &cut,
        &project,
        &recordings,
        Default::default(),
    );
    let run = crate::common::produce_run(
        Some(cut),
        &tree,
        vec![],
        Default::default(),
        &project,
        None,
        String::new(),
    );
    let seen: std::sync::Arc<std::sync::Mutex<Vec<exec::Command>>> = Default::default();
    let held = seen.clone();
    naivepost::produce_translate::set_spawn_for_test(std::sync::Arc::new(
        move |command: &exec::Command| {
            held.lock().unwrap().push(command.clone());
            // The output is the file after `-o` (join, mux) or the last argument (an encode).
            let out = command
                .argv
                .iter()
                .position(|arg| arg == "-o")
                .and_then(|at| command.argv.get(at + 1))
                .or(command.argv.last());
            if let Some(out) = out {
                let path = Path::new(out);
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(path, b"a rendered file of some length");
            }
            Ok(())
        },
    ));
    naivepost::ui::window::clear_logs_for_test();
    let made = naivepost::ui::produce_snapshot::render_half(&run, &snap);
    let logs = naivepost::ui::window_logs();
    assert!(
        logs.contains(&naivepost::produce_details::sound_past_end_log(
            2,
            &format!("{second}.mkv"),
            70.0
        )),
        "the clip that runs off its recording is named with THAT recording: {logs:?}"
    );
    assert!(
        !logs
            .iter()
            .any(|l| l.starts_with("clip 1 ") && l.contains("past the end")),
        "and the clip its tape covers is not said to be shortened: {logs:?}"
    );
    let commands = seen.lock().unwrap().clone();
    assert!(made.ok, "the press came back clean: {made:?}");
    let encodes: Vec<&exec::Command> = commands.iter().filter(|c| c.step == "clip").collect();
    assert_eq!(
        encodes.len(),
        2,
        "two kept segments, two encodes: {commands:?}"
    );
    let opened = |command: &exec::Command| -> (String, f64) {
        let argv = &command.argv;
        let input = argv.iter().position(|a| a == "-i").expect("an input");
        let seek = argv
            .iter()
            .position(|a| a == "-ss")
            .filter(|at| *at < input)
            .map_or(0.0, |at| argv[at + 1].parse().expect("a seek in seconds"));
        (argv[input + 1].clone(), seek)
    };
    let file_of = |name: &str| {
        tree.dir()
            .join(format!("sources/{name}.mkv"))
            .to_string_lossy()
            .to_string()
    };
    assert_eq!(
        opened(encodes[0]),
        (file_of(first), 10.0),
        "the first clip is cut from the first recording at its own second"
    );
    assert_eq!(
        opened(encodes[1]),
        (file_of(second), 31.5),
        "the second clip is cut from the SECOND recording, 30 s past its start plus its 1.5 s slide"
    );
    for command in &commands {
        assert_eq!(
            command.argv.iter().filter(|a| *a == "ffmpeg").count(),
            1,
            "the program name is the first argument and only there: {:?}",
            command.argv
        );
        assert!(
            command.log.ends_with(&command.argv.join(" ")),
            "and the logged line is the argv as run: {}",
            command.log
        );
        assert_eq!(
            command.argv.get(1).map(String::as_str),
            Some("-y"),
            "every step overwrites what an earlier run wrote rather than asking: {:?}",
            command.argv
        );
    }
    for command in &encodes {
        let graph = command.argv.join(" ");
        assert!(
            graph.contains("aformat=sample_fmts=fltp:sample_rates=48000")
                && !graph.contains(";format=sample_fmts")
                && !graph.contains(",format=sample_fmts"),
            "the audio chain ends in the AUDIO format filter: {graph}"
        );
        assert!(
            !graph.contains("amix"),
            "with no lane and no line there is nothing to mix, so no mix: {graph}"
        );
    }
}

/// Two cameras film the same hour (05 F2.10): each clip's encode opens the camera its scene is shown from (`Seg::cam`).
#[test]
fn f5_2_s5_each_scene_is_cut_from_its_own_camera() {
    let (_root, tree) = common::tree_in("s5-own-camera");
    let (host, guest) = ("cam2", "cam1.deblurred");
    let project = naivepost::project::Project {
        sources: [host, guest]
            .iter()
            .map(|name| Source {
                path: format!("project:sources/{name}.mkv"),
                footage: true,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let shown_from = |s: f64, e: f64, cam: i32| Seg {
        cam,
        ..common::seg(s, e)
    };
    let mut cut = cut_of(vec![
        shown_from(10.0, 20.0, 1),
        shown_from(20.0, 30.0, 0),
        shown_from(30.0, 40.0, 1),
    ]);
    cut.rows.insert(guest.to_string(), 0);
    cut.rows.insert(host.to_string(), 1);
    let recordings: Vec<naivepost::timeline::Recording> = [host, guest]
        .iter()
        .map(|name| naivepost::timeline::Recording {
            base: name.to_string(),
            start: 0.0,
            end: 100.0,
        })
        .collect();
    let snap = naivepost::ui::produce_snapshot::gather(
        &tree,
        &cut,
        &project,
        &recordings,
        Default::default(),
    );
    let run = crate::common::produce_run(
        Some(cut),
        &tree,
        vec![],
        Default::default(),
        &project,
        None,
        String::new(),
    );
    let seen: std::sync::Arc<std::sync::Mutex<Vec<exec::Command>>> = Default::default();
    let held = seen.clone();
    naivepost::produce_translate::set_spawn_for_test(std::sync::Arc::new(
        move |command: &exec::Command| {
            held.lock().unwrap().push(command.clone());
            let out = command
                .argv
                .iter()
                .position(|arg| arg == "-o")
                .and_then(|at| command.argv.get(at + 1))
                .or(command.argv.last());
            if let Some(out) = out {
                let path = Path::new(out);
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(path, b"a rendered file of some length");
            }
            Ok(())
        },
    ));
    let made = naivepost::ui::produce_snapshot::render_half(&run, &snap);
    assert!(made.ok, "the press came back clean: {made:?}");
    let commands = seen.lock().unwrap().clone();
    let opened: Vec<String> = commands
        .iter()
        .filter(|c| c.step == "clip")
        .map(|command| {
            let input = command
                .argv
                .iter()
                .position(|a| a == "-i")
                .expect("an input");
            command.argv[input + 1].clone()
        })
        .collect();
    let file_of = |name: &str| {
        tree.dir()
            .join(format!("sources/{name}.mkv"))
            .to_string_lossy()
            .to_string()
    };
    assert_eq!(
        opened,
        vec![file_of(host), file_of(guest), file_of(host)],
        "each scene is cut from the camera it is shown from, not from the first camera listed"
    );
}

/// F5.2 S6: a ⏹ that ends the encoder at any tool step is a stop; an encoder dying with no ⏹ is still the failure.
#[test]
fn f5_2_s6_a_stop_that_ends_the_encoder_is_a_stop() {
    for (tag, dies_at) in [("stop-encode", 0usize), ("stop-join", 2), ("stop-mux", 3)] {
        for pressed in [true, false] {
            let (tree, run) = run_over(
                tag,
                vec![common::seg(0.0, 10.0), common::seg(10.0, 20.0)],
                vec![],
                Default::default(),
                "",
            );
            let stopped = Rc::new(std::cell::Cell::new(false));
            let spawned = Rc::new(std::cell::Cell::new(0usize));
            let (stop_asked, stop_set) = (stopped.clone(), stopped.clone());
            let made = exec::run_render(
                &run,
                &tree,
                &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
                |_line| {},
                |_line| Ok(()),
                move |_at, _which| !stop_asked.get(),
                move |command: &exec::Command| {
                    let n = spawned.get();
                    spawned.set(n + 1);
                    if n == dies_at {
                        // ⏹ ends the child; with no ⏹ it died on its own.
                        stop_set.set(pressed);
                        return Err("ffmpeg exited with signal 9".to_string());
                    }
                    if let Some(out) = command.argv.last() {
                        let path = Path::new(out);
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let _ = std::fs::write(path, b"a rendered file");
                    }
                    Ok(())
                },
            );
            let ending = flow::finish(&flow::Halves {
                words_ok: true,
                words_reason: None,
                render_ok: made.ok,
                tag_ok: made.tag_ok,
                stopped: made.stopped,
                seconds: made.seconds,
                size: made.size.clone(),
            });
            if pressed {
                assert!(made.stopped, "{tag}: a ⏹ is a stop");
                assert_eq!(ending.status, render::stopped_log(), "{tag}");
            } else {
                assert!(!made.stopped && !made.ok, "{tag}: no ⏹ is a failure");
                assert_eq!(ending.status, render::failure_log(), "{tag}");
            }
        }
    }
}

/// F5.2 S4: a full render takes out sidecars of languages no longer ticked; the session's own sheet stays.
#[test]
fn f5_2_s4_a_full_render_takes_out_unticked_languages() {
    let (tree, run) = run_over(
        "s4-unticked",
        vec![common::seg(0.0, 10.0)],
        vec![],
        Default::default(),
        "",
    );
    let video = tree.final_video("mp4");
    let dir = video.parent().expect("the produce folder").to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["final.fr.srt", "final.fr.vtt", "final.other.srt"] {
        std::fs::write(dir.join(name), b"1\n00:00:00,000 --> 00:00:01,000\nhi\n").unwrap();
    }
    let spy = Spy::new();
    spy.run(
        &run,
        &tree,
        &mats(exec::Cues::default(), &no_wav, &seconds_2_5),
        None,
    );
    assert!(
        !dir.join("final.fr.srt").exists(),
        "French is not ticked: its sheet goes"
    );
    assert!(!dir.join("final.fr.vtt").exists(), "and its web copy");
    assert!(
        dir.join("final.other.srt").exists(),
        "a sheet no known language names stays"
    );
}
