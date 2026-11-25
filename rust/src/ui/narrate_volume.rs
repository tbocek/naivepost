//! §07-narrate#1-screen (**6**) — the Narrate page's half of the one preview volume (F2.5 S6).

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut_hear;
use crate::ui::narrate_page_state::{NarratePage, PAGE as NARRATE_PAGE};
use crate::ui::window::{self};
use crate::ui::window_doors::find_widget_by_name;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub(crate) const WIDGET: &str = "narrate-volume";

/// `None` is "not this page": only the Narrate page builds it.
pub(crate) fn scale(window: &adw::ApplicationWindow) -> Option<gtk::Scale> {
    find_widget_by_name(window.upcast_ref(), WIDGET)?
        .downcast()
        .ok()
}

/// Called from `build_window` after `set_content`: without a slot `ui::set_preview_volume` would lose the drag.
pub(crate) fn ensure_slot(window: &adw::ApplicationWindow) {
    if scale(window).is_none() {
        return;
    }
    let owned = NARRATE_PAGE.with(
        |NarratePage {
             opened_by_narrate: flag,
             ..
         }| flag.get(),
    );
    let fresh = WINDOW_PAGE.with(
        |WindowPage {
             preview_volumes: slots,
             ..
         }| slots.borrow().is_empty(),
    );
    if !owned && !fresh {
        // The newest slot is the Cut page's (or an earlier window's): this window already shares it.
        return;
    }
    WINDOW_PAGE.with(
        |WindowPage {
             preview_volumes: slots,
             ..
         }| {
            let volume =
                std::rc::Rc::new(std::cell::RefCell::new(cut_hear::PreviewVolume::default()));
            // A new slot starts at the previous window's number: one setting wherever it is shown (§A.4).
            volume.borrow_mut().set_percent(current_percent());
            slots.borrow_mut().push(volume);
        },
    );
    NARRATE_PAGE.with(
        |NarratePage {
             opened_by_narrate: flag,
             ..
         }| flag.set(true),
    );
}

/// F2.5 S6: the number goes to [`window::set_preview_volume`]; [`cut_hear::PreviewVolume`] owns the rule.
pub(crate) fn wire(window: &adw::ApplicationWindow) {
    let Some(slider) = scale(window) else {
        return;
    };
    slider.connect_value_changed(move |scale| {
        window::set_preview_volume(scale.value());
    });
}

/// 0..100, step 1, at this slot's own number, so a fresh page shows the one volume.
pub(crate) fn build() -> gtk::Scale {
    let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    slider.set_widget_name(WIDGET);
    slider.set_draw_value(false);
    slider.set_size_request(90, -1);
    // Verbatim from `cut_hear`: two wordings would be two settings (§A).
    slider.set_tooltip_text(Some(cut_hear::VOLUME_TIP));
    slider.set_value(current_percent());
    slider
}

/// The newest slot's number, or the shared default when this thread never opened one.
pub(crate) fn current_percent() -> f64 {
    WINDOW_PAGE.with(
        |WindowPage {
             preview_volumes: slots,
             ..
         }| {
            slots
                .borrow()
                .last()
                .map(|volume| volume.borrow().percent())
                .unwrap_or(cut_hear::VOLUME_DEFAULT * 100.0)
        },
    )
}

pub(crate) fn mirror(window: &adw::ApplicationWindow) {
    let percent = current_percent();
    for slider in [scale(window), crate::ui::preview_volume_scale(window)]
        .into_iter()
        .flatten()
    {
        if (slider.value() - percent).abs() > f64::EPSILON {
            slider.set_value(percent);
        }
    }
}
