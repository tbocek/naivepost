//! F3.7 Label by hand (06-effects F3.7, inventory/effects §A.7–§A.8): a label changes nothing in the picture, so
//! every check is a string or a number; floats go through a tolerance as 0.4 and 0.2 are not exact in binary.

use naivepost::cut_speed;
use naivepost::fx_label::{self, Pressed};
use naivepost::fx_volume;

use crate::common;
use common::assert_close;

fn form(name: &str, dur: f64) -> fx_label::Form {
    fx_label::Form {
        t: 12.0,
        name: name.into(),
        dur,
    }
}

/// S1: the marked band wins, then the red line, then the refusal; under [`cut_speed::MIN_MARKED_SECONDS`] a band
/// is a click that slipped and the line answers.
#[test]
fn f3_7_s1_a_band_or_a_line_and_neither_refuses() {
    let band = fx_label::press(Some((30.0, 47.5)), None);
    assert_eq!(band, Pressed::Stretched { t: 30.0, dur: 17.5 });

    assert_eq!(fx_label::press(Some((47.5, 30.0)), None), band);

    // The floor itself counts as a band; `30.2 - 30.0` would be a hair under it.
    let (from, to) = (30.0, 30.0 + cut_speed::MIN_MARKED_SECONDS);
    assert_eq!(
        fx_label::press(Some((from, to)), None),
        Pressed::Stretched {
            t: from,
            dur: to - from
        }
    );

    assert_eq!(
        fx_label::press(Some((30.0, 30.1)), Some(12.0)),
        Pressed::MarkAtLine
    );
    assert_eq!(fx_label::press(Some((30.0, 30.1)), None), Pressed::Refused);

    assert_eq!(fx_label::press(None, Some(12.0)), Pressed::MarkAtLine);
    assert_eq!(
        fx_label::press(None, Some(0.0)),
        Pressed::MarkAtLine,
        "the first second is a line like any other"
    );

    // Neither — a label's refusal is its own sentence, not volume's or speed's with the noun swapped.
    assert_eq!(fx_label::press(None, None), Pressed::Refused);
    assert_eq!(
        fx_label::NO_SECONDS,
        "click a track or mark a stretch first \u{2014} a label names a moment, so it needs one"
    );
    assert_ne!(
        fx_label::NO_SECONDS,
        fx_volume::NO_SECONDS,
        "a label asks in a label's words"
    );
    assert_ne!(
        fx_label::NO_SECONDS,
        cut_speed::NO_SECONDS,
        "...and in neither of the other two's"
    );
}

/// S1/S2: before the form is touched the mark has the band's or line's seconds and no name, fade, box or lane.
#[test]
fn f3_7_s2_the_first_mark_is_unnamed_and_two_seconds_wide() {
    // P.policy.effectDefaultSeconds ("stop/speed/volume/label 2").
    assert_close("a line gives two seconds", fx_label::LINE_SECONDS, 2.0);

    let band = fx_label::initial(Pressed::Stretched { t: 30.0, dur: 17.5 })
        .expect("a band marks something");
    assert_eq!(band.kind, "label");
    assert_close("the band's own start", band.t, 30.0);
    assert_close("the band's own length", band.dur, 17.5);
    // Left blank, so S4's refusal is real: a placeholder would let an unnamed mark reach the lane.
    assert_eq!(band.text, "", "no name yet -- the form asks for it");

    // `initial` cannot know the playhead; `initial_at_line` is the same rule with the line supplied.
    let at = fx_label::initial_at_line(12.0);
    assert_eq!(at.kind, "label");
    assert_close("at the line", at.t, 12.0);
    assert_close("P.policy.effectDefaultSeconds", at.dur, 2.0);
    assert_eq!(at.text, "");

    assert_eq!((at.trans, at.tout, at.ease.as_str()), (0.0, 0.0, ""));
    assert_eq!((at.cx, at.cy, at.hf, at.wf), (None, None, None, None));
    assert_eq!(
        (at.stay, at.rate, at.snd.as_str(), at.gain),
        (false, 0.0, "", 0.0)
    );

    assert_eq!(fx_label::initial(Pressed::Refused), None);
}

/// S2/S4: Apply refuses an empty name before a short length (the name is why the effect exists), and truncates
/// over the 10-char cap.
#[test]
fn f3_7_s4_the_name_floor_and_the_length_floor() {
    assert_eq!(
        fx_label::NO_NAME,
        "type a name and it is marked \u{2014} nothing is placed until then"
    );
    assert_eq!(
        fx_label::apply(&form("", 3.0)),
        Err(fx_label::NO_NAME.to_string())
    );
    assert_eq!(
        fx_label::apply(&form("   ", 3.0)),
        Err(fx_label::NO_NAME.to_string()),
        "whitespace is not a name either -- it would draw an empty tag"
    );
    assert_eq!(
        fx_label::apply(&form("", 0.1)),
        Err(fx_label::NO_NAME.to_string())
    );

    // Built from the constant so the accepted case is not undone by 0.4's binary representation.
    assert!(fx_label::apply(&form("reveal", fx_label::MIN_SECONDS)).is_ok());
    assert_eq!(
        fx_label::apply(&form("reveal", 0.3)),
        Err(
            "a label of 0.30 s is shorter than the shortest one this form takes (0.4) s"
                .to_string()
        )
    );

    // Over the cap the name is truncated, not refused, counted in chars so a multi-byte name is cut whole.
    let long = fx_label::apply(&form("the final boss fight", 3.0)).unwrap();
    assert_eq!(long.text.chars().count(), fx_label::NAME_MAX_CHARS);
    assert_eq!(long.text, "the final ");
    let unicode = fx_label::apply(&form("★ boss fight ★", 3.0)).unwrap();
    assert_eq!(
        unicode.text.chars().count(),
        fx_label::NAME_MAX_CHARS,
        "cut at characters, not bytes"
    );
    assert!(!unicode.text.ends_with('\u{FFFD}'), "never a broken glyph");
    assert_eq!(
        fx_label::apply(&form("ten chars!", 3.0)).unwrap().text,
        "ten chars!"
    );

    let ok = fx_label::apply(&form("boss fight", 3.0)).unwrap();
    assert_eq!(
        (ok.kind.as_str(), ok.text.as_str()),
        ("label", "boss fight")
    );
    assert_close("the form's own second", ok.t, 12.0);
    assert_close("the form's own length", ok.dur, 3.0);
    assert_eq!(
        (ok.trans, ok.tout, ok.ease.as_str()),
        (0.0, 0.0, ""),
        "a label fades nothing"
    );
    assert_eq!(
        (ok.cx, ok.cy, ok.hf, ok.wf),
        (None, None, None, None),
        "and draws no box"
    );
}
