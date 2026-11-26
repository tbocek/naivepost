// §10 P.eng.soundMinPieceSeconds (0.05 s): under it a piece of laid-over sound gets no segment, and nothing is
// split for it; `cut_copy::sound_piece_overlap` answers both `lay_pieces` and `lay_over`.

use crate::common::params;
use naivepost::cut::{Cut, Seg};
use naivepost::cut_copy as cp;
use naivepost::cut_select::Scope;
use naivepost::{cut_select, fx_lane, fx_volume};

use crate::common;
use common::{all_rows, assert_close_nano as assert_close};

const REC: &str = "2026-09-16 17-26-20";
const FILE: &str = "assets/audio.wav";

fn anywhere(id: &str) -> params::Param {
    let mut found = all_rows()
        .into_iter()
        .filter(|row| row.id == id)
        .collect::<Vec<_>>();
    // `P.eng.minPieceSeconds` is catalogued twice by design (Prepare and the Cut page), so take the first.
    assert!(!found.is_empty(), "{id} catalogued nowhere");
    found.pop().unwrap()
}

/// `params::num` trims the trailing zero, so comparing strings would pin a spelling neither side chose.
fn number_anywhere(id: &str) -> f64 {
    anywhere(id)
        .spelled
        .parse()
        .unwrap_or_else(|_| panic!("{id} spells a number"))
}

fn kept(spans: &[(f64, f64)]) -> Cut {
    let mut cut = Cut::default();
    for (s, e) in spans {
        cut.segs.push(Seg {
            s: *s,
            e: *e,
            cam: 0,
            ..Default::default()
        });
    }
    cut
}

fn sound_hand(from: f64, length: f64) -> cp::Hand {
    cp::Hand {
        from,
        length,
        scope: Scope::Sound {
            recording: REC.to_string(),
        },
    }
}

/// Sorted; how s3 checks the picture was left alone.
fn film(cut: &Cut) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = cut
        .segs
        .iter()
        .filter(|seg| seg.ins.is_empty())
        .map(|seg| (seg.s, seg.e))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    spans
}

#[test]
fn p_eng_soundminpieceseconds_s1_the_floor_is_0_05_and_catalogued_once() {
    assert_eq!(cp::MIN_SOUND_PIECE_SECONDS, 0.05);
    assert_eq!(number_anywhere("P.eng.soundMinPieceSeconds"), 0.05);

    assert_eq!(
        anywhere("P.eng.soundMinPieceSeconds").from,
        "cut_copy::MIN_SOUND_PIECE_SECONDS"
    );

    assert_eq!(
        params::family("P.eng.soundMinPieceSeconds"),
        params::Family::Eng
    );

    assert!(
        params::cut()
            .iter()
            .any(|row| row.id == "P.eng.soundMinPieceSeconds"),
        "the sound-over floor belongs to §05-cut#6's list"
    );
}

/// S2: the rule is a floor, not a refusal to lay anything at all.
#[test]
fn p_eng_soundminpieceseconds_s2_a_stretch_over_the_floor_gets_its_piece() {
    let cut = kept(&[(0.0, 10.0)]);
    let footage = &cut.segs[0];

    assert_eq!(cp::sound_piece_overlap(footage, 2.0, 8.0), Some((2.0, 8.0)));

    let hand = sound_hand(2.0, 6.0);
    let pieces = cp::lay_pieces(&cut, FILE, &hand, 2.0, 1.0);
    assert_eq!(pieces.len(), 1, "one kept stretch, one piece");
    assert_eq!((pieces[0].s, pieces[0].e), (2.0, 8.0));
    assert_eq!(
        pieces[0].ins, FILE,
        "the piece names the sound file it plays"
    );
    // `ss` walks with the session second (another item's rule): the piece starts at the span's start.
    assert_close("file second the piece starts at", pieces[0].ss, 1.0);

    // Across a hole the walk carries: `ss` counts the six unplayed seconds as read past.
    let holed = kept(&[(0.0, 10.0), (25.0, 30.0)]);
    let walked = cp::lay_pieces(&holed, FILE, &sound_hand(8.0, 22.0), 8.0, 4.0);
    assert_eq!(walked.len(), 2);
    assert_close(
        "first piece resumes at the span's file second",
        walked[0].ss,
        4.0,
    );
    assert_close("second piece resumes mid-file", walked[1].ss, 21.0);

    let mut cut = kept(&[(0.0, 10.0)]);
    let hand = sound_hand(2.0, 6.0);
    assert_eq!(
        cp::lay_over(&mut cut, FILE, &hand, 2.0, 1.0),
        1,
        "one piece laid"
    );
    assert_eq!(film(&cut), vec![(0.0, 2.0), (8.0, 10.0)]);
}

/// A lay that skipped the piece but still cut the clip would leave a join with nothing heard over it.
#[test]
fn p_eng_soundminpieceseconds_s3_under_the_floor_lays_nothing_and_splits_nothing() {
    let mut cut = kept(&[(0.0, 10.0)]);
    let footage = &cut.segs[0];

    assert_eq!(
        cp::sound_piece_overlap(footage, 9.98, 12.0),
        None,
        "0.02 s is a blink"
    );
    let hand = sound_hand(9.98, 2.0);
    assert!(
        cp::lay_pieces(&cut, FILE, &hand, 9.98, 5.0).is_empty(),
        "no piece is built"
    );

    // The load-bearing part: the footage comes back whole.
    assert_eq!(cp::lay_over(&mut cut, FILE, &hand, 9.98, 5.0), 0);
    assert_eq!(cut.segs.len(), 1, "not split into 0–9.98 and 9.98–10");
    assert_eq!(
        film(&cut),
        vec![(0.0, 10.0)],
        "the picture is exactly what it was"
    );
    assert!(
        cut.segs.iter().all(|seg| seg.ins.is_empty()),
        "no stray sound segment was added"
    );
}

/// S4: a card covers no footage of its own.
#[test]
fn p_eng_soundminpieceseconds_s4_an_insert_is_stepped_over_at_any_length() {
    let card = Seg {
        s: 4.0,
        e: 20.0,
        ins: "assets/card.png".to_string(),
        ..Default::default()
    };
    assert!(
        card.is_overwrite_insert(),
        "the fixture is an over-the-footage card"
    );
    assert_eq!(
        cp::sound_piece_overlap(&card, 0.0, 30.0),
        None,
        "an insert covers no footage, so a sound cannot lie over it"
    );

    // A spliced insert (s == e, its length in `dur`) takes no session seconds to cover.
    let spliced = Seg {
        s: 6.0,
        e: 6.0,
        ins: "copy:12.000".to_string(),
        dur: 8.0,
        ..Default::default()
    };
    assert!(spliced.is_insert(), "the fixture is a spliced copy");
    assert_eq!(cp::sound_piece_overlap(&spliced, 0.0, 30.0), None);

    let mut cut = kept(&[(0.0, 5.0), (25.0, 30.0)]);
    cut.segs.push(card.clone());
    cut.segs.push(spliced.clone());
    let hand = sound_hand(0.0, 30.0);
    let pieces = cp::lay_pieces(&cut, FILE, &hand, 0.0, 0.0);
    // Each kept stretch is asked directly, which is the question `lay_pieces` filters on.
    let asked: Vec<(f64, f64)> = cut
        .segs
        .iter()
        .filter(|seg| seg.ins.is_empty())
        .filter_map(|seg| cp::sound_piece_overlap(seg, 0.0, 30.0))
        .collect();
    assert_eq!(
        asked,
        vec![(0.0, 5.0), (25.0, 30.0)],
        "only the filmed stretches offer a piece"
    );
    assert_eq!(pieces.len(), 2, "and that is what got laid");
    assert_eq!(cp::lay_over(&mut cut, FILE, &hand, 0.0, 0.0), 2);
    // A laid piece is told from an insert by its `lane`: it names the recording it replaces, an insert names none.
    let laid_spans: Vec<(f64, f64)> = cut
        .segs
        .iter()
        .filter(|seg| !seg.lane.is_empty())
        .map(|seg| (seg.s, seg.e))
        .collect();
    assert_eq!(
        laid_spans,
        vec![(0.0, 5.0), (25.0, 30.0)],
        "pieces only where there was picture"
    );
    assert_eq!(
        cut.segs
            .iter()
            .filter(|seg| seg.lane.is_empty() && !seg.ins.is_empty())
            .count(),
        2,
        "the card and the spliced copy both survive as they were"
    );
}

#[test]
fn p_eng_soundminpieceseconds_s5_the_boundary_and_three_look_alike_floors() {
    // Exactly the floor is kept: an overlap clipped to 0.05 by float arithmetic must not be thrown away.
    let clip = kept(&[(0.0, 10.0)]);
    let footage = &clip.segs[0];
    assert_eq!(
        cp::sound_piece_overlap(footage, 0.0, 0.05),
        Some((0.0, 0.05))
    );
    // A ulp under the floor still counts, for the same reason.
    assert!(
        cp::sound_piece_overlap(footage, 0.0, 0.05f64.next_down()).is_some(),
        "a ulp under the floor is the same blink-free piece"
    );
    assert_eq!(cp::sound_piece_overlap(footage, 0.0, 0.0499), None);

    assert_ne!(
        cp::MIN_SOUND_PIECE_SECONDS,
        cut_select::MIN_SECONDS,
        "worth-keeping-after-a-removal is not worth-a-piece-of-laid-sound"
    );
    let piece_floor: f64 = params::find("P.eng.minPieceSeconds")
        .expect("the removal floor is catalogued")
        .spelled
        .parse()
        .unwrap();
    assert_eq!(piece_floor, cut_select::MIN_SECONDS);

    assert_ne!(
        cp::MIN_SOUND_PIECE_SECONDS,
        fx_lane::MIN_BAND_SECONDS,
        "the drag floor is not the sound-piece floor"
    );
    assert_eq!(
        number_anywhere("P.eng.effectMinSeconds"),
        fx_lane::MIN_BAND_SECONDS
    );

    assert_ne!(
        cp::MIN_SOUND_PIECE_SECONDS,
        fx_volume::MIN_SECONDS,
        "a form's typed floor is not a laying floor"
    );
    assert_eq!(
        number_anywhere("effects.volumeMinSeconds"),
        fx_volume::MIN_SECONDS
    );

    let sources = [
        anywhere("P.eng.soundMinPieceSeconds").from,
        anywhere("P.eng.minPieceSeconds").from,
        anywhere("P.eng.effectMinSeconds").from,
        anywhere("effects.volumeMinSeconds").from,
    ];
    for (i, a) in sources.iter().enumerate() {
        for (j, b) in sources.iter().enumerate() {
            if i != j {
                assert_ne!(a, b, "two of these floors share a constant: {a} / {b}");
            }
        }
    }
}
