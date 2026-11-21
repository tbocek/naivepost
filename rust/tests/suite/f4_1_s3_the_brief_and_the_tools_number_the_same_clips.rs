// §07 F4.1 S3: the narration brief numbers the clips the run writes, the same list its tools number, so "clip 1"
// is one clip on both sides. First rewrite: the brief numbered the whole cut and the tools only the run's clips, so
// with one clip added to a narrated cut the model's write_line(1, …), written about the cut's first clip, landed on
// the new one.

use naivepost::cut::{Cut, Seg};

fn clip(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        ..Default::default()
    }
}

#[test]
fn f4_1_s3_the_brief_numbers_only_the_clips_this_run_writes() {
    let root = crate::common::temp_dir("f41-numbering");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    let tree = naivepost::layout::Tree::new(&session).expect("a project");
    naivepost::cut::save(
        &Cut {
            segs: vec![clip(0.0, 10.0), clip(10.0, 20.0), clip(20.0, 30.0)],
            ..Default::default()
        },
        &tree,
    )
    .expect("cut.json");
    let project = naivepost::project::Project::default();
    // Only the new third clip is written this run.
    let request = naivepost::narrate_call::request_for_clips(
        &tree,
        &project,
        "",
        "",
        "",
        &[clip(20.0, 30.0)],
    );
    assert!(
        request.user.contains("CLIP 1: 20.0\u{2013}30.0"),
        "the run's clip is clip 1: {}",
        request.user
    );
    assert!(
        !request.user.contains("CLIP 2:"),
        "and the only clip: {}",
        request.user
    );
    assert!(
        !request.user.contains("CLIP 1: 0.0"),
        "the cut's first clip is not briefed as clip 1: {}",
        request.user
    );
}
