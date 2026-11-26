// §10-parameters · P.eng.effectMinSelectionSeconds — the 0.2 s that must be under the band before ⏩ Speed treats
// it as a chosen stretch rather than a slipped click: `cut_speed::MIN_MARKED_SECONDS`, borrowed by 🔊 Volume.

use crate::common::params;
use naivepost::fx_lane;
use naivepost::{cut_clamp, cut_select, cut_speed, fx_volume};

use crate::common;
use common::assert_close_nano as assert_close;

/// The single row for `id` across the three lists that carry `P.` rows; a second would be a double catalogue.
fn anywhere(id: &str) -> params::Param {
    let mut found = params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .filter(|row| row.id == id)
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "{id} catalogued {} times", found.len());
    found.pop().unwrap()
}

/// Compared as a number: `params::num` trims the trailing zero, so a string compare would pin a spelling.
fn number_anywhere(id: &str) -> f64 {
    anywhere(id)
        .spelled
        .parse()
        .unwrap_or_else(|_| panic!("{id} spells a number"))
}

#[test]
fn p_eng_effectminselectionseconds_s1_the_selection_floor_is_0_2_and_catalogued_once() {
    assert_eq!(number_anywhere("P.eng.effectMinSelectionSeconds"), 0.2);

    assert_eq!(
        anywhere("P.eng.effectMinSelectionSeconds").from,
        "cut_speed::MIN_MARKED_SECONDS"
    );

    assert_eq!(
        params::family("P.eng.effectMinSelectionSeconds"),
        params::Family::Eng
    );

    assert!(
        params::effects()
            .iter()
            .any(|row| row.id == "P.eng.effectMinSelectionSeconds"),
        "the selection floor belongs to §06-effects#6's list"
    );
}

/// S2: the band wins over the red line when the hand has marked something.
#[test]
fn p_eng_effectminselectionseconds_s2_a_band_over_the_floor_is_the_chosen_stretch() {
    assert_eq!(
        cut_speed::press(Some((30.0, 45.0)), Some(99.0)),
        cut_speed::Pressed::Stretched { t: 30.0, dur: 15.0 }
    );

    // A right-to-left drag is the same stretch: the ends are ordered before they are measured.
    assert_eq!(
        cut_speed::press(Some((45.0, 30.0)), Some(99.0)),
        cut_speed::Pressed::Stretched { t: 30.0, dur: 15.0 }
    );
}

#[test]
fn p_eng_effectminselectionseconds_s3_under_the_floor_is_a_slipped_click() {
    assert_ne!(
        cut_speed::press(Some((30.0, 30.1)), Some(99.0)),
        cut_speed::Pressed::Stretched { t: 30.0, dur: 0.1 },
        "a tenth of a second is not a chosen stretch"
    );
    assert_eq!(
        cut_speed::press(Some((30.0, 30.1)), Some(99.0)),
        cut_speed::Pressed::StopAtLine
    );

    assert_eq!(
        cut_speed::press(Some((30.0, 30.1)), None),
        cut_speed::Pressed::Refused
    );
    assert_eq!(cut_speed::initial(cut_speed::Pressed::Refused), None);
}

/// 0.2 is not representable in binary: a band dragged to exactly the floor may land a ulp under and still counts.
#[test]
fn p_eng_effectminselectionseconds_s4_the_boundary_is_not_below_rather_than_strictly_above() {
    let exact = cut_speed::press(Some((30.0, 30.0 + cut_speed::MIN_MARKED_SECONDS)), None);
    match exact {
        cut_speed::Pressed::Stretched { t, dur } => {
            assert_eq!(t, 30.0);
            assert_close(
                "a band exactly at the floor",
                dur,
                cut_speed::MIN_MARKED_SECONDS,
            );
        }
        other => panic!("a band at the floor should be a chosen stretch, got {other:?}"),
    }

    // One ulp under still counts: that is the tolerance in `press`.
    let just_under = 30.0 + cut_speed::MIN_MARKED_SECONDS.next_down();
    assert!(
        matches!(
            cut_speed::press(Some((30.0, just_under)), None),
            cut_speed::Pressed::Stretched { .. }
        ),
        "a ulp under the floor is the same drag, not a click"
    );

    assert_eq!(
        cut_speed::press(Some((30.0, 30.199)), Some(99.0)),
        cut_speed::Pressed::StopAtLine
    );
    assert_eq!(
        cut_speed::press(Some((30.0, 30.199)), None),
        cut_speed::Pressed::Refused
    );
}

#[test]
fn p_eng_effectminselectionseconds_s5_one_bound_two_rows_and_four_other_floors() {
    // §10's `P.` row and §06 §6's bare row read ONE constant.
    assert_eq!(
        number_anywhere("P.eng.effectMinSelectionSeconds"),
        number_anywhere("effects.markedBandMinSeconds")
    );
    assert_eq!(
        anywhere("P.eng.effectMinSelectionSeconds").from,
        anywhere("effects.markedBandMinSeconds").from,
        "both rows must point at the same constant, not two copies of 0.2"
    );

    // effects.volumeMinSeconds (0.1): the volume form's typed Length floor, not whether the hand dragged.
    assert_eq!(fx_volume::MIN_SECONDS, 0.1);
    assert_ne!(
        fx_volume::MIN_SECONDS,
        cut_speed::MIN_MARKED_SECONDS,
        "the form's typed floor is not the marked-band floor"
    );

    assert_ne!(
        cut_select::MIN_SECONDS,
        cut_speed::MIN_MARKED_SECONDS,
        "worth-keeping is not meant-to-drag"
    );

    assert_ne!(
        fx_lane::MIN_BAND_SECONDS,
        cut_speed::MIN_MARKED_SECONDS,
        "the drag floor is not the selection floor"
    );

    assert_ne!(
        cut_clamp::MIN_SURVIVING_SECONDS,
        cut_speed::MIN_MARKED_SECONDS,
        "the drop threshold is not the selection floor"
    );

    // Volume borrows THIS floor: a 0.1 s band passes the form's Length floor yet falls through to the line.
    const {
        assert!(
            fx_volume::MIN_SECONDS < cut_speed::MIN_MARKED_SECONDS,
            "the form's floor must stay under the selection floor or this test proves nothing"
        )
    };
    assert_ne!(
        fx_volume::press(Some((30.0, 30.1)), Some(99.0)),
        fx_volume::Pressed::Stretched { t: 30.0, dur: 0.1 },
        "volume borrows cut_speed::MIN_MARKED_SECONDS, not its own 0.1, to decide what a marked stretch is"
    );
    assert_eq!(
        fx_volume::press(Some((30.0, 30.1)), Some(99.0)),
        fx_volume::Pressed::LoudAtLine
    );
    assert_eq!(
        fx_volume::press(Some((30.0, 34.0)), None),
        fx_volume::Pressed::Stretched { t: 30.0, dur: 4.0 }
    );
}
