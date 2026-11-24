//! §07 F4.1 S4: a narration run's lines land on the clips it was asked to write; a line typed into another clip
//! while the model answered stands. First rewrite: the record taken at the press replaced everything.

use naivepost::narrate_run::landed_over;
use naivepost::narration::{Entry, Narration};

fn line(s: f64, e: f64, text: &str) -> Entry {
    Entry {
        s,
        e,
        at: 1.0,
        text: text.into(),
        ..Default::default()
    }
}

#[test]
fn f4_1_s4_a_run_keeps_lines_typed_while_it_ran() {
    // The run was asked for clip 20–40; the press saw clip 0–20 empty.
    let record = Narration {
        entries: vec![line(0.0, 20.0, ""), line(20.0, 40.0, "the model's line")],
        silent: Vec::new(),
    };
    // Meanwhile the person typed into clip 0–20.
    let now = vec![line(0.0, 20.0, "typed while it ran"), line(20.0, 40.0, "")];
    let landed = landed_over(&record, &now, &[(20.0, 40.0)]);
    let texts: Vec<&str> = landed
        .entries
        .iter()
        .map(|entry| entry.text.as_str())
        .collect();
    assert_eq!(texts, vec!["typed while it ran", "the model's line"]);
}
