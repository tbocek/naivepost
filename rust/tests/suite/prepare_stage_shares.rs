//! 04 F1.1 S6: which phase each Prepare stage belongs to, and how a phase's share of the bar is split among the
//! stages planned in it.

use naivepost::prepare_run::Phase;
use naivepost::run_stages::{self, Stage};

fn stage(name: &'static str) -> Stage {
    Stage {
        track: 0,
        name,
        phase: 0,
        of: 0,
        kind: "file",
        tasks: Vec::new(),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn f1_1_s6_every_stage_has_its_phase() {
    for name in ["sync", "frames", "speech"] {
        assert_eq!(
            run_stages::phase_of_stage(name),
            Some(Phase::Ingest),
            "{name}"
        );
    }
    for name in ["textgate", "describe", "fix", "who", "smooth"] {
        assert_eq!(
            run_stages::phase_of_stage(name),
            Some(Phase::Understand),
            "{name}"
        );
    }
    assert_eq!(
        run_stages::phase_of_stage("separation"),
        Some(Phase::Separate)
    );
}

#[test]
fn f1_1_s6_a_phase_is_split_evenly_among_its_planned_stages_in_plan_order() {
    let names = [
        "sync",
        "frames",
        "speech",
        "separation",
        "textgate",
        "describe",
        "fix",
        "who",
    ];
    let stages: Vec<Stage> = names.iter().map(|name| stage(name)).collect();
    let slices = run_stages::phase_slices(&stages, true);
    // Ingest is 10–30 %: a third each for sync, frames and speech.
    for (index, start) in [(0, 0.10), (1, 0.10 + 0.2 / 3.0), (2, 0.10 + 0.4 / 3.0)] {
        assert!(
            close(slices[index].0, start) && close(slices[index].1, 0.2 / 3.0),
            "{}: {:?}",
            names[index],
            slices[index]
        );
    }
    // Separation, walked after ingest, sets the bar back into 0–10 %.
    assert!(
        close(slices[3].0, 0.0) && close(slices[3].1, 0.10),
        "{:?}",
        slices[3]
    );
    // Understand is 30–100 %: with all four planned, a quarter each.
    for (offset, index) in (4..8).enumerate() {
        let start = 0.30 + 0.70 / 4.0 * offset as f64;
        assert!(
            close(slices[index].0, start) && close(slices[index].1, 0.175),
            "{}: {:?}",
            names[index],
            slices[index]
        );
    }
}

#[test]
fn f1_1_s6_a_stage_not_planned_leaves_its_share_to_the_others() {
    let stages = vec![stage("textgate"), stage("describe"), stage("fix")];
    let slices = run_stages::phase_slices(&stages, false);
    let third = 0.70 / 3.0;
    for (index, slice) in slices.iter().enumerate() {
        assert!(
            close(slice.0, 0.30 + third * index as f64) && close(slice.1, third),
            "{slice:?}"
        );
    }
    let last = slices[2];
    assert!(
        close(last.0 + last.1, 1.0),
        "the bar is full when the last row of the last stage is done"
    );
}

#[test]
fn f1_1_s6_smoothing_takes_a_share_of_understand_and_ends_the_bar() {
    let names = [
        "frames", "speech", "textgate", "describe", "fix", "who", "smooth",
    ];
    let stages: Vec<Stage> = names.iter().map(|name| stage(name)).collect();
    let slices = run_stages::phase_slices(&stages, false);
    let fifth = 0.70 / 5.0;
    for (offset, index) in (2..7).enumerate() {
        assert!(
            close(slices[index].0, 0.30 + fifth * offset as f64) && close(slices[index].1, fifth),
            "{}: {:?}",
            names[index],
            slices[index]
        );
    }
    let last = slices[6];
    assert!(close(last.0 + last.1, 1.0), "smoothing ends the bar full");
    for pair in slices.windows(2) {
        assert!(
            pair[1].0 >= pair[0].0,
            "the bar never falls back: {slices:?}"
        );
    }
}
