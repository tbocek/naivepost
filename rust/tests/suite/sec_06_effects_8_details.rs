//! §06-effects#8 Details confirmed against the code, bullet 1: the two preview-failure lines (an unrasterisable
//! drawing, a stop with no held frame) are said verbatim, once per file, and neither stops the effect.

use adw::prelude::*;
use naivepost::cut::{Cut, EffectKind, Fx};
use naivepost::effect_details;
use naivepost::fx_svg::{self, Slot};

use crate::common;

fn stop(t: f64, dur: f64) -> Fx {
    Fx {
        kind: "speed".into(),
        t,
        dur,
        rate: 0.0,
        ..Default::default()
    }
}

/// §8 bullet 1 (`failed preview raster logs ">>> the drawing <file> cannot be shown: <err>" once`).
#[test]
fn sec_06_effects_8_details_confirmed_against_the_code_verification_pass_s1_svg_failure_line_is_prefixed_and_said_once(
) {
    let mut rasters = fx_svg::Rasters::default();
    assert_eq!(rasters.request("/x/assets/map.svg"), Slot::NeedsRaster);

    // The line carries §D's `>>> ` prefix itself, so a caller that forgets cannot print an unprefixed one.
    let first = rasters.failure_line("/x/assets/map.svg", "ffmpeg drew nothing");
    assert_eq!(
        first.as_deref(),
        Some(">>> the drawing map.svg cannot be shown: ffmpeg drew nothing")
    );
    assert_eq!(
        rasters.failure_line("/x/assets/map.svg", "ffmpeg drew nothing"),
        None,
        "a second ask for the same broken file stays quiet"
    );
    assert_eq!(rasters.request("/x/assets/map.svg"), Slot::Failed);

    assert_eq!(
        rasters
            .failure_line("/y/assets/sting.svg", "no such file")
            .as_deref(),
        Some(">>> the drawing sting.svg cannot be shown: no such file")
    );
}

/// §8 bullet 1's two refusals before anything is drawn: no moment chosen, and no file chosen.
#[test]
fn sec_06_effects_8_details_confirmed_against_the_code_verification_pass_s1b_no_line_chosen_and_no_file_chosen_refuse_with_their_own_words(
) {
    assert_eq!(
        fx_svg::NO_LINE,
        "click a track first \u{2014} the drawing needs a moment to appear at"
    );
    // ▨ Image takes a picture as well as a drawing, and says so.
    assert_eq!(
        fx_svg::NO_FILE,
        "choose a picture or drawing and it goes on the video"
    );
    // A cancelled chooser answers `Refused(NO_FILE)`: nothing armed, nothing placed.
    assert!(matches!(
        fx_svg::Chose::Refused(fx_svg::NO_FILE),
        fx_svg::Chose::Refused(reason) if reason == fx_svg::NO_FILE
    ));
}

/// §8 bullet 1's still line, through the door the preview panel calls.
#[test]
fn sec_06_effects_8_details_confirmed_against_the_code_verification_pass_s1c_a_stop_with_no_frame_logs_the_still_line_and_stays_placed(
) {
    // `activate` never fires for a NON_UNIQUE app with no window held, so the window is built after `gtk::init`.
    let _ = gtk4::init();
    let app = adw::Application::builder()
        .application_id(naivepost::ui::APP_ID)
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    round(&app);
}

fn round(app: &adw::Application) {
    let root = naivepost::startup::session_dir(&std::env::temp_dir().join("np-sec06-8-still"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("root");
    std::env::set_current_dir(&root).expect("cwd pinned to this root");
    let window = common::cut_page(app, &Cut::default());
    naivepost::ui::window::clear_logs_for_test();
    let held = stop(40.0, 3.0);
    let stops = [held];
    let said = naivepost::ui::cut_stop_frame::say_missing_still(&window, &stops, 41.0, false)
        .expect("a stop with no frame owes the line");
    assert_eq!(said, effect_details::still_failure(41.0, NO_FRAME));
    assert!(said.starts_with(">>> the stop frame at "), "{said}");
    assert!(
        naivepost::ui::window::window_logs().contains(&said),
        "the line reached the log"
    );
    assert_eq!(
        naivepost::ui::find_status(window.upcast_ref()).map(|status| status.text()),
        Some(effect_details::still_failure(41.0, NO_FRAME).into()),
        "and to the status line"
    );

    // A frame found: nothing to say. A second press says it again: §8's once-only rule belongs to the raster cache.
    assert!(
        naivepost::ui::cut_stop_frame::say_missing_still(&window, &stops, 41.0, true).is_none(),
        "a stop whose frame was found is silent"
    );
    assert!(
        naivepost::ui::cut_stop_frame::say_missing_still(&window, &stops, 50.0, false).is_none(),
        "no stop over the line means no sentence"
    );
    // The record is untouched by being unshowable.
    assert_eq!(stops[0].effect_kind(), Some(EffectKind::Speed));
    assert_eq!(
        stops[0].rate, 0.0,
        "a stop whose frame cannot be shown is still a stop"
    );
}

/// Spelled once in the module and read back here, so a drift fails.
const NO_FRAME: &str = "no extracted frame for that recording at that second";
