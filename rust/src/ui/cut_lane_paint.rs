//! §06-effects#2-the-lane-and-the-preview — the INK on a lane bar.

use crate::cut::{EffectKind, Fx};
use crate::cut_speed;
use crate::fx_band;
use crate::fx_lane;
use crate::fx_record;
use crate::fx_volume;

#[derive(Debug, Clone, PartialEq)]
pub struct BarView {
    pub kind: EffectKind,
    /// A reframing that holds: §2's other colour, and the only kind that has one.
    pub staying: bool,
    pub width: f64,
    pub height: f64,
    /// The short line the bar prints — see [`caption_of`].
    pub text: String,
    /// The kind's glyph at the bar's left edge — see [`mark_of`].
    pub mark: &'static str,
}

pub fn view_for(effect: &Fx, width: f64, height: f64) -> BarView {
    let kind = effect.effect_kind().unwrap_or(EffectKind::Label);
    let staying = fx_lane::staying_is_a_different_effect(kind) && effect.stay;
    BarView {
        kind,
        staying,
        width,
        height,
        text: caption_of(effect),
        mark: mark_of(effect),
    }
}

pub fn mark_of(effect: &Fx) -> &'static str {
    match effect.effect_kind() {
        Some(EffectKind::Zoom) => "\u{2295}",
        Some(EffectKind::Speed) if fx_record::is_stop(effect) => "\u{23f8}",
        Some(EffectKind::Speed) => "\u{23e9}",
        Some(EffectKind::Text) => "\u{275d}",
        Some(EffectKind::Svg) => "\u{25a8}",
        Some(EffectKind::Volume) => "\u{1f50a}",
        Some(EffectKind::Label) => "\u{1f3f7}",
        Some(EffectKind::AudioShift) => "\u{21c6}",
        None => "",
    }
}

pub fn caption_of(effect: &Fx) -> String {
    match effect.effect_kind() {
        Some(EffectKind::Zoom) => format!("{:.1}s", effect.dur),
        Some(EffectKind::Speed) if fx_record::is_stop(effect) => format!("{:.1}s", effect.dur),
        Some(EffectKind::Speed) if (effect.rate - 1.0).abs() < f64::EPSILON => {
            format!("{:.1}s", effect.dur)
        }
        Some(EffectKind::Speed) => {
            // §A.3's lane column verbatim: "" nothing, "pitched", "· sound 1\u{00d7}", the scene's longer tail,
            // "silent". A rate of nought has no sound answer (§A.2's cost note says so), so it says none either.
            let suffix = match effect.snd.as_str() {
                "" | "mute" if !effect.snd.is_empty() && effect.rate > 0.0 => " silent",
                "pitch" => " pitched",
                "own" => " \u{00b7} sound 1\u{00d7}",
                "scene" => " \u{00b7} sound 1\u{00d7} to the scene's end",
                _ => "",
            };
            format!("{}{}", cut_speed::rate_label(effect.rate), suffix)
        }
        Some(EffectKind::Text) => one_line(&effect.text),
        Some(EffectKind::Svg) => std::path::Path::new(&effect.src)
            .file_name()
            .and_then(|name| name.to_str())
            .map(one_line)
            .unwrap_or_default(),
        Some(EffectKind::Volume) => fx_volume::percent_label(effect),
        Some(EffectKind::Label) => effect
            .text
            .chars()
            .take(crate::fx_label::NAME_MAX_CHARS)
            .collect(),
        // F3.13: the signed shift, and how far it reaches when that is more than its scene.
        Some(EffectKind::AudioShift) => crate::fx_audio_shift::caption(effect),
        None => String::new(),
    }
}

fn one_line(words: &str) -> String {
    let flat: String = words
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if flat.chars().count() <= CAPTION_MAX_CHARS {
        return flat;
    }
    let head: String = flat.chars().take(CAPTION_MAX_CHARS - 1).collect();
    format!("{head}\u{2026}")
}

pub const CAPTION_MAX_CHARS: usize = 22;

const INK_SIZE: f64 = 11.0;
const MARK_SIZE: f64 = 12.0;
const INK: [f64; 3] = [1.0, 1.0, 1.0];

const GRIP_TICK_PX: f64 = 2.0;

/// §06-effects#2: an effect too short for a bar at the band's scale is a round BADGE on the band, like the lens and
/// speaker badges (`cut_band_marks`): a disc of the kind's colour with the kind's mark centred on it.
pub fn paint_badge(cr: &cairo::Context, effect: &Fx, cx: f64, cy: f64, radius: f64) {
    let view = view_for(effect, radius * 2.0, radius * 2.0);
    let (r, g, b) = fx_lane::bar_colour(view.kind, view.staying);
    cr.set_source_rgba(r, g, b, 0.95);
    cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
    let _ = cr.fill();
    if !view.mark.is_empty() {
        let size = radius * 1.3;
        let x = cx - text_width(cr, view.mark, size) / 2.0;
        let _ = cr.save();
        cr.translate(0.0, cy - radius);
        draw_text(cr, view.mark, x, radius * 2.0, size);
        let _ = cr.restore();
    }
}

pub fn paint_bar(cr: &cairo::Context, view: &BarView) {
    let (r, g, b) = fx_lane::bar_colour(view.kind, view.staying);
    let alpha = fx_lane::bar_wash_alpha(view.kind);
    let (w, h) = (view.width.max(1.0), view.height.max(1.0));

    if view.kind == EffectKind::Label {
        // §A.7: a TAG, not a block — a narrow filled stub with a tick and a dashed line across the rest, because a
        // label changes nothing in the video and a full bar would claim otherwise.
        cr.set_source_rgba(r, g, b, alpha);
        cr.rectangle(0.0, 0.0, w.min(LABEL_TAG_PX), h);
        let _ = cr.fill();
        cr.set_source_rgba(INK[0], INK[1], INK[2], 0.75);
        cr.set_line_width(1.0);
        cr.move_to(w.min(LABEL_TAG_PX) + 2.0, h / 2.0);
        cr.line_to(w, h / 2.0);
        cr.set_dash(&[4.0, 3.0], 0.0);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
    } else {
        cr.set_source_rgba(r, g, b, alpha);
        cr.rectangle(0.0, 0.0, w, h);
        let _ = cr.fill();
        // The bar's own edge, a shade darker than its fill: these are the pixels a press takes as a grip
        // (`fx_band::grab_at` reads the same width the box was sized with), so the border marks where the grab
        // begins instead of leaving a soft wash with no visible start or end.
        cr.set_source_rgba(r * 0.6, g * 0.6, b * 0.6, 1.0);
        cr.set_line_width(1.0);
        cr.rectangle(0.5, 0.5, w - 1.0, h - 1.0);
        let _ = cr.stroke();
    }

    // The mark at the left, then the caption after it. Under `fx_band::GRIP_MIN_PX` there is no room for both —
    // the same threshold the grip rule uses, so the ink cannot promise text the bar has no pixels for — and a bar
    // that narrow prints its glyph alone.
    let mut x = 3.0;
    if !view.mark.is_empty() {
        draw_text(cr, view.mark, x, h, MARK_SIZE);
        x += text_width(cr, view.mark, MARK_SIZE) + 4.0;
    }
    if !view.text.is_empty() && w >= fx_band::GRIP_MIN_PX {
        // The caption stops short of the round ✕ the band stands at the bar's right end (`cut_band_marks`,
        // `Mark::EffectCross`), so the words never run under it.
        let room = if fx_band::kill_open(w) {
            w - crate::ui::cut_band_marks::CROSS_ROOM_PX
        } else {
            w
        };
        let _ = cr.save();
        cr.rectangle(0.0, 0.0, room.max(0.0), h);
        cr.clip();
        draw_text(cr, &view.text, x, h, INK_SIZE);
        let _ = cr.restore();
    }

    if view.kind != EffectKind::Label && fx_band::grips_open(view.width) {
        cr.set_source_rgba(r * 0.6, g * 0.6, b * 0.6, 1.0);
        cr.set_line_width(1.0);
        for edge in [GRIP_TICK_PX, w - GRIP_TICK_PX - 1.0] {
            cr.move_to(edge, 2.0);
            cr.line_to(edge, h - 2.0);
        }
        let _ = cr.stroke();
    }
}

pub const LABEL_TAG_PX: f64 = 14.0;

/// A layout of `words` in the lane's bold face at `size` px, through Pango so a glyph the UI font lacks (every
/// kind's mark) comes from a font that has it; cairo's own text call has no such fallback and drew empty boxes.
pub(crate) fn layout(cr: &cairo::Context, words: &str, size: f64) -> gtk4::pango::Layout {
    let layout = pangocairo::functions::create_layout(cr);
    let mut font = gtk4::pango::FontDescription::from_string("Sans Bold");
    font.set_absolute_size(size * f64::from(gtk4::pango::SCALE));
    layout.set_font_description(Some(&font));
    layout.set_text(words);
    layout
}

fn draw_text(cr: &cairo::Context, words: &str, x: f64, height: f64, size: f64) {
    cr.set_source_rgba(INK[0], INK[1], INK[2], 1.0);
    let layout = layout(cr, words, size);
    let (_, logical) = layout.pixel_extents();
    cr.move_to(x, height / 2.0 - f64::from(logical.height()) / 2.0);
    pangocairo::functions::show_layout(cr, &layout);
}

/// Width `words` takes at `size`. Used only to place the caption after the mark.
fn text_width(cr: &cairo::Context, words: &str, size: f64) -> f64 {
    let (_, logical) = layout(cr, words, size).pixel_extents();
    f64::from(logical.width())
}

pub fn painted_surface_for_test(view: &BarView) -> Result<cairo::ImageSurface, cairo::Error> {
    let surface = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        view.width.max(1.0) as i32,
        view.height.max(1.0) as i32,
    )?;
    {
        let cr = cairo::Context::new(&surface)?;
        paint_bar(&cr, view);
    }
    Ok(surface)
}
