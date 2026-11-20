//! F1.7 S1 at ▶: the describe plan of many footage sources is ONE line, not one a recording (a resumed
//! 11-scaling printed 95 of them, 2026-11-20); a refusal still names its own recording, and one source
//! keeps its own line.

use naivepost::clock::frame_name;
use naivepost::describe;
use naivepost::layout::Tree;

/// A scratch project folder, the way `describe_flow::scratch` makes one.
fn project(name: &str) -> (std::path::PathBuf, Tree) {
    let root =
        std::env::temp_dir().join(format!("naivepost-f17-plan-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join(format!("{name}.naivepost"));
    std::fs::create_dir_all(&dir).expect("session folder");
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    (root, tree)
}

/// F1.6's output for one lane, as `describe_stage_widgets` seeds it: frames on the clock names, the
/// marker, `scenes.tsv`.
fn seed(tree: &Tree, lane: &str, seconds: &[f64], changes: &[f64]) {
    let dir = tree.frames_dir(lane);
    std::fs::create_dir_all(&dir).expect("frames dir");
    for at in seconds {
        std::fs::write(dir.join(format!("{}.jpg", frame_name(*at))), b"jpeg").expect("frame");
    }
    std::fs::write(tree.frames_marker(lane), "0.25|1.0\n").expect("marker");
    let rows: String = changes.iter().map(|at| format!("{at}\t5.0\n")).collect();
    std::fs::write(tree.scenes_tsv(lane), rows).expect("scenes.tsv");
}

/// One picture every 10 s over 160 s with a change at 80 s: eight frames go, two requests (the widget
/// check's numbers).
fn thinned() -> Vec<f64> {
    (0..16).map(|i| i as f64 * 10.0).collect()
}

#[test]
fn f1_7_s1_many_recordings_plan_in_one_line() {
    let (_root, tree) = project("many");
    let lanes: Vec<String> = (1..=3).map(|n| format!("take{n}")).collect();
    for lane in &lanes {
        seed(&tree, lane, &thinned(), &[80.0]);
    }
    // A lane with no frames yet says nothing (its frames stage is about to run).
    let mut asked = lanes.clone();
    asked.push("not-yet".to_string());
    assert_eq!(
        describe::plan_lines(&tree, &asked),
        vec![">>> describe: 3 recordings, 24 frames -> 6 requests".to_string()]
    );
}

#[test]
fn f1_7_s1_a_refusal_keeps_its_own_line() {
    let (_root, tree) = project("refusal");
    seed(&tree, "take1", &thinned(), &[80.0]);
    seed(&tree, "take2", &thinned(), &[80.0]);
    // Every frame of the grid: S0's every-frame refusal.
    let every: Vec<f64> = (0..400).map(|i| i as f64 * 0.04).collect();
    seed(&tree, "every", &every, &[]);
    let lines = describe::plan_lines(
        &tree,
        &[
            "take1".to_string(),
            "every".to_string(),
            "take2".to_string(),
        ],
    );
    assert_eq!(
        lines,
        vec![
            describe::every_frame_refusal("every"),
            ">>> describe: 2 recordings, 16 frames -> 4 requests".to_string(),
        ]
    );
}

#[test]
fn f1_7_s1_one_recording_keeps_its_own_line() {
    let (_root, tree) = project("one");
    seed(&tree, "lecture", &thinned(), &[80.0]);
    assert_eq!(
        describe::plan_lines(&tree, &["lecture".to_string()]),
        vec![">>> [lecture] describe: 8 frames -> 2 requests".to_string()]
    );
}
