//! §10-parameters · P.eng.aspectStaySeconds (1.0 s): the length of the staying zoom an aspect change places
//! (`fx_aspect::HOLD_SECONDS`), consumed in exactly one of F3.2's three branches.

use crate::common::params;
use naivepost::cut::Cut;
use naivepost::{fx_aspect, fx_zoom};

/// Searched across all five lists: §10's `P.` row must be found once in the whole catalogue.
fn anywhere(id: &str) -> params::Param {
    let mut found = params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .chain(crate::common::params_narrate::rows())
        .chain(params::produce())
        .filter(|row| row.id == id)
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "{id} catalogued {} times", found.len());
    found.pop().unwrap()
}

/// Compared as a number: `params::num` trims the trailing zero.
fn number_anywhere(id: &str) -> f64 {
    anywhere(id)
        .spelled
        .parse()
        .unwrap_or_else(|_| panic!("{id} spells a number"))
}

#[test]
fn p_eng_aspectstayseconds_s1_the_stay_is_1_0_and_catalogued_once() {
    assert_eq!(fx_aspect::HOLD_SECONDS, 1.0);
    assert_eq!(number_anywhere("P.eng.aspectStaySeconds"), 1.0);

    assert_eq!(
        anywhere("P.eng.aspectStaySeconds").from,
        "fx_aspect::HOLD_SECONDS"
    );

    assert_eq!(
        params::family("P.eng.aspectStaySeconds"),
        params::Family::Eng
    );

    assert!(
        params::cut()
            .iter()
            .any(|row| row.id == "P.eng.aspectStaySeconds"),
        "the aspect's stay belongs to §05-cut#6's list, beside effects.aspectHoldSeconds"
    );
}

#[test]
fn p_eng_aspectstayseconds_s2_a_shape_with_no_staying_zoom_places_one_second_of_hold() {
    let cut = Cut::default();
    assert!(
        !fx_zoom::a_staying_zoom_exists(&cut.fx),
        "the fixture must really have nothing staying"
    );

    let chosen = fx_aspect::choose(&cut, "9:16");
    let zoom = chosen
        .zoom
        .clone()
        .expect("this branch places the framing zoom");
    assert_eq!(zoom.kind, "zoom");
    assert_eq!(zoom.t, 0.0, "at 0:00, the first second of the session");
    assert_eq!(zoom.dur, fx_aspect::HOLD_SECONDS);
    assert_eq!(zoom.dur, 1.0);
    assert!(
        zoom.stay,
        "a reframing stays; that is what makes it a camera move rather than an event"
    );

    // A staying camera has nowhere to pull back to, so no fades.
    assert_eq!((zoom.trans, zoom.tout), fx_zoom::fades(true));
    assert_eq!((zoom.trans, zoom.tout), (0.0, 0.0));

    // The whole frame, centred: `fx_zoom::SETTLED`.
    assert_eq!(zoom.cx, Some(fx_zoom::SETTLED.cx));
    assert_eq!(zoom.cy, Some(fx_zoom::SETTLED.cy));
    assert_eq!(zoom.hf, Some(fx_zoom::SETTLED.hf));
    assert_eq!(
        (zoom.cx, zoom.cy, zoom.hf),
        (Some(0.5), Some(0.5), Some(1.0))
    );
    assert_eq!(
        zoom.cam, 0,
        "no row asked for: the pick owns no lane of its own"
    );

    assert_eq!(chosen.aspect, "9:16");
    assert_eq!(
        chosen.status,
        "aspect 9:16 \u{2014} a \u{2295} zoom at 0:00 holds the whole frame, centred"
    );
}

#[test]
fn p_eng_aspectstayseconds_s3_an_existing_staying_zoom_means_no_second_hold() {
    let mut cut = Cut::default();
    // Placed by hand at 12 s for 4 s, not 1.0 s, so a wrongly-added hold cannot hide behind matching lengths.
    cut.fx
        .push(fx_zoom::new_zoom((0.4, 0.5, 0.6), 12.0, 4.0, true, 0));
    assert!(
        fx_zoom::a_staying_zoom_exists(&cut.fx),
        "the fixture must exercise THIS branch"
    );
    let before = cut.fx.len();

    let chosen = fx_aspect::choose(&cut, "9:16");
    assert_eq!(
        chosen.zoom, None,
        "the lane already decides the framing; nothing is added"
    );
    assert_eq!(chosen.aspect, "9:16", "the shape itself is still stored");
    assert_eq!(
        chosen.status,
        "aspect 9:16 \u{2014} the zooms on the lane decide the framing"
    );

    assert_eq!(cut.fx.len(), before);
    assert_eq!(cut.fx[0].dur, 4.0);
    assert_ne!(cut.fx[0].dur, fx_aspect::HOLD_SECONDS);
}

#[test]
fn p_eng_aspectstayseconds_s4_source_places_no_hold_at_all() {
    let cut = Cut::default();
    let chosen = fx_aspect::choose(&cut, fx_aspect::SOURCE);
    assert_eq!(
        chosen.zoom, None,
        "nothing is added for the footage's own shape"
    );
    assert_eq!(
        chosen.aspect, "",
        "unset is stored empty, not as the word \"source\""
    );
    assert_eq!(
        chosen.status,
        "aspect: the source's own \u{2014} the video comes out the shape it was filmed"
    );

    let mut cut = Cut::default();
    fx_aspect::apply(&mut cut, fx_aspect::SOURCE);
    assert!(
        cut.fx.is_empty(),
        "a pick of `source` must not leave a hold lying on the lane"
    );
    assert_eq!(cut.aspect, "");
}

#[test]
fn p_eng_aspectstayseconds_s5_one_constant_two_rows_and_not_the_hand_placed_default() {
    assert_eq!(
        number_anywhere("P.eng.aspectStaySeconds"),
        number_anywhere("effects.aspectHoldSeconds")
    );
    assert_eq!(
        anywhere("P.eng.aspectStaySeconds").from,
        anywhere("effects.aspectHoldSeconds").from,
        "both rows must point at the same constant, not two copies of 1.0"
    );

    // The hand-placed zoom's default is 3 s; that row spells a family ("zoom 3; stop/speed/volume/label 2").
    assert_eq!(fx_zoom::DEFAULT_SECONDS, 3.0);
    assert_ne!(
        fx_aspect::HOLD_SECONDS,
        fx_zoom::DEFAULT_SECONDS,
        "an aspect's hold must not quietly become a hand-placed zoom's length"
    );
    let family = anywhere("P.policy.effectDefaultSeconds").spelled;
    assert_eq!(family, "zoom/text/svg 3; stop/speed/volume/label 2");
    assert!(
        !family.contains(&format!("zoom {}", fx_aspect::HOLD_SECONDS)),
        "the default-length family must not claim the aspect's hold as a zoom default: {family}"
    );

    // The shape and its hold arrive in one `apply` call, so the page pushes one history step.
    let mut cut = Cut::default();
    let status = fx_aspect::apply(&mut cut, "1:1");
    assert_eq!(cut.aspect, "1:1");
    assert_eq!(cut.fx.len(), 1, "the shape brought its hold with it");
    assert_eq!(cut.fx[0].t, 0.0);
    assert_eq!(cut.fx[0].dur, fx_aspect::HOLD_SECONDS);
    assert!(cut.fx[0].stay);
    assert!(
        status.contains("0:00"),
        "the line names the second the hold starts: {status}"
    );
    assert_eq!(
        status,
        "aspect 1:1 \u{2014} a \u{2295} zoom at 0:00 holds the whole frame, centred"
    );
}
