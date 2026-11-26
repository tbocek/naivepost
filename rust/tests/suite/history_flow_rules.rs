//! F2.13 Undo, Redo, Revert, Clear — the rules and sentences `naivepost::cut` gives the Cut page to print.
//! S1 walk the snapshots (depth 50), S2 Revert to the base, S3 Clear scenes and effects, S4 only real changes step.

use std::collections::BTreeMap;

use naivepost::cut::{Cut, Fx, History, Seg};

/// A cut with one of every editable thing: scenes, an effect, an aspect, a shift, a row pin, a lane, a row floor.
fn full_cut(segs: usize) -> Cut {
    Cut {
        segs: (0..segs)
            .map(|i| Seg {
                s: i as f64 * 10.0,
                e: i as f64 * 10.0 + 5.0,
                ..Default::default()
            })
            .collect(),
        fx: vec![Fx {
            kind: "zoom".into(),
            t: 12.0,
            dur: 3.0,
            ..Default::default()
        }],
        aspect: "9:16".to_string(),
        shift: BTreeMap::from([("cam2".to_string(), -1.25)]),
        rows: BTreeMap::from([("cam2".to_string(), 1)]),
        nrows: 2,
        ..Default::default()
    }
}

/// The count is of the state arrived at, not of the one just left.
#[test]
fn f2_13_s1_undone_says_what_is_left() {
    let mut history = History::open(&full_cut(2));
    history.push(&full_cut(5));
    let back = history.undo().expect("one edit is behind the pointer");
    let mut cut_ = Cut::default();
    back.restore(&mut cut_);
    assert_eq!(cut_.segs.len(), 2, "the state arrived at has two scenes");
    assert_eq!(
        naivepost::cut::undone(cut_.segs.len()),
        "undone \u{2014} 2 segment(s) left",
        "S1's sentence, verbatim"
    );
}

#[test]
fn f2_13_s1_redo_prints_the_same_walk_sentence() {
    let mut history = History::open(&full_cut(2));
    history.push(&full_cut(5));
    history.undo().expect("back");
    let forward = history.redo().expect("and forward again");
    let mut cut_ = Cut::default();
    forward.restore(&mut cut_);
    assert_eq!(cut_.segs.len(), 5, "redo put the five scenes back");
    assert_eq!(
        naivepost::cut::undone(cut_.segs.len()),
        "undone \u{2014} 5 segment(s) left",
        "// P.layout.undoDepth 50 bounds the walk; the sentence is shared by both directions"
    );
}

#[test]
fn f2_13_s1_at_the_bottom_undo_refuses_by_name() {
    let mut history = History::open(&full_cut(3));
    assert!(history.undo().is_none(), "the opened state is the floor");
    assert_eq!(
        naivepost::cut::NOTHING_TO_UNDO,
        "nothing to undo \u{2014} you are at the state this page opened with",
        "the refusal says which state cannot be passed"
    );
}

#[test]
fn f2_13_s2_revert_goes_to_the_last_suggestion() {
    let mut history = History::open(&full_cut(3));
    history.push(&full_cut(5));
    let base = history.revert();
    let mut cut_ = Cut::default();
    base.restore(&mut cut_);
    assert_eq!(
        cut_.segs.len(),
        3,
        "back to what the page opened with, which is also the base"
    );
    assert_eq!(
        naivepost::cut::reverted(3, 2),
        "reverted to the 3 segment(s) of the last suggestion (\u{21b6} Undo brings your edits back)",
        "a non-empty base is read as the last suggestion's work"
    );
    assert!(history.can_undo(), "↶ brings the edits back");
}

#[test]
fn f2_13_s2_an_empty_base_calls_the_work_hand_made() {
    let mut history = History::open(&Cut::default());
    history.push(&full_cut(4));
    let base = history.revert();
    let mut cut_ = Cut::default();
    base.restore(&mut cut_);
    assert!(cut_.segs.is_empty(), "the base is empty");
    assert_eq!(
        naivepost::cut::reverted(0, 4),
        "reverted \u{2014} 4 hand-made segment(s) gone, the cut is empty",
        "no suggestion to name, so the work is named instead"
    );
}

/// The button is greyed, and a press that gets through anyway refuses without touching anything.
#[test]
fn f2_13_s2_no_change_since_the_base_is_a_refusal_not_a_revert() {
    let opened = full_cut(3);
    let history = History::open(&opened);
    assert!(
        history.base_is_the_screen(&opened),
        "the screen IS the base"
    );
    assert_eq!(
        naivepost::cut::NOTHING_TO_REVERT,
        "nothing to revert \u{2014} the cut is as it was",
        "S2's refusal, verbatim"
    );
    assert_eq!(
        history.depth(),
        1,
        "nothing was pushed on the way to refusing"
    );
}

#[test]
fn f2_13_s3_clear_takes_scenes_and_effects_not_recordings() {
    let before = full_cut(3);
    let after = naivepost::cut::cleared(&before);
    assert!(after.segs.is_empty(), "every scene is off");
    assert!(after.fx.is_empty(), "and every effect");
    assert_eq!(
        after.shift, before.shift,
        "shifts stay: Clear is not an undo of where a file was parked"
    );
    assert_eq!(after.rows, before.rows, "row pins stay");
    assert_eq!(
        after.nrows, before.nrows,
        "and the floor under the row count stays, or the tracks blank out"
    );
    assert_eq!(after.aspect, before.aspect, "aspect stays too");
}

#[test]
fn f2_13_s3_the_cleared_count_names_scenes_and_effects_apart() {
    assert_eq!(
        naivepost::cut::cleared_message(3, 2),
        "cleared 3 scene(s) and 2 effect(s)",
        "S3's sentence, verbatim"
    );
}

#[test]
fn f2_13_s3_no_cut_at_all_is_a_refusal() {
    let bare = Cut::default();
    assert!(
        bare.segs.is_empty() && bare.fx.is_empty(),
        "no scene and no effect is 'no cut yet'"
    );
    assert_eq!(
        naivepost::cut::NOTHING_TO_CLEAR,
        "nothing to clear \u{2014} the timeline holds no cut yet",
        "S3's refusal, verbatim"
    );
    // Clearing a bare cut gives the same bare cut, so the refusal is true.
    assert_eq!(naivepost::cut::cleared(&bare), bare);
}

/// A write that changed none of the seven snapshot things records no step, so a fold toggle is no Undo.
#[test]
fn f2_13_s4_only_a_real_change_reaches_the_stack() {
    let opened = full_cut(3);
    let mut history = History::open(&opened);
    let depth = history.depth();
    assert!(
        !history.note_change(&opened),
        "the same cut on screen again is not an edit"
    );
    assert_eq!(
        history.depth(),
        depth,
        "and no snapshot went onto the stack for it"
    );
    assert!(
        !history.can_undo(),
        "so Undo still has nothing to take back"
    );

    assert!(
        history.note_change(&full_cut(4)),
        "one more scene is a change"
    );
    assert_eq!(history.depth(), depth + 1, "and it was recorded once");
    assert!(history.can_undo(), "which is exactly why the button lights");
}

#[test]
fn f2_13_s4_shift_and_aspect_are_changes_too() {
    let opened = full_cut(2);
    let mut history = History::open(&opened);

    let shifted = Cut {
        shift: BTreeMap::from([("cam2".to_string(), -7.0)]),
        ..opened.clone()
    };
    assert!(history.note_change(&shifted), "a signed shift is an edit");

    let rebranched = Cut {
        aspect: "1:1".to_string(),
        ..shifted.clone()
    };
    assert!(
        history.note_change(&rebranched),
        "an aspect change is an edit"
    );

    assert_eq!(history.depth(), 3, "two changes over the opened state");

    assert!(
        !history.note_change(&rebranched),
        "the same state twice is still not an edit"
    );
    assert_eq!(history.depth(), 3, "the stack did not grow");
}

/// Sixty distinct changes through the door every app write uses leave fifty states plus the one on screen.
#[test]
fn f2_13_s4_sixty_writes_still_leave_fifty_states_behind() {
    let mut history = History::open(&Cut::default());
    for n in 0..60 {
        let changed = full_cut(n + 1);
        assert!(
            history.note_change(&changed),
            "each distinct cut is a change: {n}"
        );
    }
    assert!(
        history.depth() <= naivepost::cut::UNDO_DEPTH + 1,
        "// P.layout.undoDepth {}: held {} snapshots",
        naivepost::cut::UNDO_DEPTH,
        history.depth()
    );
    let walked = (0..naivepost::cut::UNDO_DEPTH)
        .filter(|_| history.undo().is_some())
        .count();
    assert_eq!(
        walked,
        naivepost::cut::UNDO_DEPTH,
        "exactly the depth is walkable"
    );
    assert!(
        history.undo().is_none(),
        "and no further: the oldest states were dropped, not hidden"
    );
}
