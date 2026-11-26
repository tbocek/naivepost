// §10 P.eng.turnGapSeconds (0.5 s): `transcribe::glue_turns` joins two turns of the same speaker with no more than
// this much silence between them, so a breath does not hand one sentence to two people.

use crate::common::params;
use naivepost::requests::Turn;
use naivepost::transcribe;

use crate::common;
use common::all_rows;

/// Counted in samples at the one rate every sidecar uses.
fn turn(start: f64, end: f64, speaker: u32) -> Turn {
    Turn {
        start_sample: (start * 16000.0) as u64,
        end_sample: (end * 16000.0) as u64,
        speaker_id: speaker,
    }
}

fn turns(spans: &[(f64, f64, u32)]) -> Vec<Turn> {
    spans.iter().map(|(s, e, id)| turn(*s, *e, *id)).collect()
}

fn spoken(spans: &[(f64, f64, u32)]) -> Vec<(f64, f64, String)> {
    transcribe::glue_turns(&turns(spans))
}

#[test]
fn p_eng_turngapseconds_s1_the_gap_is_0_5_and_catalogued_once() {
    assert_eq!(transcribe::TURN_GLUE, 0.5);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.turnGapSeconds")
        .expect("the turn gap must be catalogued for Prepare, whose transcription reads it");
    assert_eq!(
        row.from, "transcribe::TURN_GLUE",
        "a row must name the constant its rule reads"
    );
    assert_eq!(
        row.spelled, "0.5",
        "§10 spells it 0.5, so the catalogue must too"
    );
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 0.5);

    assert_eq!(params::family("P.eng.turnGapSeconds"), params::Family::Eng);

    // Exactly one row for it across all five lists.
    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.turnGapSeconds")
            .count(),
        1,
        "P.eng.turnGapSeconds catalogued more than once"
    );
}

#[test]
fn p_eng_turngapseconds_s2_exactly_half_a_second_of_silence_still_glues() {
    // Gap = 1.5 - 1.0 = 0.5 exactly, which clears the inclusive `<=`.
    let glued = spoken(&[(0.0, 1.0, 0), (1.5, 2.5, 0)]);
    assert_eq!(
        glued.len(),
        1,
        "exactly 0.5 s of gap: still one turn: {glued:?}"
    );
    assert_eq!(glued[0], (0.0, 2.5, "SPEAKER_00".to_string()));

    let split = spoken(&[(0.0, 1.0, 0), (1.6, 2.5, 0)]);
    assert_eq!(split.len(), 2, "0.6 s of gap: the turn ended: {split:?}");
    assert_eq!(split[0].1, 1.0, "the first turn keeps its own end");
    assert_eq!(
        split[1].0, 1.6,
        "the second starts where the diarizer put it"
    );

    assert_ne!(glued.len(), split.len());
}

/// S3: the glue chains, so a sentence cut at three breaths is still one turn.
#[test]
fn p_eng_turngapseconds_s3_same_speaker_chains_and_another_speaker_never_joins() {
    let two = spoken(&[(0.0, 1.0, 0), (1.0, 2.0, 1)]);
    assert_eq!(two.len(), 2, "a speaker change always ends a turn: {two:?}");
    assert_eq!(two[0].2, "SPEAKER_00");
    assert_eq!(two[1].2, "SPEAKER_01");

    let chain = spoken(&[(0.0, 1.0, 0), (1.2, 2.0, 0), (2.3, 3.0, 0)]);
    assert_eq!(chain.len(), 1, "each gap is inside the bound: {chain:?}");
    assert_eq!(chain[0], (0.0, 3.0, "SPEAKER_00".to_string()));

    // A first gap of 0.7 cuts the chain at once, and the later pieces keep their own span.
    let broken = spoken(&[(0.0, 1.0, 0), (1.7, 2.0, 0), (2.3, 3.0, 0)]);
    assert_eq!(
        broken.len(),
        2,
        "gap of 0.7 before the second piece ends the first turn: {broken:?}"
    );
    assert_eq!(
        broken[0],
        (0.0, 1.0, "SPEAKER_00".to_string()),
        "the first turn stops where the silence began"
    );
    assert_eq!(
        broken[1],
        (1.7, 3.0, "SPEAKER_00".to_string()),
        "pieces two and three glued to each other"
    );
}

#[test]
fn p_eng_turngapseconds_s4_a_shorter_later_turn_never_shortens_and_only_the_previous_turn_is_compared(
) {
    // (a) Glues, but its end (2.0) is before the kept end (3.0): the `end > previous.1` guard keeps the span.
    let inside = spoken(&[(0.0, 3.0, 0), (3.1, 2.0, 0)]);
    assert_eq!(
        inside.len(),
        1,
        "0.1 s apart, same speaker: one turn: {inside:?}"
    );
    assert_eq!(inside[0].1, 3.0, "the earlier, wider end survives");
    assert_eq!(inside[0].0, 0.0);

    // (b) Two same-speaker pieces that would glue are apart in the list, so each is compared against another
    // speaker and nothing merges: the input's order matters.
    let interleaved = spoken(&[(0.0, 1.0, 0), (5.0, 6.0, 1), (6.2, 7.0, 0)]);
    assert_eq!(
        interleaved.len(),
        3,
        "no adjacent same-speaker pair: {interleaved:?}"
    );
    assert_eq!(
        interleaved.iter().map(|t| t.2.as_str()).collect::<Vec<_>>(),
        vec!["SPEAKER_00", "SPEAKER_01", "SPEAKER_00"]
    );

    let once = spoken(&[(0.0, 1.0, 0), (1.2, 2.0, 0), (2.3, 3.0, 0)]);
    let twice = transcribe::glue_turns(&[turn(once[0].0, once[0].1, 0)]);
    assert_eq!(twice, once, "one turn in, one turn out");
}

/// S5: several constants sit near 0.5, so the ids and the homes are what keep the rules apart.
#[test]
fn p_eng_turngapseconds_s5_neighbours_are_tighter_looser_and_differently_owned() {
    // P.eng.mergeGapSeconds (0.7): the turn bound is tighter than the word-group bound.
    assert_eq!(transcribe::MERGE_GAP, 0.7);
    const {
        assert!(
            transcribe::TURN_GLUE < transcribe::MERGE_GAP,
            "a turn ends sooner than a word group does"
        )
    };

    // P.eng.mergeNearSeconds (1.0) is looser, since diarization edges are not exact; P.eng.mergeMaxSeconds caps a
    // segment's length. Neither is a turn boundary.
    assert_eq!(transcribe::MERGE_NEAR, 1.0);
    assert_eq!(transcribe::MERGE_MAX_LEN, 12.0);
    assert_ne!(
        transcribe::TURN_GLUE,
        transcribe::MERGE_NEAR,
        "a turn gap is not a word's reach for a speaker"
    );
    assert_ne!(
        transcribe::TURN_GLUE,
        transcribe::MERGE_MAX_LEN,
        "a turn gap is not a segment cap"
    );

    let anchor = params::find("P.eng.minAnchorOverlap").expect("minAnchorOverlap is catalogued");
    assert_eq!(anchor.spelled, "0.5");
    assert_eq!(anchor.from, "diarize::MIN_ANCHOR_OVERLAP");
    assert_ne!(
        anchor.from, "transcribe::TURN_GLUE",
        "same number, different rule and module"
    );
    // A different family as well, so the prefix alone separates it.
    let scene =
        params::find("P.machine.sceneMinGapSeconds").expect("sceneMinGapSeconds is catalogued");
    assert_eq!(scene.spelled, "0.5");
    assert_ne!(
        params::family("P.eng.turnGapSeconds"),
        params::family("P.machine.sceneMinGapSeconds"),
        "a turn gap is Eng, a scene gap is Machine"
    );
    // On the effects page, so `find` (Prepare only) cannot see it.
    let clip = all_rows()
        .into_iter()
        .find(|r| r.id == "P.eng.minClipSeconds")
        .expect("minClipSeconds is catalogued (Effects page)");
    assert_eq!(clip.spelled, "0.5");
    assert_eq!(clip.from, "tools::cutpass::MIN_CLIP_SECONDS");
    assert!(
        params::find("P.eng.minClipSeconds").is_none(),
        "`find` searches Prepare only"
    );

    assert_eq!(
        [
            params::find("P.eng.turnGapSeconds").map(|r| r.from),
            params::find("P.eng.minAnchorOverlap").map(|r| r.from),
            Some(clip.from),
        ]
        .iter()
        .cloned()
        .collect::<std::collections::HashSet<_>>()
        .len(),
        3,
        "three distinct homes behind the same number"
    );
}
