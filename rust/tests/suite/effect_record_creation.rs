// §06-effects §1 record: a new effect carries exactly its kind's columns, nothing beyond time, length and kind.

use naivepost::cut::{self, EffectKind, Fx};
use naivepost::fx_record as rec;
use naivepost::layout::Tree;

const KINDS: [EffectKind; 6] = [
    EffectKind::Zoom,
    EffectKind::Speed,
    EffectKind::Text,
    EffectKind::Svg,
    EffectKind::Volume,
    EffectKind::Label,
];

/// A throwaway project with one hand-written cut file, so legacy spellings go through `cut::load`'s migration.
fn with_cut(tag: &str, text: &str) -> (std::path::PathBuf, Tree) {
    let root = std::env::temp_dir().join(format!(
        "naivepost-fxrec-create-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    std::fs::write(dir.join("cut/cut.json"), text).unwrap();
    (root, Tree::new(&dir).unwrap())
}

#[test]
fn sec_06_effects_1_record_s16_the_six_kinds_spell_their_way_back() {
    for kind in KINDS {
        let made = rec::blank(kind, 0.0, 1.0);
        // `EffectKind::parse` is private, so the round trip goes through `effect_kind`.
        assert_eq!(
            made.effect_kind(),
            Some(kind),
            "{} round-trips through the record's own kind reader",
            made.kind
        );
    }
    // Never written as "stop": a stop is a rate of nought on a speed.
    let speed = rec::blank(EffectKind::Speed, 0.0, 1.0);
    assert_eq!(speed.kind, "speed");
    let stop_like = Fx {
        kind: "stop".into(),
        t: 0.0,
        dur: 1.0,
        ..Default::default()
    };
    assert_eq!(stop_like.effect_kind(), Some(EffectKind::Speed));
    assert_ne!(speed.kind, "stop");
}

#[test]
fn sec_06_effects_1_record_s17_an_old_record_still_reads_after_the_new_one() {
    let fresh = rec::blank(EffectKind::Zoom, 30.0, 4.0);
    let fresh_json = serde_json::to_string(&fresh).unwrap();
    let text = format!(
        "{{\"segs\": [], \"fx\": [{{\"kind\": \"view\", \"t\": 4.0, \"dur\": 2.0, \"mute\": true}}, {fresh_json}]}}"
    );
    let (_root, tree) = with_cut("legacy", &text);
    let loaded = cut::load(&tree).expect("the cut loads");
    assert_eq!(loaded.fx.len(), 2);

    let old = &loaded.fx[0];
    assert_eq!(
        old.effect_kind(),
        Some(EffectKind::Zoom),
        "`view` became a zoom"
    );
    assert_eq!(old.snd, "mute", "`mute` became the sound answer");
    assert!(
        !old.mute,
        "and the legacy flag is cleared on the way through"
    );

    let now = &loaded.fx[1];
    assert_eq!(
        *now, fresh,
        "the record written today reads back byte-for-byte the same thing"
    );
}
