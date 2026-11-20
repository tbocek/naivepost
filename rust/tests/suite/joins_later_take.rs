//! 04 F1.10: "BEFORE gives way first" held in code. Words said twice -- at the kept end of BEFORE and at the end of
//! what an answer takes from AFTER -- go from BEFORE, so the later take keeps them. Compared bare, in any language.

use naivepost::joins::{self, later_take_keeps_repeat};
use naivepost::tools::textedit::Join;

fn entries(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

#[test]
fn an_exact_repeat_dropped_from_after_goes_from_before() {
    // 09-rest 68:35, set by hand: the second saying stays.
    let before = entries("deshalb die Tiefe und Kosten einer Abfrage begrenzen.");
    let after = entries("einer Abfrage begrenzen. Dazu kommt mit HTTP/2");
    assert_eq!(later_take_keeps_repeat(&before, 0, &after, 3), Some((3, 0)));
}

#[test]
fn a_repeat_at_the_end_of_a_longer_removal_is_split_between_the_takes() {
    // 09-rest 61:00, set by hand: "rückwärtskompatibel sein" from BEFORE, only "müssen" from AFTER.
    let before = entries("an der Datenbank rückwärtskompatibel sein. Und das kennen Sie.");
    let after = entries("müssen rückwärtskompatibel sein und schließlich das Testen.");
    assert_eq!(later_take_keeps_repeat(&before, 4, &after, 3), Some((6, 1)));
}

#[test]
fn it_holds_in_any_language_and_script() {
    let english = (
        entries("the gateway forwards the requests."),
        entries("forwards the requests. Then it logs"),
    );
    assert_eq!(
        later_take_keeps_repeat(&english.0, 0, &english.1, 3),
        Some((3, 0))
    );
    // Case and punctuation of any script are not words.
    let french = (
        entries("Le client envoie la requête,"),
        entries("Envoie la REQUÊTE et attend"),
    );
    assert_eq!(
        later_take_keeps_repeat(&french.0, 0, &french.1, 3),
        Some((3, 0))
    );
    let russian = (
        entries("сервер отвечает кодом ошибки"),
        entries("кодом ошибки 401"),
    );
    assert_eq!(
        later_take_keeps_repeat(&russian.0, 0, &russian.1, 2),
        Some((2, 0))
    );
    // A script without spaces: the entries are the aligner's words.
    let japanese = (
        vec!["サーバー".into(), "が".into(), "応答".into(), "する".into()],
        vec!["応答".into(), "する".into(), "。".into(), "次".into()],
    );
    assert_eq!(
        later_take_keeps_repeat(&japanese.0, 0, &japanese.1, 2),
        Some((2, 0))
    );
}

#[test]
fn what_is_not_a_repeat_is_left_as_answered() {
    // One shared word is how two sentences meet, not a restart.
    assert_eq!(
        later_take_keeps_repeat(
            &entries("we stop here and"),
            0,
            &entries("and then we go"),
            1
        ),
        None
    );
    // Nothing taken from AFTER, or words AFTER takes that BEFORE does not end with.
    assert_eq!(
        later_take_keeps_repeat(&entries("a b c d"), 2, &entries("c d e"), 0),
        None
    );
    assert_eq!(
        later_take_keeps_repeat(&entries("one two three"), 0, &entries("four five six"), 2),
        None
    );
    // The old saying already removed by the answer: the kept end no longer repeats anything.
    assert_eq!(
        later_take_keeps_repeat(
            &entries("x y einer Abfrage"),
            2,
            &entries("einer Abfrage z"),
            2
        ),
        None
    );
}

#[test]
fn the_join_applies_the_moved_counts() {
    let before = ["Kosten", "einer", "Abfrage", "begrenzen."];
    let after = [
        "einer",
        "Abfrage",
        "begrenzen.",
        "Dazu",
        "kommt",
        "mit",
        "HTTP/2",
        "und",
        "HTTP/3",
    ];
    let mut join = Join::new(&before, &after);
    let shown_before: Vec<String> = before.iter().map(|w| w.to_string()).collect();
    let shown_after: Vec<String> = after.iter().map(|w| w.to_string()).collect();
    let reply = r#"{"drop_before":"","drop_after":"einer Abfrage begrenzen."}"#;
    assert_eq!(
        joins::answer_join(&mut join, reply, &shown_before, &shown_after),
        joins::Outcome::Applied {
            before: 3,
            after: 0,
            leave: 0
        }
    );
}

/// 11-scaling 09-56-09/09-57-50 (2026-11-20): the earlier saying in the fixer's spelling, the later one left in the
/// recogniser's ("BoLD" heard as "bald"). The model took the later saying as a false start and answered
/// `drop_after: "läuft dafür das Protokoll bald"`; set by hand, the earlier saying goes. Words compare as the text
/// edit's dedupe compares them, so the two sayings are one repeat.
#[test]
fn a_repeat_spelled_apart_by_one_letter_is_still_the_later_takes() {
    let before = entries(
        "innerhalb von 6,4 Tagen anfechten. Und seit Februar 25 läuft dafür das Protokoll BoLD.",
    );
    let after = entries("läuft dafür das Protokoll bald vorher durfte nur eine feste Liste");
    assert_eq!(later_take_keeps_repeat(&before, 0, &after, 5), Some((5, 0)));
    // Short words are held to exactness, as there: "du" is no saying of "da".
    assert_eq!(
        later_take_keeps_repeat(&entries("so ist es da"), 0, &entries("es du"), 2),
        None
    );
}
