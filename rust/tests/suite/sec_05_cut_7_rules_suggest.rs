//! §05-cut §7 bullet 6, "Suggest replaces the footage half and the effects, keeps inserts, and sets the base",
//! through the landing door; no window, since `suggested_cut` reads the cut it lands onto from its argument.

use crate::common;
use common::fx;
use naivepost::cut::{self, Cut, Seg};
use naivepost::layout;
use naivepost::suggest::Applied;
use naivepost::ui::cut_suggest_land;

fn seg(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        cam: 0,
        ..Default::default()
    }
}

/// A hand-placed card: `ins` names its file, which is what makes it not footage (§7: "inserts are files").
fn card(s: f64, e: f64, file: &str) -> Seg {
    Seg {
        s,
        e,
        ins: file.into(),
        ..Default::default()
    }
}

/// Two footage scenes, one card between them, and a zoom placed against those seconds.
fn cut_before() -> Cut {
    Cut {
        segs: vec![
            seg(0.0, 10.0),
            card(10.0, 12.0, "title.png"),
            seg(12.0, 30.0),
        ],
        fx: vec![fx("zoom", 2.0, 3.0)],
        ..Default::default()
    }
}

#[test]
fn sec_05_cut_7_rules_s6_a_resuggest_keeps_the_cards_and_moves_the_base() {
    let before = cut_before();
    // The answer shares no seconds with the old footage and keeps no inserts: the card must survive from `before`.
    let answer = Applied {
        segs: vec![(40.0, 55.0), (60.0, 71.5)],
        kept_inserts: Vec::new(),
        effects: vec![fx("speed", 41.0, 2.0)],
        log: Vec::new(),
    };

    let landed = cut_suggest_land::suggested_cut(&before, &answer);

    let cards: Vec<&Seg> = landed.segs.iter().filter(|s| !s.ins.is_empty()).collect();
    assert_eq!(
        cards,
        vec![&card(10.0, 12.0, "title.png")],
        "§7's `keeps inserts`: the hand card survives a re-suggest exactly as it was — {:?}",
        landed.segs
    );

    let footage: Vec<(f64, f64)> = landed
        .segs
        .iter()
        .filter(|s| s.ins.is_empty())
        .map(|s| (s.s, s.e))
        .collect();
    assert_eq!(
        footage,
        vec![(40.0, 55.0), (60.0, 71.5)],
        "§7's `replaces the footage half`: every suggested scene is present, in order — {footage:?}"
    );

    for old in [(0.0, 10.0), (12.0, 30.0)] {
        assert!(
            !footage.contains(&old),
            "the scene the model did not choose is gone from the footage half: {old:?} still in {footage:?}"
        );
    }

    // `keep_inserts` sorts, so the card sits between its scenes rather than after them.
    let starts: Vec<f64> = landed.segs.iter().map(|s| s.s).collect();
    let mut sorted = starts.clone();
    sorted.sort_by(f64::total_cmp);
    assert_eq!(
        starts, sorted,
        "the landed list stays in time order: {starts:?}"
    );

    assert_eq!(
        landed.fx, answer.effects,
        "§7's `and the effects`: the suggestion's decorations replace the ones placed against scenes that \
         are no longer kept"
    );

    // "sets the base": Revert returns the suggestion and drops a hand edit made after it.
    let mut history = cut::History::open(&before);
    history.note_change(&before);
    history.suggested(&landed);
    let back = history.revert();
    assert_eq!(
        back.segs, landed.segs,
        "Revert lands on the suggestion's segments"
    );
    assert_eq!(back.fx, landed.fx, "…with the suggestion's effects");
    assert!(
        history.base_is_the_screen(&landed),
        "the base IS the last suggestion (§2), so the page says `nothing to revert` right after one"
    );
    assert!(
        !history.base_is_the_screen(&before),
        "and the pre-suggestion cut is no longer the base: {:?}",
        before.segs
    );
}

/// The `Applied` a no-model words cut hands the same door: spans only, no kept inserts and no effects.
fn plain_answer(spans: &[(f64, f64)]) -> Applied {
    Applied {
        segs: spans.to_vec(),
        kept_inserts: Vec::new(),
        effects: Vec::new(),
        log: Vec::new(),
    }
}

/// §7's last clause, "the page is rebuilt only when Prepare's output changed", on `cut_rebuild`'s identity.
#[test]
fn sec_05_cut_7_rules_s8_the_page_rebuilds_only_when_prepare_output_changed() {
    use naivepost::ui::cut_rebuild;

    let tree = session_tree();
    // No output yet: the first look is a change, the next is not, so an unprepared project does not rebuild each beat.
    cut_rebuild::forget();
    assert!(
        cut_rebuild::fingerprint(&tree).is_none(),
        "no session.tsv means no fingerprint: {:?}",
        tree.session_tsv()
    );
    assert!(
        cut_rebuild::output_changed(&tree),
        "absent output counts as changed once"
    );
    assert!(
        !cut_rebuild::output_changed(&tree),
        "and unchanged after that — nothing has appeared"
    );

    write_session(&tree, b"t\tfile\n0.0\tcam0.mp4\n");
    assert!(
        cut_rebuild::output_changed(&tree),
        "output appeared, so the rows must be laid out again"
    );
    assert!(
        !cut_rebuild::output_changed(&tree),
        "the same bytes again are not a change: re-probing every footage file for nothing"
    );

    // A same-size rewrite needs the mtime, so this appends rather than relying on a clock tick.
    write_session(&tree, b"t\tfile\n0.0\tcam0.mp4\n12.5\tmic.wav\n");
    assert!(
        cut_rebuild::output_changed(&tree),
        "a longer session.tsv is a new output: {:?}",
        cut_rebuild::fingerprint(&tree)
    );
    assert!(!cut_rebuild::output_changed(&tree), "and it settles again");

    std::fs::remove_file(tree.session_tsv()).expect("session.tsv removed");
    assert!(
        cut_rebuild::output_changed(&tree),
        "output disappearing is not 'unchanged'"
    );
    assert!(
        !cut_rebuild::output_changed(&tree),
        "back to steady absence"
    );

    // Opening another folder forgets everything, so a byte-identical file elsewhere still rebuilds.
    write_session(&tree, b"t\tfile\n0.0\tcam0.mp4\n");
    assert!(cut_rebuild::output_changed(&tree), "it came back");
    assert!(!cut_rebuild::output_changed(&tree), "steady");
    cut_rebuild::forget();
    assert!(
        cut_rebuild::output_changed(&tree),
        "after a folder is taken over, the same bytes count as new output"
    );
}

fn session_tree() -> layout::Tree {
    let root = std::env::temp_dir().join(format!("np-rebuild-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root");
    layout::Tree::new(naivepost::startup::session_dir(&root)).expect("a .naivepost folder")
}

/// Put bytes at Prepare's own output path, creating `transcript/` the way the writer does.
fn write_session(tree: &layout::Tree, bytes: &[u8]) {
    let path = tree.session_tsv();
    std::fs::create_dir_all(path.parent().expect("transcript/")).expect("transcript dir");
    std::fs::write(&path, bytes).expect("session.tsv written");
}

#[test]
fn sec_05_cut_7_rules_s6_b_a_words_cut_carries_the_cards_too() {
    // §S2a's words cut goes through the same door with no inserts and no effects: it replaces the effects too.
    let before = cut_before();
    let landed = cut_suggest_land::suggested_cut(&before, &plain_answer(&[(1.0, 9.0)]));
    assert!(
        landed.segs.iter().any(|s| s.ins == "title.png"),
        "the card survives a words cut as it survives a model one: {:?}",
        landed.segs
    );
    assert_eq!(
        landed
            .segs
            .iter()
            .filter(|s| s.ins.is_empty())
            .map(|s| (s.s, s.e))
            .collect::<Vec<_>>(),
        vec![(1.0, 9.0)],
        "the words cut's spans are the whole footage half"
    );
    assert!(
        landed.fx.is_empty(),
        "effects go with the footage half even when the proposal names none: {:?}",
        landed.fx
    );
}
