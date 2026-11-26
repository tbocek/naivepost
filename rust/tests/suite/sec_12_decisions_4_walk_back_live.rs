//! §12-decisions §4, fourth bullet: the walk-back runs after every reply and the page shows what it did — as one
//! function (s1), through the live words door (s2), and from a real click on the Cut page's ▶ (s3).

use adw::prelude::*;
use naivepost::cut_effect_decisions::Candidate;
use naivepost::suggest::{self, Walk};
use naivepost::ui;
use naivepost::ui::cut_suggest_land;

use crate::common;
use common::settle;

/// Word edges, the candidate kind the walk trusts most after a shot change.
fn edges(seconds: &[f64]) -> Vec<(f64, Candidate)> {
    seconds
        .iter()
        .map(|at| (*at, Candidate::WordEdge))
        .collect()
}

/// Two stretches with a 1.2 s hole (under `SEAM_MAX_SECONDS`), both edges off the word edges so both move.
pub fn stamped_pair() -> Vec<(f64, f64)> {
    vec![(4.0, 39.5), (19.2, 38.0)]
}

/// …and the walk that closes it: speech across the gap, word edges just outside both stamps, no dead air.
pub fn spoken_hole_walk() -> Walk {
    Walk {
        // Talk across the gap: a span merely touching it does not count (`spans_overlap` is half-open).
        talked: vec![(17.0, 21.0)],
        silences: vec![],
        snap_points: edges(&[5.0, 39.0]),
        marks: vec![],
        words: Vec::new(),
    }
}

/// Shared with the _b binary (one `run_with_args` per process), so the wire test computes the door's own cut.
use crate::suite::_sec_12_walk_back_fixture as walk_fixture;
use walk_fixture::{base_cut, publish_tape, words_fixture};

/// S1: the hole closes because somebody talked in it, both edges snap, and the account says both.
#[test]
fn sec_12_decisions_4_what_stays_out_of_the_models_hands_on_purpose_s1_the_words_reply_runs_the_whole_walk_back(
) {
    let stamped = stamped_pair();
    let walk = spoken_hole_walk();
    let before = suggest::close_holes(&stamped, &walk.talked, suggest::SEAM_MAX_SECONDS);
    let walked = suggest::walk_back_spans(&stamped, &walk);
    assert_eq!(
        walked.segs.len(),
        1,
        "the spoken hole was closed: {:?} ({} before closing)",
        walked.segs,
        before.len()
    );
    assert_eq!(
        walked.segs,
        vec![(5.0, 39.0)],
        "the mid-word start moved onto the word edge outside it, and the end past the last word edge moved back"
    );
    assert_eq!(
        walked.closed_len, 2,
        "`closed_len` counts the stretches LEFT after closing, not the holes shut: {walked:?}"
    );
    assert_eq!(
        walked.moved, 3,
        "the first stretch's two edges and the second's end moved onto word edges, and the count says so: {walked:?}"
    );
    // §4's "the page shows what it did".
    let said = suggest::walk_report(walked.closed_len, walked.moved);
    assert!(
        said.contains("2 stretch") && said.contains("3 edge(s) moved"),
        "{said}"
    );
    // The count is of edges.
    let one = suggest::walk_back_spans(&[(4.0, 39.5)], &walk);
    assert_eq!(one.segs, vec![(5.0, 39.0)]);
    assert_eq!(one.moved, 2, "both edges of the one stretch moved: {one:?}");
    // A walk that changes nothing says nothing (unlike `apply`'s unconditional §S3 line).
    let still = suggest::walk_back_spans(&[(5.0, 39.0)], &walk);
    assert_eq!(
        still.moved, 0,
        "edges already on candidates do not move: {still:?}"
    );
    assert_eq!(still.segs, vec![(5.0, 39.0)]);
}

/// Pulling the steps out of `apply` leaves the model arm unchanged: the audit gate and the clamp still run.
#[test]
fn sec_12_decisions_4_what_stays_out_of_the_models_hands_on_purpose_s1_apply_and_the_new_door_agree(
) {
    let stamped = stamped_pair();
    let walk = spoken_hole_walk();
    let applied = suggest::apply(&stamped, &[], &[], &walk);
    let walked = suggest::walk_back_spans(&stamped, &walk);
    assert_eq!(
        applied.segs, walked.segs,
        "one implementation of the walk: apply must land exactly what the new door computes"
    );
    // An empty walk is refused by `apply` alone (§1's fourth row), where the model can be told about it.
    let bare = suggest::apply(&stamped, &[], &[], &Walk::default());
    assert!(
        bare.segs.is_empty(),
        "a walk with no materialisation places nothing: {bare:?}"
    );
    assert!(
        bare.log[0].starts_with("!!!"),
        "and says why: {:?}",
        bare.log
    );
}

/// S2: the words door itself, on the live path `press_words` uses.
#[test]
fn sec_12_decisions_4_what_stays_out_of_the_models_hands_on_purpose_s2_the_words_door_lands_the_walked_cut_and_says_so(
) {
    static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            door_round(app);
            RAN.store(true, std::sync::atomic::Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the words-door round never ran inside activate"
    );
}

/// A real window: `run_words` lands its cut on the page, and libadwaita initialises only in `run_with_args`.
fn door_round(app: &adw::Application) {
    let f = words_fixture("door");
    let project = f.project.clone();
    let base = base_cut();
    publish_tape();
    let read = naivepost::cut_suggest_words_run::inputs(&f.tree, &project, &base);
    let plain = suggest::words_cut(&read.runs, &read.marks, &read.silences);
    // `close_holes` acts on the trimmed runs, so those must show the spoken gap.
    assert!(
        read.runs.len() > 1,
        "the base needs two filmed stretches for there to be a hole between them: {:?}",
        read.runs
    );
    let trimmed: Vec<(f64, f64)> = read.runs.iter().map(suggest::trim_run_to_words).collect();
    // The hole must be closed by the walk `walk_of` builds, not a hand-written table.
    let walk = naivepost::ui::cut_suggest_model_run::walk_of(&read);
    let closed = suggest::close_holes(&trimmed, &walk.talked, suggest::SEAM_MAX_SECONDS);
    assert!(
        closed.len() < trimmed.len(),
        "the envelope really puts a spoken hole between the trimmed runs: {trimmed:?} -> {closed:?}"
    );
    // A seam this rule may close: over the silence floor, under the seam maximum (as numbers, so a retune fails).
    let seam = trimmed[1].0 - trimmed[0].1;
    assert!(
        seam > naivepost::cut_wave_edges::SILENCE_MIN_SECONDS
            && seam < suggest::SEAM_MAX_SECONDS
            && seam < suggest::DEAD_AIR_MAX_SECONDS,
        "the seam is {seam}s: outside ({}, {}, {}) the walk would not close it",
        naivepost::cut_wave_edges::SILENCE_MIN_SECONDS,
        suggest::SEAM_MAX_SECONDS,
        suggest::DEAD_AIR_MAX_SECONDS
    );

    let window = ui::build_window(app, &f.project, "Prepare");
    window.present();
    ui::seed_review_cut(&base);
    cut_suggest_land::point_session_at(Some(f.tree.clone()));
    settle();
    publish_tape();
    let landed = naivepost::cut_suggest_words_run::run_words(&window, &f.tree, &project);
    settle();
    assert!(landed.wrote, "the words door wrote a cut: {landed:?}");
    assert_ne!(
        landed.cut.segs.len(),
        plain.segs.len(),
        "the walk-back changed what `words_cut` settled on: plain {:?} -> landed {:?}",
        plain.segs,
        landed.cut.segs
    );
    assert_eq!(
        ui::window_preview::newest_review_cut().segs,
        landed.cut.segs,
        "the page holds the walked cut, not the unwalked one"
    );
    assert!(
        landed.log.contains("walk-back:") && landed.log.contains("edge(s) moved"),
        "§4's 'the page shows what it did', in the line the door returns: {:?}",
        landed.log
    );
    cut_suggest_land::point_session_at(None);
    window.close();
}
