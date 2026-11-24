//! §07 F4.1 S5 refit: a clip split around a line keeps the line with the piece its own second stands in. First
//! rewrite: the piece overlapping most of the old clip took it, so a line in the shorter half moved to the other.

use naivepost::cut::Seg;
use naivepost::narration::Entry;

#[test]
fn f4_1_s5_refit_keeps_a_line_with_the_piece_that_holds_it() {
    // The old clip 0–30 is now 0–8 and 8–30; the line speaks at 4 s, in the short piece.
    let segs = vec![
        Seg {
            s: 0.0,
            e: 8.0,
            ..Default::default()
        },
        Seg {
            s: 8.0,
            e: 30.0,
            ..Default::default()
        },
    ];
    let mut entries = vec![Entry {
        s: 0.0,
        e: 30.0,
        at: 4.0,
        text: "early".into(),
        ..Default::default()
    }];
    let (moved, orphan) = naivepost::shell::refit(&segs, &mut entries);
    assert_eq!((moved, orphan), (1, 0));
    assert_eq!(
        (entries[0].s, entries[0].e, entries[0].at),
        (0.0, 8.0, 4.0),
        "it stays where it is heard"
    );
}
