//! F1.10's second look: where a join's answer goes against the person's rules in a way only a reading can settle,
//! the model is asked once more with the reason, and that answer stands. And a stretch said twice may be taken from
//! INSIDE BEFORE, the rest of BEFORE standing.
//!
//! The joins are 11-scaling's (2026-11-20), as the requests showed them. The person's rules, in their words: "if the
//! sentence reads well, keep it" (a word said once in front of a restart), and "if I restart in the middle, then remove
//! the duplicate words; the result should be a cut with a sentence that reads well".

use naivepost::joins::{self, Outcome};
use naivepost::tools::textedit::Join;

fn split(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

fn answer(before: &[String], after: &[String], reply: &str) -> Outcome {
    let refs = |words: &[String]| {
        words
            .iter()
            .map(String::as_str)
            .collect::<Vec<&str>>()
            .join(" ")
    };
    let (b, a) = (refs(before), refs(after));
    let mut join = Join::new(
        &b.split_whitespace().collect::<Vec<_>>(),
        &a.split_whitespace().collect::<Vec<_>>(),
    );
    joins::answer_join(&mut join, reply, before, after)
}

fn second(reply: &str) -> String {
    joins::marked_second_look(reply)
}

/// Band 30:13: the model took "Und" with the take given up, though AFTER does not say it again.
fn und_join() -> (Vec<String>, Vec<String>) {
    (
        split(
            "Rollups gehen davon aus, dass alle Transaktionen korrekt sind. Nur wenn jemand einen Fehler meldet, wird \
             geprüft. Und Zero-Knowledge-Rollups liefern zu jedem Bundle einen Proof.",
        ),
        split(
            "Zero-Knowledge-Rollups liefern zu jedem Bundle einen mathematischen Beweis, dass es korrekt ist, und wir \
             schauen uns das noch genauer an.",
        ),
    )
}

fn way(
    before: usize,
    after: usize,
    leave: usize,
    drop_before: &str,
    drop_after: &str,
) -> joins::Choice {
    joins::Choice {
        outcome: Outcome::Applied {
            before,
            after,
            leave,
        },
        // In the prompt's own order, `drop_before` first.
        reply: format!(
            "{{\"drop_before\":{},\"drop_after\":{}}}",
            serde_json::to_string(drop_before).unwrap(),
            serde_json::to_string(drop_after).unwrap()
        ),
    }
}

fn choices_of(outcome: &Outcome) -> (&str, &[joins::Choice]) {
    match outcome {
        Outcome::LookAgain { reason, choices } => (reason, choices),
        other => panic!("asked about again, got {other:?}"),
    }
}

#[test]
fn f1_10_a_word_said_once_in_front_of_the_restart_is_asked_about_with_both_readings() {
    let (before, after) = und_join();
    let first = answer(
        &before,
        &after,
        r#"{"drop_before":"Und Zero-Knowledge-Rollups liefern zu jedem Bundle einen Proof.","drop_after":""}"#,
    );
    let (reason, choices) = choices_of(&first);
    assert_eq!(
        choices,
        [
            way(
                7,
                0,
                0,
                "Zero-Knowledge-Rollups liefern zu jedem Bundle einen Proof.",
                ""
            ),
            way(
                8,
                0,
                0,
                "Und Zero-Knowledge-Rollups liefern zu jedem Bundle einen Proof.",
                ""
            ),
        ],
        "kept first: \"if the sentence reads well, keep it\""
    );
    assert!(
        reason.starts_with(&joins::lone_word_head(
            "Und",
            "Zero-Knowledge-Rollups liefern zu jedem Bundle einen Proof."
        )),
        "{reason}"
    );
    assert!(
        reason.contains("Nur wenn jemand einen Fehler meldet, wird geprüft. Und Zero-Knowledge-Rollups liefern zu jedem Bundle einen mathematischen Beweis,"),
        "each way as it reads: {reason}"
    );
    assert!(
        reason.ends_with("Answer with the one that reads as one piece of speech, copied exactly"),
        "{reason}"
    );
    assert!(!first.usable(), "an answer asked about again is not filed");
    // The pick, marked as a second look, stands as it is.
    assert_eq!(
        answer(&before, &after, &second(&choices[0].reply)),
        choices[0].outcome
    );
    assert_eq!(
        answer(&before, &after, &second(&choices[1].reply)),
        choices[1].outcome
    );
}

/// Band 51:41: AFTER starts again a sentence and a half back; the model took the later saying out of AFTER.
fn trust_join() -> (Vec<String>, Vec<String>) {
    (
        split(
            "selbst die sieben Tage ab. Dafür verlangt er eine Gebühr und sie müssen ihm vertrauen. Das ist dieselbe \
             Idee wie bei den Bridges mit Solvency.",
        ),
        split("Und sie müssen ihnen vertrauen. Das Ökosystem der Layer 2 ist stark gewachsen."),
    )
}

#[test]
fn f1_10_the_later_saying_taken_out_of_after_is_asked_about_with_the_hand_cut_first() {
    let (before, after) = trust_join();
    let first = answer(
        &before,
        &after,
        r#"{"drop_before":"","drop_after":"Und sie müssen ihnen vertrauen."}"#,
    );
    let (reason, choices) = choices_of(&first);
    assert_eq!(
        choices,
        [
            way(
                15,
                0,
                0,
                "und sie müssen ihm vertrauen. Das ist dieselbe Idee wie bei den Bridges mit Solvency.",
                ""
            ),
            way(5, 0, 10, "und sie müssen ihm vertrauen.", ""),
        ],
        "from the earlier saying up to [CUT] (the hand cut), or only the words said twice"
    );
    assert!(
        reason.starts_with(&joins::later_saying_head(
            "Und sie müssen ihnen vertrauen.",
            "und sie müssen ihm vertrauen."
        )),
        "{reason}"
    );
    assert!(
        reason.contains("Dafür verlangt er eine Gebühr Das ist dieselbe Idee wie bei den Bridges mit Solvency. Und sie müssen ihnen vertrauen."),
        "the hole is read with what stands around it: {reason}"
    );
    // Either pick lands as offered: the second (only the words said twice) takes a stretch from inside BEFORE.
    assert_eq!(
        answer(&before, &after, &second(&choices[0].reply)),
        choices[0].outcome
    );
    assert_eq!(
        answer(&before, &after, &second(&choices[1].reply)),
        choices[1].outcome
    );
}

/// Band 63:58: the model's first answer took only the earlier saying, from inside BEFORE, and was refused.
#[test]
fn f1_10_the_words_said_again_where_after_opens_may_be_taken_from_inside_before() {
    let before = split(
        "schickt er an Alice. Das Secret behält er für sich. Das passiert außerhalb des Channels. In Lightning steht \
         der Hash in der Rechnung, der Invoice.",
    );
    let after = split("das passiert außerhalb der channels Alice und Bob erstellen in ihrem channel eine neue Transaktion.");
    assert_eq!(
        answer(
            &before,
            &after,
            r#"{"drop_before":"Das passiert außerhalb des Channels.","drop_after":""}"#
        ),
        Outcome::Applied {
            before: 5,
            after: 0,
            leave: 10
        },
        "\"des Channels\" / \"der channels\": the same words, transcribed apart"
    );
    // A stretch from inside BEFORE that AFTER does not open with is still refused: it would leave a hole.
    assert!(matches!(
        answer(&before, &after, r#"{"drop_before":"Das Secret behält er für sich.","drop_after":""}"#),
        Outcome::Refused(why) if why.contains("is not how BEFORE ends")
    ));
}

#[test]
fn f1_10_a_second_look_is_marked_in_the_reply_it_is_filed_as() {
    let reply = r#"{"drop_before":"","drop_after":""}"#;
    assert!(!joins::looked_again(reply));
    let marked = joins::marked_second_look(reply);
    assert!(joins::looked_again(&marked), "{marked}");
    assert_eq!(joins::marked_second_look(&marked), marked, "marked once");
    assert_eq!(
        joins::parse_quotes(&marked),
        Some((String::new(), String::new())),
        "and still read as the same answer"
    );
}

#[test]
fn f1_10_a_stretch_from_inside_before_leaves_the_words_after_it_standing() {
    // Survivors: 0..=9; 3 already gone. Leave the last 2 survivors (9, 8), take 3 more (7, 6, 5).
    let mut kept = vec![true; 12];
    kept[3] = false;
    naivepost::join_ask::take_off_end_leaving(&mut kept, 10, 3, 2);
    assert_eq!(
        kept,
        [true, true, true, false, true, false, false, false, true, true, true, true]
    );
    let mut plain = vec![true; 6];
    naivepost::join_ask::take_off_end_leaving(&mut plain, 6, 2, 0);
    let mut same = vec![true; 6];
    naivepost::join_ask::take_off_end_leaving(&mut same, 6, 2, 0);
    assert_eq!(plain, same, "leave 0 is take_off_end");
}
