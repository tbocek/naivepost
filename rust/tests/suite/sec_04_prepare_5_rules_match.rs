//! §04-prepare §5 bullet 3, second half: "'prefer the later saying' is the direction of the match, not a request
//! to the model": the answer names its side, and nothing the app sends asks the model to choose.

use naivepost::joins;
use naivepost::prompts;
use naivepost::tools::textedit::{self, Side};

/// Phrases that would put the choice in the model's hands; none appears in any text the app sends.
const ASKS_THE_MODEL: [&str; 4] = [
    "prefer the later",
    "which copy",
    "you choose which",
    "tell me which",
];

fn words(text: &str) -> Vec<String> {
    text.split(' ').map(str::to_string).collect()
}

/// BEFORE ends "...i say it", AFTER starts "say it again": whichever side the answer names, BEFORE loses them.
#[test]
fn sec_04_prepare_5_rules_b3_the_direction_of_the_match_keeps_the_later_saying() {
    let before = words("so then i say it");
    let after = words("say it again but longer");
    let refs_before: Vec<&str> = before.iter().map(String::as_str).collect();
    let refs_after: Vec<&str> = after.iter().map(String::as_str).collect();

    let mut join = textedit::Join::new(&refs_before, &refs_after);
    let reply = r#"{"drop_before":"","drop_after":"say it"}"#;
    let outcome = joins::answer_join(&mut join, reply, &before, &after);
    assert_eq!(
        outcome,
        joins::Outcome::Applied {
            before: 2,
            after: 0,
            leave: 0
        },
        "the doubled pair quoted from AFTER's head comes off BEFORE: the later saying stays"
    );
    assert!(
        join.words_taken(Side::After).is_empty(),
        "AFTER gave up nothing"
    );
    assert_eq!(
        join.words_taken(Side::Before),
        vec!["say".to_string(), "it".to_string()],
        "and they are exactly the repeated words, taken from BEFORE's tail"
    );

    let mut join = textedit::Join::new(&refs_before, &refs_after);
    let reply = r#"{"drop_before":"say it","drop_after":""}"#;
    assert_eq!(
        joins::answer_join(&mut join, reply, &before, &after),
        joins::Outcome::Applied {
            before: 2,
            after: 0,
            leave: 0
        },
        "the same words quoted as BEFORE's tail come off BEFORE"
    );
}

/// Neither the shipped prompt file nor this flow's request asks which copy to keep.
#[test]
fn sec_04_prepare_5_rules_b3_the_direction_is_not_asked_of_the_model() {
    let shipped = prompts::shipped_text("textedit").expect("textedit ships wording");
    for phrase in ASKS_THE_MODEL {
        assert!(
            !shipped.to_lowercase().contains(phrase),
            "the shipped textedit prompt asks the model ({phrase:?}); §5 says the direction is the app's"
        );
    }
    assert!(
        shipped.contains("so remove from BEFORE"),
        "the shipped wording states the direction itself"
    );
    assert!(
        shipped
            .to_lowercase()
            .contains("what was said last is what the speaker meant to keep"),
        "and names why: the later saying is the one meant"
    );

    let request = joins::request(
        "",
        3,
        7,
        "the take trailed off [CUT] and the next begins",
        &words("the take trailed off"),
        &words("and the next begins"),
        None,
    );
    assert!(request.contains("JOIN 3 of 7"), "{request}");
    assert!(
        request.contains("BEFORE (the end of the take that was interrupted)"),
        "{request}"
    );
    assert!(
        request.contains("AFTER (the whole take that follows, up to where the next one starts)"),
        "{request}"
    );
    assert!(
        request.contains("{\"drop_before\":\"...\",\"drop_after\":\"...\"}"),
        "{request}"
    );
    for phrase in ASKS_THE_MODEL {
        assert!(
            !request.to_lowercase().contains(phrase),
            "the join request asks the model ({phrase:?}): {request}"
        );
    }
    // Asking whether thinking is on is a different question (§F1.10).
    assert!(
        joins::thinking_on(),
        "P.machine.textEditThinking: this job thinks"
    );
}

/// A quote starting or ending inside a several-word entry takes that entry whole; a quote matching no ending
/// is still refused.
#[test]
fn sec_04_prepare_5_rules_b3_a_quote_inside_an_entry_of_several_words_takes_it_whole() {
    let before: Vec<String> = [
        "we",
        "land",
        "with",
        "that. The",
        "last",
        "article",
        "is",
        "here.",
    ]
    .iter()
    .map(|w| w.to_string())
    .collect();
    let after = words("the last article is here this author found");
    let refs_before: Vec<&str> = before.iter().map(String::as_str).collect();
    let refs_after: Vec<&str> = after.iter().map(String::as_str).collect();

    let mut join = textedit::Join::new(&refs_before, &refs_after);
    let reply = r#"{"drop_before":"The last article is here.","drop_after":""}"#;
    assert_eq!(
        joins::answer_join(&mut join, reply, &before, &after),
        joins::Outcome::Applied {
            before: 5,
            after: 0,
            leave: 0
        },
        "the entry the quote starts inside goes with it"
    );

    let shared: Vec<String> = ["this", "author found", "it"]
        .iter()
        .map(|w| w.to_string())
        .collect();
    let refs_shared: Vec<&str> = shared.iter().map(String::as_str).collect();
    let mut join = textedit::Join::new(&refs_before, &refs_shared);
    let reply = r#"{"drop_before":"","drop_after":"this author"}"#;
    assert_eq!(
        joins::answer_join(&mut join, reply, &before, &shared),
        joins::Outcome::Applied {
            before: 0,
            after: 2,
            leave: 0
        },
        "and on AFTER, the entry the quote ends inside"
    );

    let mut join = textedit::Join::new(&refs_before, &refs_after);
    let reply = r#"{"drop_before":"The first article is here.","drop_after":""}"#;
    assert!(
        matches!(
            joins::answer_join(&mut join, reply, &before, &after),
            joins::Outcome::Refused(_)
        ),
        "a quote that is not how BEFORE ends is still refused"
    );
}
