//! P.machine.maxProposedEffects (§10): the cap on effects per cut reply; a speed is exempt (05-cut#8).

use crate::common;
use crate::common::params;
use common::fx;
use naivepost::cut::EffectKind;
use naivepost::cut_effects_pass as pass;
use naivepost::cut_suggest;

/// The one catalogue row for `id`, across every section.
fn row(id: &str) -> params::Param {
    let mut found = params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .chain(crate::common::params_narrate::rows())
        .chain(params::produce())
        .filter(|row| row.id == id)
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "{id} catalogued {} times", found.len());
    found.pop().unwrap()
}

#[test]
fn p_machine_maxproposedeffects_s1_the_cap_is_a_thousand() {
    assert_eq!(pass::MAX_PROPOSED_EFFECTS, 1000);
    // Inclusive: the cap means "<= cap".
    assert!(pass::effect_cap_allows(pass::MAX_PROPOSED_EFFECTS));
    assert!(!pass::effect_cap_allows(pass::MAX_PROPOSED_EFFECTS + 1));
    assert!(pass::effect_cap_allows(0));
}

#[test]
fn p_machine_maxproposedeffects_s2_a_whole_segment_rate_is_exempt() {
    assert_eq!(pass::counts_against_effect_cap(EffectKind::Speed), 0);
    for kind in [
        EffectKind::Zoom,
        EffectKind::Text,
        EffectKind::Svg,
        EffectKind::Volume,
        EffectKind::Label,
    ] {
        assert_eq!(pass::counts_against_effect_cap(kind), 1, "{kind:?}");
    }
    for kind in [
        EffectKind::Zoom,
        EffectKind::Speed,
        EffectKind::Text,
        EffectKind::Svg,
        EffectKind::Volume,
        EffectKind::Label,
    ] {
        let expected = if cut_suggest::is_speed_effect(kind) {
            0
        } else {
            1
        };
        assert_eq!(pass::counts_against_effect_cap(kind), expected, "{kind:?}");
    }
}

#[test]
fn p_machine_maxproposedeffects_s3_the_count_ignores_exempt_kinds() {
    let mixed = vec![
        fx("speed", 1.0, 4.0),
        fx("zoom", 2.0, 3.0),
        fx("text", 3.0, 3.0),
        fx("volume", 4.0, 3.0),
        fx("label", 5.0, 0.0),
    ];
    assert_eq!(
        pass::proposed_effect_count(&mixed),
        4,
        "the speed cost nothing"
    );

    let all_speeds = vec![fx("speed", 1.0, 4.0), fx("speed", 6.0, 2.0)];
    assert_eq!(pass::proposed_effect_count(&all_speeds), 0);

    assert_eq!(pass::proposed_effect_count(&[]), 0);

    // An unrecognised kind is charged: a cap that cannot see a kind is no cap.
    let unknown = vec![fx("blur", 1.0, 3.0)];
    assert_eq!(pass::proposed_effect_count(&unknown), 1);
    assert!(unknown[0].effect_kind().is_none());
}

#[test]
fn p_machine_maxproposedeffects_s4_a_normal_reply_passes_and_a_runaway_is_bounded() {
    let deliberate = vec![
        fx("zoom", 10.0, 3.0),
        fx("text", 40.0, 3.0),
        fx("volume", 90.0, 3.0),
    ];
    assert!(pass::effect_cap_allows(pass::proposed_effect_count(
        &deliberate
    )));

    assert!(pass::effect_cap_allows(pass::MAX_PROPOSED_EFFECTS));
    assert!(!pass::effect_cap_allows(pass::MAX_PROPOSED_EFFECTS + 1));

    let at_cap = vec![fx("zoom", 1.0, 1.0); pass::MAX_PROPOSED_EFFECTS];
    assert_eq!(
        pass::proposed_effect_count(&at_cap),
        pass::MAX_PROPOSED_EFFECTS
    );
    assert!(pass::effect_cap_allows(pass::proposed_effect_count(
        &at_cap
    )));
    let mut over = at_cap;
    over.push(fx("zoom", 2.0, 1.0));
    assert!(!pass::effect_cap_allows(pass::proposed_effect_count(&over)));
}

#[test]
fn p_machine_maxproposedeffects_s5_it_is_catalogued_once_under_its_own_id() {
    let r = row("P.machine.maxProposedEffects");
    assert_eq!(r.spelled, "1000");
    assert_eq!(r.from, "cut_effects_pass::MAX_PROPOSED_EFFECTS");
    // §10 files it under Machine: a bound on reply handling, not a judgement about the video.
    assert_eq!(
        params::family("P.machine.maxProposedEffects"),
        params::Family::Machine
    );
    assert_eq!(r.spelled, pass::MAX_PROPOSED_EFFECTS.to_string());
}

#[test]
fn p_machine_maxproposedeffects_s6_no_second_home_for_the_same_bound() {
    let all_ids: Vec<String> = params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .chain(crate::common::params_narrate::rows())
        .chain(params::produce())
        .map(|r| r.id.to_string())
        .collect();
    let homes: Vec<&String> = all_ids
        .iter()
        .filter(|id| id.contains("maxProposedEffects"))
        .collect();
    assert_eq!(
        homes.len(),
        1,
        "one bound must have one row, found {homes:?}"
    );
    assert_eq!(homes[0], "P.machine.maxProposedEffects");
}
