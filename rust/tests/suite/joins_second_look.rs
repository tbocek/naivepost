//! F1.10's second look: an answer against the person's rules is asked about once more with the reason, and that
//! answer stands; a stretch said twice may be taken from inside BEFORE.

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

/// The person's cut each time (11-scaling 51:41, 11-cloud 31:23 and 33:51): from the earlier saying through [CUT].
#[test]
fn f1_10_the_later_saying_taken_out_of_after_goes_from_before_through_the_cut() {
    let (before, after) = trust_join();
    assert_eq!(
        answer(
            &before,
            &after,
            r#"{"drop_before":"","drop_after":"Und sie müssen ihnen vertrauen."}"#,
        ),
        Outcome::Applied {
            before: 15,
            after: 0,
            leave: 0
        },
        "\"und sie müssen ihm vertrauen. Das ist dieselbe Idee …\" goes, AFTER stays whole"
    );
    // 11-cloud 33:51: the model also took BEFORE's last words; the earlier saying sits before them.
    let before = split(
        "Ein Mock verhält sich so, wie Sie glauben, dass er sich verhalten sollte, und halt eben nicht wie das \
         Original. Und wenn diese Annahme falsch ist, ist der Test grün, aber dann die Produktion eben nicht. Und ein Mock für die Datenbank prüft nicht, ob Ihre SQL-Abfrage stimmt. \
         Und ich verwende es halt, das Original, wo es mit vertretbarem Aufwand geht. Und ich sage",
    );
    let after = split("Ein Mock für die Datenbank prüft nicht, ob ihre SQL-Anfrage stimmt.");
    assert_eq!(
        answer(
            &before,
            &after,
            r#"{"drop_before":"Und ich sage","drop_after":"Ein Mock für die Datenbank prüft nicht, ob ihre SQL-Anfrage stimmt."}"#,
        ),
        Outcome::Applied {
            before: 28,
            after: 0,
            leave: 0
        },
        "from \"Und ein Mock\", the sentence's own start, through [CUT]"
    );
}

/// 11-scaling 63:58: a quote of the words AFTER opens with, from inside BEFORE, goes with all after it up to [CUT];
/// the middle alone would leave what followed it in front of the second saying (11-cloud 31:23).
#[test]
fn f1_10_the_words_said_again_where_after_opens_go_from_inside_before_through_the_cut() {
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
            before: 15,
            after: 0,
            leave: 0
        },
        "\"des Channels\" / \"der channels\": the same words, transcribed apart"
    );
    // A stretch from inside BEFORE that AFTER does not open with is still refused: it would leave a hole.
    assert!(matches!(
        answer(&before, &after, r#"{"drop_before":"Das Secret behält er für sich.","drop_after":""}"#),
        Outcome::Refused(why) if why.contains("is not how BEFORE ends")
    ));
}

/// 11-cloud 95:53: AFTER says the sentence again with a word more ("was genau passiert ist"); the quote of its first
/// saying still goes with all after it up to [CUT].
#[test]
fn f1_10_words_said_again_with_one_word_more_go_from_inside_before_through_the_cut() {
    let before = split(
        "Das sind die Stellen, an denen man später wissen will, was passiert ist. Und was dazwischen in einer Funktion \
         geschieht, das gehört meistens ins Log-Level Debug. Und das wird eben, wie gesagt, hier beschrieben.",
    );
    let after = split(
        "Das sind die Stellen, an denen man später wissen will, was genau passiert ist und was der Zustand bei diesem \
         Übergang entsprechend war.",
    );
    let quote = r#"{"drop_before":"Das sind die Stellen, an denen man später wissen will, was passiert ist.","drop_after":""}"#;
    assert_eq!(
        answer(&before, &after, quote),
        Outcome::Applied {
            before: before.len(),
            after: 0,
            leave: 0
        }
    );
    // Two words more is another sentence, not the same one said again.
    let reworded = split("Das sind die Stellen, an denen man später sicher wissen will, was genau passiert ist.");
    assert!(matches!(
        answer(&before, &reworded, quote),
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

/// 10-htlc 48:07: BEFORE breaks off in the sentence AFTER says whole; the model took both sayings.
fn topf_join() -> (Vec<String>, Vec<String>) {
    (
        split(
            "Vergleichen wir die Ansätze: HTLCs haben zwei große Vorteile. Man muss keiner dritten Partei vertrauen \
             und es gibt keinen großen Topf mit Coins, der den",
        ),
        split(
            "Und es gibt keinen großen Topf mit Coins, den man angreifen kann. Den ein Angreifer stehlen kann. Jeder \
             Swap sperrt nur die Coins der beiden Beteiligten.",
        ),
    )
}

#[test]
fn f1_10_both_sayings_removed_is_asked_about_with_after_s_kept() {
    let (before, after) = topf_join();
    let gone = "und es gibt keinen großen Topf mit Coins, der den";
    let taken = "Und es gibt keinen großen Topf mit Coins, den man angreifen kann.";
    let first = answer(
        &before,
        &after,
        &format!(r#"{{"drop_before":"{gone}","drop_after":"{taken}"}}"#),
    );
    let (reason, choices) = choices_of(&first);
    assert_eq!(
        choices,
        [way(10, 12, 0, gone, taken), way(10, 0, 0, gone, "")],
        "the answer as given first"
    );
    assert!(
        reason.starts_with(&joins::both_sayings_head(gone, taken)),
        "{reason}"
    );
    assert!(
        reason.contains("Partei vertrauen Den ein Angreifer stehlen kann.")
            && reason.contains("Partei vertrauen Und es gibt keinen großen Topf mit Coins, den man angreifen kann."),
        "each way as it reads: {reason}"
    );
    assert_eq!(
        answer(&before, &after, &second(&choices[1].reply)),
        choices[1].outcome
    );
    assert_eq!(
        answer(&before, &after, &second(&choices[0].reply)),
        choices[0].outcome
    );
    let restart = answer(
        &before,
        &after,
        &format!(r#"{{"drop_before":"{gone}","drop_after":""}}"#),
    );
    assert_eq!(
        restart,
        Outcome::Applied {
            before: 10,
            after: 0,
            leave: 0
        },
        "AFTER's saying kept: no question"
    );
}

/// 09-account 9:26: a 45-word take given up whole, said again shorter once AFTER's first saying goes. The tool takes AFTER's
/// words first, so the take passes the 40-word maximum: "… Ein Paymaster kann das Gas schenken, zum Beispiel eine App an
/// ihre Benutzer, welche …", read as by hand (refused before, so the take and its saying again both stayed).
#[test]
fn f1_10_a_take_said_again_shorter_goes_whole_past_the_word_maximum() {
    let before = split(
        "Dann zieht der Entry Point die Gaskosten nicht vom Account ab, sondern vom Guthaben des Paymasters ein. Ein \
         Paymaster kann das Gas schenken, zum Beispiel eine App für ihre Benutzer, welche zum Beispiel eine Transaktion \
         durchführen möchte, auf den entsprechenden Contract dieser App. Der kann dann von diesem Paymaster eben \
         finanziert werden. Man kann dann auch mit USDC zum Beispiel zahlen. Das alles hängt natürlich vom Entry Point",
    );
    let after = split(
        "Ein Paymaster kann das Gas auch schenken, zum Beispiel eine App an ihre Benutzer, welche mit einem \
         spezifischen Smart Contract interagieren, oder er lässt sich es in USDC vom Account bezahlen, das wäre \
         ebenfalls möglich. Das zu ERC-4337, jetzt zu EIP-7702.",
    );
    let take = before[before.len() - 45..].join(" ");
    assert!(take.starts_with("zum Beispiel eine App für ihre Benutzer, welche"));
    assert_eq!(
        answer(
            &before,
            &after,
            &format!(r#"{{"drop_before":"{take}","drop_after":"Ein Paymaster kann das Gas auch schenken,"}}"#),
        ),
        Outcome::Applied {
            before: 45,
            after: 7,
            leave: 0
        }
    );
}
