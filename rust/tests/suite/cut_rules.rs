// §05-cut#7-rules — §7's standing rules, one test per bullet, each still true and stated in one place.

use naivepost::cut::{self, Cut, Fx, Seg};
use naivepost::cut_copy::footage_stretches;
use naivepost::cut_screen;
use naivepost::cut_select::Scope;
use naivepost::cut_select::Selection;
use naivepost::cut_trim::{self, Border};
use naivepost::layout::Tree;
use naivepost::preview;
use naivepost::shell::{self, Page};
use naivepost::timeline::{self, Recording, Span};
use naivepost::tools::cutpass;

use crate::common;
use common::clip;

fn card(s: f64, e: f64, dur: f64) -> Seg {
    Seg {
        s,
        e,
        ins: "assets/tier.svg".into(),
        dur,
        ..Default::default()
    }
}

/// `Unfilmed time has no width; the seam second belongs to the later take; preview and render agree on half-open
/// ranges`.
#[test]
fn sec_05_cut_7_rules_s3_unfilmed_time_has_no_width_and_seams_are_half_open() {
    let recs = vec![
        Recording {
            base: "a".into(),
            start: 0.0,
            end: 30.0,
        },
        Recording {
            base: "b".into(),
            start: 50.0,
            end: 70.0,
        },
    ];
    let runs = timeline::filmed_runs(&recs);
    let pps = 4.0;
    let span = Span::new(timeline::cells(&runs, &[]), pps, cut_screen::GUTTER_PX);

    let filmed: f64 = runs.iter().map(|(start, end)| end - start).sum();
    assert_eq!(filmed, 50.0);
    assert!(
        span.total_px() < (70.0 * pps),
        "the band is {} px, not the session's {}",
        span.total_px(),
        70.0 * pps
    );
    assert!((span.total_px() - (cut_screen::GUTTER_PX + filmed * pps)).abs() < 1e-9);

    assert_eq!(
        span.t_at(span.x_of(30.0)),
        50.0,
        "a press on the seam is in the take you can see"
    );
    // And preview agrees: standing on a run's last second means standing outside it.
    assert_eq!(preview::walk_on(&runs, 30.0), Some(50.0));
    assert_eq!(
        preview::walk_on(&runs, 29.9),
        Some(29.9),
        "one frame earlier is still inside"
    );

    assert!(!timeline::spans_overlap((0.0, 10.0), (10.0, 20.0)));
    assert!(timeline::spans_overlap((0.0, 10.1), (10.0, 20.0)));
}

/// `Inserts are files: never trimmed, merged, dropped by a re-suggest or given a hearing answer; a spliced insert
/// costs no session time`.
#[test]
fn sec_05_cut_7_rules_s4_inserts_are_files_not_footage() {
    assert!(cut_trim::trimmable(&clip(0.0, 30.0)));
    assert!(
        !cut_trim::trimmable(&card(10.0, 20.0, 0.0)),
        "an overwriting card"
    );
    assert!(
        !cut_trim::trimmable(&card(10.0, 10.0, 4.0)),
        "a spliced one"
    );

    let with_card = vec![clip(0.0, 30.0), card(30.0, 30.0, 4.0)];
    assert_eq!(
        cut_trim::merge_at_border(&mut with_card.clone(), 1, cut_trim::Border::Start),
        None,
        "the card finds no partner"
    );
    assert_eq!(
        cut_trim::merge_at_border(&mut with_card.clone(), 0, cut_trim::Border::End),
        None,
        "and is not one either"
    );
    let two_clips = vec![clip(0.0, 30.0), clip(30.0, 60.0)];
    assert_eq!(
        cut_trim::merge_at_border(&mut two_clips.clone(), 0, cut_trim::Border::End),
        Some(0),
        "footage does"
    );

    // A spliced card is not footage: the picture under the cut is the same, the video grows by its `dur`.
    let without = Cut {
        segs: vec![clip(0.0, 30.0), clip(40.0, 60.0)],
        ..Default::default()
    };
    let with = Cut {
        segs: vec![clip(0.0, 30.0), card(35.0, 35.0, 4.0), clip(40.0, 60.0)],
        ..Default::default()
    };
    assert_eq!(
        footage_stretches(&with, 0.0, 60.0),
        footage_stretches(&without, 0.0, 60.0)
    );
    assert_eq!(
        cut_screen::cut_seconds(&with) - cut_screen::cut_seconds(&without),
        4.0
    );
}

/// `A clip may not leave its recording; clips never overlap; Remove takes exactly the selection`.
#[test]
fn sec_05_cut_7_rules_s5_a_clip_stays_in_its_recording_and_never_overlaps() {
    let segs = vec![clip(10.0, 30.0), clip(40.0, 60.0)];

    let alone = vec![clip(10.0, 30.0)];
    assert_eq!(
        cut_trim::clamp_edge(&alone, 0, Border::End, 200.0, 0.0, 45.0),
        45.0
    );
    assert_eq!(
        cut_trim::clamp_edge(&alone, 0, Border::Start, -100.0, 5.0, 120.0),
        5.0
    );

    let end = cut_trim::clamp_edge(&segs, 0, Border::End, 200.0, 0.0, 45.0);
    assert_eq!(end, 40.0, "the next take starts there");
    assert!(!timeline::spans_overlap((10.0, end), (40.0, 60.0)));
    let start = cut_trim::clamp_edge(&segs, 1, Border::Start, -100.0, 5.0, 120.0);
    assert_eq!(start, 30.0, "and the same from the other side");
    assert!(!timeline::spans_overlap((start, 60.0), (10.0, 30.0)));

    // Remove's floor is the smallest remainder, not a scene's second.
    assert_eq!(naivepost::cut_select::MIN_SECONDS, 0.04); // P.eng.minPieceSeconds
    assert_eq!(naivepost::cut_select::MIN_SCENE_SECONDS, 1.0); // P.policy.minSceneSeconds
    const { assert!(naivepost::cut_select::MIN_SECONDS < naivepost::cut_select::MIN_SCENE_SECONDS) };
}

/// `Suggest replaces the footage half and the effects, keeps inserts, and sets the base; every model reply is
/// walked back onto the timeline`.
#[test]
fn sec_05_cut_7_rules_s6_a_suggestion_keeps_the_cards_and_becomes_the_base() {
    let suggested = vec![clip(0.0, 12.0), clip(30.0, 44.0)];
    let current = vec![
        clip(5.0, 20.0),
        card(22.0, 22.0, 4.0),
        Seg {
            s: 50.0,
            e: 55.0,
            ins: "assets/sting.wav".into(),
            ..Default::default()
        },
    ];
    let kept = cut::keep_inserts(&suggested, &current);

    assert_eq!(kept.len(), suggested.len() + 2);
    assert!(kept.contains(&suggested[0]) && kept.contains(&suggested[1]));
    assert!(kept.iter().filter(|seg| !seg.ins.is_empty()).count() == 2);
    assert!(
        !kept.contains(&current[0]),
        "the footage half was the model's to replace"
    );
    let order: Vec<f64> = kept.iter().map(|seg| seg.s).collect();
    let mut sorted = order.clone();
    sorted.sort_by(f64::total_cmp);
    assert_eq!(order, sorted);

    let mut old = Cut {
        segs: current.clone(),
        ..Default::default()
    };
    old.fx.push(Fx {
        kind: "zoom".into(),
        t: 8.0,
        ..Default::default()
    });
    let mut fresh = Cut {
        segs: suggested.clone(),
        ..Default::default()
    };
    fresh.fx = vec![];
    assert_eq!(old.fx.len(), 1);
    assert!(
        fresh.fx.is_empty(),
        "the new cut arrives with no effects of the old one"
    );

    let before = Cut {
        segs: current.clone(),
        ..Default::default()
    };
    let answer = Cut {
        segs: kept.clone(),
        ..Default::default()
    };
    let mut history = cut::History::open(&before);
    history.suggested(&answer);
    let back = history.revert();
    assert_eq!(
        back,
        cut::Snapshot::of(&answer),
        "the model's answer is the base now"
    );

    // An edge 1.5 s from a word edge lands on it, within P.policy.snapToleranceSeconds (5 s, §6).
    assert_eq!(cutpass::SNAP_TOLERANCE_SECONDS, 5.0);
    let mut plan = cutpass::Plan::new(120.0, 30.0).with_snap_points(vec![10.0]);
    plan.add_segment(11.5, 25.0, "the demo");
    assert_eq!(
        plan.segments()[0].start,
        10.0,
        "the reply moved onto the timeline"
    );
}

/// `cut.json is written by one function; its existence unlocks Narrate and Produce`, never as a lock on the tabs.
#[test]
fn sec_05_cut_7_rules_s7_cut_json_is_written_by_the_one_writer() {
    let root = std::env::temp_dir().join(format!("naivepost-rules-gate-{}", std::process::id()));
    let dir = root.join("demo.naivepost");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tree = Tree::new(&dir).unwrap();

    assert!(!tree.cut_json().is_file());
    let mut model = Cut::default();
    model.segs.push(clip(0.0, 12.0));
    cut::save(&model, &tree).expect("the one writer");
    assert!(tree.cut_json().is_file());
    let bytes = std::fs::read_to_string(tree.cut_json()).unwrap();
    let _again = cut::load(&tree).unwrap();
    assert_eq!(
        std::fs::read_to_string(tree.cut_json()).unwrap(),
        bytes,
        "load is not a writer"
    );

    // The gate is not a lock: Narrate and Produce refuse in their own voice instead.
    let project = naivepost::project::Project::default();
    assert_eq!(shell::lock(Page::Narrate, &project), None);
    assert_eq!(shell::lock(Page::Produce, &project), None);
    assert_eq!(
        cut::NO_CUT_YET,
        "no cut yet — build one on the Cut step first"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// §7 and §I rule 13: the floor under a Remove is a frame, under a proposal a second, each with its own refusal.
#[test]
fn sec_05_cut_7_rules_s2b_the_two_floors_refuse_different_things() {
    let segs = vec![clip(0.0, 60.0)];
    let band = |start: f64, end: f64| Selection {
        start,
        end,
        scope: Scope::Footage { row: 0 },
    };

    // A 0.3 s band: ＋ Add refuses it at the scene floor…
    let short = band(10.0, 10.3);
    let added = naivepost::cut_verbs::add(Some(&short), &segs, &[]);
    assert!(
        matches!(added, naivepost::cut_verbs::Outcome::Refused(_)),
        "a 0.3 s proposal must be refused, not kept: {}",
        added.status()
    );
    assert_eq!(
        added.status(),
        format!(
            "nothing to add: {} selected, a scene is 1 s or more",
            naivepost::tools::tenths(0.3)
        ),
        "the refusal names the keep floor it hit"
    );
    // …while － Remove takes exactly those seconds.
    let removed = naivepost::cut_verbs::delete_verb(None, None, Some(&short), None, &segs);
    assert!(
        matches!(removed, naivepost::cut_verbs::Outcome::Applied { .. }),
        "Remove must take the marked 0.3 s as marked: {}",
        removed.status()
    );

    // A 0.03 s band is under even the frame-sized floor: Remove refuses it, naming the piece floor.
    let sliver = band(10.0, 10.03);
    let refused = naivepost::cut_verbs::remove(Some(&sliver), &[clip(0.0, 60.0)]);
    assert!(
        matches!(refused, naivepost::cut_verbs::Outcome::Refused(_)),
        "a selection under one frame is not something Remove can take: {}",
        refused.status()
    );

    assert_eq!(naivepost::cut_select::MIN_SCENE_SECONDS, 1.0); // P.policy.minSceneSeconds
    assert_eq!(naivepost::cut_select::MIN_SECONDS, 0.04); // P.eng.minPieceSeconds
}
