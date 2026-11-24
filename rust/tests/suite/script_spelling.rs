//! F1.8 S4a: a word the speaker said, written the way their script writes it, and nothing else of the script taken.
//! The cases are the ones measured on four lectures (10-api, 09-rest, 08-dex, 11-scaling, 2026-11-22).

use naivepost::script_spelling::{script_of, Speller};
use naivepost::textfmt::Line;

const CONTEXT: &str = "A lecture.\n\n****SCRIPT START****\nGuten Tag, ich begrüsse Sie.\n\n***********4\n\
Der Default-Wert steht im Avro-Schema. Gross ist die Grösse. Es läuft über HTTP/2 mit ASN.1 und 10'000 Requests.\n\
[click]\nDer Pfad ist /users/42 und kostet 6,4 Franken. Das ist eine Funktion, vier- oder fünfmal. Ein Byte.\n\
[Quelle https://example.org/x]\nDie E-Mail-Adresse. Das schliesst den Kreis.\n****SCRIPT STOP****\nNo effects.";

fn speller() -> Speller {
    Speller::from_context(CONTEXT).expect("the context holds a script")
}

fn spelled(text: &str) -> String {
    speller().respell(text).0
}

#[test]
fn f1_8_s4a_the_script_is_read_without_its_markers() {
    let script = script_of(CONTEXT).expect("a script");
    assert!(script.contains("Default-Wert"));
    assert!(
        !script.contains("*****"),
        "slide markers are not spoken: {script}"
    );
    assert!(
        !script.contains("[click]") && !script.contains("https://"),
        "{script}"
    );
    assert!(
        !script.contains("No effects"),
        "only the block between the markers"
    );
    assert!(script_of("no script here").is_none());
    assert!(Speller::from_context("no script here").is_none());
}

#[test]
fn f1_8_s4a_the_same_letters_take_the_script_s_writing() {
    assert_eq!(
        spelled("der defaultwert steht im avroschema"),
        "der Default-Wert steht im Avro-Schema"
    );
    assert_eq!(spelled("über http2 mit asn1."), "über HTTP/2 mit ASN.1.");
    assert_eq!(spelled("die größe ist groß"), "die Grösse ist gross");
    assert_eq!(spelled("ich begrüße Sie"), "ich begrüsse Sie");
    assert_eq!(spelled("die emailadresse"), "die E-Mail-Adresse");
    let (_, changes) = speller().respell("der defaultwert, groß");
    assert_eq!(changes.len(), 2, "each change is said: {changes:?}");
    assert_eq!(
        (changes[0].heard.as_str(), changes[0].written.as_str()),
        ("defaultwert", "Default-Wert")
    );
}

#[test]
fn f1_8_s4a_a_capital_follows_the_line_and_the_script_s_nouns() {
    // The script capitalises "Gross" only at a sentence's start: the line's lower case stays.
    assert_eq!(spelled("das ist groß"), "das ist gross");
    // A word the line starts its sentence with keeps its capital, the script's lower-case words too.
    assert_eq!(spelled("Groß ist das"), "Gross ist das");
    assert_eq!(
        spelled("Schließt das den Kreis?"),
        "Schliesst das den Kreis?"
    );
    assert_eq!(spelled("das schließt"), "das schliesst");
    // A noun the script capitalises inside a sentence is written with its capital.
    assert_eq!(spelled("die größe"), "die Grösse");
}

#[test]
fn f1_8_s4a_nothing_else_of_the_script_is_taken() {
    // A number stands as heard: its separators are its value.
    assert_eq!(spelled("es kostet 64 Franken"), "es kostet 64 Franken");
    assert_eq!(spelled("10000 Requests"), "10000 Requests");
    // A path or a URL in the script is not how a spoken word is written.
    assert_eq!(spelled("die users"), "die users");
    // A trailing dash is the script's punctuation, not the word.
    assert_eq!(spelled("vier oder fünf"), "vier oder fünf");
    // Other letters are another word, however it sounds: "Function" is not the script's "Funktion", "Bite" no "Byte".
    assert_eq!(spelled("eine Function"), "eine Function");
    assert_eq!(spelled("bitte ein bite"), "bitte ein bite");
    // An apostrophe is part of the word.
    assert_eq!(spelled("gibt's"), "gibt's");
    // Case alone is the fixer's.
    assert_eq!(spelled("ein byte"), "ein byte");
}

#[test]
fn f1_8_s4a_the_fixed_lines_are_written_the_script_s_way_and_listed() {
    let root = crate::common::temp_dir_tagged("script-spelling");
    let dir = root.join("lecture.naivepost");
    std::fs::create_dir_all(&dir).expect("the project folder");
    naivepost::project::save(
        &naivepost::project::Project {
            context: CONTEXT.to_string(),
            ..Default::default()
        },
        &dir,
    )
    .expect("the project file");
    let tree = naivepost::layout::Tree::new(&dir).expect("a tree");
    let lines = vec![Line {
        start: 1.5,
        end: 4.0,
        speaker: "SPEAKER_00".into(),
        text: "Der Defaultwert ist groß.".into(),
    }];
    naivepost::fix_transcripts::write_fixed(&tree, "cam", true, false, &lines).expect("written");
    let fixed =
        naivepost::textfmt::read_lines(&tree.transcript_fixed_tsv("cam")).expect("the fixed lines");
    assert_eq!(fixed[0].text, "Der Default-Wert ist gross.");
    let srt = std::fs::read_to_string(tree.subtitles_srt("cam")).expect("the subtitles");
    assert!(srt.contains("Der Default-Wert ist gross."), "{srt}");
    let record = std::fs::read_to_string(tree.script_spelling_tsv("cam")).expect("the record");
    assert!(
        record.contains("1.50\tDefaultwert\tDefault-Wert"),
        "{record}"
    );
    // Written again with nothing to respell, the record goes.
    let plain = vec![Line {
        text: "Nichts davon.".into(),
        ..lines[0].clone()
    }];
    naivepost::fix_transcripts::write_fixed(&tree, "cam", true, false, &plain).expect("written");
    assert!(!tree.script_spelling_tsv("cam").exists());
    let _ = std::fs::remove_dir_all(&root);
}
