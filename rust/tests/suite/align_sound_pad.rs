//! §10-parameters · P.eng.alignSoundPadSeconds (0.25 s): quiet kept around an alignment piece so a fading word is
//! not clipped; spent by both `align::trim` and `align::bare_voiced`.

use crate::common::params;
use naivepost::align;
use naivepost::asr::Silence;
use naivepost::requests::Word;
use naivepost::transcribe::SAMPLE_RATE;

use crate::common;
use common::all_rows;

/// A word spoken between two seconds, in the samples the ASR sidecar carries.
fn word(text: &str, from: f64, to: f64) -> Word {
    Word {
        word: text.to_string(),
        start_sample: (from * SAMPLE_RATE as f64) as u64,
        end_sample: (to * SAMPLE_RATE as f64) as u64,
    }
}

#[test]
fn p_eng_alignsoundpadseconds_s1_the_pad_is_a_quarter_second_and_catalogued_once() {
    assert_eq!(align::PAD, 0.25);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.alignSoundPadSeconds")
        .expect("the alignment pad must be catalogued for Prepare, whose align pass reads it");
    assert_eq!(
        row.from, "align::PAD",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "0.25");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 0.25);

    assert_eq!(
        params::family("P.eng.alignSoundPadSeconds"),
        params::Family::Eng,
        "§10 files it among the engineering constants"
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.alignSoundPadSeconds")
            .count(),
        1,
        "P.eng.alignSoundPadSeconds catalogued more than once"
    );
}

#[test]
fn p_eng_alignsoundpadseconds_s2_the_pad_reaches_into_the_quiet_on_both_sides() {
    // One sounding stretch 5.0..25.0, so the piece is 4.75..25.25.
    let silences = [
        Silence {
            start: 0.0,
            end: 5.0,
        },
        Silence {
            start: 25.0,
            end: 30.0,
        },
    ];
    let piece = align::trim((0.0, 30.0), &silences).expect("something has sound");
    assert_eq!(piece, (4.75, 25.25), "both ends padded by PAD: {piece:?}");

    assert_eq!(
        5.0 - piece.0,
        align::PAD,
        "the head took PAD of the leading quiet"
    );
    assert_eq!(
        piece.1 - 25.0,
        align::PAD,
        "the tail took PAD of the trailing quiet"
    );
    assert_eq!(
        (piece.1 - piece.0) - (25.0 - 5.0),
        2.0 * align::PAD,
        "the piece is the speech plus a pad at each end"
    );
}

/// S3: the pad never leaves the window (`.max(t0)` / `.min(t1)` in `trim()`).
#[test]
fn p_eng_alignsoundpadseconds_s3_the_pad_is_clamped_to_the_window() {
    // Head clamp: sound 0.0..0.1 at the very front, so the pad lands on 0.0, never negative.
    let head = align::trim(
        (0.0, 30.0),
        &[Silence {
            start: 0.1,
            end: 5.0,
        }],
    )
    .expect("sliver counts");
    assert_eq!(
        head.0, 0.0,
        "the pad cannot reach before the window opens: {head:?}"
    );
    assert!(
        head.1 <= 30.0,
        "nothing extends past the window's end: {head:?}"
    );

    // Tail clamp: sounding 5.0..29.9 wants 29.9 + 0.25 = 30.15, but t1 is 30.0.
    let tail = align::trim(
        (0.0, 30.0),
        &[
            Silence {
                start: 0.0,
                end: 5.0,
            },
            Silence {
                start: 29.9,
                end: 30.0,
            },
        ],
    )
    .expect("something has sound");
    assert_eq!(
        tail.1, 30.0,
        "the pad is cut off at the window's end, not 30.15: {tail:?}"
    );
    assert_ne!(
        tail.1, 30.15,
        "the unclamped sum would have been 30.15: {tail:?}"
    );
    assert_eq!(
        tail.0,
        5.0 - align::PAD,
        "and the head still got its full pad: {tail:?}"
    );

    for piece in [head, tail] {
        assert!(
            piece.0 >= 0.0 && piece.1 <= 30.0,
            "piece outside its window: {piece:?}"
        );
    }
}

/// S4: the same pad in `bare_voiced`: each word's coverage widened by PAD, then the SOUND left uncovered summed. A
/// listed pause adds nothing, so the main fixture lists nothing quiet. `voiced` assumes an ascending silence list.
#[test]
fn p_eng_alignsoundpadseconds_s4_the_same_pad_shows_up_as_bare_seconds() {
    // Padded coverage [0.75, 3.25] and [4.75, 7.25] leaves 0.75 + 1.5 + 0.75 = 3.0 bare.
    let w = vec![word("one", 1.0, 3.0), word("two", 5.0, 7.0)];
    let all_sound = align::bare_voiced(&w, 8.0, &[]);
    assert!(
        (all_sound - 3.0).abs() < 1e-9,
        "with nothing listed quiet, bare is every second outside the padded words: got {all_sound}"
    );
    assert!(
        ((0.75 + ((5.0 - 3.0) - 2.0 * align::PAD) + 0.75) - all_sound).abs() < 1e-9,
        "the three legs add up through PAD"
    );

    // The gap listed as silence drops out: bare falls to 1.5, exactly `gap - 2*PAD` less.
    let mid_quiet = align::bare_voiced(
        &w,
        8.0,
        &[Silence {
            start: 3.0,
            end: 5.0,
        }],
    );
    assert!(
        (mid_quiet - 1.5).abs() < 1e-9,
        "listing the gap removes its share: got {mid_quiet}"
    );
    assert!(
        (all_sound - mid_quiet - ((5.0 - 3.0) - 2.0 * align::PAD)).abs() < 1e-9,
        "what came off is the gap minus one PAD per side: {all_sound} -> {mid_quiet}"
    );

    // The tail listed instead: 3.0 - 0.75 = 2.25; what goes is the sounding part of the leg listed silent.
    let tail_quiet = align::bare_voiced(
        &w,
        8.0,
        &[Silence {
            start: 7.0,
            end: 8.0,
        }],
    );
    assert!(
        (tail_quiet - 2.25).abs() < 1e-9,
        "quieting the tail removes its 0.75: got {tail_quiet}"
    );
    assert!(
        (all_sound - tail_quiet - 0.75).abs() < 1e-9,
        "exactly the tail's worth: {all_sound} -> {tail_quiet}"
    );

    // The pad's job: with everything outside the words silent, quiet next to speech is not a missing word.
    let hushed = align::bare_voiced(
        &w,
        8.0,
        &[
            Silence {
                start: 0.0,
                end: 1.0,
            },
            Silence {
                start: 3.0,
                end: 5.0,
            },
            Silence {
                start: 7.0,
                end: 8.0,
            },
        ],
    );
    assert_eq!(
        hushed, 0.0,
        "nothing sounding outside the words leaves nothing bare: got {hushed}"
    );
}

#[test]
fn p_eng_alignsoundpadseconds_s5_neighbours_by_home_not_by_number() {
    // `edges::WORD_PAD` is the room a cut leaves a word: a different job at a different stage.
    let word_pad = params::find("P.eng.wordPadSeconds").expect("wordPadSeconds is catalogued");
    assert_eq!(word_pad.from, "edges::WORD_PAD");
    assert_eq!(word_pad.spelled, "0.08");
    const {
        assert!(
            align::PAD != naivepost::edges::WORD_PAD,
            "the alignment pad and the cut pad are separate numbers"
        )
    };
    const {
        assert!(
            align::PAD > naivepost::edges::WORD_PAD,
            "an alignment piece keeps far more quiet about it than a cut leaves a word"
        )
    };

    // The window this pad is taken around: it can never swallow a piece, even at the halving floor.
    assert_eq!(align::WINDOW, 60.0);
    assert_eq!(align::MIN_PIECE, 15.0);
    assert_eq!(
        params::find("P.machine.alignChunkMinSeconds").map(|r| r.from),
        Some("align::MIN_PIECE"),
        "the halving floor is catalogued from the same constant"
    );
    const {
        assert!(
            2.0 * align::PAD < align::MIN_PIECE,
            "0.5 << 15: a padded piece never eats its own window"
        )
    };

    // `CUT_SEEK` decides where a piece starts; PAD how much quiet travels with it.
    let cut_seek =
        params::find("P.eng.alignCutSeekSeconds").expect("alignCutSeekSeconds is catalogued");
    assert_eq!(cut_seek.from, "align::CUT_SEEK");
    const {
        assert!(
            align::PAD < align::CUT_SEEK,
            "the pad is smaller than the reach that placed the edge it pads: … < …"
        )
    };
}
