//! F4.6 S5: the sample's legs — is a take on disk, speak one that isn't, play it, stop it.

use crate::layout::Tree;
use crate::narrate_details;
use crate::narrate_preview_leg;
use crate::voice_ref;

/// Hearing a take already on disk is instant, so it must not make the page look busy.
pub fn already_heard(tree: &Tree, voice: &str, text: &str) -> Option<String> {
    let file = voice_ref::sample_file(tree, voice, text);
    let cached = voice_ref::sample_cached(tree, voice, text)?;
    crate::ui::window::log_line(&narrate_details::sample_file_log(
        &file_name(&file),
        cached.len() as u64,
        None,
    ));
    play_file(&file).ok()
}

/// Shared by ▶ and ⟳; returns the status to print (the press owns the bar).
pub fn speak(
    tree: &Tree,
    voice: &str,
    pitch: f64,
    text: &str,
    roll: usize,
) -> Result<String, String> {
    // §6: log who spoke what first; a sample has no output file to inspect.
    crate::ui::window::log_line(&narrate_details::sample_log(
        voice,
        pitch,
        if roll == 0 { None } else { Some(roll) },
        text,
    ));
    // A roll is a new take, so a new seed.
    let key = crate::narration::key_for(
        &crate::narration::Entry {
            text: text.to_string(),
            roll: roll as i32,
            ..Default::default()
        },
        Some(voice),
    );
    let seed = crate::narration::tts_seed(&key);
    let language = crate::project::load(tree.dir())
        .map(|project| project.policy.language.value)
        .unwrap_or_default();
    match crate::speak_leg::speak(tree, text, "", seed, &key, &language) {
        crate::narrate_tts::Outcome::Refused(why) => Err(why),
        crate::narrate_tts::Outcome::Take(take) => {
            let bytes = std::fs::read(&take).map_err(|err| format!("{}: {err}", take.display()))?;
            // §6: an under-sized answer is named and not stored, else every later press succeeds in silence.
            if (bytes.len() as u64) < MIN_REPLY_BYTES {
                let file = voice_ref::sample_file(tree, voice, text);
                let said =
                    narrate_details::sample_too_small_log(&file_name(&file), bytes.len() as u64);
                crate::ui::window::log_line(&said);
                return Err(said);
            }
            voice_ref::store_sample(tree, voice, text, &bytes)?;
            let file = voice_ref::sample_file(tree, voice, text);
            crate::ui::window::log_line(&narrate_details::sample_file_log(
                &file_name(&file),
                bytes.len() as u64,
                Some("just now"),
            ));
            play_file(&file)
        }
    }
}

/// A reply this small carries no audio (a wav header is 44 bytes plus one 16-bit frame).
pub const MIN_REPLY_BYTES: u64 = 46;

pub fn play_file(file: &std::path::Path) -> Result<String, String> {
    let player = narrate_preview_leg::voice_program();
    let path = file.to_string_lossy().into_owned();
    let args = narrate_preview_leg::audio_argv(&player, &path, 0.0, None, 1.0);
    let child = narrate_preview_leg::spawn_player(&player, &args).map_err(|_| {
        format!(
            "{player} could not play the sample \u{2014} it is at {}",
            file.display()
        )
    })?;
    PLAYERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(child);
    Ok(narrate_details::sample_playing_status().to_string())
}

/// §1 **8** ▶: seconds `from`..`to` of a recording, sound only, held with the sample players so ⏹ reaches it.
pub fn play_span(file: &std::path::Path, from: f64, to: f64) -> Result<(), String> {
    let player = narrate_preview_leg::voice_program();
    // An endless `to` plays to the file's end; a player with no end is ended by `narrate_page_take::walk_on`.
    let args =
        narrate_preview_leg::audio_argv(&player, &file.to_string_lossy(), from, Some(to), 1.0);
    let child = narrate_preview_leg::spawn_player(&player, &args)
        .map_err(|_| format!("{player} could not play {}", file.display()))?;
    PLAYERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(child);
    Ok(())
}

static PLAYERS: std::sync::LazyLock<std::sync::Mutex<Vec<std::process::Child>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(Vec::new()));

/// Freeze or thaw every sample player (§6 "sample paused"); `None` when none is playing.
pub fn hold_paused(hold: bool) -> Option<bool> {
    let mut held = false;
    PLAYERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain_mut(|child| {
            if child.try_wait().ok().flatten().is_some() {
                return false; // finished on its own (`-autoexit`): nothing to signal
            }
            let pid = child.id();
            if hold {
                crate::narrate_preview_media::pause_pids(&[pid]);
            } else {
                crate::narrate_preview_media::resume_pids(&[pid]);
            }
            held = true;
            true
        });
    held.then_some(hold)
}

fn alive() -> Vec<Option<std::process::ExitStatus>> {
    PLAYERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter_mut()
        .map(|child| child.try_wait().ok().flatten())
        .collect()
}

/// Every spawned player ran to the end ("takes played"), none stopped by ⏹; empty is `false`.
pub fn all_finished() -> bool {
    let statuses = self::alive();
    !statuses.is_empty() && statuses.iter().all(|status| status.is_some())
}

pub fn stop() -> usize {
    let mut killed = 0usize;
    PLAYERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain_mut(|child| match child.try_wait() {
            Ok(Some(_)) => false,
            Ok(None) => {
                let _ = child.kill();
                killed += 1;
                false
            }
            Err(_) => false,
        });
    killed
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}
