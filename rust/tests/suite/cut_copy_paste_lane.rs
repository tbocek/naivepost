//! F2.9 Copy, Paste (spec/05-cut.md) against `naivepost::cut_copy`: what ⧉ Copy takes and refuses, and where ⧉ Paste
//! puts the seconds.

use naivepost::cut::{Cut, Seg};
use naivepost::cut_copy as cp;
use naivepost::cut_screen::cut_seconds;
use naivepost::cut_select::{Scope, Selection};
use naivepost::tools;

/// The recording a lane names — `Cut::lanes`' key and every laid piece's `lane`.
const REC: &str = "2026-09-16 17-26-20";
/// A file second the copied sound is read from, so a laid piece can be told from the footage it stands over.
const FILE: &str = "assets/audio.wav";

fn footage_selection(start: f64, end: f64) -> Selection {
    Selection {
        start,
        end,
        scope: Scope::Footage { row: 0 },
    }
}

fn sound_selection(start: f64, end: f64) -> Selection {
    Selection {
        start,
        end,
        scope: Scope::Sound {
            recording: REC.to_string(),
        },
    }
}

/// The hand after an allowed copy, panicking with the refusal otherwise.
fn taken(selection: &Selection) -> cp::Hand {
    match cp::copy(Some(selection)) {
        cp::Take::Taken(hand) => hand,
        cp::Take::TooShort(why) => panic!("copy refused for length: {why}"),
        cp::Take::NothingSelected(why) => panic!("copy refused: {why}"),
    }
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

/// Every kept footage span, sorted: how a paste is checked to leave the picture alone.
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

/// Laid pieces: each names a recording and reads a file second, unlike a pasted card (both carry `ins`).
fn pieces(cut: &Cut) -> Vec<(f64, f64, f64)> {
    let mut found: Vec<(f64, f64, f64)> = cut
        .segs
        .iter()
        .filter(|seg| seg.lane == REC && !seg.ins.is_empty() && seg.ss > 0.0)
        .map(|seg| (seg.s, seg.e, seg.ss))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

fn is_close(got: f64, want: f64) -> bool {
    (got - want).abs() < 1e-9
}

/// S1: ⧉ Copy takes ≥ 1 s (`P.policy.minSceneSeconds`) whole, and a right-to-left drag gives the same seconds.
#[test]
fn f2_9_s1_a_second_of_selection_is_taken_in_hand() {
    let hand = taken(&footage_selection(12.0, 20.0));
    assert!(
        is_close(hand.from, 12.0),
        "from is the lower end, got {}",
        hand.from
    );
    assert!(
        is_close(hand.length, 8.0),
        "eight seconds, got {}",
        hand.length
    );
    assert_eq!(
        hand.scope,
        Scope::Footage { row: 0 },
        "what was drawn on travels with the seconds"
    );

    let backwards = taken(&footage_selection(20.0, 12.0));
    assert!(
        is_close(backwards.from, 12.0),
        "a right-to-left drag starts where the seconds start"
    );
    assert!(
        is_close(backwards.length, 8.0),
        "and is still eight seconds of them"
    );

    // Exactly a second is the shortest thing that can be taken.
    assert!(
        matches!(
            cp::copy(Some(&footage_selection(4.0, 5.0))),
            cp::Take::Taken(_)
        ),
        "1.0 s is enough"
    );
    assert!(
        matches!(
            cp::copy(Some(&footage_selection(4.0, 4.99))),
            cp::Take::TooShort(_)
        ),
        "0.99 s is not"
    );
}

/// S1: the refusals in words: an under-floor stretch to two decimals, and an empty band says where to draw.
#[test]
fn f2_9_s1_under_a_second_there_is_nothing_worth_copying() {
    let cp::Take::TooShort(why) = cp::copy(Some(&footage_selection(4.0, 4.5))) else {
        panic!("half a second must not be copyable");
    };
    assert_eq!(
        why,
        "the selection is 0.50 s \u{2014} under 1 s there is nothing worth copying"
    );

    let cp::Take::NothingSelected(why) = cp::copy(None) else {
        panic!("an empty band cannot be copied")
    };
    assert_eq!(
        why,
        "select a stretch of the pictures or of their sound first \u{2014} \u{29c9} Copy takes the selection in hand"
    );
}

#[test]
fn f2_9_s1_taking_a_copy_leaves_the_selection_on_the_band() {
    let film = footage_selection(12.0, 20.0);
    let _hand = taken(&film);
    assert!(
        is_close(film.start, 12.0) && is_close(film.end, 20.0),
        "the band still spans what it spanned"
    );
    assert_eq!(film.scope, Scope::Footage { row: 0 });

    let sound = sound_selection(12.0, 20.0);
    let _hand = taken(&sound);
    assert_eq!(
        sound.scope,
        Scope::Sound {
            recording: REC.to_string()
        },
        "a lane's band still names its recording"
    );
}

#[test]
fn f2_9_s1_the_hand_says_what_it_holds() {
    let hand = taken(&footage_selection(12.0, 20.0));
    assert_eq!(
        cp::copied_status(&hand),
        "copied 00:12 \u{2013} 00:20 (8.0 s) \u{2014} click where it goes, then \u{29c9} Paste"
    );

    let sound = taken(&sound_selection(12.0, 20.0));
    assert_eq!(
        cp::copied_status(&sound),
        format!("copied 8.0 s of {REC} (00:12 \u{2013} 00:20) \u{2014} click where it goes, then \u{29c9} Paste")
    );

    assert!(
        cp::copied_status(&hand).contains(&tools::mm_ss(hand.from)),
        "the status quotes the hand"
    );
}

/// S2: a footage paste is a spliced insert `copy:<seconds>` (`s == e` with a `dur`), its name round-tripping.
#[test]
fn f2_9_s2_a_footage_paste_is_a_spliced_copy_card() {
    let hand = taken(&footage_selection(12.0, 20.0));
    let card = cp::spliced(&hand, 30.0);
    assert!(
        is_close(card.s, 30.0) && is_close(card.e, 30.0),
        "s == e opens the cut there"
    );
    assert!(is_close(card.dur, 8.0), "and it owns eight seconds");
    assert!(card.is_insert(), "a card covers no footage of its own");
    assert_eq!(
        card.copy_seconds(),
        Some(12.0),
        "the file name is copy:<seconds> the source started at"
    );
    assert!(
        is_close(card.ss, 0.0),
        "a card reads no file second, which keeps it spliced and not overwriting"
    );
}

#[test]
fn f2_9_s2_pasting_footage_lengthens_the_cut_and_names_both_totals() {
    let mut cut = kept(&[(0.0, 30.0), (40.0, 70.0)]);
    assert!(
        is_close(cut_seconds(&cut), 60.0),
        "the two stretches are a minute"
    );

    let mut hand: Option<cp::Hand> = Some(taken(&footage_selection(12.0, 20.0)));
    let said = cp::paste(
        &mut cut,
        &mut hand,
        Some(35.0),
        FILE,
        12.0,
        &[REC.to_string()],
    )
    .expect("a footage paste needs only a line");
    assert_eq!(
        said,
        "pasted 8.0 s from 00:12 at 00:35 \u{2014} the cut is 01:08, was 01:00"
    );

    assert_eq!(
        cut.segs
            .iter()
            .filter(|seg| seg.copy_seconds().is_some())
            .count(),
        1,
        "the card is in the cut"
    );
    assert!(
        is_close(cut_seconds(&cut), 68.0),
        "and the cut really did grow by eight seconds"
    );
}

#[test]
fn f2_9_s2_a_paste_needs_a_line_first() {
    let mut cut = kept(&[(0.0, 30.0)]);
    let mut hand: Option<cp::Hand> = Some(taken(&footage_selection(12.0, 20.0)));
    assert_eq!(
        cp::paste(&mut cut, &mut hand, None, FILE, 12.0, &[REC.to_string()]).unwrap_err(),
        cp::NO_LINE_YET
    );
    assert!(
        hand.is_some(),
        "the seconds are still in hand for when the line exists"
    );
    assert_eq!(cut.segs.len(), 1, "and nothing was placed at zero");
}

/// S2: a sound copy crossing a hole becomes one piece per kept stretch, each reading its own part of the file.
#[test]
fn f2_9_s2_sound_is_laid_over_the_kept_footage_in_pieces() {
    let mut cut = kept(&[(0.0, 20.0), (30.0, 40.0)]);
    // Twenty seconds laid at 14 run to 34: six seconds and four, the hole from 20 to 30 never played.
    let hand = taken(&sound_selection(50.0, 70.0));
    assert_eq!(
        cp::footage_stretches(&cut, 14.0, 22.0),
        vec![(14.0, 20.0)],
        "a span that stops short of the next stretch sees one"
    );
    assert_eq!(
        cp::footage_stretches(&cut, 14.0, 34.0),
        vec![(14.0, 20.0), (30.0, 34.0)],
        "and two once it reaches the next"
    );

    let laid = cp::lay_over(&mut cut, FILE, &hand, 14.0, 5.0);
    assert_eq!(laid, 2, "one piece per kept stretch");

    let pieces = pieces(&cut);
    assert_eq!(pieces.len(), 2);
    assert!(
        is_close(pieces[0].0, 14.0) && is_close(pieces[0].1, 20.0),
        "the first piece runs to the hole"
    );
    assert!(
        is_close(pieces[0].2, 5.0),
        "and starts at the file second it was copied from"
    );
    assert!(
        is_close(pieces[1].0, 30.0) && is_close(pieces[1].1, 34.0),
        "the second resumes where the footage came back"
    );
    assert!(
        is_close(pieces[1].2, 21.0),
        "sixteen seconds into the file: where the copy stands at 30, hole and all"
    );
    for seg in cut
        .segs
        .iter()
        .filter(|seg| seg.lane == REC && !seg.ins.is_empty())
    {
        // One lane name for the whole span, however many pieces.
        assert_eq!(seg.lane, REC);
    }

    assert_eq!(film(&cut), vec![(0.0, 14.0), (34.0, 40.0)]);
    assert_eq!(
        cp::laid_status(20.0, REC, 2, 14.0),
        format!("laid 20.0 s of {REC} over 2 stretches of footage at 00:14")
    );
}

#[test]
fn f2_9_s2_one_stretch_says_the_footage_not_stretches() {
    let mut cut = kept(&[(10.0, 24.0)]);
    let hand = taken(&sound_selection(12.0, 20.0));
    assert_eq!(cp::lay_over(&mut cut, FILE, &hand, 14.0, 5.0), 1);

    let pieces = pieces(&cut);
    assert_eq!(pieces.len(), 1);
    assert!(
        is_close(pieces[0].0, 14.0) && is_close(pieces[0].1, 22.0),
        "one piece inside the stretch"
    );
    assert_eq!(film(&cut), vec![(10.0, 14.0), (22.0, 24.0)]);

    let before = kept(&[(10.0, 24.0)]);
    assert!(
        is_close(cut_seconds(&cut), cut_seconds(&before)),
        "no second was added by laying a sound over it"
    );
    assert_eq!(
        cp::laid_status(8.0, REC, 1, 14.0),
        format!("laid 8.0 s of {REC} over the footage at 00:14")
    );
}

#[test]
fn f2_9_s2_a_sound_with_no_picture_under_it_is_refused_and_stays_in_hand() {
    let mut cut = kept(&[(0.0, 20.0)]);
    let mut hand: Option<cp::Hand> = Some(taken(&sound_selection(12.0, 20.0)));
    let before = cut.segs.clone();

    assert_eq!(
        cp::no_footage_status(50.0),
        "the cut keeps no footage at 00:50 \u{2014} a sound needs a picture under it".to_string()
    );
    assert_eq!(
        cp::paste(
            &mut cut,
            &mut hand,
            Some(50.0),
            FILE,
            12.0,
            &[REC.to_string()]
        )
        .unwrap_err(),
        cp::no_footage_status(50.0)
    );

    assert!(hand.is_some(), "the copy survives a paste that missed");
    assert_eq!(cut.segs, before, "and the miss changed nothing");
}

#[test]
fn f2_9_s2_an_insert_is_not_a_picture_under_a_sound() {
    let mut cut = Cut::default();
    cut.segs.push(Seg {
        s: 40.0,
        e: 40.0,
        ins: "assets/sting.mp4".into(),
        dur: 3.0,
        ..Default::default()
    });

    assert!(
        cp::footage_stretches(&cut, 38.0, 44.0).is_empty(),
        "an insert stands over no footage"
    );

    let mut hand: Option<cp::Hand> = Some(taken(&sound_selection(12.0, 20.0)));
    assert_eq!(
        cp::paste(
            &mut cut,
            &mut hand,
            Some(40.0),
            FILE,
            12.0,
            &[REC.to_string()]
        )
        .unwrap_err(),
        cp::no_footage_status(40.0)
    );
    assert_eq!(cut.segs.len(), 1, "nothing was laid over the card");
}

#[test]
fn f2_9_s2_pasting_consumes_the_copy_once() {
    let mut cut = kept(&[(0.0, 30.0)]);
    let mut hand: Option<cp::Hand> = Some(taken(&footage_selection(12.0, 20.0)));
    cp::paste(
        &mut cut,
        &mut hand,
        Some(10.0),
        FILE,
        12.0,
        &[REC.to_string()],
    )
    .expect("a line was placed");
    assert!(hand.as_ref().is_none(), "the paste consumed it");

    let second = cp::paste(
        &mut cut,
        &mut hand,
        Some(20.0),
        FILE,
        12.0,
        &[REC.to_string()],
    );
    assert!(
        second.is_err(),
        "with nothing in hand there is nothing to paste"
    );
    assert_eq!(
        cut.segs
            .iter()
            .filter(|seg| seg.copy_seconds().is_some())
            .count(),
        1,
        "and no second card appeared"
    );
    assert!(hand.is_none(), "nothing was left in hand for Esc to drop");
}
