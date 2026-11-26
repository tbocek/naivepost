//! F0.7 S4: each stored value is said in the log with its field, value and `because`; only `Set` outcomes count.

use naivepost::policy::{self, Proposal};
use naivepost::project::{CutMode, MarkingPass, Policy};

fn proposal(field: &str, value: &str, because: &str) -> Proposal {
    Proposal {
        field: field.to_string(),
        value: value.to_string(),
        because: because.to_string(),
    }
}

fn derive_with(policy: &mut Policy, rounds: Vec<Vec<Proposal>>) -> policy::Derived {
    let rounds = std::cell::RefCell::new(rounds.into_iter());
    policy::derive(
        policy,
        "cut on the words, keep every pass on",
        &mut |_, _| rounds.borrow_mut().next().unwrap_or_default(),
    )
}

#[test]
fn f0_7_s4_a_stored_field_is_said_with_its_value_and_because() {
    let mut policy = Policy::default();
    let derived = derive_with(
        &mut policy,
        vec![vec![
            proposal("markingPass", "joins", "the seams are what matter here"),
            proposal("cutMode", "words", "no model needed for this cut"),
        ]],
    );
    assert_eq!(
        derived.applied.len(),
        2,
        "both proposals were valid, so both should have landed: {derived:?}"
    );
    let lines = policy::derived_log(&derived, &policy);
    assert_eq!(lines.len(), 2, "one line per stored field, got {lines:?}");
    assert!(
        lines[0].contains("markingPass") && lines[0].contains("joins"),
        "the first line must name the field and the stored value: {:?}",
        lines[0]
    );
    assert!(
        lines[0].contains("the seams are what matter here"),
        "the line carries the `because` the model sent: {:?}",
        lines[0]
    );
    assert!(
        lines[1].contains("cutMode")
            && lines[1].contains("words")
            && lines[1].contains("no model needed for this cut"),
        "so does the second: {:?}",
        lines[1]
    );
    // Both enums spell the same here, so the stored state is checked as well as the string.
    assert_eq!(policy.marking_pass.value, MarkingPass::Joins);
    assert_eq!(policy.cut_mode.value, CutMode::Words);
}

#[test]
fn f0_7_s4_a_switch_lands_as_on_or_off_in_the_line() {
    // A switch is spelled on/off (§10), never `false` or `0`.
    let mut policy = Policy::default();
    let derived = derive_with(
        &mut policy,
        vec![vec![proposal(
            "captionsPass",
            "off",
            "the lecture is captioned already",
        )]],
    );
    let lines = policy::derived_log(&derived, &policy);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("captionsPass") && lines[0].contains("off"),
        "a switch is said as on/off: {lines:?}"
    );
    assert!(lines[0].contains("the lecture is captioned already"));
}

#[test]
fn f0_7_s4_a_refused_field_is_not_logged_as_stored() {
    // Round one is out of range, round two fixes it: only the fix is said, with round two's reason.
    let mut policy = Policy::default();
    let derived = derive_with(
        &mut policy,
        vec![
            vec![proposal("markingPass", "sideways", "I insist")],
            vec![proposal("markingPass", "none", "there is nothing to mark")],
        ],
    );
    assert_eq!(derived.refusals.len(), 1, "{derived:?}");
    let lines = policy::derived_log(&derived, &policy);
    assert_eq!(
        lines.len(),
        1,
        "the refused proposal earns no stored line: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("sideways")),
        "a refused value must not appear as stored: {lines:?}"
    );
    assert!(
        lines[0].contains("none") && lines[0].contains("there is nothing to mark"),
        "the accepted proposal is the one said: {lines:?}"
    );
}

#[test]
fn f0_7_s4_an_empty_context_logs_nothing_because_nothing_was_set() {
    // S1 stops before any proposal: the defaults stand and the log says nothing about them.
    let mut policy = Policy::default();
    let derived = policy::derive(&mut policy, "   \n ", &mut |_, _| Vec::new());
    assert!(derived.used_defaults, "{derived:?}");
    assert!(
        policy::derived_log(&derived, &policy).is_empty(),
        "a defaults-only derivation has nothing to report"
    );
}

#[test]
fn what_could_not_be_derived_is_said_and_a_dead_model_is_asked_again() {
    let mut policy = Policy::default();
    let mut unknown =
        |_: &policy::DerivationRequest, _: &[String]| vec![proposal("noSuchField", "1", "")];
    let derived = policy::derive(&mut policy, "some context", &mut unknown);
    let lines = policy::refused_log(&derived);
    assert_eq!(
        lines.len(),
        1,
        "a refusal repeated each round is one line: {lines:?}"
    );
    assert!(lines[0].starts_with("!!! policy:") && lines[0].contains("noSuchField"));
    assert!(!derived.model_fault, "the model answered");

    let mut dead = |_: &policy::DerivationRequest, _: &[String]| {
        vec![proposal(
            naivepost::policy_call::FAULT_FIELD,
            "",
            "the model is down",
        )]
    };
    let derived = policy::derive(&mut policy, "some context", &mut dead);
    assert!(derived.model_fault);
    assert!(policy::refused_log(&derived)[0].contains("the model is down"));
}
