//! The one badge the `03-settings` snapshot paints, and nothing else.

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui;

/// The settings the `03-settings` picture shows, in the boxes.
pub fn pictured_conf() -> crate::settings::Conf {
    let mut conf = crate::settings::Conf::default();
    // The four audio.cpp ids §2 names for their tasks, so the rows read as a configured machine.
    conf.tts_model = "index-tts2".to_string();
    conf.asr_model = "qwen3-asr".to_string();
    conf.diar_model = "sortformer-diar".to_string();
    conf.sep_model = "bs-roformer".to_string();
    conf.align_model = "qwen3-aligner".to_string();
    // §5's picture is of a configured machine, and the Writing block has to show its own two ids: with
    // both boxes on their placeholders the Model row reads as unset, and "Fetch models" exists precisely to
    // fill that box, so the shot shows the id it would have produced.
    conf.server = "http://127.0.0.1:8731".to_string();
    conf.model = "qwen2.5vl:7b".to_string();
    conf
}

/// Ask the ffmpeg row what it makes of this machine's binary and stage the answer. The box is empty, as
/// §5's picture shows it, so this is the same test a person's press makes: `ffmpeg` on PATH.
/// Painted as the dialog is staged, as the model list's mark is: painted at the shot itself (the first rewrite), the
/// new text left the badge and every box around it waiting for a layout, and the picture came out empty ("window
/// produced no render node").
pub fn stage_ffmpeg_row(dialog: &adw::Window) {
    let verdict = crate::settings_probe_rows::ffmpeg_row("");
    if verdict.is_err() {
        return;
    }
    let phase = ui::settings::press_test("ffmpeg", "", verdict);
    let badge = crate::ui::window::find_widget_by_name(dialog.upcast_ref(), "badge-ffmpeg")
        .and_then(|widget| widget.downcast::<gtk::Label>().ok());
    if let Some(badge) = badge {
        ui::settings::paint_badge(&badge, &phase);
    }
}

/// Stage what "Fetch models" would have produced, from the ids §2 names for this machine.
pub fn stage_model_list(dialog: &adw::Window) {
    let conf = pictured_conf();
    let ids: Vec<String> = [
        conf.model.clone(),
        conf.tts_model.clone(),
        conf.asr_model.clone(),
        conf.diar_model.clone(),
        conf.sep_model,
    ]
    .into_iter()
    .filter(|id| !id.is_empty())
    .collect();
    // Staged only when the listing would really pass: an unexplained ✓ is worse than a blank mark, and
    // §5 keeps a failing verdict in a tooltip no photograph can show.
    let Ok(said) = crate::model_list::list_verdict(&ids) else {
        return;
    };
    let Some(list) = crate::ui::window::find_widget_by_name(dialog.upcast_ref(), "model-list")
        .and_then(|widget| widget.downcast::<gtk::DropDown>().ok())
    else {
        return;
    };
    let shown: Vec<&str> = ids.iter().map(String::as_str).collect();
    list.set_model(Some(&gtk::StringList::new(&shown)));
    // Start on the first id, which is what a listing with something to pick looks like; Use still needs its
    // own press before the Model box changes (§9).
    list.set_selected(0);
    let phase = ui::settings::press_test(ui::settings::FETCH_KEY, "", Ok(said));
    let mark = crate::ui::window::find_widget_by_name(
        dialog.upcast_ref(),
        &format!("badge-{}", ui::settings::FETCH_KEY),
    )
    .and_then(|widget| widget.downcast::<gtk::Label>().ok());
    if let Some(mark) = mark {
        ui::settings::paint_badge(&mark, &phase);
    }
}
