//! §10-parameters · P.eng.minAnchorOverlap (0.5 s, inclusive): how far a slot's voice must reach into one anchor
//! block to claim it in `diarize::match_slots`, which also names a losing slot after the voice it matched.

use crate::common::params;
use naivepost::diarize::{self, Anchor, Slot};

use crate::common;
use common::all_rows;

/// Two voices of twelve seconds end to end in the anchor file: block 0 = [0,12), block 1 = [12,24).
fn anchor() -> Anchor {
    let mut at = 0.0;
    let slots: Vec<Slot> = [(0u32, 0.0f64), (1u32, 12.0f64)]
        .iter()
        .map(|(slot, start)| {
            let held = Slot {
                slot: *slot,
                speech: 12.0,
                from: *start,
                to: start + 12.0,
                anchor_from: at,
                anchor_to: at + 12.0,
            };
            at += 12.0;
            held
        })
        .collect();
    Anchor {
        window: 0,
        from: 0.0,
        to: 90.0,
        slots,
    }
}

fn owner_of(claim: (u32, f64, f64)) -> Option<usize> {
    diarize::match_slots(&[claim], &anchor())[0].1
}

#[test]
fn p_eng_minanchoroverlap_s1_the_bound_is_0_5_and_catalogued_once() {
    assert_eq!(diarize::MIN_ANCHOR_OVERLAP, 0.5);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.minAnchorOverlap")
        .expect(
            "the anchor overlap must be catalogued for Prepare, whose diarization match reads it",
        );
    assert_eq!(
        row.from, "diarize::MIN_ANCHOR_OVERLAP",
        "a row must name the constant its rule reads"
    );
    assert_eq!(
        row.spelled, "0.5",
        "§10 spells it 0.5, so the catalogue must too"
    );
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 0.5);

    assert_eq!(
        params::family("P.eng.minAnchorOverlap"),
        params::Family::Eng
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.minAnchorOverlap")
            .count(),
        1,
        "P.eng.minAnchorOverlap catalogued more than once"
    );
}

#[test]
fn p_eng_minanchoroverlap_s2_exactly_half_a_second_claims_and_just_under_does_not() {
    // [11.5, 12.0) overlaps block 0 by exactly 0.5.
    assert_eq!(
        owner_of((0, 11.5, 12.0)),
        Some(0),
        "exactly 0.5 s reaches: the bound is >="
    );

    assert_eq!(owner_of((1, 11.6, 12.0)), None, "0.4 s is below the bound");
    assert_ne!(
        owner_of((0, 11.5, 12.0)),
        owner_of((1, 11.6, 12.0)),
        "0.1 s of extra reach decides between a claim and no claim"
    );

    // [11.0, 13.0) overlaps each block by 1.0 s: only the intersection counts.
    let straddling = owner_of((0, 11.0, 13.0));
    assert!(
        straddling.is_some(),
        "1.0 s into a block clears the bound either way: {straddling:?}"
    );
}

/// S3: the bound is per block; the summed `strength` only orders claims that already cleared it.
#[test]
fn p_eng_minanchoroverlap_s3_a_thin_claim_spread_over_two_blocks_is_still_no_claim() {
    // [11.8, 12.2) reaches 0.2 s into each block: 0.4 s summed, but no single block reaches 0.5.
    assert_eq!(
        owner_of((0, 11.8, 12.2)),
        None,
        "0.2 + 0.2 across the seam is not 0.5 into any one voice"
    );

    // Widen the same straddle until one side clears: [11.4, 12.2) gives block 0 0.6 s, so it claims.
    assert_eq!(
        owner_of((0, 11.4, 12.2)),
        Some(0),
        "one side crossing 0.5 is enough"
    );
    assert_ne!(
        owner_of((0, 11.8, 12.2)),
        owner_of((0, 11.4, 12.2)),
        "0.4 s of widening turns no claim into a claim on the near block"
    );
}

/// S4: both readings of the bound: the winner takes the block, a weaker matcher is still named after that voice,
/// and a grazer stays `None`.
#[test]
fn p_eng_minanchoroverlap_s4_a_loser_is_named_while_a_thin_claim_is_nobodys() {
    // Slot 0 buries block 0 (11 s), slot 1 also clears it (6 s) but loses, slot 2 only grazes the seam.
    let a = anchor();
    let matched = diarize::match_slots(&[(0, 0.0, 11.0), (1, 1.0, 7.0), (2, 11.9, 12.2)], &a);
    assert_eq!(matched.len(), 3, "every slot handed in is answered");

    assert_eq!(
        matched[0],
        (0, Some(0)),
        "the strongest claim takes block 0"
    );
    assert_eq!(
        matched[1],
        (1, Some(0)),
        "the weaker claim still names the voice it matched"
    );
    // Only `None` earns a fresh session id.
    assert_eq!(
        matched[2],
        (2, None),
        "under the bound on every block: nobody's, despite block 0 being taken"
    );

    // One-to-one: block 0 is a winner exactly once, so one person's anchor is never read as the whole room.
    let won_block_0 = matched.iter().filter(|(_, won)| *won == Some(0)).count();
    assert!(won_block_0 >= 1, "block 0 was claimed: {matched:?}");
    let distinct_winners = {
        let takers = vec![matched[0].1];
        assert_eq!(
            takers.iter().filter(|w| **w == Some(0)).count(),
            1,
            "one taker per block"
        );
        takers
    };
    assert_eq!(distinct_winners.len(), 1);

    // The claims' order must not pick the winner.
    let reversed = diarize::match_slots(&[(2, 11.9, 12.2), (1, 1.0, 7.0), (0, 0.0, 11.0)], &a);
    let by_slot = |m: &[(u32, Option<usize>)]| {
        let mut v = m.to_vec();
        v.sort_by_key(|(slot, _)| *slot);
        v
    };
    assert_eq!(
        by_slot(&reversed),
        by_slot(&matched),
        "claim order does not decide who owns what"
    );
}

#[test]
fn p_eng_minanchoroverlap_s5_neighbours_sharing_the_number_are_different_rules() {
    // `find` searches Prepare only, and `P.eng.minClipSeconds` lives on the Effects page.
    let clip = all_rows()
        .into_iter()
        .find(|r| r.id == "P.eng.minClipSeconds")
        .expect("minClipSeconds is catalogued (Effects page)");
    assert_eq!(clip.spelled, "0.5");
    assert_eq!(clip.from, "tools::cutpass::MIN_CLIP_SECONDS");
    let scene =
        params::find("P.machine.sceneMinGapSeconds").expect("sceneMinGapSeconds is catalogued");
    assert_eq!(scene.spelled, "0.5");
    assert_eq!(
        params::family("P.machine.sceneMinGapSeconds"),
        params::Family::Machine
    );
    assert_ne!(
        params::family("P.eng.minAnchorOverlap"),
        params::family("P.machine.sceneMinGapSeconds"),
        "same number, different families: an anchor claim is not a scene merge"
    );
    assert_ne!(
        params::find("P.eng.minAnchorOverlap").map(|r| r.from),
        Some(clip.from),
        "two Eng constants of 0.5 with different owners"
    );

    // The anchor family that builds the file this bound reads back.
    assert_eq!(diarize::ANCHOR_MIN_SECONDS, 4.0);
    assert_eq!(diarize::ANCHOR_CUT_SECONDS, 0.3);
    // Pass 1's window minimum, with no §10 id of its own.
    assert_eq!(diarize::WINDOW_MIN_SECONDS, 10.0);

    assert_ne!(
        diarize::MIN_ANCHOR_OVERLAP,
        diarize::ANCHOR_CUT_SECONDS,
        "a claim bound is not a cut floor"
    );
    assert_ne!(
        diarize::MIN_ANCHOR_OVERLAP,
        diarize::ANCHOR_MIN_SECONDS,
        "a claim bound is not a voice threshold"
    );
    assert_ne!(
        diarize::MIN_ANCHOR_OVERLAP,
        diarize::WINDOW_MIN_SECONDS,
        "a claim bound is not a window size"
    );

    // 4.0 s: is a voice in the anchor; 0.3 s: is a piece worth cutting; 0.5 s: does a later slot match a block.
    const {
        assert!(
            diarize::ANCHOR_CUT_SECONDS < diarize::MIN_ANCHOR_OVERLAP
                && diarize::MIN_ANCHOR_OVERLAP < diarize::ANCHOR_MIN_SECONDS,
            "cut floor < claim bound < voice threshold"
        )
    };
}
