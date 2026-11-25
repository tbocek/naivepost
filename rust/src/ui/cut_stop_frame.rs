//! §06-effects#8 bullet 1 — a **stop** whose held frame the preview cannot show. Only said: the render takes its
//! still from the footage through ffmpeg.

use adw::prelude::Cast;

use crate::cut::Fx;
use crate::effect_details;
use crate::fx_record;
use crate::ui;

const NO_FRAME: &str = "no extracted frame for that recording at that second";

/// Half-open like every range in the app; a stop is a speed of rate 0 ([`fx_record::is_stop`]).
fn stop_covers(fx: &[Fx], t: f64) -> bool {
    fx.iter()
        .filter(|effect| fx_record::is_stop(effect))
        .any(|effect| {
            let (from, to) = effect.spans();
            from <= t && t < to
        })
}

/// `found` is the panel's own answer, so this only speaks; returns the line logged, `None` when nothing was said.
pub fn say_missing_still(
    window: &adw::ApplicationWindow,
    fx: &[Fx],
    t: f64,
    found: bool,
) -> Option<String> {
    if found || !stop_covers(fx, t) {
        return None;
    }
    // §8 `neither stops the effect`.
    if effect_details::preview_failure_stops_the_effect() {
        return None;
    }
    let said = effect_details::still_failure(t, NO_FRAME);
    crate::ui::window::log_line(&said);
    if let Some(status) = ui::find_status(window.upcast_ref()) {
        status.set_text(&said);
    }
    Some(said)
}
