//! The `08-produce` screen (§08-produce §1), published through the page's own door: the fixture carries no
//! `produce/publish/` files.

use crate::ui;
use adw::prelude::*;

pub(crate) fn paint(window: &adw::ApplicationWindow, screen: &str, dir: &std::path::Path) -> bool {
    if screen == "08-produce" {
        let mut state = ui::produce_page::read_state();
        state.frames = (1..=3)
            .map(|n| format!("project:produce/publish/frame-{n}.jpg"))
            .collect();
        state.instruction =
            "Make the speaker mid-gesture at the whiteboard, keep the room dark \u{2014} \
no words, no logos."
                .into();
        state.negative = "watermarks, lettering, extra limbs".into();
        state.title = "Ethereum, one lecture at a time".into();
        state.thumb_title = state.title.clone();
        // One marked box, so the shot shows the ✎ chip rather than an empty chip row.
        state.texts = vec![crate::project::TextMark {
            cx: 0.5,
            cy: 0.8,
            wf: 0.7,
            hf: 0.2,
            text: "one lecture at a time".into(),
        }];
        state.title_seeded = true;
        // §A draws the crop box only when the base's shape differs from the video's, unknown in the fixture.
        state.base_shape = Some((1080, 1920));
        state.video_shape = (1920, 1080);
        state.description =
            "Lecture two of the series: gas, smart contracts and accounts, with the \
architecture behind them.
"
            .into();
        // §A's Default column, from the rules module so the shot agrees with the tests.
        for (row, value) in crate::produce_screen::defaults() {
            match row {
                "Container" | "Codec" | "Preset" | "Resolution" | "Frame rate" | "Audio"
                | "Subtitles" => set_setting_row(&mut state, row, value),
                _ => (),
            }
        }
        state.game_volume = 0.22;
        state.crf = 24.0;
        state.blurred_edges = true;
        state.translate = vec!["German".into()];
        state.session_language = "English".into();
        ui::produce_page::set_state(state);
        window.set_default_size(1280, crate::shell::WINDOW_MIN_H);
        if let Some(band) = ui::find_source_widget(window, "main-divider")
            .and_then(|w| w.downcast::<adw::gtk::Paned>().ok())
        {
            band.set_position(crate::shell::PAGE_BAND_PX);
        }
        ui::tab_button(window, crate::shell::Page::Produce)
            .expect("the shell has a Produce tab")
            .emit_clicked();
        crate::snapshot_face::pump_context(16);
        ui::produce_page::refresh(window);
        // §1's 15 is the bottom bar's readout, read as Open reads it.
        if let Ok(project) = crate::project::load(dir) {
            ui::window::paint_readouts_for(window, &project, dir);
        }
        crate::snapshot_face::pump_context(16);
        return true;
    }

    false
}

fn set_setting_row(state: &mut ui::produce_page::ProduceState, row: &str, value: &str) {
    match row {
        "Container" => state.container = value.to_string(),
        "Codec" => state.codec = value.to_string(),
        "Preset" => state.preset = value.to_string(),
        "Resolution" => state.resolution = value.to_string(),
        "Frame rate" => state.frame_rate = value.to_string(),
        "Audio" => state.audio = value.to_string(),
        "Subtitles" => state.subtitles = value.to_string(),
        _ => (),
    }
}
