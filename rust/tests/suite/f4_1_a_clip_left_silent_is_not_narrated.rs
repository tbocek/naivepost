//! 07 F4.1 / 12 §3.24 (2026-11-22, the person: "Both A"): ▶ Write-and-speak respects a clip left silent on purpose.
//! Deleting a clip's last line marks it "plays its own audio"; the run then neither asks the model about it (with the
//! rewrite toggle off or on) nor lands a line the model returns for it, and the clip stays on the silent list. A clip
//! that got a line by hand since is narrated as any other. With nothing left to write, the run makes no call.

use naivepost::narrate_run::{self, Written};
use naivepost::narration::{Entry, Narration, Silent};

const A: (f64, f64) = (0.0, 10.0);
const B: (f64, f64) = (10.0, 20.0);
const C: (f64, f64) = (20.0, 30.0);

fn line(clip: (f64, f64), text: &str) -> Entry {
    Entry {
        s: clip.0,
        e: clip.1,
        text: text.into(),
        emotion: "calm".into(),
        ..Default::default()
    }
}

/// A has a line, B was left silent (its last line deleted), C has none.
fn record() -> Narration {
    Narration {
        entries: vec![line(A, "a line")],
        silent: vec![Silent { s: B.0, e: B.1 }],
    }
}

#[test]
fn f4_1_the_run_does_not_ask_about_a_clip_left_silent() {
    let clips = [A, B, C];
    let plan = narrate_run::plan_run(false, &clips, &record(), "aria");
    assert_eq!(
        plan.clips,
        vec![C],
        "only the clip with no line and no silence"
    );
    let plan = narrate_run::plan_run(true, &clips, &record(), "aria");
    assert_eq!(
        plan.clips,
        vec![A, C],
        "rewriting every line still leaves B alone"
    );

    // A line typed into B by hand since: B is narrated as any other clip again.
    let mut typed = record();
    typed.entries.push(line(B, "typed by hand"));
    let plan = narrate_run::plan_run(true, &clips, &typed, "aria");
    assert_eq!(plan.clips, vec![A, B, C]);
}

#[test]
fn f4_1_a_line_for_a_clip_left_silent_is_not_landed() {
    let written = [
        Written {
            start: B.0,
            end: B.1,
            at: 1.0,
            text: "over the demo".into(),
            emotion: "calm".into(),
        },
        Written {
            start: C.0,
            end: C.1,
            at: 1.0,
            text: "for C".into(),
            emotion: "calm".into(),
        },
    ];
    let folded = narrate_run::fold_written(&record(), &written);
    let texts: Vec<&str> = folded.entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, vec!["a line", "for C"]);
    assert!(folded.left_silent(B.0, B.1), "B keeps its silence");
}

#[test]
fn f4_1_with_nothing_to_write_the_log_says_no_call() {
    let plan = narrate_run::plan_run(false, &[A, B], &record(), "aria");
    assert!(plan.clips.is_empty());
    assert!(
        plan.log
            .ends_with("nothing to write, speaking the lines there"),
        "{}",
        plan.log
    );
}
