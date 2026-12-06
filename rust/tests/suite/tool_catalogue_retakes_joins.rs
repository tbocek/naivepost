//! §02-services §3 directive B, 3.4 Retake marking and 3.5 Text edit: the tools say back in seconds and words
//! what a model's naming becomes, and refuse with a sentence rather than guess.

use naivepost::tools::retakes::{self, Line, Marks, Trim};
use naivepost::tools::textedit::{self, Join, Side};

/// Ten lines of two seconds, a one-second gap after every third: 20 s spoken in a 30-second session.
fn session() -> Marks {
    let lines = (1..=10u32)
        .map(|n| {
            let start = (n as f64 - 1.0) * 3.0;
            Line {
                n,
                start,
                end: start + 2.0,
                ..Default::default()
            }
        })
        .collect();
    Marks::new(lines, 20.0)
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s4_a_mark_reports_what_it_removes() {
    let mut marks = session();
    let body = marks.mark_abandoned_at(
        1,
        3,
        Some(6),
        Trim {
            lead: 0.5,
            tail: 1.0,
        },
        0.0,
    );
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("an ok is JSON");

    // Lines 1-3 run 0..8 s; the trims leave 0.5..7, which the model needs to hear: those are not its numbers.
    assert_eq!(parsed["removed"][0], serde_json::json!(0.5));
    assert_eq!(parsed["removed"][1], serde_json::json!(7.0));
    assert_eq!(parsed["seconds"], serde_json::json!(6.5));
    assert_eq!(parsed["trimmed"], serde_json::json!(true));
    assert_eq!(parsed["merged"], serde_json::json!(false));
    assert_eq!(parsed["again"], serde_json::json!(6));

    assert_eq!(parsed["speech_marked"], serde_json::json!(0.325));
    // P.machine.retakeCeil
    assert_eq!(parsed["ceiling"], serde_json::json!(0.4));

    // Line 8 starts at 21 and line 9 ends at 26; with no trim, `trimmed` says so.
    let body = marks.mark_abandoned_at(8, 9, Some(10), Trim::none(), 0.0);
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["removed"][0], serde_json::json!(21.0));
    assert_eq!(parsed["removed"][1], serde_json::json!(26.0));
    assert_eq!(parsed["trimmed"], serde_json::json!(false));

    // `again` 0 (never picked up) is always legal: no replacement for the reach or inside rule to check.
    let body = marks.mark_abandoned_at(10, 10, None, Trim::none(), 0.0);
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(parsed.get("error").is_none(), "{body}");
    assert_eq!(parsed["again"], serde_json::Value::Null);

    let body = marks.mark_abandoned_at(
        4,
        4,
        None,
        Trim {
            lead: 5.0,
            tail: 5.0,
        },
        0.0,
    );
    assert!(body.contains("breath"), "{body}");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s4_every_refusal_names_its_reason() {
    let mut marks = session();
    let reason = |body: String| -> String {
        serde_json::from_str::<serde_json::Value>(&body).unwrap()["error"]
            .as_str()
            .unwrap()
            .to_string()
    };

    // 1. The replacement is inside the stretch; §3.4 gives this wording outright.
    let body = reason(marks.mark_abandoned_at(2, 6, Some(4), Trim::none(), 0.0));
    assert_eq!(
        body,
        "lines 2-6 say they are said again at line 4, which is inside them -- not a mark"
    );

    // 2. Out of range: the session runs 1..=10.
    let body = reason(marks.mark_abandoned_at(9, 12, None, Trim::none(), 0.0));
    assert!(body.contains("out of range"), "{body}");
    assert!(body.contains("1..=10"), "{body}");
    let body = reason(marks.mark_abandoned_at(6, 2, None, Trim::none(), 0.0));
    assert!(body.contains("out of range"), "{body}");

    // 3. The replacement is farther than the reach (P.machine.retakeReachSeconds).
    assert_eq!(retakes::RETAKE_REACH_SECONDS, 180.0);
    let mut at_limit = Marks::new(
        vec![
            Line {
                n: 1,
                start: 0.0,
                end: 2.0,
                ..Default::default()
            },
            Line {
                n: 2,
                start: 182.0,
                end: 184.0,
                ..Default::default()
            },
            Line {
                n: 3,
                start: 400.0,
                end: 402.0,
                ..Default::default()
            },
        ],
        6.0,
    );
    // Exactly 180 s is allowed.
    let body = at_limit.mark_abandoned_at(1, 1, Some(2), Trim::none(), 0.0);
    assert!(
        !body.contains("error"),
        "exactly the reach is the limit: {body}"
    );
    let mut past = Marks::new(
        vec![
            Line {
                n: 1,
                start: 0.0,
                end: 2.0,
                ..Default::default()
            },
            Line {
                n: 2,
                start: 182.1,
                end: 184.0,
                ..Default::default()
            },
            Line {
                n: 3,
                start: 400.0,
                end: 402.0,
                ..Default::default()
            },
        ],
        6.0,
    );
    let body = reason(past.mark_abandoned_at(1, 1, Some(2), Trim::none(), 0.0));
    assert!(body.contains("not the same attempt"), "{body}");
    assert!(body.contains("180"), "{body}");

    let body = reason(marks.mark_abandoned_at(1, 2, Some(99), Trim::none(), 0.0));
    assert!(body.contains("send 0"), "{body}");

    // 4. Shorter than a breath (P.machine.retakeMinSeconds).
    assert_eq!(retakes::RETAKE_MIN_SECONDS, 0.3);
    let mut tight = Marks::new(
        vec![
            Line {
                n: 1,
                start: 0.0,
                end: 0.3,
                ..Default::default()
            },
            Line {
                n: 2,
                start: 5.0,
                end: 6.0,
                ..Default::default()
            },
        ],
        10.0,
    );
    // Exactly 0.3 s is allowed: the rule is "shorter than".
    let body = tight.mark_abandoned_at(1, 1, None, Trim::none(), 0.0);
    assert!(
        !body.contains("error"),
        "exactly the minimum is a mark: {body}"
    );
    let mut short = Marks::new(
        vec![
            Line {
                n: 1,
                start: 0.0,
                end: 0.29,
                ..Default::default()
            },
            Line {
                n: 2,
                start: 5.0,
                end: 6.0,
                ..Default::default()
            },
        ],
        10.0,
    );
    let body = reason(short.mark_abandoned_at(1, 1, None, Trim::none(), 0.0));
    assert!(body.contains("breath"), "{body}");
    assert!(body.contains("0.29"), "{body}");

    let total = marks.finish();
    assert_eq!(total.share, 0.0);
    assert_eq!(total.marks, 0);
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s4_marks_merge_and_can_be_taken_back() {
    let mut marks = session();
    marks.mark_abandoned_at(1, 3, None, Trim::none(), 0.0);
    let body = marks.mark_abandoned_at(3, 5, None, Trim::none(), 0.0);
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["merged"], serde_json::json!(true));
    assert_eq!(marks.marks().len(), 1);
    assert_eq!(marks.marks()[0].removed, (0.0, 14.0));

    // Over the ceiling: 14 s of 20 s spoken, and nothing thrown away.
    let total = marks.finish();
    assert_eq!(total.share, 0.7);
    assert!(total.over);

    // Lines 4-5 run 9..14 s, so 0..9 remain.
    let body = marks.unmark(4, 5);
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["seconds_taken_back"], serde_json::json!(5.0));
    assert!(
        (marks.finish().share - 0.45).abs() < 1e-9,
        "{:?}",
        marks.finish()
    );
    assert!(
        marks.finish().over,
        "still over the ceiling after one take-back"
    );
    assert_eq!(marks.marks()[0].removed, (0.0, 9.0));

    // Telling the model now, rather than discarding its work at the end, lets it come under.
    marks.unmark(1, 2);
    assert!(!marks.finish().over, "{:?}", marks.finish());

    let body = marks.unmark(11, 12);
    assert!(body.contains("out of range"), "{body}");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s4_the_short_pauses_are_included() {
    // P.machine.retakePauseSeconds
    assert_eq!(retakes::RETAKE_PAUSE_SECONDS, 1.5);

    // Gaps of 0.9, 1.4 and 2.0 s: the first two are under the threshold, where a speaker stops and restarts.
    let marks = Marks::new(
        vec![
            Line {
                n: 1,
                start: 0.0,
                end: 2.0,
                ..Default::default()
            },
            Line {
                n: 2,
                start: 2.9,
                end: 4.0,
                ..Default::default()
            },
            Line {
                n: 3,
                start: 5.4,
                end: 6.0,
                ..Default::default()
            },
            Line {
                n: 4,
                start: 8.0,
                end: 9.0,
                ..Default::default()
            },
        ],
        9.0,
    );
    let with_pause = marks.lines_with_pause(1, 4);
    let pauses: Vec<f64> = with_pause.iter().map(|(_, pause)| *pause).collect();
    assert!((pauses[1] - 0.9).abs() < 1e-9, "{pauses:?}");
    assert!((pauses[2] - 1.4).abs() < 1e-9, "{pauses:?}");
    assert!((pauses[3] - 2.0).abs() < 1e-9, "{pauses:?}");
    let under = pauses
        .iter()
        .filter(|p| **p < retakes::RETAKE_PAUSE_SECONDS)
        .count();
    assert_eq!(
        under, 3,
        "the first line has no pause before it: {pauses:?}"
    );

    // A range's first pause is measured against the line before it in the session, not reported as zero.
    let tail = marks.lines_with_pause(3, 4);
    assert_eq!(tail.len(), 2);
    assert!((tail[0].1 - 1.4).abs() < 1e-9);

    assert!((retakes::pause_before(marks.lines(), 2) - 0.9).abs() < 1e-9);
    assert_eq!(retakes::pause_before(marks.lines(), 99), 0.0);
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s4_finish_reads_the_share_against_the_ceil()
{
    // P.machine.retakeCeil
    assert_eq!(retakes::RETAKE_CEIL, 0.4);

    let mut marks = session();
    let total = marks.finish();
    assert_eq!((total.share, total.ceiling, total.over), (0.0, 0.4, false));
    assert_eq!(total.marks, 0);

    marks.mark_abandoned_at(1, 2, None, Trim::none(), 0.0);
    let total = marks.finish();
    assert!((total.share - 0.25).abs() < 1e-9, "{total:?}");
    assert!(!total.over);

    // Past it while there is still something to take back: lines 4-8 run 9..23 s.
    marks.mark_abandoned_at(4, 8, None, Trim::none(), 0.0);
    let total = marks.finish();
    assert!((total.share - 0.95).abs() < 1e-9, "{total:?}");
    assert!(total.share > retakes::RETAKE_CEIL, "{total:?}");
    assert!(total.over);
    assert_eq!(total.marks, 2);

    // A share of nothing is zero rather than a division that reports infinity.
    let empty = Marks::new(
        vec![Line {
            n: 1,
            start: 0.0,
            end: 5.0,
            ..Default::default()
        }],
        0.0,
    );
    assert_eq!(empty.finish().share, 0.0);
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s5_a_drop_names_the_words_it_takes() {
    let mut join = Join::new(
        &["so", "that", "is", "the", "first"],
        &["take", "and", "then", "the", "next"],
    );

    let body = join.drop_words(Side::After, 2);
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("an ok is JSON");
    assert_eq!(parsed["side"], serde_json::json!("after"));
    assert_eq!(parsed["count"], serde_json::json!(2));
    assert_eq!(parsed["words"][0], serde_json::json!("take"));
    assert_eq!(parsed["words"][1], serde_json::json!("and"));
    assert_eq!(
        parsed["across_the_join"].as_str().unwrap(),
        "so that is the first then the next"
    );

    let body = join.drop_words(Side::After, 1);
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["count"], serde_json::json!(3));
    assert_eq!(join.words_taken(Side::After).len(), 3);
    assert_eq!(join.sentence(), "so that is the first the next");

    // Words off the end of the first take come off its tail, nearest the join.
    let mut other = Join::new(&["one", "two", "three"], &["four", "five"]);
    other.drop_words(Side::Before, 2);
    assert_eq!(other.words_taken(Side::Before), vec!["two", "three"]);
    assert_eq!(other.sentence(), "one four five");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s5_a_drop_is_refused_before_it_costs() {
    let mut join = Join::new(&["a", "b", "c", "d"], &["e", "f", "g", "h"]);
    let reason = |body: String| -> String {
        serde_json::from_str::<serde_json::Value>(&body).unwrap()["error"]
            .as_str()
            .unwrap()
            .to_string()
    };

    // (a) A stretch of no words is not at the join; keep_join is the answer that means that.
    let body = reason(join.drop_words(Side::Before, 0));
    assert!(body.contains("keep_join"), "{body}");
    assert_eq!(join.dropped_count(Side::Before), 0);

    // (b) The side has four words, so five were never on the table.
    let body = reason(join.drop_words(Side::After, 5));
    assert!(body.contains("only 4 were shown"), "{body}");
    assert!(body.contains("after"), "{body}");

    // (d) Eight words shown, so 60% is 4.8: five of one side is over it. P.machine.seamCeil
    assert_eq!(textedit::SEAM_CEIL, 0.6);
    let body = join.drop_words(Side::After, 4);
    assert!(
        !body.contains("error"),
        "four of eight is under the ceiling: {body}"
    );
    // Counted across calls, not per call.
    let body = reason(join.drop_words(Side::After, 1));
    assert!(body.contains("60%"), "{body}");
    assert_eq!(
        join.dropped_count(Side::After),
        4,
        "the refusal took nothing more"
    );

    // (c) P.machine.seamMaxWords, counted across calls.
    assert_eq!(textedit::SEAM_MAX_WORDS, 40);
    let words: Vec<&str> = (0..120)
        .map(|n| if n % 2 == 0 { "x" } else { "y" })
        .collect();
    let before = &words[..60];
    // AFTER says nothing of BEFORE again: opening as BEFORE's removal does, it would be a take given up whole.
    let after = ["z"; 60];
    let mut long = Join::new(before, &after);
    assert!(!long.drop_words(Side::Before, 30).contains("error"));
    let body = reason(long.drop_words(Side::Before, 30));
    assert!(body.contains("at most 40"), "{body}");
    assert_eq!(
        long.dropped_count(Side::Before),
        30,
        "the refusal took nothing more"
    );

    assert_eq!(long.shown_count(Side::Before), 60);
}

/// An entry the fixed transcript left empty is no word: 34 said words plus 12 empty entries are 34, not 46.
#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s5_empty_entries_are_not_words() {
    let mut before: Vec<&str> = vec!["kept"; 60];
    before.extend(std::iter::repeat_n("said", 34));
    before.extend(std::iter::repeat_n("", 12));
    let mut join = Join::new(&before, &["next", "take"]);
    let body = join.drop_words(Side::Before, 46);
    assert!(
        !body.contains("error"),
        "34 said words are under 40: {body}"
    );
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["count"], serde_json::json!(34));
    assert_eq!(
        join.dropped_count(Side::Before),
        46,
        "the empty entries go with them"
    );

    let mut over: Vec<&str> = vec!["kept"; 60];
    over.extend(std::iter::repeat_n("said", 41));
    over.extend(std::iter::repeat_n("", 3));
    let mut join = Join::new(&over, &["next"]);
    let body = join.drop_words(Side::Before, 44);
    assert!(body.contains("that is 41 words"), "{body}");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s5_keeping_is_an_answer_and_words_are_cheap(
) {
    let mut join = Join::new(&["one", "two"], &["three", "four"]);
    join.drop_words(Side::After, 1);
    assert_eq!(join.dropped_count(Side::After), 1);

    // Nothing removed, and the drops made before it are off the table.
    let body = join.keep_join();
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["kept"], serde_json::json!(true));
    assert_eq!(parsed["removed"], serde_json::json!(0));
    assert_eq!(join.dropped_count(Side::After), 0);
    assert_eq!(join.sentence(), "one two three four");

    // Asking past the shown cap is how a model checks a seam that looked longer than the extract.
    let words: Vec<&str> = (0..300).map(|n| if n < 10 { "a" } else { "b" }).collect();
    let join = Join::new(&words, &words);
    assert_eq!(join.shown_count(Side::Before), textedit::SEAM_REACH_WORDS); // P.machine.seamReachWords
    let more = join.get_words(Side::Before, 200);
    assert_eq!(more.len(), 200, "past the shown cap");
    assert_eq!(join.get_words(Side::After, 10_000).len(), 300);

    let small = Join::new(&["one", "two", "three"], &["four", "five"]);
    assert_eq!(small.get_words(Side::Before, 2), vec!["two", "three"]);
    assert_eq!(small.get_words(Side::After, 2), vec!["four", "five"]);
}

/// P.machine.seamSaidAgain: a first take abandoned whole may pass the 40-word maximum when the next take says it again.
#[test]
fn sec_02_services_3_5_a_take_said_again_whole_goes_past_the_word_maximum() {
    let first_take = "die vierte die entscheidung ist das partial update aus der letzten vorlesung wissen sie put \
        ersetzt eine ressource ganz patch ändert einen teil und die frage ist wie die anfrage bei patch aussieht die \
        einfachere variante ist json ich bin nicht der typ der sich in die kamera schaut";
    let earlier = "viele apis für finanzdaten schicken deshalb alle beträge und kurse als strings oder eben in der \
        kleinsten einheit";
    let before_text = format!("{earlier} {first_take}");
    let before: Vec<&str> = before_text.split_whitespace().collect();
    let after_text = "Die vierte Entscheidung ist das Partial Update. Aus der letzten Vorlesung wissen Sie: PUT ersetzt \
        eine Ressource ganz, PATCH ändert ein Teil, und der Standard zu PATCH legt aber nicht fest, wie der Body der \
        Anfrage aussieht, und das müssen Sie entscheiden. Und dafür gibt es auch zwei standardisierte Formate. Das \
        einfachere hier ist der JSON Merge Patch aus dem folgenden RFC hier. Der Client schickt ein JSON, das aussieht \
        wie die Ressource, aber nur die Felder enthält, die sich auch ändern.";
    let after: Vec<&str> = after_text.split_whitespace().collect();
    let taken = first_take.split_whitespace().count();
    assert_eq!(taken, 49);
    let mut join = Join::new(&before, &after);
    let body = join.drop_words(Side::Before, taken);
    assert!(
        !body.contains("error"),
        "the take said again goes whole: {body}"
    );
    assert_eq!(join.dropped_count(Side::Before), taken);

    let unrelated = "Ganz andere Worte folgen hier nach dem Schnitt, über Wetter, Berge, Seen und Wanderwege im Herbst, \
        dazu Brot und Käse, Kaffee am Morgen, Zeitungen am Kiosk und Züge, die pünktlich fahren, wie immer.";
    let other: Vec<&str> = unrelated.split_whitespace().collect();
    let mut refused = Join::new(&before, &other);
    let body = refused.drop_words(Side::Before, taken);
    assert!(body.contains("at most 40"), "{body}");
    assert!(
        textedit::said_again_share(
            &before[before.len() - taken..]
                .iter()
                .map(|w| w.to_string())
                .collect::<Vec<_>>(),
            &after.iter().map(|w| w.to_string()).collect::<Vec<_>>()
        ) >= textedit::SEAM_SAID_AGAIN
    );
}

/// A take given up whole and said again shorter, in other words, opens where the take after the join starts again: it
/// passes the 40-word maximum however little of it is said again; a removal that does not open so is still refused.
#[test]
fn sec_02_services_3_5_a_take_said_again_shorter_goes_past_the_word_maximum() {
    let split = |text: &str| -> Vec<String> { text.split_whitespace().map(str::to_string).collect() };
    let refs = |words: &[String]| -> Vec<String> { words.to_vec() };
    let ask = |before: &str, after: &str, from_after: usize, from_before: usize| -> (String, f64) {
        let (before, after) = (split(before), split(after));
        let b: Vec<&str> = before.iter().map(String::as_str).collect();
        let a: Vec<&str> = after.iter().map(String::as_str).collect();
        let mut join = Join::new(&b, &a);
        if from_after > 0 {
            assert!(!join.drop_words(Side::After, from_after).contains("error"));
        }
        let share = textedit::said_again_share(&refs(&before[before.len() - from_before..]), &after);
        (join.drop_words(Side::Before, from_before), share)
    };
    // 11-cloud 54:24: 57 words, said again from "Ein Beispiel" on, 35 % of them.
    let (body, share) = ask(
        "Das ist ein weiterer Punkt, den wir gleich vertiefen. Ein Beispiel für das Problem ohne Migration: Entwickler \
         A fügt lokal eine Spalte email hinzu, Entwickler B weiss nichts davon und deployt Code, der diese Spalte \
         erwartet. In der Produktion gibt es die Spalte nicht und die Anwendung stürzt ab mit der Meldung, dass die \
         Spalte nicht existiert. Und die Einschätzung dazu: Wer alleine an einer kleinen",
        "Ein Beispiel dazu, eben was schiefgehen kann ohne diese Migration: Ein Entwickler A fügt lokal eine Spalte \
         \"email\" hinzu, das ist dann entsprechend im Code drin. Und B weiss nichts davon und checkt den Code aus und \
         sieht, dass es dann",
        0,
        57,
    );
    assert!(!body.contains("error"), "{body}");
    assert!(share < textedit::SEAM_SAID_AGAIN, "{share}");
    // 09-account 9:26: 45 words, said again from "zum Beispiel eine App" once AFTER's first saying goes, 22 % of them.
    let paymaster = "Dann zieht der Entry Point die Gaskosten nicht vom Account ab, sondern vom Guthaben des Paymasters \
         ein. Ein Paymaster kann das Gas schenken, zum Beispiel eine App für ihre Benutzer, welche zum Beispiel eine \
         Transaktion durchführen möchte, auf den entsprechenden Contract dieser App. Der kann dann von diesem \
         Paymaster eben finanziert werden. Man kann dann auch mit USDC zum Beispiel zahlen. Das alles hängt natürlich \
         vom Entry Point";
    let again = "Ein Paymaster kann das Gas auch schenken, zum Beispiel eine App an ihre Benutzer, welche mit einem \
         spezifischen Smart Contract interagieren, oder er lässt sich es in USDC vom Account bezahlen, das wäre \
         ebenfalls möglich.";
    let (body, share) = ask(paymaster, again, 7, 45);
    assert!(!body.contains("error"), "{body}");
    assert!(share < textedit::SEAM_SAID_AGAIN, "{share}");
    let (body, _) = ask(paymaster, again, 0, 45);
    assert!(body.contains("at most 40"), "AFTER whole does not start there: {body}");
    // 11-cloud 57:26: the next take goes on to another point; the hand cut keeps all 41 words.
    let (body, _) = ask(
        "Die Migration beim Start dann läuft, sobald die erste Der Grund ist, dass Rolling Update läuft. Die \
         Migration beim Start, dann läuft sie, sobald die erste neue Instanz startet. In diesem Moment laufen noch \
         drei Altinstanzen mit dem alten Code auf dem neuen Schema, und das muss natürlich koordiniert werden.",
        "Und es gibt noch eine Entscheidung: Wann läuft die Migration? Die einfache Variante ist beim Start der \
         Anwendung. In Spring Boot mit Flyway ist das die Standardeinstellung.",
        0,
        41,
    );
    assert!(body.contains("at most 40"), "{body}");
}
