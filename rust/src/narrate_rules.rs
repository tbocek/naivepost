//! §07-narrate#5 — the Narrate page's standing rules no other module owns (`spec/07-narrate.md` §5).

use crate::narrate_data::OWN_VOICE;
use crate::narrate_screen::{VoiceOption, CAPTIONS};
use crate::run::NARRATOR_SLOTS;

/// §5: `captions` (an id, the picker's first row) speaks nothing; it joins a run, never shortens it (F4.6 S1).
pub fn voice_is_captions(voice: &str) -> bool {
    voice == CAPTIONS
}

/// `own` is slot 1, `narrator2`..`narratorN` are 2..=N; anything else, or past [`NARRATOR_SLOTS`], is `None`.
pub fn narrator_slot(id: &str) -> Option<usize> {
    if id == OWN_VOICE {
        return Some(1);
    }
    let number = id.strip_prefix("narrator")?.parse::<usize>().ok()?;
    (1..=NARRATOR_SLOTS).contains(&number).then_some(number)
}

/// The dropdown row for the stored voice; `None` shows no row rather than silently picking the wrong speaker.
/// `narrator1` names `own`'s row.
pub fn picker_row(options: &[VoiceOption], stored: &str) -> Option<usize> {
    let wanted = if narrator_slot(stored) == Some(1) {
        OWN_VOICE
    } else {
        stored
    };
    options.iter().position(|option| option.id == wanted)
}

/// The sentence for a voice [`picker_row`] did not find (F4.6 S1).
pub fn missing_voice(stored: &str, voices_dir: &str) -> String {
    if let Some(slot) = narrator_slot(stored) {
        return format!(
            "narrator {slot} is not tagged on the Prepare step \u{2014} tag a recording, or pick another voice"
        );
    }
    format!("voice \"{stored}\" is no longer in {voices_dir} \u{2014} pick another")
}
