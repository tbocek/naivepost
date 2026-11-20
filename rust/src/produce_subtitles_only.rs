//! 08 F5.3 S2b (new, 2026-11-20) — a change of Translate alone is not a new video.
//!
//! The stamp weighs the ticked languages beside the encoder settings, so ticking German after a render made the whole
//! video read as stale and ▶ asked to overwrite it — an encode of many minutes for a subtitle (the person: "I just want
//! a German translation, why did it ask me to overwrite?"). Here the gate is asked again with Translate as the finished
//! video carries it (the sheets `final.<code>.srt` beside it); when THAT is the stored stamp, only the languages
//! changed, and ▶ translates the new ones off the video's own sheet (`final.srt`, already on the finished clock),
//! drops the ones no longer ticked, and — with the subtitles a track in the file — sets the tracks again with the
//! picture and sound copied. No encode, no question.

use crate::layout::Tree;
use crate::produce_subtitles as subs;
use crate::project::Produce;

/// The translated languages the finished video carries: each known language whose sheet stands beside it.
pub fn carried(tree: &Tree, languages: &[crate::roles::Language]) -> Vec<String> {
    languages
        .iter()
        .map(|language| language.code.clone())
        .filter(|code| tree.final_srt(Some(code)).is_file())
        .collect()
}

/// Is the stored stamp these settings' with Translate as the video carries it — written as the page stores a tick
/// (the language's name) or as its code? Then nothing but the languages changed.
pub fn languages_only(
    stored: Option<&str>,
    settings: &Produce,
    carried: &[String],
    stamp_of: &dyn Fn(&Produce) -> String,
) -> bool {
    let Some(stored) = stored else {
        return false;
    };
    let as_names: Vec<String> = carried
        .iter()
        .map(|code| crate::roles::language_name(code))
        .collect();
    [as_names, carried.to_vec()].into_iter().any(|translate| {
        let with = Produce {
            translate,
            ..settings.clone()
        };
        stamp_of(&with) == stored
    })
}

/// The run's opening line.
pub const OPENING: &str =
    ">>> only the subtitle languages changed \u{2014} translating and setting the tracks, the video is not encoded again";

/// The log line when it is done.
pub fn done_line(added: &[String], dropped: &[String]) -> String {
    let names = |codes: &[String]| {
        codes
            .iter()
            .map(|code| crate::roles::language_name(code))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut said = String::from(">>> subtitles");
    if !added.is_empty() {
        said.push_str(&format!(": {} added", names(added)));
    }
    if !dropped.is_empty() {
        said.push_str(&format!(
            "{} {} taken out",
            if added.is_empty() { ":" } else { ";" },
            names(dropped)
        ));
    }
    said.push_str(" \u{2014} the video itself is unchanged, nothing was encoded again");
    said
}

/// Bring the finished video's subtitles to `settings`' Translate: translate what is newly ticked off `final.srt`,
/// write its sheets, take out what is no longer ticked, and set the file's tracks again when they are a track in it.
#[allow(clippy::too_many_arguments)] // the run's pieces, each handed in so a test scripts the model and ffmpeg
pub fn run(
    tree: &Tree,
    settings: &Produce,
    session_language: &str,
    carried: &[String],
    languages: &[crate::roles::Language],
    translate: &crate::produce_translate::Ask,
    log: &mut dyn FnMut(&str),
    spawn: &dyn Fn(&crate::produce_exec::Command) -> Result<(), String>,
) -> Result<String, String> {
    let ext = crate::produce_exec::container_ext(settings);
    let video = tree.final_video(ext);
    let own = tree.final_srt(None);
    let cues = subs::parse_srt(&std::fs::read_to_string(&own).unwrap_or_default());
    if cues.is_empty() {
        return Err(format!("{}: no subtitle sheet to translate", own.display()));
    }
    let wanted: Vec<String> = subs::track_languages(session_language, &settings.translate);
    let added: Vec<String> = wanted
        .iter()
        .filter(|code| !carried.contains(code))
        .cloned()
        .collect();
    let dropped: Vec<String> = carried
        .iter()
        .filter(|code| !wanted.contains(code))
        .cloned()
        .collect();
    for code in &added {
        log(&crate::produce_render::translate_log(
            cues.len(),
            &crate::roles::language_name(code),
        ));
    }
    for tracked in
        crate::produce_translate::track(&cues, session_language, &added, translate, |line| {
            log(line)
        })
    {
        if let Some(warning) = &tracked.warning {
            log(warning);
        }
        let lines = if tracked.cues.is_empty() {
            cues.clone()
        } else {
            tracked.cues
        };
        for (path, text) in [
            (
                tree.final_srt(Some(&tracked.language)),
                subs::srt_text(&lines),
            ),
            (
                tree.final_vtt(Some(&tracked.language)),
                subs::vtt_text(&lines),
            ),
        ] {
            std::fs::write(&path, text).map_err(|why| format!("{}: {why}", path.display()))?;
        }
        log(&crate::produce_render::sidecar_log(
            crate::produce_exec::video_stem(),
            Some(&tracked.language),
        ));
    }
    for code in &dropped {
        let _ = std::fs::remove_file(tree.final_srt(Some(code)));
        let _ = std::fs::remove_file(tree.final_vtt(Some(code)));
    }
    let (_, carried_mode) = crate::produce_screen::apply_container_rules(
        settings.container,
        settings.codec,
        settings.subtitles,
    );
    if carried_mode == crate::project::Subtitles::TrackInFile && video.is_file() {
        let sheets: Vec<(String, std::path::PathBuf)> =
            std::iter::once((session_language.to_string(), own.clone()))
                .chain(
                    wanted
                        .iter()
                        .map(|code| (code.clone(), tree.final_srt(Some(code)))),
                )
                .collect();
        let tracks: Vec<(&str, &std::path::Path)> = sheets
            .iter()
            .map(|(code, path)| (code.as_str(), path.as_path()))
            .collect();
        let fresh = video.with_file_name(format!(
            "{}.tracks.{ext}",
            crate::produce_exec::video_stem()
        ));
        let mut argv =
            crate::produce_render::retrack_command(&video, &tracks, settings, &fresh, languages);
        argv.insert(1, "-y".to_string());
        let command = crate::produce_exec::Command {
            step: "muxing",
            log: format!(">>> muxing: {}", argv.join(" ")),
            argv,
        };
        log(&command.log);
        spawn(&command)?;
        std::fs::rename(&fresh, &video).map_err(|why| format!("{}: {why}", video.display()))?;
    }
    Ok(done_line(&added, &dropped))
}
