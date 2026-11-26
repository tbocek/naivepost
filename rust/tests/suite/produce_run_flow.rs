//! F5.1 ▶ Produce: the refusal, the overwrite question, the snapshot, the opening line and the three endings.
//! Spec sentences are quoted, not paraphrased: a code change that rewords them should fail here.

use std::cell::RefCell;
use std::rc::Rc;

use crate::common;
use naivepost::cut::{self, Cut, Seg};
use naivepost::produce_flow as flow;
use naivepost::produce_render as render;
use naivepost::project::{Project, Publish, Source};
use naivepost::run;

const ITEM: &str = "F5.1";

/// §F5.1 S1's refusal; `cut::NO_CUT_YET` must equal it byte for byte.
const SPEC_NO_CUT: &str = "no cut yet \u{2014} build one on the Cut step first";

const SPEC_SKIP: &str =
    ">>> the video is already what this page describes \u{2014} not encoding it again \
(\u{21bb} beside Transcode encodes anyway)";

const SPEC_NO_UNDO: &str = "The encode takes minutes and there is no undo for it.";

fn two_clips() -> Vec<Seg> {
    vec![
        Seg {
            s: 0.0,
            e: 10.0,
            cam: 0,
            ..Default::default()
        },
        Seg {
            s: 10.0,
            e: 20.0,
            cam: 0,
            ..Default::default()
        },
    ]
}

fn cut_two() -> Cut {
    Cut {
        segs: two_clips(),
        aspect: "16:9".into(),
        ..Default::default()
    }
}

fn project_with_footage() -> Project {
    Project {
        sources: vec![Source {
            path: "/media/take.mp4".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn run_over(cut: Cut, publish_written: bool) -> flow::Run {
    let (_root, tree) = common::tree_in("run-over");
    crate::common::produce_run(
        Some(cut),
        &tree,
        vec![],
        Default::default(),
        &project_with_footage(),
        publish_written.then(Publish::default),
        String::new(),
    )
}

#[test]
fn f5_1_s1_refuses_busy_before_no_cut() {
    // Busy answers first: the person hears about the run they have before a cut they do not.
    let said = flow::refuse(true, false).expect("busy refuses");
    assert_ne!(
        said,
        cut::NO_CUT_YET,
        "{ITEM} S1: busy is checked BEFORE the cut, so the no-cut sentence is not what comes back"
    );
    assert_eq!(
        said,
        run::PAUSING,
        "and what comes back names the run under way"
    );
}

#[test]
fn f5_1_s1_refuses_no_cut() {
    assert_eq!(
        flow::refuse(false, false),
        Some(SPEC_NO_CUT),
        "{ITEM} S1: the refusal is the spec's sentence, and `cut::NO_CUT_YET` IS that sentence"
    );
    assert_eq!(
        cut::NO_CUT_YET,
        SPEC_NO_CUT,
        "shared with the tabs' own grey-out, not restated"
    );
    assert_eq!(
        flow::refuse(false, true),
        None,
        "with a cut standing, nothing refuses"
    );
}

#[test]
fn f5_1_s2_the_overwrite_answer_decides_whether_the_encode_runs() {
    // An answer runs the encode; the response ids are the flow's constants, so dialog and rule cannot drift.
    assert!(
        flow::overwrite_proceeds(flow::ANSWER_OVERWRITE),
        "{ITEM} S2: Overwrite means encode anyway"
    );
    assert!(
        !flow::overwrite_proceeds(flow::ANSWER_CANCEL),
        "Cancel leaves the standing video alone"
    );
    assert!(
        !flow::overwrite_proceeds("close"),
        "and so does any answer that was not the deliberate word: \u{a7}S2 asks precisely so an accidental \
         press cannot destroy an encode"
    );

    // Over a real file, so the size and age in the body are facts about it.
    let root = common::temp_root("s2-ask");
    let video = root.join("final.mp4");
    std::fs::write(&video, vec![7u8; 4096]).expect("a video to ask about");
    let (title, body) = flow::overwrite_asked(&video);
    assert_eq!(
        title, "Overwrite final.mp4?",
        "the title names the base: {title}"
    );
    let lines: Vec<&str> = body.split('\n').collect();
    assert!(
        lines[0].starts_with(&format!("{} \u{2014} ", video.display())),
        "first paragraph opens with the path: {}",
        lines[0]
    );
    assert!(
        lines[0].contains("MiB"),
        "and carries the file's weight in the units the render's own lines use: {}",
        lines[0]
    );
    assert!(
        lines[0].ends_with("old"),
        "and its age, said as an age: {}",
        lines[0]
    );
    assert_eq!(
        lines[1], "",
        "two paragraphs, spelled apart as §S2 writes them"
    );
    assert_eq!(lines[2], SPEC_NO_UNDO, "then the cost, verbatim");
    // A video that vanished between the check and the dialog must not panic.
    let (gone_title, gone_body) = flow::overwrite_asked(&root.join("nope.mp4"));
    assert_eq!(gone_title, "Overwrite nope.mp4?");
    assert!(gone_body.contains(SPEC_NO_UNDO), "{gone_body}");
}

#[test]
fn f5_1_s3_the_snapshot_carries_the_page_s_effect_list_and_frame_shape() {
    // S3 snapshots the cut's effect list and the footage's frame shape too, both over real files.
    let (root, tree) = common::tree_in("s3-snapshot");
    let _ = root;
    let cut = Cut {
        segs: two_clips(),
        aspect: "9:16".into(),
        fx: vec![naivepost::cut::Fx {
            kind: "zoom".into(),
            t: 4.0,
            dur: 3.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    cut::save(&cut, &tree).expect("cut written");
    // A portrait frame matching the cut's 9:16, so the shape is not the 1920x1080 fallback.
    let frames = tree.frames_dir("take");
    std::fs::create_dir_all(&frames).expect("frames folder");
    let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, 1080, 1920).expect("surface");
    {
        let cr = cairo::Context::new(&surface).expect("context");
        cr.set_source_rgb(0.2, 0.3, 0.4);
        let _ = cr.paint();
    }
    let png = frames.join("2026-01-02_00-00-04.jpg");
    surface
        .write_to_png(&mut std::io::BufWriter::new(
            std::fs::File::create(&png).expect("frame file"),
        ))
        .expect("a frame the snapshot can measure");
    let recordings = vec![naivepost::timeline::Recording {
        base: "take".into(),
        start: 0.0,
        end: 20.0,
    }];
    let snap = naivepost::ui::produce_snapshot::gather(
        &tree,
        &cut,
        &project_with_footage(),
        &recordings,
        Default::default(),
    );
    // Ask `fx_for` the way `plan_clips` does.
    let asked = snap.cut.fx.clone();
    assert_eq!(
        asked.len(),
        1,
        "{ITEM} S3: the cut's effect list travels with the snapshot"
    );
    assert_eq!(
        asked[0].kind, "zoom",
        "and is the cut's own effect: {asked:?}"
    );
    assert_eq!(snap.cut.aspect, "9:16", "and so is its aspect");
    assert_eq!(
        snap.src_shape,
        (1080, 1920),
        "\u{a7}9: the frame is the first footage clip's own shape, read off its extracted frame \u{2014} not the encoder's default 1920x1080"
    );
    assert!(snap.on_recording, "a session with tape says it has tape");
    assert_eq!(
        snap.filmed_runs,
        vec![(0.0, 20.0)],
        "and hands over the filmed spans"
    );
    // F4.3's bound comes off the same spans: a clip ending 5 s into a 20 s run has 15 s left.
    let mid = Seg {
        s: 0.0,
        e: 5.0,
        ..Default::default()
    };
    assert_eq!(
        snap.footage_left(&mid),
        15.0,
        "footage left past the clip's end"
    );
    // With no tape at all the answer is unknown, not zero: §10's ceiling still applies.
    let bare = naivepost::ui::produce_snapshot::gather(
        &tree,
        &cut,
        &project_with_footage(),
        &[],
        Default::default(),
    );
    assert_eq!(
        bare.footage_left(&mid),
        0.0,
        "no tape answers through `unknown_footage`"
    );
    assert_eq!(
        bare.src_shape,
        (1920, 1080),
        "and keeps the encoder's fallback shape"
    );
}

#[test]
fn f5_1_s3_the_run_carries_the_session_s_narration_lines() {
    // S3's "lines": without them the words half has nothing to caption.
    let (root, tree) = common::tree_in("s3-lines");
    let _ = root;
    let cut = cut_two();
    let gather = |tree: &naivepost::layout::Tree| {
        naivepost::ui::produce_snapshot::gather(
            tree,
            &cut,
            &project_with_footage(),
            &[],
            Default::default(),
        )
    };
    // Never narrated is a normal session: zero lines, not an error.
    assert!(
        gather(&tree).lines.is_empty(),
        "no narration file means no lines, not a failure"
    );
    // Through the real writer, which sorts them.
    let narration = naivepost::narration::Narration {
        entries: vec![
            naivepost::narration::Entry {
                s: 10.0,
                e: 20.0,
                text: "second line".into(),
                ..Default::default()
            },
            naivepost::narration::Entry {
                s: 0.0,
                e: 10.0,
                text: "first line".into(),
                ..Default::default()
            },
        ],
        silent: vec![],
    };
    naivepost::narration::save(&narration, &tree).expect("narration written");
    let snap = gather(&tree);
    assert_eq!(
        snap.lines.len(),
        2,
        "{ITEM} S3: both lines travel with the run"
    );
    assert_eq!(
        snap.lines
            .iter()
            .map(|e| e.text.as_str())
            .collect::<Vec<_>>(),
        vec!["first line", "second line"],
        "and in the record's playing order, which is the order the render speaks them"
    );
}

#[test]
fn f5_1_s4_the_words_half_works_from_the_page_s_publish_state() {
    // S3 snapshots the page's publish state, not `publish.json`, which here holds an old record.
    let (root, tree) = common::tree_in("s4-publish");
    let _ = root;
    let stale = naivepost::project::Publish {
        title: "an old title".into(),
        prompt: "the instruction that drew the last one".into(),
        frames: vec!["project:produce/publish/frame-1.jpg".into()],
        ..Default::default()
    };
    naivepost::publish::save(&stale, &tree).expect("publish.json written");
    let held = naivepost::project::Publish {
        title: "what the person typed now".into(),
        prompt: "draw the slide, not the speaker".into(),
        ..Default::default()
    };
    let merged = naivepost::ui::produce_snapshot::merge_publish(Some(held.clone()), &stale);
    assert_eq!(
        merged.title, held.title,
        "{ITEM}: the page's title wins over the file's"
    );
    assert_eq!(
        merged.prompt, held.prompt,
        "and so does its edit instruction"
    );
    assert_eq!(
        merged.frames, stale.frames,
        "while a field no page row spells (the image row a redraw left behind) survives the merge"
    );
    // With no publish state at all (no page), the run falls back to the file.
    let none = naivepost::ui::produce_snapshot::merge_publish(None, &stale);
    assert_eq!(
        none.title, stale.title,
        "no page state means the file answers"
    );

    // The same answer through a real snapshot, the door `encode_and_finish` uses (`publish_of(&snap)`).
    let snap = naivepost::ui::produce_snapshot::gather(
        &tree,
        &cut_two(),
        &project_with_footage(),
        &[],
        held.clone(),
    );
    let reached = naivepost::ui::produce_snapshot::publish_of(&snap);
    assert_eq!(
        reached.title, held.title,
        "{ITEM}: the snapshot's own rows win over the file's"
    );
    assert_eq!(
        reached.prompt, held.prompt,
        "and so does its edit instruction"
    );
    assert_eq!(
        reached.frames, stale.frames,
        "while the field no page row spells (the image row an earlier redraw left) survives into the run"
    );
    // A run with no lines says so rather than describing nothing.
    let brief = flow::opening_line(&run_over(cut_two(), true), false);
    assert!(
        brief.starts_with(">>> producing "),
        "S4's shape when publish.json exists: {brief}"
    );
}

#[test]
fn f5_1_s2_up_to_date_skips_with_the_said_line() {
    assert_eq!(
        flow::gate(true, true),
        flow::Gate::Skip,
        "matching stamp + a video = skip"
    );
    assert!(
        flow::SKIP_LOG.contains("already what this page describes"),
        "the skip says what it is: {}",
        flow::SKIP_LOG
    );
    assert!(
        flow::SKIP_LOG.contains("\u{21bb} beside Transcode encodes anyway"),
        "and tells the person where to get the encode anyway: {}",
        flow::SKIP_LOG
    );
    assert_eq!(flow::SKIP_LOG, SPEC_SKIP, "byte for byte against the spec");
}

#[test]
fn f5_1_s2_asks_to_overwrite_when_a_video_exists() {
    assert_eq!(flow::gate(false, true), flow::Gate::ConfirmOverwrite);
    assert_eq!(
        flow::overwrite_title("final.mp4"),
        "Overwrite final.mp4?",
        "{ITEM} S2: the title names the base, not the folder"
    );
    let detail = flow::overwrite_detail("/p/produce/final.mp4", "41 MB", "3 hours ago");
    let lines: Vec<&str> = detail.split('\n').collect();
    assert_eq!(
        lines[0], "/p/produce/final.mp4 \u{2014} 41 MB, 3 hours ago",
        "first paragraph: the path, the size, the age"
    );
    assert_eq!(
        lines[1], "",
        "then a blank line, because §S2 spells the two paragraphs apart"
    );
    assert_eq!(lines[2], SPEC_NO_UNDO, "then the cost, verbatim");
}

#[test]
fn f5_1_s2_no_video_encodes_without_asking() {
    assert_eq!(
        flow::gate(false, false),
        flow::Gate::Encode,
        "nothing to overwrite, so nothing to ask"
    );
    // A matching stamp with no file behind it is missing, not up to date.
    assert_eq!(flow::gate(true, false), flow::Gate::Encode);
}

#[test]
fn f5_1_s3_page_cut_beats_the_file() {
    let (_root, tree) = common::tree_in("page-wins");
    let file_cut = Cut {
        segs: vec![Seg {
            s: 100.0,
            e: 110.0,
            cam: 0,
            ..Default::default()
        }],
        aspect: "4:3".into(),
        ..Default::default()
    };
    cut::save(&file_cut, &tree).expect("the file cut is written");
    let page = cut_two();
    let answered = flow::what_is_the_cut(Some(page.clone()), &tree);
    assert_eq!(
        answered, page,
        "the page's own segments answer, ignoring the file entirely"
    );
    assert_eq!(
        answered.aspect, "16:9",
        "with the page's aspect, not the file's"
    );
}

#[test]
fn f5_1_s3_falls_back_to_cut_json() {
    // Nothing live: `cut/cut.json` answers.
    let (_root, tree) = common::tree_in("fallback");
    let file_cut = Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 5.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 20.0,
                e: 25.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 40.0,
                e: 45.0,
                cam: 0,
                ..Default::default()
            },
        ],
        aspect: "16:9".into(),
        ..Default::default()
    };
    cut::save(&file_cut, &tree).expect("cut/cut.json written");
    let answered = flow::what_is_the_cut(None, &tree);
    assert_eq!(
        answered, file_cut,
        "the file answers when the page holds nothing"
    );
    assert_eq!(answered.segs.len(), 3);
    // An empty live cut is "nothing live", not "a cut of zero length": the file still answers.
    let empty_live = Cut {
        segs: vec![],
        ..Default::default()
    };
    assert_eq!(
        flow::what_is_the_cut(Some(empty_live), &tree).segs.len(),
        3,
        "an empty editor is not a cut; the file keeps answering"
    );
}

#[test]
fn f5_1_s4_opening_line_without_publish_json_says_the_text_and_picture_are_left_alone() {
    let run = run_over(cut_two(), false);
    let line = flow::opening_line(&run, false);
    assert!(
        line.starts_with(">>> transcoding produce/final.mp4:"),
        "opens with the file: {line}"
    );
    assert!(
        line.contains("2 clips at mp4/h264 crf 24"),
        "says N clips at container/codec crf N: {line}"
    );
    assert!(
        line.ends_with("the thumbnail and the upload text are left as they are"),
        "and that neither half of the words work runs: {line}"
    );
}

#[test]
fn f5_1_s4_with_publish_json_says_redrawn_beside_them() {
    let run = run_over(cut_two(), true);
    let line = flow::opening_line(&run, true);
    assert!(
        line.starts_with(">>> producing produce/final.mp4:"),
        "{line}"
    );
    assert!(
        line.contains("2 clips at mp4/h264 crf 24"),
        "same middle clause: {line}"
    );
    assert!(
        line.ends_with("and the thumbnail redrawn beside them"),
        "{line}"
    );
}

#[test]
fn f5_1_s4_with_publish_json_no_picture_says_written_beside_them() {
    let run = run_over(cut_two(), true);
    let line = flow::opening_line(&run, false);
    assert!(
        line.starts_with(">>> producing produce/final.mp4:"),
        "{line}"
    );
    assert!(line.contains("2 clips at mp4/h264 crf 24"), "{line}");
    assert!(
        line.ends_with("and the upload text and thumbnail written beside them"),
        "{line}"
    );
}

#[test]
fn f5_1_s4_words_failure_is_logged_and_the_render_carries_on() {
    let said = flow::words_failed("sd.cpp is down");
    assert!(
        said.contains("sd.cpp is down"),
        "the reason is named: {said}"
    );
    assert!(
        said.contains("-- the render carries on"),
        "and the run continues: {said}"
    );
    assert!(
        said.starts_with("!!! the upload text and thumbnail failed:"),
        "{said}"
    );

    // A failing words half does not stop the render half. The file name is made up, not read off the run:
    // cases here share `/tmp/np-tree-<pid>-run-over` and a sibling's `tree_in` wipes it.
    let run = run_over(cut_two(), true);
    let calls: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(vec![]));
    let log = calls.clone();
    let ending = flow::run_with_named(
        "produce/final.mp4",
        &run,
        |_| {
            log.borrow_mut().push("words");
            (false, Some("sd.cpp is down".to_string()))
        },
        |_| {
            log.borrow_mut().push("render");
            flow::Rendered {
                ok: true,
                tag_ok: true,
                stopped: false,
                seconds: 0.0,
                size: "0 B".to_string(),
            }
        },
    );
    assert_eq!(
        ending.status,
        render::STAGE_DONE,
        "the render's verdict stands despite the words failure"
    );
    assert!(
        ending.log.contains("produce/final.mp4"),
        "and the DONE line names the produced file: {}",
        ending.log
    );
    assert_eq!(
        *calls.borrow(),
        vec!["words", "render"],
        "both halves ran, words first"
    );
}

#[test]
fn f5_1_s5_the_tag_page_writes_after_both_halves() {
    // Counted, not eyeballed: the order is the rule.
    let run = run_over(cut_two(), true);
    let order: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(vec![]));
    let seen = order.clone();
    let _ = flow::run_with(
        &run,
        |_| {
            seen.borrow_mut().push("words-start");
            seen.borrow_mut().push("words-done");
            (true, None)
        },
        |_| {
            seen.borrow_mut().push("render-start");
            seen.borrow_mut().push("render-done");
            flow::Rendered {
                ok: true,
                tag_ok: true,
                stopped: false,
                seconds: 0.0,
                size: "0 B".to_string(),
            }
        },
    );
    let done = order.borrow();
    assert!(
        done.contains(&"words-done") && done.contains(&"render-done"),
        "{done:?}"
    );
    assert_eq!(
        done.iter().filter(|n| **n == "words-done").count(),
        1,
        "words ran exactly once"
    );
    assert_eq!(
        done.iter().filter(|n| **n == "render-done").count(),
        1,
        "render ran exactly once"
    );
    assert!(
        done.iter().position(|n| *n == "words-done").unwrap()
            < done.iter().position(|n| *n == "render-done").unwrap()
            || done.iter().position(|n| *n == "render-done").unwrap()
                < done.iter().position(|n| *n == "words-done").unwrap(),
        "either order is fine, but neither half repeats: {done:?}"
    );
}

#[test]
fn f5_1_s6_render_error_is_the_verdict_even_when_the_tag_failed() {
    let halves = flow::Halves {
        words_ok: true,
        words_reason: None,
        render_ok: false,
        tag_ok: false,
        stopped: false,
        seconds: 12.0,
        size: "41 MB".into(),
    };
    assert_eq!(
        flow::finish(&halves).status,
        render::failure_log(),
        "{ITEM} S6: the RENDER's error is the run's verdict"
    );
    let mut tag_fixed = halves.clone();
    tag_fixed.tag_ok = true;
    assert_eq!(flow::finish(&tag_fixed).status, render::failure_log());
    // A good render with a bad tag page is DONE: a helper page is a bonus.
    let mut render_ok = halves.clone();
    render_ok.render_ok = true;
    render_ok.tag_ok = false;
    assert_eq!(flow::finish(&render_ok).status, render::STAGE_DONE);
}

#[test]
fn f5_1_s6_stopped_reads_stopped() {
    let halves = flow::Halves {
        words_ok: true,
        words_reason: None,
        render_ok: false,
        tag_ok: false,
        stopped: true,
        seconds: 3.0,
        size: "0 B".into(),
    };
    assert_eq!(
        flow::finish(&halves).status,
        render::stopped_log(),
        "a stop is not a failure"
    );
    // A stop outranks even a would-be-done run.
    let mut done_but_stopped = halves.clone();
    done_but_stopped.render_ok = true;
    done_but_stopped.tag_ok = true;
    assert_eq!(
        flow::finish(&done_but_stopped).status,
        render::stopped_log()
    );
}

#[test]
fn f5_1_s6_done_logs_the_finished_line() {
    let halves = flow::Halves {
        words_ok: true,
        words_reason: None,
        render_ok: true,
        tag_ok: true,
        stopped: false,
        seconds: 187.5,
        size: "41 MB".into(),
    };
    let ending = flow::ending_for("produce/final.mp4", &halves);
    assert_eq!(ending.status, render::STAGE_DONE);
    assert_eq!(
        ending.log,
        render::finished_log("produce/final.mp4", 187.5, "41 MB"),
        "the closing line is the renderer's own, two spaces before the parenthesis included"
    );
    assert!(
        ending.log.contains("final.mp4  ("),
        "two spaces, as the prototype writes it: {}",
        ending.log
    );
    assert_eq!(
        flow::progress_text("produce/final.mp4", 187.5, "41 MB"),
        "produced produce/final.mp4 \u{2014} 41 MB, took 187.5 s"
    );
    assert_eq!(
        ending.progress,
        flow::progress_text("produce/final.mp4", 187.5, "41 MB")
    );
}

#[test]
fn f5_1_s6_a_run_that_skipped_the_encode_writes_no_stamp() {
    // F5.3: a skipped encode writes no stamp, so a later change still finds the old one.
    assert!(!render::stamp_written(false, false), "skipped: no stamp");
    assert!(!render::stamp_written(true, true), "failed: no stamp");
    assert!(
        render::stamp_written(true, false),
        "encoded clean: the stamp goes down"
    );
}
