//! P.machine.fixTries (10-parameters): how many asks one block of the transcript fixer gets (F1.8).

use std::cell::Cell;

use crate::common::params::{self, Family};
use naivepost::fix_transcripts as fix;
use naivepost::textfmt::Line;

/// One ASR row, ten seconds long, so a block of N reads as N distinct rows.
fn lines(count: usize) -> Vec<Line> {
    (0..count)
        .map(|index| Line {
            start: index as f64 * 10.0,
            end: index as f64 * 10.0 + 9.0,
            speaker: "SPEAKER_00".into(),
            text: format!("uh number {index} about the thing"),
        })
        .collect()
}

#[test]
fn p_machine_fixtries_s2_an_unfixable_block_is_asked_twice_and_no_more() {
    let asked = Cell::new(0);
    let outcome = fix::fix_block(&lines(2), "", |_| {
        asked.set(asked.get() + 1);
        // Refused every time: a row that is not in this block, which the tool answers by name.
        Ok(vec![fix::Reply::Fix {
            n: 99,
            text: "not a row of this block".into(),
        }])
    })
    .unwrap();

    assert_eq!(asked.get(), fix::attempts());
    assert!(!outcome.valid, "out of tries");
    assert_eq!(outcome.fixed, 0, "nothing was fixed");
    assert_eq!(
        outcome.lines,
        lines(2),
        "the ASR's own lines stand untouched"
    );
}

#[test]
fn p_machine_fixtries_s3_the_second_try_can_repair_what_the_first_lost() {
    let seen = std::cell::RefCell::new(Vec::<String>::new());
    let outcome = fix::fix_block(&lines(2), "", |ask| {
        seen.borrow_mut().push(ask.to_string());
        if seen.borrow().len() == 1 {
            // First answer refused: one row right, one row out of the block.
            return Ok(vec![
                fix::Reply::Fix {
                    n: 1,
                    text: "cleaned first line".into(),
                },
                fix::Reply::Fix {
                    n: 9,
                    text: "out of range".into(),
                },
            ]);
        }
        // Second answer: both rows addressed and the reply closed with finish.
        Ok(vec![
            fix::Reply::Fix {
                n: 1,
                text: "cleaned first line".into(),
            },
            fix::Reply::Fix {
                n: 2,
                text: "cleaned second line".into(),
            },
        ])
    })
    .unwrap();

    let asks = seen.borrow();
    assert_eq!(asks.len(), 2, "saved on the retry, within the bound");
    assert!(outcome.valid);
    assert_eq!(outcome.fixed, 2);
    assert_eq!(outcome.lines[0].text, "cleaned first line");
    assert_eq!(outcome.lines[1].text, "cleaned second line");
    // The second ask carries the refusal it has to correct.
    assert!(!asks[0].contains("refused"));
    assert!(
        asks[1].contains("The previous answer was refused"),
        "{}",
        asks[1]
    );
    assert!(
        asks[1].contains("line 9 is not in this block"),
        "{}",
        asks[1]
    );
}

#[test]
fn p_machine_fixtries_s5_the_give_up_line_says_refused_not_crashed() {
    let log = fix::give_up_log("lecture", 2, 5);
    assert!(log.contains("lecture"), "{log}");
    assert!(
        log.contains("block 3/5"),
        "one-based position in the source: {log}"
    );
    assert!(log.contains("kept its ASR text"), "{log}");
    assert!(
        log.contains(&format!("refused {} times", fix::BLOCK_TRIES)),
        "{log}"
    );
    assert!(log.starts_with("!!!"), "it is an error line: {log}");
}

#[test]
fn p_machine_fixtries_s6_family_is_machine_and_the_row_is_deliberately_unrowed() {
    assert_eq!(params::family("P.machine.fixTries"), Family::Machine);
    // No row: §04#4 does not list this id, so the value lives with its rule in fix_transcripts::BLOCK_TRIES.
    assert!(
        params::find("P.machine.fixTries").is_none(),
        "unrowed by design; see BLOCK_TRIES' doc comment"
    );
    let blocks = params::find("P.machine.fixBlockLines");
    assert!(
        blocks.is_some(),
        "P.machine.fixBlockLines should have a row"
    );
    assert_eq!(blocks.unwrap().from, "prepare::FIX_BLOCK_LINES");
}

/// The model hands back the recogniser's bare words: valid but cleaning nothing, so the block is asked again.
#[test]
fn f1_8_a_block_handed_back_raw_is_asked_again() {
    use naivepost::fix_transcripts::{fix_block, AnsweredRow, Reply};
    use naivepost::textfmt::Line;
    let line = |text: &str| Line {
        start: 1.0,
        end: 5.0,
        speaker: "SPEAKER_00".to_string(),
        text: text.to_string(),
    };
    let row = |text: &str| {
        vec![Reply::Row(AnsweredRow {
            start: 1.0,
            end: 5.0,
            speaker: "SPEAKER_00".to_string(),
            text: text.to_string(),
        })]
    };
    let raw = "sollen sie verstehen wie sich web architektur entwickelt";
    let clean = "Sollen Sie verstehen, wie sich Web-Architektur entwickelt.";
    let mut asks = Vec::new();
    let outcome = fix_block(&[line(raw)], "", |message| {
        asks.push(message.to_string());
        Ok(row(if asks.len() == 1 { raw } else { clean }))
    })
    .expect("the block runs");
    assert_eq!(asks.len(), 2, "asked again");
    assert!(
        asks[1].contains("gave every line back unchanged"),
        "and told why"
    );
    assert!(outcome.valid);
    assert_eq!(outcome.lines[0].text, clean);

    // Too short to clean: unchanged is the right answer.
    let mut asked = 0;
    let outcome = fix_block(&[line("und noch äh")], "", |_| {
        asked += 1;
        Ok(row("und noch äh"))
    })
    .expect("the block runs");
    assert_eq!(asked, 1);
    assert!(outcome.valid);
}

/// F1.8: an answer that gives the lines back as the recogniser heard them is refused, and the second ask puts what
/// was wrong BEFORE the lines, where it is read: after them, the model copied the lines back again (11-cloud,
/// 2026-11-28).
#[test]
fn p_machine_fixtries_s4_lines_given_back_raw_are_asked_again_with_the_note_first() {
    let raw: Vec<Line> = (0..2)
        .map(|index| Line {
            start: index as f64 * 10.0,
            end: index as f64 * 10.0 + 9.0,
            speaker: "SPEAKER_00".into(),
            text: format!("und das prinzip dahinter lässt sich einhalten teil {index}"),
        })
        .collect();
    let seen = std::cell::RefCell::new(Vec::<String>::new());
    let outcome = fix::fix_block(&raw, "", |ask| {
        seen.borrow_mut().push(ask.to_string());
        Ok(raw
            .iter()
            .enumerate()
            .map(|(at, line)| fix::Reply::Fix {
                n: at as u32 + 1,
                text: if seen.borrow().len() == 1 {
                    line.text.clone()
                } else {
                    format!("Und das Prinzip, Teil {at}.")
                },
            })
            .collect())
    })
    .unwrap();
    let asks = seen.borrow();
    assert_eq!(asks.len(), 2);
    assert!(outcome.valid, "the second answer is clean text");
    let note = format!("The previous answer was refused: {}", fix::LEFT_RAW);
    assert!(
        asks[1].starts_with(&note),
        "the note opens the second ask: {}",
        asks[1]
    );
    assert!(asks[1].ends_with(&asks[0]), "then the ask as it was");
    assert!(fix::LEFT_RAW.contains("Answer line for line"));
}
