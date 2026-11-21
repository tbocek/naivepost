// F5.2 S10 / §08 §6: a render that ends early leaves no stamp vouching for what it left, and never a broken video
// under the finished one's name. First rewrite: planning deleted the sidecars but kept the old stamp, and the mux wrote
// `final.mp4` in place, so after a failed or stopped mux the next ▶ called a damaged video "already what this page
// describes".

use naivepost::cut::{Cut, Seg};
use naivepost::produce_exec as exec;
use naivepost::produce_render::{self as render, Clip};
use naivepost::project::{Container, Preset, Produce, Resolution, Subtitles};

use crate::common;

fn run_once(tree: &naivepost::layout::Tree, mux_fails: bool) -> (exec::Plan, exec::Ran) {
    let cut = Cut {
        segs: vec![Seg {
            s: 1.0,
            e: 3.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let settings = Produce {
        container: Container::Mp4,
        preset: Preset::Ultrafast,
        resolution: Resolution::P720,
        subtitles: Subtitles::None,
        ..Default::default()
    };
    let project = naivepost::project::Project::default();
    let run = naivepost::produce_flow::snapshot(
        Some(cut),
        tree,
        Vec::new(),
        settings,
        &project,
        None,
        "1".to_string(),
    );
    let source_file = |clip: &Clip| Some(("/nowhere/source.mkv".to_string(), clip.seg_s));
    let refuse: &'static naivepost::produce_translate::Ask =
        Box::leak(Box::new(|_m: &str, _n: &[usize]| {
            Err("no translation here".to_string())
        }));
    let sources = Vec::new;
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
        words: &|_c| Vec::new(),
        translate: refuse,
        probe: &|_f| None,
        filmed_runs: naivepost::produce_plan_logs::NO_TAPE,
        base_of: &|_s| "cam".to_string(),
    };
    let plan = exec::plan(&run, tree, &mats);
    let ran = exec::walk(
        &plan,
        &mats,
        |_l| {},
        |_s| Ok(()),
        |_a, _w| true,
        |command: &exec::Command| {
            if command.step == "muxing" {
                // A real mux writes its output, the last argument, and a stopped one leaves a part of it.
                let out = command.argv.last().expect("an output").clone();
                std::fs::write(
                    &out,
                    if mux_fails {
                        "half a video"
                    } else {
                        "the new video"
                    },
                )
                .expect("the mux's file");
                return if mux_fails {
                    Err("killed by ⏹".to_string())
                } else {
                    Ok(())
                };
            }
            Ok(())
        },
    );
    (plan, ran)
}

#[test]
fn f5_2_s10_a_mux_cut_short_leaves_the_finished_video_and_no_stamp() {
    let (_root, tree) = common::tree_in("render-cut-short");
    let video = tree.final_video("mp4");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, "the last finished video").unwrap();
    naivepost::produce_stamp::write_stamp(&tree, "an old stamp").unwrap();

    let (plan, ran) = run_once(&tree, true);
    assert!(ran.failed.is_some(), "the mux failed: {ran:?}");
    assert!(
        naivepost::produce_stamp::read_stamp(&tree).is_none(),
        "no stamp vouches for this run"
    );
    assert_eq!(
        std::fs::read_to_string(&video).unwrap(),
        "the last finished video",
        "never a broken video under its name"
    );
    assert!(
        !exec::muxing_beside(&plan.video).exists(),
        "and no half-written mux is left beside it"
    );

    let (_plan, ran) = run_once(&tree, false);
    assert!(ran.muxed, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(&video).unwrap(),
        "the new video",
        "a finished mux takes the name"
    );
}
