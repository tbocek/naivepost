//! P.machine.seamRetries (spec/10-parameters.md, default 1) — the refused join asked again by Prepare's text-edit
//! pass ([`naivepost::seam_retries`]), each ask in its own cache slot.

use crate::common::params::{self, Family};
use naivepost::seam_retries::{self as sr, SEAM_RETRIES};
use naivepost::tools::textedit::{Join, Side};
use serde_json::json;

#[test]
fn p_machine_seamretries_s1_default_one_makes_two_asks() {
    assert_eq!(SEAM_RETRIES, 1);
    // The first answer plus the one retry.
    assert_eq!(sr::attempts(SEAM_RETRIES), 2);
    assert_eq!(sr::attempts(0), 1);
}

#[test]
fn p_machine_seamretries_s2_each_ask_keys_elsewhere() {
    let base = "JOIN 41 of 57.\n\nBEFORE: ... \n\nAFTER: ...";
    let first = sr::ask_slot(base, 0);
    let second = sr::ask_slot(base, 1);
    assert_eq!(first, base);
    assert!(second.contains("try 2"), "{second}");
    assert_ne!(first, second);
    // llm_cache keys on the exact request: a shared slot would serve back the reply just refused.
    let k1 = params_key(&first);
    let k2 = params_key(&second);
    assert!(k1.is_some() && k2.is_some());
    assert_ne!(
        k1, k2,
        "a refused answer must not be re-served to the retry"
    );
    assert_ne!(k2, params_key(&sr::ask_slot(base, 2)));
}

fn params_key(slot: &str) -> Option<String> {
    naivepost::llm_cache::key(&[json!("textedit"), json!(slot)])
}

#[test]
fn p_machine_seamretries_s3_log_tail_says_whether_it_will_ask_again() {
    assert_eq!(sr::log_tail(0, SEAM_RETRIES), "asking once more");
    assert_eq!(sr::log_tail(1, SEAM_RETRIES), "nothing removed there");
    assert_eq!(sr::log_tail(0, 0), "nothing removed there");
    // The tail tracks what is left, not the bound itself.
    assert_eq!(sr::log_tail(2, 3), "asking once more");
    assert_eq!(sr::log_tail(3, 3), "nothing removed there");
}

#[test]
fn p_machine_seamretries_s4_the_join_cannot_be_asked_past_the_bound() {
    let mut asking = sr::Asking::start(SEAM_RETRIES);
    assert_eq!(asking.attempt, 0);
    assert!(more_coming(&asking), "the first ask has not been made yet");

    assert_eq!(asking.refused(), Some("asking once more"));
    assert_eq!(asking.attempt, 1);
    assert!(!more_coming(&asking));

    assert_eq!(asking.refused(), Some("nothing removed there"));
    assert_eq!(asking.attempt, 2);
    assert!(!more_coming(&asking));

    assert_eq!(asking.refused(), None);
    assert_eq!(asking.attempt, 2, "no ask granted past attempts(1)");
    assert!(!sr::more_coming(asking.attempt, asking.retries));

    let mut fresh = sr::Asking::start(SEAM_RETRIES);
    let a = sr::ask_slot("base", fresh.attempt);
    fresh.refused();
    let b = sr::ask_slot("base", fresh.attempt);
    assert_eq!(a, "base");
    assert_eq!(b, "base|try 2");
}

fn more_coming(asking: &sr::Asking) -> bool {
    asking.attempt < asking.retries
}

#[test]
fn p_machine_seamretries_s5_a_refusal_removes_nothing() {
    // Keeping a stumble is a smaller fault than cutting something said once (spec/04-prepare.md).
    let words_before = ["und", "das", "ist"];
    let words_after = ["der", "aktuellste", "Release"];

    let mut kept = Join::new(&words_before, &words_after);
    let answer = kept.keep_join();
    assert!(
        answer.contains("\"kept\":true") || answer.contains("kept"),
        "{answer}"
    );
    assert!(answer.contains("removed"), "{answer}");
    assert_eq!(kept.dropped_count(Side::Before), 0);
    assert_eq!(kept.dropped_count(Side::After), 0);

    // A count of zero is not a stretch at the join: nothing taken, and it says why.
    let mut refused = Join::new(&words_before, &words_after);
    let err = refused.drop_words(Side::After, 0);
    assert!(err.contains("keep_join"), "{err}");
    assert_eq!(refused.dropped_count(Side::After), 0);
    assert_eq!(refused.words_taken(Side::After).len(), 0);
}

#[test]
fn p_machine_seamretries_s6_family_is_machine_and_the_row_is_deliberately_unrowed() {
    // §10's family comes from the prefix, even though this id has no row.
    assert_eq!(params::family("P.machine.seamRetries"), Family::Machine);
    // No row: §04#4 does not list this id, and prepare_parameters pins that list by order.
    assert!(
        params::find("P.machine.seamRetries").is_none(),
        "unrowed by design; see seam_retries' module comment"
    );
    for sibling in [
        "P.machine.seamReachWords",
        "P.machine.seamMaxWords",
        "P.machine.seamCeil",
    ] {
        assert!(
            params::find(sibling).is_some(),
            "{sibling} should have a row"
        );
    }
}
