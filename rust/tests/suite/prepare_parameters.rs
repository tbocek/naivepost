//! §04-prepare#4 Parameters used, checked against [`crate::common::params`]: every id present, each spelled
//! from the constant its rule uses, so the catalogue and §10 cannot drift.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common::params;
use naivepost::asr::{self, Answer};
use naivepost::layout::Tree;
use naivepost::tools::{describe, retakes, textedit};
use naivepost::{frames, hand_edit, prepare, requests, roles};

/// Scratch paths only mean something under a real `.naivepost` tree.
fn tree(tag: &str) -> Tree {
    let dir = std::env::temp_dir().join(format!("naivepost-params-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("inputs")).unwrap();
    Tree::new(dir.join("talk.naivepost")).expect("a .naivepost folder is a project")
}

fn spelled(id: &str) -> String {
    params::find(id)
        .unwrap_or_else(|| panic!("{id} is in §4's list and so must be catalogued"))
        .spelled
}

fn number(id: &str) -> f64 {
    spelled(id)
        .parse()
        .unwrap_or_else(|_| panic!("{id} spells a number"))
}

#[test]
fn sec_04_prepare_4_parameters_used_s1_every_parameter_the_section_names_is_catalogued() {
    // §4 names these eighteen by hand; the order here is the order it names them in.
    let named = [
        "P.policy.minTakeSeconds",
        "P.machine.retakePauseSeconds",
        "P.machine.retakeRuns",
        "P.machine.retakeReachSeconds",
        "P.machine.retakeMinSeconds",
        "P.machine.retakeCeil",
        "P.machine.retakeFragmentSeconds",
        "P.machine.againReachSeconds",
        "P.machine.seamReachWords",
        "P.machine.seamMaxWords",
        "P.machine.seamCeil",
        "P.machine.seamSaidAgain",
        "P.machine.describeFramesPerReq",
        "P.machine.describeRecentEvents",
        "P.machine.describeCtxSegs",
        "P.machine.describeCtxWindowSeconds",
        "P.machine.fixBlockLines",
    ];
    let ids: Vec<&str> = params::prepare()
        .into_iter()
        .map(|param| param.id)
        .collect();
    for id in named {
        assert!(ids.contains(&id), "{id} missing from the catalogue");
    }
    // No row twice: a duplicate would mean two homes for one bound.
    let first: Vec<&str> = named.to_vec();
    assert_eq!(&ids[..named.len()], &first[..]);
    let unique: std::collections::HashSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "one row per parameter");

    // §10's own spellings of the values, quoted from its rows.
    let rows = [
        ("P.machine.retakePauseSeconds", "1.5"),
        ("P.machine.retakeRuns", "3"),
        ("P.machine.retakeReachSeconds", "180"),
        ("P.machine.retakeMinSeconds", "0.3"),
        ("P.machine.retakeCeil", "0.4"),
        ("P.machine.retakeFragmentSeconds", "6"),
        ("P.machine.againReachSeconds", "25"),
        ("P.machine.seamReachWords", "140"),
        ("P.machine.seamMaxWords", "40"),
        ("P.machine.seamCeil", "0.6"),
        ("P.machine.describeFramesPerReq", "4"),
        ("P.machine.describeRecentEvents", "3"),
        ("P.machine.describeCtxSegs", "2"),
        ("P.machine.describeCtxWindowSeconds", "10"),
        ("P.machine.fixBlockLines", "25"),
        ("P.policy.minTakeSeconds", "2"),
    ];
    for (id, want) in rows {
        assert_eq!(spelled(id), want, "{id}");
    }

    for param in params::prepare() {
        assert!(!param.from.is_empty(), "{} names no constant", param.id);
        assert!(
            param.from.contains("::"),
            "{}: {} is not module::CONST",
            param.id,
            param.from
        );
    }

    // An id Prepare never reads is simply not there.
    assert_eq!(params::find("P.policy.deadAirMaxSeconds"), None);
    assert_eq!(
        params::family("P.policy.markingPass"),
        params::Family::Policy
    );
    assert_eq!(params::family("P.machine.slots"), params::Family::Machine);
    // The JPEG quality is §10's unlisted engineering value, so it claims no `P.` prefix.
    assert_eq!(params::family("machine.jpegQuality"), params::Family::Other);
}

#[test]
fn sec_04_prepare_4_parameters_used_s2_the_retake_numbers_are_the_ones_the_pass_uses() {
    // P.policy.minTakeSeconds — a shorter recording is a start/stop, not a take.
    assert_eq!(
        number("P.policy.minTakeSeconds"),
        requests::MIN_TAKE_SECONDS
    );
    assert_eq!(spelled("P.policy.minTakeSeconds"), "2");

    // P.machine.retakePauseSeconds / retakeRuns / retakeReachSeconds / retakeMinSeconds / retakeCeil /
    // retakeFragmentSeconds / againReachSeconds.
    assert_eq!(
        number("P.machine.retakePauseSeconds"),
        retakes::RETAKE_PAUSE_SECONDS
    );
    assert_eq!(
        spelled("P.machine.retakeRuns"),
        roles::RETAKE_RUNS_POOLED.to_string()
    );
    assert_eq!(
        number("P.machine.retakeReachSeconds"),
        retakes::RETAKE_REACH_SECONDS
    );
    assert_eq!(
        number("P.machine.retakeMinSeconds"),
        retakes::RETAKE_MIN_SECONDS
    );
    assert_eq!(number("P.machine.retakeCeil"), retakes::RETAKE_CEIL);
    assert_eq!(
        number("P.machine.retakeFragmentSeconds"),
        retakes::RETAKE_FRAGMENT_SECONDS
    );
    assert_eq!(
        number("P.machine.againReachSeconds"),
        retakes::AGAIN_REACH_SECONDS
    );

    // The ceiling is a share, not seconds: it has to stay under one or every mark would be refused.
    const { assert!(retakes::RETAKE_CEIL < 1.0) };
    const { assert!(retakes::RETAKE_FRAGMENT_SECONDS > retakes::RETAKE_MIN_SECONDS) };
    const { assert!(retakes::AGAIN_REACH_SECONDS < retakes::RETAKE_REACH_SECONDS) };
}

#[test]
fn sec_04_prepare_4_parameters_used_s3_the_seam_numbers_are_the_join_pass_owns() {
    assert_eq!(
        spelled("P.machine.seamReachWords"),
        textedit::SEAM_REACH_WORDS.to_string()
    );
    assert_eq!(
        spelled("P.machine.seamMaxWords"),
        textedit::SEAM_MAX_WORDS.to_string()
    );
    assert_eq!(number("P.machine.seamCeil"), textedit::SEAM_CEIL);

    // The most a join may remove sits inside what is shown on either side of it.
    const { assert!(textedit::SEAM_MAX_WORDS < textedit::SEAM_REACH_WORDS) };

    // P.eng.keepReachWords — the hand edit's backward match, the same family of look-back.
    assert_eq!(
        spelled("P.eng.keepReachWords"),
        hand_edit::KEEP_REACH.to_string()
    );
}

#[test]
fn sec_04_prepare_4_parameters_used_s4_describe_s_frames_per_call_and_context_sizes() {
    // P.machine.describeFramesPerReq: four frames a call, and the readout counts requests against it.
    assert_eq!(spelled("P.machine.describeFramesPerReq"), "4");
    assert_eq!(roles::VISION_FRAMES_PER_CALL, 4);
    assert_eq!(
        roles::vision_batches(12),
        3,
        "twelve frames are three calls of four"
    );
    assert_eq!(
        roles::vision_batches(9),
        3,
        "and a part-call still costs one"
    );
    assert_eq!(roles::vision_batches(0), 0);

    // P.machine.describeRecentEvents / describeCtxSegs / describeCtxWindowSeconds.
    assert_eq!(
        spelled("P.machine.describeRecentEvents"),
        describe::RECENT_EVENTS.to_string()
    );
    assert_eq!(describe::RECENT_EVENTS, 3);
    assert_eq!(
        spelled("P.machine.describeCtxSegs"),
        describe::CTX_SEGS.to_string()
    );
    assert_eq!(describe::CTX_SEGS, 2);
    assert_eq!(
        number("P.machine.describeCtxWindowSeconds"),
        describe::CTX_WINDOW_SECONDS
    );
    assert_eq!(describe::CTX_WINDOW_SECONDS, 10.0);

    // Per side per source, so the brief is bounded by segs × window, not by the whole recording.
    const { assert!(describe::CTX_WINDOW_SECONDS > 0.0) };
}

#[test]
fn sec_04_prepare_4_parameters_used_s6_frames_workers_quality_and_scratch() {
    // P.eng.frameGridSeconds: extraction's fixed grid, which Freq no longer sets.
    assert_eq!(spelled("P.eng.frameGridSeconds"), "0.25");
    assert_eq!(frames::GRID, prepare::EXTRACTION_GRID);

    // The worker count stays in its band, also for an empty job, which must still extract.
    for cpus in [0usize, 1, 4, 8, 64] {
        for jobs in [0usize, 1, frames::TINY_JOB_FRAMES, 1000] {
            let got = frames::workers(cpus, jobs);
            assert!(
                (1..=frames::WORKERS_MAX).contains(&got),
                "cpus {cpus} jobs {jobs} -> {got}"
            );
        }
    }
    assert_eq!(frames::workers(32, 1000), frames::WORKERS_MAX);
    assert_eq!(
        frames::workers(8, frames::TINY_JOB_FRAMES + 1),
        frames::WORKERS_MIN
    );

    assert_eq!(number("P.machine.sceneThreshold"), frames::SCENE_THRESHOLD);
    assert_eq!(
        number("P.machine.sceneMinGapSeconds"),
        frames::SCENE_MIN_GAP
    );

    // Sent frames are scaled to 896 wide (§1's `.llmframes/`); kept ones are written at -q:v 2, unscaled.
    assert_eq!(spelled("P.machine.describeFrameWidth"), "896");
    assert_eq!(params::find("machine.jpegQuality").unwrap().spelled, "2");
    let plans = frames::extract_plan("/tmp/in.mkv", &[0.0, 0.25], Path::new("/tmp/out"), 0.0);
    let args = plans
        .iter()
        .map(|plan| plan.join(" "))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(plans.len(), 2);
    assert!(
        !args.contains("scale"),
        "the delivered frames stay full size: {args}"
    );
    assert!(args.contains("-q:v 2"), "at the stored quality: {args}");

    // Scratch lives under prepare/inputs/<source>/, cleaned on success only: a stop leaves `asr/c03.wav`.
    let tree = tree("scratch");
    fs::create_dir_all(tree.input_dir(SOURCE)).unwrap();
    for path in [
        tree.asr_scratch(SOURCE),
        tree.diar_scratch(SOURCE),
        align_dir(&tree),
    ] {
        assert!(
            path.starts_with(tree.prepare_dir().join("inputs").join(SOURCE)),
            "{}",
            path.display()
        );
    }

    let mut asked = 0;
    asr::run(&tree, SOURCE, 10.0, "qwen3-asr", "en", &[], |_file| {
        asked += 1;
        Ok(Answer {
            text: "one take".into(),
            words: vec![],
        })
    })
    .expect("one request");
    assert_eq!(asked, 1);
    assert!(
        !tree.asr_scratch(SOURCE).exists(),
        "success clears its own mess"
    );

    let stopped = asr::run(&tree, SOURCE, 10.0, "qwen3-asr", "en", &[], |_file| {
        Err("no room for the model".into())
    });
    assert!(stopped.is_err(), "a refusal is a failure");
}

const SOURCE: &str = "mic.wav";

/// Diarization has no stage yet (F1.3), so its scratch path comes from the layout directly.
fn align_dir(tree: &Tree) -> PathBuf {
    tree.align_scratch(SOURCE)
}
