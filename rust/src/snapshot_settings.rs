//! The one badge the `03-settings` snapshot paints, and nothing else.

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui;

pub fn pictured_conf() -> crate::settings::Conf {
    let mut conf = crate::settings::Conf::default();
    // The four audio.cpp ids §2 names, so the rows read as a configured machine.
    conf.tts_model = "index-tts2".to_string();
    conf.asr_model = "qwen3-asr".to_string();
    conf.diar_model = "sortformer-diar".to_string();
    conf.sep_model = "bs-roformer".to_string();
    conf.align_model = "qwen3-aligner".to_string();
    // The Writing block shows its own two ids: on placeholders the Model row reads as unset.
    conf.server = "http://127.0.0.1:8731".to_string();
    conf.model = "qwen2.5vl:7b".to_string();
    conf
}

/// The box is empty, as §5 pictures it, so `ffmpeg` on PATH is tested. Staged with the dialog: a mark
/// painted at the shot itself has no render node yet.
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
    // Only when the listing would pass: an unexplained ✓ is worse than a blank mark.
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
