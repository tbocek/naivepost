//! §07-narrate#1-screen, number **9**: "Add file…" — copy one recording into the voices folder and use it (§A.6).

use crate::ui::narrate_page_state::{NarratePage, PAGE as NARRATE_PAGE};
use adw::prelude::*;
use gtk4 as gtk;

const CHOOSER_TITLE: &str = "Choose a voice sample";

/// **9** Add file…: a cancel says so and copies nothing.
#[expect(
    deprecated,
    reason = "the 4.10 replacement cannot offer a filtered native chooser"
)]
pub fn press_add_file(window: &adw::ApplicationWindow) {
    let chooser = gtk::FileChooserNative::builder()
        .title(CHOOSER_TITLE)
        .modal(true)
        .action(gtk::FileChooserAction::Open)
        .build();
    let filter = gtk::FileFilter::new();
    // One suffix: the folder only ever lists `.wav`.
    filter.set_name(Some("audio"));
    filter.add_pattern("*.wav");
    chooser.add_filter(&filter);
    let win = window.clone();
    chooser.connect_response(move |chooser, response| {
        let picked = if response == gtk::ResponseType::Accept {
            chooser.file().as_ref().and_then(|f| f.path())
        } else {
            None
        };
        answer_chooser(&win, picked);
    });
    NARRATE_PAGE.with(
        |NarratePage {
             choosers_raised: raised,
             ..
         }| raised.set(raised.get() + 1),
    );
    crate::ui::chooser_hold::show(&chooser);
}

pub fn choosers_raised_for_test() -> usize {
    NARRATE_PAGE.with(|page| page.choosers_raised.get())
}

/// The door the chooser's response runs: no pick says so; a pick is converted on a worker and offered when it lands.
pub fn answer_chooser(window: &adw::ApplicationWindow, picked: Option<std::path::PathBuf>) {
    let Some(path) = picked else {
        set_status(window, &refused_no_file());
        return;
    };
    set_status(window, &copying_status(&path));
    let held = window.clone();
    crate::ui::background::run(
        "add a voice file",
        move || copy_voice_file(&path),
        move |copied| {
            let said = match copied {
                Ok(name) => offer_copied(&held, &name),
                Err(why) => why,
            };
            set_status(&held, &said);
        },
    );
}

/// `say` is private to the page, so this goes straight to the widget.
pub(crate) fn set_status(window: &adw::ApplicationWindow, said: &str) {
    if let Some(status) = crate::ui::window::find_status(window.upcast_ref()) {
        status.set_text(said);
    }
}

/// A cancelled dialog must not read as a copy that happened.
pub fn refused_no_file() -> String {
    "no file chosen \u{2014} nothing was copied into the voices folder".to_string()
}

pub fn copying_status(source: &std::path::Path) -> String {
    format!(
        "copying {} into the voices folder\u{2026}",
        source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| source.display().to_string())
    )
}

/// The ffmpeg half of [`add_voice_file`], touching no window: answers the name the file was filed under.
pub fn copy_voice_file(source: &std::path::Path) -> Result<String, String> {
    if !source.exists() {
        return Err(format!(
            "{} is not there \u{2014} nothing was copied",
            source.display()
        ));
    }
    let folder = voices_folder();
    crate::settings::ensure_voices_folder(&folder)?;
    let taken = crate::voices::list_wavs(&folder);
    // §6's `name-2`, `name-3` sequence: a second copy never overwrites or re-keys the first.
    let name = crate::voices::target_name(&taken, source);
    let target = folder.join(&name);
    // §6: said before the conversion runs, the step a slow copy waits on.
    crate::ui::window::log_line(&crate::narrate_details::reference_convert_log(&name));
    let ffmpeg = ffmpeg_program();
    let args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
        "-i".into(),
        source.to_string_lossy().into_owned(),
        "-vn".into(),
        "-ac".into(),
        "1".into(),
        "-c:a".into(),
        "pcm_s16le".into(),
        target.to_string_lossy().into_owned(),
    ];
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    crate::subprocess::run(&ffmpeg, &borrowed, |_| {})
        .map_err(|why| format!("{} could not be copied: {why}", source.display()))?;
    Ok(name)
}

/// Offered now, since the picker's rows come from page state.
fn offer_copied(window: &adw::ApplicationWindow, name: &str) -> String {
    crate::ui::narrate_page::offer_voice(name);
    crate::ui::narrate_page::refresh(window);
    format!("{name} added to the voices folder \u{2014} pick it in the voice dropdown")
}

/// Settings' `AUDIOCPP_VOICES`, else the legacy models root's `voices/`, else the platform's own.
pub fn voices_folder() -> std::path::PathBuf {
    let paths = crate::settings::from_environment();
    let conf = paths
        .as_ref()
        .and_then(|paths| crate::settings::read(paths).ok())
        .unwrap_or_default();
    let legacy = std::env::var(crate::settings::LEGACY_MODELS).unwrap_or_default();
    let data_dir = paths
        .map(|paths| paths.data_dir)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    crate::settings::voices_folder(
        &conf.voices,
        &legacy,
        std::env::var("FLATPAK_ID").is_ok(),
        &data_dir,
    )
}

/// The Settings box, else the bare name, as `speak_leg` reads it.
fn ffmpeg_program() -> String {
    let conf = crate::settings::from_environment()
        .and_then(|paths| crate::settings::read(&paths).ok())
        .unwrap_or_default();
    if conf.ffmpeg.trim().is_empty() {
        "ffmpeg".to_string()
    } else {
        conf.ffmpeg
    }
}
