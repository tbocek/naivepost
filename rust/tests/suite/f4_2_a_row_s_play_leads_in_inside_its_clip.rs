//! §07 §1: a row's ▶ leads its line in from three seconds ahead, never from before its own clip starts nor over an
//! earlier line of the clip. First rewrite: the floor was 0, so a line a second into its clip was led in from the
//! clip before.

use naivepost::narrate_screen::{audition, audition_floor, Audition};
use naivepost::narration::Entry;

fn line(s: f64, at: f64) -> Entry {
    Entry {
        s,
        e: s + 20.0,
        at,
        text: "words".into(),
        ..Default::default()
    }
}

#[test]
fn f4_2_a_row_s_play_leads_in_inside_its_clip() {
    let entries = vec![line(0.0, 5.0), line(40.0, 1.0), line(40.0, 9.0)];
    // One second into the clip at 40 s: the lead-in stops at the clip's start.
    let floor = audition_floor(&entries, &entries[1]);
    assert_eq!(floor, 40.0);
    let (case, _) = audition(false, false, false, false, 2, floor, 41.0);
    assert_eq!(case, Audition::Speak { from: 40.0 });
    // The second line of the clip stops at the first one's moment.
    assert_eq!(audition_floor(&entries, &entries[2]), 41.0);
}
