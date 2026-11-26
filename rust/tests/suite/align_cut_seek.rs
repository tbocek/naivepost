//! §10-parameters · P.eng.alignCutSeekSeconds (4 s): how far an alignment cut slides to a silence, far less than the
//! chunker's 20 s. `cut_points` filters strictly (`< seek`), so fixtures sit strictly inside the reach.

use crate::common::params;
use naivepost::align;
use naivepost::asr::{self, Silence};

use crate::common;
use common::all_rows;

/// The aligner's own cut over a recording: the ASR's ceiling with the aligner's reach.
fn cut(duration: f64, silences: &[Silence]) -> Vec<f64> {
    asr::cut_points(duration, silences, align::WINDOW, align::CUT_SEEK)
}

fn cut_reach(duration: f64, silences: &[Silence], seek: f64) -> Vec<f64> {
    asr::cut_points(duration, silences, align::WINDOW, seek)
}

#[test]
fn p_eng_aligncutseekseconds_s1_the_reach_is_4_and_catalogued_once() {
    assert_eq!(align::CUT_SEEK, 4.0);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.alignCutSeekSeconds")
        .expect(
            "the alignment cut's reach must be catalogued for Prepare, whose align pass reads it",
        );
    assert_eq!(
        row.from, "align::CUT_SEEK",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "4");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 4.0);

    assert_eq!(
        params::family("P.eng.alignCutSeekSeconds"),
        params::Family::Eng,
        "§10 files it among the engineering constants"
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.alignCutSeekSeconds")
            .count(),
        1,
        "P.eng.alignCutSeekSeconds catalogued more than once"
    );
}

#[test]
fn p_eng_aligncutseekseconds_s2_a_silence_inside_the_reach_takes_the_cut() {
    // ceil(240/(60-2·4)) = 5 pieces, wants 48, 96, 144, 192; the silence [49, 52] (midpoint 50.5) is 2.5 off 48.
    let edges = cut(
        240.0,
        &[Silence {
            start: 49.0,
            end: 52.0,
        }],
    );
    assert_eq!(
        edges.first().copied(),
        Some(0.0),
        "the recording starts at zero: {edges:?}"
    );
    assert_eq!(
        edges.last().copied(),
        Some(240.0),
        "and ends where it was: {edges:?}"
    );
    assert!(
        edges.iter().any(|e| (*e - 50.5).abs() < 1e-9),
        "the cut slid onto the silence midpoint 50.5: {edges:?}"
    );
    assert!(
        !edges.iter().any(|e| (*e - 48.0).abs() < 1e-9),
        "the nominal 48.0 was replaced, not kept alongside: {edges:?}"
    );
    for untouched in [96.0, 144.0, 192.0] {
        assert!(
            edges.iter().any(|e| (*e - untouched).abs() < 1e-9),
            "{untouched} stayed nominal: {edges:?}"
        );
    }
    assert_eq!(edges.len(), 6, "five pieces, six edges: {edges:?}");

    // [50, 54]'s midpoint is exactly 4.0 from 48.0; the filter is strict, so the reach is "under 4 s".
    let exact = cut(
        240.0,
        &[Silence {
            start: 50.0,
            end: 54.0,
        }],
    );
    assert!(
        exact.iter().any(|e| (*e - 48.0).abs() < 1e-9),
        "exactly CUT_SEEK away is outside a strict `<`: {exact:?}"
    );
    assert!(
        !exact.iter().any(|e| (*e - 52.0).abs() < 1e-9),
        "the boundary midpoint was not slid onto: {exact:?}"
    );
}

#[test]
fn p_eng_aligncutseekseconds_s3_beyond_the_reach_the_nominal_cut_stands() {
    // Midpoint 53.0 is 5.0 past 48.0: out of reach.
    let far = cut(
        240.0,
        &[Silence {
            start: 52.5,
            end: 53.5,
        }],
    );
    assert!(
        far.iter().any(|e| (*e - 48.0).abs() < 1e-9),
        "the nominal 48.0 stands when nothing is in reach: {far:?}"
    );
    assert!(
        !far.iter().any(|e| (*e - 53.0).abs() < 1e-9),
        "the unreachable midpoint was not slid onto: {far:?}"
    );

    let near = cut(
        240.0,
        &[Silence {
            start: 49.0,
            end: 52.0,
        }],
    );
    assert_ne!(
        near, far,
        "moving the silence 2.5 s decides whether the cut slides"
    );

    // The chunker's `asr::SEEK_MAX` (20) zeroes its reach at this ceiling (`2*seek >= limit`): a third answer.
    let borrowed = asr::cut_points(
        240.0,
        &[Silence {
            start: 52.5,
            end: 53.5,
        }],
        align::WINDOW,
        asr::SEEK_MAX,
    );
    assert_eq!(
        borrowed,
        vec![0.0, 40.0, 80.0, 120.0, 160.0, 200.0, 240.0],
        "the chunker's 20 s reach trips its own guard here and cuts even, sliding nowhere"
    );
    assert_ne!(borrowed, far, "same fixture, two reaches, two cuts");

    // Asked for 5.0, the midpoint refused above is taken.
    let wider = cut_reach(
        240.0,
        &[Silence {
            start: 52.5,
            end: 53.5,
        }],
        5.5,
    );
    assert!(
        wider.iter().any(|e| (*e - 53.0).abs() < 1e-9),
        "a 5.5 s reach takes what 4 s leaves alone: {wider:?}"
    );
    assert_ne!(
        wider, far,
        "one and a half seconds of reach decide whether this silence is used"
    );
}

#[test]
fn p_eng_aligncutseekseconds_s4_a_short_ceiling_clamps_the_reach_below_the_constant() {
    // `cut_points` clamps the reach to `limit/6`, then `step/3`: at a 12 s ceiling 4.0 becomes 2.0, so a midpoint
    // 3.0 off the nominal 7.5 is out of reach.
    let small = asr::cut_points(
        60.0,
        &[Silence {
            start: 9.0,
            end: 12.0,
        }],
        12.0,
        align::CUT_SEEK,
    );
    assert!(
        small.iter().any(|e| (*e - 7.5).abs() < 1e-9),
        "the nominal 7.5 stands at a 12 s ceiling: {small:?}"
    );
    assert!(
        !small.iter().any(|e| (*e - 10.5).abs() < 1e-9),
        "midpoint 10.5 is 3.0 off, past the clamped 2.0 reach: {small:?}"
    );
    // A requested reach inside the clamp takes the same silence.
    let live = asr::cut_points(
        60.0,
        &[Silence {
            start: 9.0,
            end: 12.0,
        }],
        12.0,
        1.0,
    );
    assert!(
        live.iter().any(|e| (*e - 10.5).abs() < 1e-9),
        "a 1.0 s reach (under the 2.0 clamp) reaches it: {live:?}"
    );

    // At the real ceiling the constant survives both trims untouched, so CUT_SEEK really is the reach.
    let seek = align::CUT_SEEK;
    let window = align::WINDOW;
    assert!(
        seek <= window / 6.0,
        "4 <= 60/6 = 10: unclamped at the align window"
    );
    assert!(
        2.0 * seek < window,
        "and never trips the walk-past guard either"
    );
}

#[test]
fn p_eng_aligncutseekseconds_s5_neighbours_by_home_not_by_number() {
    // A chunk cut that slides costs only a join; an alignment cut moves what a stretch of words is timed against.
    let asr_seek =
        params::find("P.eng.asrCutSeekSeconds").expect("asrCutSeekSeconds is catalogued");
    assert_eq!(asr_seek.spelled, "20");
    assert_eq!(asr_seek.from, "asr::SEEK_MAX");
    const {
        assert!(
            align::CUT_SEEK < asr::SEEK_MAX,
            "the aligner slides far less far than the chunker"
        )
    };

    // Sliding stops once the reach is half the window, so 4 s still slides at the 15 s floor (2·4 < 15).
    assert_eq!(align::WINDOW, 60.0);
    assert_eq!(align::MIN_PIECE, 15.0);
    assert_eq!(
        params::find("P.machine.alignChunkMinSeconds").map(|r| r.from),
        Some("align::MIN_PIECE"),
        "the halving floor is catalogued from the same constant"
    );
    const {
        assert!(
            2.0 * align::CUT_SEEK < align::MIN_PIECE,
            "8 < 15: the reach keeps sliding when the window halves to its floor"
        )
    };
    const {
        assert!(
            2.0 * asr::SEEK_MAX >= align::MIN_PIECE,
            "the chunker's reach would stop sliding at that floor -- which is fine for chunks, not for align"
        )
    };

    // `align::PAD` is how much quiet goes up with a window's sound, not a cut reach.
    assert_eq!(align::PAD, 0.25);
    assert_ne!(
        align::CUT_SEEK,
        align::PAD,
        "a pad is not a search distance"
    );
}
