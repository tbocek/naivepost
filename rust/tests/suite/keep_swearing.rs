//! P.policy.keepSwearing (10-parameters): the captions cleaning rule is prompt wording the model reads (F3.9).

use std::path::Path;

use crate::common::params::{self, Family};
use naivepost::cut_captions;
use naivepost::project;

#[test]
fn p_policy_keepswearing_s1_kept_by_default() {
    let policy = project::Policy::default();
    assert!(policy.keep_swearing.value);
    assert_eq!(policy.keep_swearing.origin, project::Origin::Default);
    assert_eq!(params::family("P.policy.keepSwearing"), Family::Policy);
}

#[test]
fn p_policy_keepswearing_s4_the_rule_is_the_shipped_captions_prompt() {
    let key = "captions";
    assert!(params::family("P.policy.keepSwearing") == Family::Policy);
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("spec")
        // `shipped_file` answers relative to the spec tree root, hence the `spec/` above.
        .join(naivepost::prompts::shipped_file(key).expect("captions has a shipped file"));
    let shipped = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file:?}: {e}"));
    for clause in ["the swearing kept", "no repeated words, sentence case"] {
        assert!(shipped.contains(clause), "shipped prompt lacks {clause:?}");
    }
}

#[test]
fn p_policy_keepswearing_s5_catalogued_once_spelled_true() {
    let mut found = params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .filter(|row| row.id == "P.policy.keepSwearing")
        .collect::<Vec<_>>();
    assert_eq!(
        found.len(),
        1,
        "P.policy.keepSwearing catalogued {} times",
        found.len()
    );
    let row = found.pop().unwrap();
    assert_eq!(row.spelled, "true");
    assert!(row.from.contains("keep_swearing"), "{}", row.from);
}

#[test]
fn p_policy_keepswearing_s6_the_context_reaches_the_request() {
    // The User Context is what the captions request carries; it must reach the message verbatim.
    let msg = cut_captions::message(
        "keep the swearing",
        &[(1, 10.0)],
        &[(1, 0.5, "what was said over the clip")],
    );
    assert!(msg.contains("keep the swearing"), "{msg}");
    assert!(msg.contains(cut_captions::CLIPS_HEADER), "{msg}");
    assert!(msg.contains("[+0.5s] what was said over the clip"), "{msg}");
}
