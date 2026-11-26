//! F3.4 S4 — the caption's half of "preview = render": every number is asked of [`crate::fx_text`], whose fit is
//! arithmetic rather than font measurement, so both sides agree.

use crate::cut::Fx;
use crate::fx_text::{self, Box_};

/// Fractions of the output frame (§06#1), each asked per missing field (a drag that sized a box keeps the centre).
pub fn box_of(effect: &Fx, fit: (f64, f64)) -> (f64, f64, f64, f64) {
    let (cx, cy) = effect.centre();
    let box_ = Box_ {
        cx,
        cy,
        wf: effect.wf.unwrap_or(fx_text::LOWER_THIRD.wf),
        hf: effect.hf.unwrap_or(fx_text::LOWER_THIRD.hf),
    };
    box_.to_px(fit.0, fit.1)
}

/// Through the one lettering the thumbnail's words use ([`crate::produce_upload_print::draw_text_box`]).
pub fn draw(cr: &cairo::Context, effect: &Fx, fit: (f64, f64), alpha: f64) {
    let (x, y, w, h) = box_of(effect, fit);
    crate::produce_upload_print::draw_text_box(cr, &effect.text, x, y, w, h, alpha);
}
