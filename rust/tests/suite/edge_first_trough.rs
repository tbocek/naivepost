//! 04 F1.11 (new, 2026-11-13) "next to the word that stays": the edge follows the word's tail over its ripple,
//! goes into the FIRST trough and stands a pad past its floor; what sounds after that trough is not the word's.

use naivepost::edges::{AlignedWord, Edges, EDGE_PAD};
use naivepost::wave::Wave;

const HZ: f64 = 200.0;

/// An envelope from (seconds, level) runs, at 200 Hz.
fn envelope(runs: &[(f64, u8)]) -> Edges {
    let mut peaks = Vec::new();
    for (seconds, level) in runs {
        peaks.extend(std::iter::repeat_n(*level, (seconds * HZ).round() as usize));
    }
    Edges::new(
        Wave {
            hz: HZ,
            chans: vec![peaks],
        },
        0.0,
    )
}

fn word(s: f64, e: f64) -> AlignedWord {
    AlignedWord {
        word: String::new(),
        s,
        e,
    }
}

#[test]
fn f1_11_the_edge_stays_in_the_first_trough_after_the_kept_word() {
    // 10-htlc "…sechsundfünfzig | und": the kept word, a short dip, the dropped word's first sound, and only
    // then, just before the dropped word's stamped start, the quietest instant of the reach.
    let edges = envelope(&[
        (1.0, 0),
        (1.0, 200), // the kept word, 1.0 to 2.0
        (0.05, 20), // its trough
        (0.25, 90), // the dropped word's onset, ahead of its stamp
        (0.05, 0),  // quieter than the trough, 0.3 s on
        (1.0, 200),
    ]);
    let placed = edges.end_after(&word(1.0, 2.0), 2.35);
    assert!(
        placed < 2.0 + 0.05 + 0.011,
        "in the trough next to the word, not 0.3 s on where it is quietest: {placed}"
    );
    assert!(placed >= 2.0);

    // The same toward the front: before a kept word the cut resumes in the trough next to it.
    let edges = envelope(&[
        (1.0, 200),
        (0.05, 0),  // quietest, 0.3 s before the word
        (0.25, 90), // the dropped word's last sound
        (0.05, 20), // the trough next to the kept word
        (1.0, 200), // the kept word, 1.35 on
        (1.0, 0),
    ]);
    let placed = edges.start_before(&word(1.35, 2.35), 1.0);
    assert!(
        placed > 1.35 - 0.05 - EDGE_PAD - 0.011 && placed <= 1.35,
        "{placed}"
    );
}

#[test]
fn f1_11_a_tail_is_followed_over_its_ripple() {
    // "…werden." stamped to end at 2.0 while its sound goes on for 60 ms, one low bucket at the stamp itself
    // (a quarter of the peak is 50: the tail's 80 is the word, the 30 a ripple, the 4 after it its end).
    let edges = envelope(&[
        (1.0, 0),
        (1.0, 200),
        (0.005, 30),
        (0.06, 80),
        (0.05, 4),
        (1.0, 0),
    ]);
    let placed = edges.end_after(&word(1.0, 2.0), 2.4);
    assert!(placed >= 2.065, "past the tail, not on the stamp: {placed}");
    assert!(
        placed <= 2.065 + 0.06 + 0.011,
        "and not far into the silence: {placed}"
    );
}
