//! P.policy.narrationRewrite (spec/10-parameters.md, default off): off writes only clips without a line, on
//! rewrites every clip's line ([`naivepost::narrate_rewrite`], F4.1 S4).

use crate::common::params::{self, Family};
use naivepost::narrate_rewrite as rw;
use naivepost::narration::{Entry, Narration, Silent};
use naivepost::project;

const A: (f64, f64) = (10.0, 20.0);
const B: (f64, f64) = (20.0, 30.0);

fn entry(start: f64, end: f64, text: &str) -> Entry {
    Entry {
        s: start,
        e: end,
        at: 0.0,
        text: text.into(),
        ..Default::default()
    }
}

/// A cut of two clips, one of which already has a line, and B marked silent by hand.
fn narration() -> Narration {
    Narration {
        entries: vec![entry(A.0, A.1, "the opening line")],
        silent: vec![Silent { s: B.0, e: B.1 }],
    }
}

#[test]
fn p_policy_narrationrewrite_s1_off_is_the_default() {
    // Off by default, so an untouched project never rewrites a line the user may have edited.
    let policy = project::Policy::default();
    assert!(!policy.narration_rewrite.value);
    assert_eq!(policy.narration_rewrite.origin, project::Origin::Default);
    assert_eq!(params::family("P.policy.narrationRewrite"), Family::Policy);
}

#[test]
fn p_policy_narrationrewrite_s2_off_writes_only_clips_without_a_line() {
    let n = Narration {
        silent: vec![],
        ..narration()
    };
    let clips = [A, B];
    assert_eq!(rw::clips_to_write(false, &clips, &n), vec![B]);
    assert_eq!(rw::indexes_without_line(&clips, &n).len(), 1);
    assert_eq!(n.entries.len(), 1);
    assert!(n.has_line(A.0, A.1));
    let all_lined = Narration {
        entries: vec![entry(A.0, A.1, "a"), entry(B.0, B.1, "b")],
        silent: vec![],
    };
    assert_eq!(
        rw::clips_to_write(false, &clips, &all_lined),
        Vec::<(f64, f64)>::new()
    );
    assert_eq!(rw::indexes_without_line(&clips, &all_lined).len(), 0);
}

#[test]
fn p_policy_narrationrewrite_s3_on_rewrites_every_line() {
    let n = Narration {
        silent: vec![],
        ..narration()
    };
    let clips = [A, B];
    // On buys the whole redo: A's existing line is included.
    assert_eq!(rw::clips_to_write(true, &clips, &n), clips.to_vec());
    let all_lined = Narration {
        entries: vec![entry(A.0, A.1, "a"), entry(B.0, B.1, "b")],
        silent: vec![],
    };
    assert_eq!(rw::clips_to_write(true, &clips, &all_lined), clips.to_vec());
}

#[test]
fn p_policy_narrationrewrite_s4_the_reason_names_the_cause() {
    let n = Narration {
        silent: vec![],
        ..narration()
    };
    let clips = [A, B];
    let missing = rw::indexes_without_line(&clips, &n);
    assert_eq!(missing, vec![1]);
    assert!(
        rw::indexes_without_line(&clips, &narration()).is_empty(),
        "B left silent on purpose is not missing"
    );

    // Toggle on wins over staleness: the cause is the user's request, not a gap.
    assert_eq!(rw::why(true, &missing, 2, 1, 0), "rewriting every line");
    assert_eq!(
        rw::why(false, &[0, 1], 2, 0, 0),
        "there is no narration yet"
    );
    assert_eq!(
        rw::why(false, &missing, 2, 1, 0),
        "clip 2 has no narration \u{2014} it is new, or the cut moved under it"
    );
    // Lines on video the cut dropped come first among the stale cases: the run has work to undo.
    assert_eq!(
        rw::why(false, &missing, 2, 3, 1),
        "the narration has lines for clips the cut no longer has"
    );
    assert_eq!(
        rw::why(false, &[], 2, 2, 0),
        "every clip already has a line"
    );

    assert_eq!(
        rw::log_line("rewriting every line", 2),
        ">>> narrate: rewriting every line \u{2014} writing 2 clip(s), one LLM call, then speaking them"
    );
    assert!(rw::log_line("there is no narration yet", 1).starts_with(">>> narrate: "));
}

#[test]
fn p_policy_narrationrewrite_s5_the_silent_list_is_untouched_either_way() {
    let mut n = narration();
    n.sort();
    assert!(n.is_silent(B.0, B.1), "B is marked silent by hand");
    assert!(!n.is_silent(A.0, A.1));

    let before = n.clone();
    let off = rw::clips_to_write(false, &[A, B], &n);
    assert_eq!(n, before, "an off pass left everything alone");
    // The silent marker is the user's decision and outlives a full rewrite of the entries.
    let on = rw::clips_to_write(true, &[A, B], &n);
    assert_eq!(
        n, before,
        "even a rewrite-everything pass leaves the markers alone"
    );
    assert!(n.is_silent(B.0, B.1));
    // A clip left silent on purpose is not written, off or on (12 §3.24).
    assert!(!off.contains(&B));
    assert!(!on.contains(&B));
}

#[test]
fn p_policy_narrationrewrite_s6_rowed_as_off_and_absent_reads_as_off() {
    // `params::find` answers Prepare's rows only, so the Narrate section is searched directly.
    let row = crate::common::params_narrate::rows()
        .into_iter()
        .find(|param| param.id == "P.policy.narrationRewrite")
        .expect("§10's row exists");
    assert_eq!(row.spelled, "off");
    assert!(row.from.contains("narration_rewrite"), "{}", row.from);

    let policy = project::Policy {
        narration_rewrite: project::Field {
            value: true,
            origin: project::Origin::User,
            // `because` is skipped when absent (F0.7 S4), keeping the key set this test pins.
            because: None,
        },
        ..Default::default()
    };
    let json = serde_json::to_string(&policy).unwrap();
    assert!(json.contains("\"narrationRewrite\""), "{json}");

    // A project file older than this parameter has no key, and reads as off.
    let old: project::Policy = serde_json::from_str("{}").unwrap();
    assert!(!old.narration_rewrite.value);
    assert_eq!(old.narration_rewrite.origin, project::Origin::Default);
}
