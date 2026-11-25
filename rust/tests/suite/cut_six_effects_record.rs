// §06-effects#1-record — the effect record's field table (spec/06-effects.md §1): each kind reads exactly its own
// fields, plus the readings the table states outright and the legacy spellings its last paragraph settles.

use naivepost::cut::{EffectKind, Fx};
use naivepost::fx_record as rec;

const KINDS: [EffectKind; 6] = [
    EffectKind::Zoom,
    EffectKind::Speed,
    EffectKind::Text,
    EffectKind::Svg,
    EffectKind::Volume,
    EffectKind::Label,
];

/// Every row of §1's table except `t`, which needs no row.
const FIELDS: [rec::Field; 15] = [
    rec::Field::Dur,
    rec::Field::Trans,
    rec::Field::Tout,
    rec::Field::Ease,
    rec::Field::Cx,
    rec::Field::Cy,
    rec::Field::Hf,
    rec::Field::Wf,
    rec::Field::Stay,
    rec::Field::Rate,
    rec::Field::Snd,
    rec::Field::Gain,
    rec::Field::Words,
    rec::Field::Source,
    rec::Field::Cam,
];

fn fx(kind: &str, t: f64) -> Fx {
    Fx {
        kind: kind.into(),
        t,
        ..Default::default()
    }
}

/// The first row: `t, dur` for all six kinds, `dur` being the whole bar including the fades.
#[test]
fn sec_06_effects_1_record_s1_time_and_length() {
    for kind in KINDS {
        assert!(rec::uses(kind, rec::Field::Dur), "{kind:?} has a length");
    }
    let glide = Fx {
        kind: "zoom".into(),
        t: 30.0,
        dur: 5.0,
        trans: 1.0,
        tout: 2.0,
        ..Default::default()
    };
    assert_eq!(glide.spans(), (30.0, 35.0));
    let hard = Fx {
        kind: "label".into(),
        t: 4.0,
        dur: 2.0,
        ..Default::default()
    };
    assert_eq!(hard.spans(), (4.0, 6.0), "a label has a length too");
    assert_eq!(fx("label", 9.0).spans(), (9.0, 9.0));
}

/// `stay`: pull back (false) or reframe until the next zoom (true), on a zoom only.
#[test]
fn sec_06_effects_1_record_s4_stay() {
    for kind in KINDS {
        assert_eq!(
            rec::uses(kind, rec::Field::Stay),
            matches!(kind, EffectKind::Zoom),
            "{kind:?}"
        );
    }
    assert!(!fx("zoom", 3.0).stay);
    assert!(
        Fx {
            stay: true,
            ..fx("zoom", 3.0)
        }
        .stay
    );
}

/// `text / src`: a caption's words and a label's name share one key; an svg's file has its own.
#[test]
fn sec_06_effects_1_record_s7_words_and_drawing() {
    use rec::Field;
    for kind in KINDS {
        let wordy = matches!(kind, EffectKind::Text | EffectKind::Label);
        assert_eq!(rec::uses(kind, Field::Words), wordy, "{kind:?}");
        assert_eq!(
            rec::uses(kind, Field::Source),
            matches!(kind, EffectKind::Svg),
            "{kind:?}"
        );
    }

    let caption = Fx {
        text: "the reveal".into(),
        ..fx("text", 2.0)
    };
    let marked = Fx {
        text: "boss fight".into(),
        ..fx("label", 40.0)
    };
    assert_eq!(caption.text.as_str(), "the reveal");
    assert_eq!(marked.text.as_str(), "boss fight");
    let lookalike = Fx {
        text: "assets/tier.svg".into(),
        ..fx("text", 2.0)
    };
    assert_eq!(lookalike.text.as_str(), "assets/tier.svg");
    assert_eq!(
        lookalike.src.as_str(),
        "",
        "and it is not the drawing's file"
    );
    let drawn = Fx {
        src: "assets/tier.svg".into(),
        ..fx("svg", 2.0)
    };
    assert_eq!(drawn.src.as_str(), "assets/tier.svg");
}

#[test]
fn sec_06_effects_1_record_s9_a_volume_rides_the_whole_bed() {
    let bed = Fx {
        dur: 2.0,
        gain: 0.5,
        ..fx("volume", 6.0)
    };
    assert!(rec::rides_whole_bed(&bed), "a volume is the whole bed");
    assert!(!rec::rides_whole_bed(&fx("text", 6.0)));
}

/// Six kinds by fifteen rows (the two ends of `trans, tout, ease` and of `rate, snd` are one answer each).
#[test]
fn sec_06_effects_1_record_s11_the_table_has_no_other_answers() {
    let expected: [(EffectKind, &[rec::Field]); 6] = [
        (
            EffectKind::Zoom,
            &[
                rec::Field::Dur,
                rec::Field::Trans,
                rec::Field::Tout,
                rec::Field::Ease,
                rec::Field::Cx,
                rec::Field::Cy,
                rec::Field::Hf,
                rec::Field::Stay,
                rec::Field::Cam,
            ],
        ),
        (
            EffectKind::Speed,
            &[
                rec::Field::Dur,
                rec::Field::Trans,
                rec::Field::Tout,
                rec::Field::Ease,
                rec::Field::Rate,
                rec::Field::Snd,
            ],
        ),
        (
            EffectKind::Text,
            &[
                rec::Field::Dur,
                rec::Field::Trans,
                rec::Field::Tout,
                rec::Field::Ease,
                rec::Field::Cx,
                rec::Field::Cy,
                rec::Field::Hf,
                rec::Field::Wf,
                rec::Field::Words,
            ],
        ),
        (
            EffectKind::Svg,
            &[
                rec::Field::Dur,
                rec::Field::Trans,
                rec::Field::Tout,
                rec::Field::Ease,
                rec::Field::Cx,
                rec::Field::Cy,
                rec::Field::Hf,
                rec::Field::Wf,
                rec::Field::Source,
            ],
        ),
        (
            EffectKind::Volume,
            &[
                rec::Field::Dur,
                rec::Field::Trans,
                rec::Field::Tout,
                rec::Field::Ease,
                rec::Field::Gain,
            ],
        ),
        (EffectKind::Label, &[rec::Field::Dur, rec::Field::Words]),
    ];
    for (kind, read) in expected {
        for field in FIELDS {
            assert_eq!(
                rec::uses(kind, field),
                read.contains(&field),
                "{kind:?} / {field:?}"
            );
        }
    }
    // A `–` row is only "never read": a file may carry the key and this build keeps it untouched.
    let odd = Fx {
        kind: "label".into(),
        t: 1.0,
        gain: 3.0,
        cx: Some(0.4),
        ..Default::default()
    };
    assert_eq!(
        odd.gain, 3.0,
        "a field the kind does not read is still kept"
    );
    assert_eq!(odd.effect_kind(), Some(EffectKind::Label));
}
