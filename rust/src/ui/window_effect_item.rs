//! §06-effects#1-record: the effect dropdown's record door, re-exported through `window`.

use crate::cut::{self};
use crate::fx_record;
use crate::ui::cut_label_hand::press_label_item;
use crate::ui::cut_speed_hand::press_speed_item;
use crate::ui::cut_svg::press_svg_item;
use crate::ui::cut_text_hand::press_text_item;
use crate::ui::cut_volume_hand::press_volume_item;
use crate::ui::cut_zoom_hand::press_zoom_item;
use crate::ui::window::{record_edit, refresh_effects_lane, save_insert_cut};

pub fn press_effect_item(window: &adw::ApplicationWindow, kind: cut::EffectKind) -> String {
    // F3.1 S1: a Zoom is not recorded here: ⊕ Zoom arms a drag, and the box drawn becomes the zoom.
    if kind == cut::EffectKind::Zoom {
        return press_zoom_item(window);
    }
    // F3.3 S1: nor Speed: ⏩ Speed opens a form (the band's seconds or a stop at the line, rate, sound, fades).
    if kind == cut::EffectKind::Speed {
        return press_speed_item(window);
    }
    // F3.4 S1: nor Text: ❝ Text arms a gesture, and the box clicked or dragged on the picture becomes the caption.
    if kind == cut::EffectKind::Text {
        return press_text_item(window);
    }
    // F3.5 S1: nor SVG: it asks for the file first and only then arms the gesture.
    if kind == cut::EffectKind::Svg {
        return press_svg_item(window);
    }
    if kind == cut::EffectKind::Volume {
        return press_volume_item(window);
    }
    if kind == cut::EffectKind::Label {
        return press_label_item(window);
    }
    // F3.13 S1: an audio shift opens its form on the chosen scene's camera; its first answer records it.
    if kind == cut::EffectKind::AudioShift {
        return crate::ui::cut_audio_shift_hand::press_audio_shift_item(window);
    }
    let mut cut_ = crate::ui::window_preview::newest_review_cut();
    let at = crate::ui::cut_paste_line::paste_line();
    fx_record::record_into(&mut cut_, kind, at, fx_record::NEW_EFFECT_SECONDS);
    save_insert_cut(&cut_);
    record_edit(window, &cut_);
    refresh_effects_lane(window);
    fx_record::recorded_status(kind)
}
