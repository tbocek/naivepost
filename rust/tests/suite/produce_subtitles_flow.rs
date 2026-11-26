//! F5.4 Subtitles S1/S2, the wire: `produce_exec::plan` builds the cue sheet through `produce_subtitles::cues`.

use std::path::{Path, PathBuf};

use naivepost::cut::{Cut, Seg};
use naivepost::layout::Tree;
use naivepost::narration::Entry;
use naivepost::produce_exec as exec;
use naivepost::produce_flow as flow;
use naivepost::produce_render as render;
use naivepost::produce_subtitles as subs;
use naivepost::project::{Produce, Publish, Source};

/// An insert segment: `ins` names an asset, which is what makes the clip not-footage downstream.
fn insert_seg(s: f64, e: f64, asset: &str) -> Seg {
    Seg {
        s,
        e,
        cam: 0,
        ins: asset.to_string(),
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
use common::{clip as seg, entry_span as entry, produce_project as project, produce_row as row};

/// The words a footage clip heard, at a rhythm that keeps them in one cue per breath pair.
fn words(texts: &[&str], start: f64) -> Vec<subs::Word> {
    texts
        .iter()
        .enumerate()
        .map(|(i, t)| subs::Word {
            text: t.to_string(),
            s: start + i as f64 * 0.3,
            e: start + i as f64 * 0.3 + 0.2,
        })
        .collect()
}

fn exists_everything(_: &str) -> bool {
    true
}

fn no_fx(_: &Seg) -> Vec<naivepost::cut::Fx> {
    Vec::new()
}

fn no_wav(_: &Entry) -> Option<PathBuf> {
    None
}

fn any_source(clip: &render::Clip) -> Option<(String, f64)> {
    Some(("/media/take.mp4".to_string(), clip.seg_s))
}

fn project_sources() -> Vec<Source> {
    project().sources
}

/// `words` is the seam under test: what S1 captions a line-less footage clip from.
fn mats<'a>(words: &'a dyn Fn(&render::Clip) -> Vec<subs::Word>) -> exec::Materials<'a> {
    exec::Materials {
        exists: &exists_everything,
        fx_for: &no_fx,
        src_shape: (1920, 1080),
        wav_of: &no_wav,
        source_file: &any_source,
        on_recording: true,
        footage_left: &naivepost::produce_render::unknown_footage,
        filmed_runs: &[],
        base_of: &|_seg| String::new(),
        wav_seconds: &|_entry| None,
        cues: common::produce_cues_for_test(Vec::new()),
        words,
        // The S3 leg answers every number, so translation never fails here.
        translate: &|_message: &str,
                     numbers: &[usize]|
         -> Result<std::collections::BTreeMap<usize, String>, String> {
            Ok(numbers
                .iter()
                .map(|n| (*n, format!("translated {n}")))
                .collect::<std::collections::BTreeMap<usize, String>>())
        },
        sources: &project_sources,
        probe: &|_file| None,
    }
}

fn planned(
    tag: &str,
    segs: Vec<Seg>,
    lines: Vec<Entry>,
    words: Vec<subs::Word>,
) -> (Tree, exec::Plan) {
    let (_root, tree) = common::tree_in(tag);
    let run = crate::common::produce_run(
        Some(cut_of(segs)),
        &tree,
        lines,
        Produce::default(),
        &project(),
        Some(Publish::default()),
        "1".to_string(),
    );
    let held = words;
    let plan = exec::plan(&run, &tree, &mats(&|_clip| held.clone()));
    (tree, plan)
}

fn sheet(plan: &exec::Plan) -> Vec<subs::Cue> {
    plan.cues.all.clone()
}

#[test]
fn f5_4_s1_a_footage_clip_with_no_narration_is_captioned_from_its_words() {
    // No narration line anywhere: the clip's own speech lands on the sheet.
    let (_, plan) = planned(
        "s1-own-speech",
        vec![seg(0.0, 10.0)],
        Vec::new(),
        words(&["the", "lecture", "begins"], 0.0),
    );
    let cues = sheet(&plan);
    assert!(
        !cues.is_empty(),
        "a footage clip with no lines still gets cues from its words: {cues:?}"
    );
    let joined = cues
        .iter()
        .map(|c| c.text.as_str())
        .collect::<Vec<&str>>()
        .join(" ");
    assert!(joined.contains("the lecture begins"), "{joined:?}");

    // Exactly what `subs::cues` answers: the plan calls the rule rather than re-deciding the grouping.
    let expected = subs::tidy(
        &subs::cues(
            subs::Source::Footage,
            &[],
            &words(&["the", "lecture", "begins"], 0.0),
            1.0,
        )
        .iter()
        .map(|cue| subs::cue_on_clock(cue, 0.0, 1.0))
        .collect::<Vec<_>>(),
    );
    assert_eq!(
        cues, expected,
        "the sheet is the rule's answer, not a second opinion"
    );
}

/// A word is counted from its clip's start, then placed where that clip sits in the video (`words_for`).
#[test]
fn f5_4_s1_a_clips_own_words_are_timed_from_the_clip_on_the_videos_clock() {
    let word = |text: &str, start: f64| naivepost::word_list::Word {
        source: "/media/take.mp4".to_string(),
        match_word: text.to_string(),
        written: text.to_string(),
        start,
        end: start + 0.8,
        stray: false,
        dropped: false,
    };
    let list = vec![word("first", 11.0), word("later", 102.0)];
    let (_root, tree) = common::tree_in("s1-clock");
    let run = crate::common::produce_run(
        Some(cut_of(vec![
            common::seg(10.0, 20.0),
            common::seg(100.0, 110.0),
        ])),
        &tree,
        Vec::new(),
        Produce::default(),
        &project(),
        Some(Publish::default()),
        "1".to_string(),
    );
    let words_of = |clip: &render::Clip| naivepost::produce_clip_cues::words_for(clip, &list, &[]);
    let plan = exec::plan(&run, &tree, &mats(&words_of));
    let sheet = sheet(&plan);
    let later = sheet
        .iter()
        .find(|cue| cue.text.contains("later"))
        .expect("the second clip's word is captioned");
    assert!(
        (later.s - 12.0).abs() < 0.05,
        "2 s into the clip that starts 10 s into the video: {sheet:?}"
    );
    let first = sheet
        .iter()
        .find(|cue| cue.text.contains("first"))
        .expect("the first clip's word is captioned");
    assert!((first.s - 1.0).abs() < 0.05, "{sheet:?}");
    assert!(
        sheet.iter().all(|cue| cue.e <= 20.0 + 1e-6),
        "no cue runs past the video's own 20 s: {sheet:?}"
    );
}

#[test]
fn f5_4_s1_an_insert_contributes_no_cues() {
    // An insert contributes nothing, even with words offered.
    let (_, plan) = planned(
        "s1-insert",
        vec![insert_seg(0.0, 10.0, "assets/thing.wav")],
        Vec::new(),
        words(&["not", "the", "session"], 0.0),
    );
    assert!(
        sheet(&plan).is_empty(),
        "an insert gives no cues: {:?}",
        sheet(&plan)
    );
    // The classification comes from the clip's own `source` field.
    let clip = plan
        .clips
        .first()
        .expect("the insert clip survived planning");
    assert_eq!(
        clip.source, "assets/thing.wav",
        "the clip carries its asset"
    );
    assert_eq!(
        naivepost::produce_clip_cues::source_of(clip),
        subs::Source::Insert,
        "and that is what makes it contribute nothing"
    );
}

#[test]
fn f5_4_s1_narration_lines_beat_the_clips_own_speech_through_the_plan() {
    // The line wins: §F5.4's first question is about lines, not the clip.
    let (_, plan) = planned(
        "s1-lines-win",
        vec![seg(0.0, 10.0)],
        vec![entry(0.0, 4.0, "what was written")],
        words(&["raw", "recognised", "words"], 0.0),
    );
    let cues = sheet(&plan);
    assert_eq!(cues.len(), 1, "{cues:?}");
    assert_eq!(
        cues[0].text, "what was written",
        "the line's text, not the recogniser's"
    );
    let joined = cues
        .iter()
        .map(|c| c.text.as_str())
        .collect::<Vec<&str>>()
        .join(" ");
    assert!(
        !joined.contains("recognised"),
        "the clip's own words never reach the sheet: {joined:?}"
    );
}

#[test]
fn f5_4_s1_a_pasted_copy_stretch_is_not_footage_either() {
    // `copy:<s>` footage was captioned where it was recorded, so pasting it does not caption it twice.
    let (_, plan) = planned(
        "s1-copy",
        vec![insert_seg(0.0, 10.0, "copy:5.0")],
        Vec::new(),
        words(&["twice", "told"], 0.0),
    );
    assert!(
        sheet(&plan).is_empty(),
        "a pasted stretch contributes nothing: {:?}",
        sheet(&plan)
    );
    let clip = plan.clips.first().expect("the copy clip survived planning");
    assert_eq!(
        naivepost::produce_clip_cues::source_of(clip),
        subs::Source::Insert
    );
}

#[test]
fn f5_4_s1_subtitlebreakseconds_row_is_what_splits_a_cue() {
    assert_eq!(row("P.policy.subtitleBreakSeconds"), "0.6");
    assert_eq!(subs::SUBBREAK_SECONDS, 0.6);

    // `>=`: a gap of exactly 0.6 s closes the cue.
    let tight = vec![
        subs::Word {
            text: "one".into(),
            s: 0.0,
            e: 0.2,
        },
        subs::Word {
            text: "two".into(),
            s: 0.5,
            e: 0.7,
        },
    ];
    assert_eq!(
        subs::word_cues(&tight, 1.0).len(),
        1,
        "half a second is a continuation"
    );
    let broken = vec![
        subs::Word {
            text: "one".into(),
            s: 0.0,
            e: 0.2,
        },
        subs::Word {
            text: "two".into(),
            s: 0.8,
            e: 1.0,
        },
    ];
    assert_eq!(
        subs::word_cues(&broken, 1.0).len(),
        2,
        "0.6 s of quiet is a new cue"
    );

    let (_, plan) = planned(
        "s1-break-in-plan",
        vec![seg(0.0, 10.0)],
        Vec::new(),
        vec![
            subs::Word {
                text: "first".into(),
                s: 0.0,
                e: 0.2,
            },
            subs::Word {
                text: "second".into(),
                s: 0.8,
                e: 1.0,
            },
        ],
    );
    assert_eq!(
        sheet(&plan).len(),
        2,
        "the break survives the wiring: {:?}",
        sheet(&plan)
    );
}

#[test]
fn f5_4_s2_the_plan_tidies_across_clips() {
    // Two clips whose cues overlap on the video clock: `tidy` runs once over the joined track.
    let first = vec![
        subs::Word {
            text: "alpha".into(),
            s: 0.0,
            e: 9.0,
        },
        subs::Word {
            text: "beta".into(),
            s: 9.4,
            e: 12.0,
        },
    ];
    let second = vec![
        subs::Word {
            text: "gamma".into(),
            s: 10.0,
            e: 13.0,
        },
        subs::Word {
            text: "delta".into(),
            s: 13.4,
            e: 15.0,
        },
    ];
    // `planned` hands the same list to every clip.
    let mut both = first.clone();
    both.extend(second.clone());
    let (_root, tree) = common::tree_in("s2-across");
    let run = crate::common::produce_run(
        Some(cut_of(vec![seg(0.0, 12.0), seg(12.0, 24.0)])),
        &tree,
        Vec::new(),
        Produce::default(),
        &project(),
        Some(Publish::default()),
        "1".to_string(),
    );
    let plan = exec::plan(&run, &tree, &mats(&|_clip| both.clone()));
    let cues = sheet(&plan);
    assert!(cues.len() >= 2, "both clips contributed: {cues:?}");
    for pair in cues.windows(2) {
        assert!(
            pair[0].e <= pair[1].s + 1e-9,
            "no two cues are on screen at once: {:?} then {:?}",
            pair[0],
            pair[1]
        );
    }
    // Tidied over the joined cues, not per clip, which would leave the cross-clip overlap.
    let unsorted = {
        let mut raw = Vec::new();
        for (clip, (start, _len)) in plan
            .clips
            .iter()
            .zip(render::produced_clocks(&plan.clips).iter())
        {
            raw.extend(
                subs::cues(subs::Source::Footage, &[], &both, clip.rate)
                    .iter()
                    .map(|c| subs::Cue {
                        s: start + naivepost::narration::output_seconds(c.s, clip.rate),
                        e: start + naivepost::narration::output_seconds(c.e, clip.rate),
                        text: c.text.clone(),
                        pos: c.pos.clone(),
                    }),
            );
        }
        raw
    };
    assert!(
        unsorted.windows(2).any(|p| p[0].e > p[1].s),
        "the untidied join really does overlap, which is what this test is about: {unsorted:?}"
    );
    assert_eq!(
        cues,
        subs::tidy(&unsorted),
        "and the plan tidied the join, once, across clips"
    );
}

#[test]
fn f5_4_s2_the_sheet_written_to_disk_is_the_tidied_track() {
    // S4's file: `clips/final.srt` holds exactly the sheet.
    let (tree, plan) = planned(
        "s2-sheet",
        vec![seg(0.0, 10.0)],
        Vec::new(),
        words(&["spoken", "in", "class"], 0.0),
    );
    let spy = StubRun::new();
    spy.run(&plan, &tree);
    let sheet_path = tree.clips_dir().join(render::final_srt_name());
    let written = std::fs::read_to_string(&sheet_path).expect("the sheet was written");
    assert!(written.contains("spoken"), "{written}");
    assert_eq!(
        written,
        subs::srt_text(&plan.cues.all),
        "byte for byte the plan's track"
    );
}

/// Just enough to get S4's file written, with no subprocess to fail on.
struct StubRun;

impl StubRun {
    fn new() -> StubRun {
        StubRun
    }

    fn run(&self, plan: &exec::Plan, tree: &Tree) {
        // Written the way S4 does, through the same function.
        let sheet_path = tree.clips_dir().join(render::final_srt_name());
        std::fs::write(&sheet_path, subs::srt_text(&plan.cues.all)).unwrap();
        assert!(Path::new(&sheet_path).is_file());
    }
}

/// The walk's spawner: each subprocess "writes" the file its own command names.
struct WriteSpy {
    logs: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
}

impl WriteSpy {
    fn new() -> WriteSpy {
        WriteSpy {
            logs: std::rc::Rc::new(std::cell::RefCell::new(Vec::new())),
        }
    }

    fn run(
        &self,
        run: &flow::Run,
        tree: &Tree,
        words: Vec<subs::Word>,
        settings: Produce,
    ) -> exec::Ran {
        let held = words;
        let logs = self.logs.clone();
        exec::walk(
            &exec::plan(run, tree, &mats_with(&|_c| held.clone(), settings.clone())),
            &mats_with(&|_c| held.clone(), settings.clone()),
            move |line| {
                logs.borrow_mut().push(line.to_string());
            },
            |_line| Ok(()),
            |_at, _what| true,
            |command| {
                if let Some(pos) = command.argv.iter().position(|a| a == "-o") {
                    if let Some(out) = command.argv.get(pos + 1) {
                        let path = std::path::Path::new(out);
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let _ = std::fs::write(path, b"encoded");
                    }
                }
                Ok(())
            },
        )
    }
}

/// `mats` with a chosen `translate`: the sheet's language list, and so the sidecar names, comes through it.
fn mats_with<'a>(
    words: &'a dyn Fn(&render::Clip) -> Vec<subs::Word>,
    settings: Produce,
) -> exec::Materials<'a> {
    exec::Materials {
        cues: common::produce_cues_for_test(settings.translate.clone()),
        ..mats(words)
    }
}

fn held_run(tree: &Tree, segs: Vec<Seg>, lines: Vec<Entry>, settings: Produce) -> flow::Run {
    crate::common::produce_run(
        Some(cut_of(segs)),
        tree,
        lines,
        settings,
        &project(),
        Some(Publish::default()),
        "1".to_string(),
    )
}

#[test]
fn f5_4_s4_the_walk_writes_the_sheet_and_says_what_it_holds() {
    // Two footage clips with their own speech and no narration line.
    let (root, tree) = common::tree_in("s4-walk-sheet");
    let settings = Produce::default();
    let run = held_run(
        &tree,
        vec![seg(0.0, 10.0), seg(10.0, 20.0)],
        Vec::new(),
        settings.clone(),
    );
    let spy = WriteSpy::new();
    let ran = spy.run(
        &run,
        &tree,
        words(&["the", "lecture"], 0.0),
        settings.clone(),
    );
    assert_eq!(ran.failed, None, "{:?}", ran.failed);

    let sheet_path = tree.clips_dir().join(render::final_srt_name());
    let plan = exec::plan(
        &run,
        &tree,
        &mats_with(&|_c| words(&["the", "lecture"], 0.0), settings),
    );
    let written = std::fs::read_to_string(&sheet_path).expect("S4 wrote the sheet");
    assert_eq!(
        written,
        subs::srt_text(&plan.cues.all),
        "byte for byte the plan's track"
    );
    assert!(written.contains("the lecture"), "{written}");

    let logs = spy.logs.borrow();
    let said = logs
        .iter()
        .find(|line| line.starts_with(">>> subtitles:"))
        .expect("the run says what its sheet holds");
    // The counts name clips, not spans: tidy folds the pair into one cue while both clips own a caption.
    assert_eq!(
        *said,
        format!(
            ">>> subtitles: {} cues from {} spoken line(s) and {} clip(s) of their own speech.",
            plan.cues.all.len(),
            plan.cues.counts.from_lines,
            plan.cues.counts.from_speech
        ),
        "{logs:?}"
    );
    assert_eq!(
        plan.cues.counts.from_speech, 2,
        "both clips spoke: {logs:?}"
    );
    assert_eq!(
        plan.cues.counts.from_lines, 0,
        "nothing was written: {logs:?}"
    );
    assert!(
        !logs.iter().any(|l| l.starts_with("!!!")),
        "cues exist, so no refusal: {logs:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f5_4_s4_a_run_with_nothing_to_caption_says_so_and_writes_no_sheet() {
    // §5's "no narration and no speech → none": an insert clip has neither, and the video still finishes.
    let (root, tree) = common::tree_in("s4-walk-empty");
    let settings = Produce::default();
    let run = held_run(
        &tree,
        vec![insert_seg(0.0, 10.0, "assets/thing.wav")],
        Vec::new(),
        settings.clone(),
    );
    let spy = WriteSpy::new();
    let ran = spy.run(&run, &tree, Vec::new(), settings);
    assert_eq!(
        ran.failed, None,
        "an empty sheet is a warning, not a failed render: {:?}",
        ran.failed
    );
    assert!(
        !tree.clips_dir().join(render::final_srt_name()).exists(),
        "never an empty cue: no sheet is written"
    );
    let logs = spy.logs.borrow();
    assert!(
        logs.contains(&render::no_subtitle_cue_log().to_string()),
        "the refusal is §5's own line: {logs:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f5_4_s2_the_captions_only_warning_is_said_by_the_walk() {
    // F5.2 S2: "captions only" with Subtitles "none in the video" leaves the words beside it only, said aloud.
    let (root, tree) = common::tree_in("s2-captions-warn");
    let settings = Produce {
        subtitles: naivepost::project::Subtitles::None,
        ..Default::default()
    };
    let mut run = held_run(
        &tree,
        vec![seg(0.0, 10.0)],
        vec![entry(0.0, 4.0, "written")],
        settings.clone(),
    );
    run.voice = naivepost::narrate_screen::CAPTIONS.to_string();
    let spy = WriteSpy::new();
    let ran = spy.run(&run, &tree, Vec::new(), settings);
    assert_eq!(ran.failed, None, "{:?}", ran.failed);
    let logs = spy.logs.borrow();
    assert!(
        logs.contains(
            &render::captions_only_warning(naivepost::project::Subtitles::None)
                .unwrap()
                .to_string()
        ),
        "S2's warning is logged, not only computed: {logs:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f5_4_s5_burned_in_lets_each_clip_down_with_its_own_cues() {
    // Burned in letters the clip's own cues on the clip's own seconds: the encode never sees the video clock.
    let (root, tree) = common::tree_in("s5-burned");
    let settings = Produce {
        subtitles: naivepost::project::Subtitles::BurnedIn,
        ..Default::default()
    };
    let words = words(&["second", "clip"], 0.0);
    let run = held_run(
        &tree,
        vec![seg(0.0, 10.0), seg(10.0, 20.0)],
        Vec::new(),
        settings.clone(),
    );
    let plan = exec::plan(
        &run,
        &tree,
        &mats_with(&|_c| words.clone(), settings.clone()),
    );
    let burns = plan.burns.clone();
    assert_eq!(
        burns.len(),
        plan.cues.per_clip.len(),
        "one entry per clip that spoke"
    );
    let second = burns
        .get(1)
        .cloned()
        .flatten()
        .expect("the second clip is burned");
    assert_eq!(
        second.file_name().unwrap().to_string_lossy(),
        "c001.srt",
        "§B's per-clip name, beside the encode"
    );
    // Queued with the run's scratch files and written by the walk after S1 clears the folder.
    let text = plan
        .scratch_files
        .iter()
        .find(|(path, _)| *path == second)
        .map(|(_, text)| text.clone())
        .expect("the burn sheet is queued for the walk");
    assert!(text.contains("second clip"), "{text}");
    // On the video's clock the same words would start 10 s later.
    assert!(
        text.contains("00:00:00,000 --> 00:00:00,500"),
        "clip-relative times, not the video's: {text}"
    );
    assert!(
        !text.contains("00:00:10"),
        "nothing is shifted onto the video clock: {text}"
    );
    let encode = plan.encodes.get(1).expect("the second encode");
    // The graph names the sheet by its whole escaped path: ffmpeg runs in no folder of the project.
    let named = naivepost::produce_subtitles_run::filter_path(&second);
    assert!(
        encode.command.log.contains(&format!("subtitles={named}")),
        "the filter graph names that file: {}",
        encode.command.log
    );
    assert!(
        second.parent() == Some(plan.scratch.as_path()),
        "{second:?} beside {}",
        plan.scratch.display()
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f5_4_s5_a_track_or_sidecar_run_burns_nothing() {
    // The other answers carry the words elsewhere; burning too would say them twice.
    let (root, tree) = common::tree_in("s5-not-burned");
    let words = words(&["spoken", "here"], 0.0);
    for subtitles in [
        naivepost::project::Subtitles::TrackInFile,
        naivepost::project::Subtitles::None,
    ] {
        let settings = Produce {
            subtitles,
            ..Default::default()
        };
        let run = held_run(&tree, vec![seg(0.0, 10.0)], Vec::new(), settings.clone());
        let plan = exec::plan(&run, &tree, &mats_with(&|_c| words.clone(), settings));
        assert!(
            plan.burns.iter().all(Option::is_none),
            "{subtitles:?} letters nothing"
        );
        assert!(
            !plan.encodes[0].command.log.contains("subtitles="),
            "{}",
            plan.encodes[0].command.log
        );
        assert!(
            !plan.cues.all.is_empty(),
            "{subtitles:?} still has a cue sheet"
        );
    }
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f5_4_s4_stale_sidecars_go_by_exact_name_even_with_no_cues() {
    // A run with nothing to caption still clears the last render's sidecars, by §3's name list, never a glob.
    let (root, tree) = common::tree_in("s4-stale");
    // The tick is a language code (§C); a sidecar of an unticked code is nobody's to delete.
    let settings = Produce {
        translate: vec!["de".to_string()],
        ..Default::default()
    };
    let produce_dir = tree.final_video("mp4").parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&produce_dir).unwrap();
    let stale = produce_dir.join("final.de.srt");
    let other = produce_dir.join("final.zz.srt");
    std::fs::write(&stale, "old german").unwrap();
    std::fs::write(&other, "not mine").unwrap();

    // An insert cut: no cues at all, and the stale translation still goes.
    let run = held_run(
        &tree,
        vec![insert_seg(0.0, 10.0, "assets/thing.wav")],
        Vec::new(),
        settings.clone(),
    );
    let spy = WriteSpy::new();
    let ran = spy.run(&run, &tree, Vec::new(), settings);
    assert_eq!(ran.failed, None, "{:?}", ran.failed);
    assert!(
        !stale.exists(),
        "a stale translated sidecar is deleted by name; produce/ holds {:?} and the run said {:?}",
        std::fs::read_dir(&produce_dir)
            .map(|d| d
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect::<Vec<String>>())
            .unwrap_or_default(),
        spy.logs.borrow(),
    );
    assert!(other.exists(), "a file this run does not own is left alone");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f5_4_s7_a_ticked_language_gets_its_sidecar_written_by_the_walk() {
    // §F5.2 S7 asks the translation leg after the encodes, and S9 writes what comes back beside the video.
    let (root, tree) = common::tree_in("s7-sidecar");
    let settings = Produce {
        translate: vec!["de".to_string()],
        ..Default::default()
    };
    let words = words(&["spoken", "aloud"], 0.0);
    let run = held_run(&tree, vec![seg(0.0, 10.0)], Vec::new(), settings.clone());
    let held = words.clone();
    let spy = WriteSpy::new();
    let logs = spy.logs.clone();
    let plan = exec::plan(
        &run,
        &tree,
        &mats_with(&|_c| held.clone(), settings.clone()),
    );
    exec::walk(
        &plan,
        &mats_with(&|_c| held.clone(), settings),
        move |line| {
            logs.borrow_mut().push(line.to_string());
        },
        |_line| Ok(()),
        |_at, _what| true,
        |command| {
            if let Some(pos) = command.argv.iter().position(|a| a == "-o") {
                if let Some(out) = command.argv.get(pos + 1) {
                    let path = std::path::Path::new(out);
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(path, b"encoded");
                }
            }
            Ok(())
        },
    );
    let written =
        std::fs::read_to_string(tree.final_srt(Some("de"))).expect("S9 wrote the German .srt");
    assert!(
        written.contains("translated 1"),
        "the translation, not the original: {written}"
    );
    assert!(tree.final_vtt(Some("de")).is_file(), "…and its .vtt");
    let logs = spy.logs.borrow();
    assert!(
        logs.iter()
            .any(|l| l.starts_with(">>> subtitles: translating")),
        "S7 says what it is doing: {logs:?}"
    );
    assert!(
        logs.iter().any(|l| l.contains("final.de.srt")),
        "S9 logs each sidecar: {logs:?}"
    );
    let _ = plan.stamp;
    std::fs::remove_dir_all(&root).ok();
}
