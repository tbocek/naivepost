//! A block answered with its cleaned text alone keeps the fix: one line takes the sentence, several lines each take
//! their own stretch of the paragraph. Anything less certain is still refused.

use naivepost::fix_transcripts::{fix_block, Reply, ONE_PARAGRAPH};
use naivepost::textfmt::Line;

fn line(text: &str) -> Line {
    Line {
        start: 0.6,
        end: 4.76,
        speaker: "SPEAKER_00".into(),
        text: text.into(),
    }
}

const ASR: &str = "then the black cats it's a wild dry at the moment so see you next week";

fn answered(lines: &[Line], bare: &str) -> (bool, Vec<String>) {
    let bare = bare.to_string();
    let out = fix_block(lines, "", |_| Ok(vec![Reply::Bare(bare.clone())])).unwrap();
    (
        out.valid,
        out.lines.iter().map(|l| l.text.clone()).collect(),
    )
}

#[test]
fn a_one_line_block_takes_the_sentence_and_keeps_its_time_and_speaker() {
    let fixed = "Then the black cats, it's a wild ride at the moment. So see you next week.";
    let lines = [line(ASR)];
    let out = fix_block(&lines, "", |_| Ok(vec![Reply::Bare(fixed.to_string())])).unwrap();
    assert!(out.valid);
    assert_eq!(out.lines[0].text, fixed);
    assert_eq!((out.lines[0].start, out.lines[0].end), (0.6, 4.76));
    assert_eq!(out.lines[0].speaker, "SPEAKER_00");
}

#[test]
fn a_remark_about_the_line_is_not_the_line() {
    let (valid, texts) = answered(&[line(ASR)], "Sure, I can help with that transcript.");
    assert!(!valid);
    assert_eq!(texts, [ASR]);
}

#[test]
fn a_longer_block_cannot_tell_where_a_sentence_belongs() {
    let (valid, _) = answered(&[line(ASR), line("second line")], ASR);
    assert!(!valid);
}

fn at(start: f64, end: f64, text: &str) -> Line {
    Line {
        start,
        end,
        speaker: "SPEAKER_00".into(),
        text: text.into(),
    }
}

/// 11-scaling, 2026-11-20 09-50-00: a two-line block, answered first with this one paragraph (refused, "no lines")
/// and then with the lines exactly as asked (refused, raw), so the recording kept its ASR text.
fn scaling_block() -> [Line; 2] {
    [
        at(0.93, 12.21, "die fraud proofs mit der challenge periode die sind einfacher und diese rollups sind auch mit der ethereum kompatibel und so können sie smart contracts praktisch"),
        at(12.21, 21.33, "unverändert deployen der nachteil einer auszahlung auf layer eins dauert so lange wie die challenge periode beispiele sind"),
    ]
}

const SCALING_ANSWER: &str = "Die Fraud Proofs mit der Challenge Periode, die sind einfacher, und diese Rollups sind auch mit Ethereum kompatibel, und so können sie Smart Contracts praktisch unverändert deployen. Der Nachteil: Eine Auszahlung auf Layer eins dauert so lange wie die Challenge Periode. Beispiele sind";

#[test]
fn a_longer_block_answered_as_one_paragraph_gives_each_line_its_own_words() {
    let lines = scaling_block();
    let mut asks = 0;
    let out = fix_block(&lines, "", |_| {
        asks += 1;
        Ok(vec![Reply::Bare(SCALING_ANSWER.to_string())])
    })
    .unwrap();
    assert!(out.valid, "the paragraph is the fix");
    assert_eq!(asks, 1, "taken on the first answer, no retry");
    let texts: Vec<&str> = out.lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Die Fraud Proofs mit der Challenge Periode, die sind einfacher, und diese Rollups sind auch mit Ethereum kompatibel, und so können sie Smart Contracts praktisch",
            "unverändert deployen. Der Nachteil: Eine Auszahlung auf Layer eins dauert so lange wie die Challenge Periode. Beispiele sind",
        ]
    );
    let times: Vec<(f64, f64, &str)> = out
        .lines
        .iter()
        .map(|l| (l.start, l.end, l.speaker.as_str()))
        .collect();
    assert_eq!(
        times,
        [(0.93, 12.21, "SPEAKER_00"), (12.21, 21.33, "SPEAKER_00")],
        "every line keeps its own time and speaker"
    );
}

#[test]
fn a_paragraph_that_leaves_a_line_without_its_words_is_refused_and_the_retry_asks_for_clean_lines()
{
    let lines = scaling_block();
    // Only the first line's words: the second line has none of its own in the answer.
    let first_only = "Die Fraud Proofs mit der Challenge Periode, die sind einfacher, und diese Rollups sind auch mit Ethereum kompatibel.";
    let mut asked = Vec::new();
    let out = fix_block(&lines, "", |message| {
        asked.push(message.to_string());
        Ok(vec![Reply::Bare(first_only.to_string())])
    })
    .unwrap();
    assert!(!out.valid);
    assert_eq!(out.lines[0].text, lines[0].text, "the ASR text stands");
    assert!(
        asked[1].ends_with(&format!("The previous answer was refused: {ONE_PARAGRAPH}")),
        "the retry says why: {}",
        asked[1]
    );
    assert!(
        ONE_PARAGRAPH.contains("cleaned text"),
        "and asks for the cleaned text, not the lines as sent"
    );
}

#[test]
fn a_raw_paragraph_is_still_raw() {
    let lines = scaling_block();
    let raw = format!("{} {}", lines[0].text, lines[1].text);
    let (valid, texts) = answered(&lines, &raw);
    assert!(!valid, "the recogniser's words back, joined, clean nothing");
    assert_eq!(texts, [lines[0].text.clone(), lines[1].text.clone()]);
}

#[test]
fn a_remark_for_a_longer_block_is_told_it_held_no_lines() {
    let lines = scaling_block();
    let mut asked = Vec::new();
    let out = fix_block(&lines, "", |message| {
        asked.push(message.to_string());
        Ok(vec![Reply::Bare(
            "Sure, I can clean these lines for you.".to_string(),
        )])
    })
    .unwrap();
    assert!(!out.valid);
    assert!(
        asked[1].ends_with(&format!(
            "The previous answer was refused: {}",
            naivepost::fix_transcripts::NO_LINES
        )),
        "a remark is not a paragraph of the text: {}",
        asked[1]
    );
}
