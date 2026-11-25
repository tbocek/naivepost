//! §07-narrate#4-parameters-used — the Narrate rows of the parameter catalogue. Nothing here owns a number: every
//! row reads the constant its rule reads.

use crate::common::params::{loudnorm_spelled, num, param, Param};
use naivepost::narrate_data;
use naivepost::narrate_pass;
use naivepost::narrate_preview;
use naivepost::narrate_screen;
use naivepost::narrate_tts;
use naivepost::produce_render;
use naivepost::project;
use naivepost::voice_ref;

/// Every number the Narrate page draws or waits with, in §1's order.
pub fn rows() -> Vec<Param> {
    vec![
        // The take band (§1's number 10).
        param(
            "P.eng.takeMinSeconds",
            num(narrate_screen::TAKE_MIN_SECONDS),
            "narrate_screen::TAKE_MIN_SECONDS",
        ),
        param(
            "narrate.takeLabelPx",
            num(narrate_screen::TAKE_LABEL_MIN_PX),
            "narrate_screen::TAKE_LABEL_MIN_PX",
        ),
        // §10:133 lists the band's geometry by area, so these four carry no `P.` id.
        param(
            "narrate.bandRulerPx",
            num(narrate_screen::BAND_RULER_PX),
            "narrate_screen::BAND_RULER_PX",
        ),
        param(
            "narrate.bandLanePx",
            num(narrate_screen::BAND_LANE_PX),
            "narrate_screen::BAND_LANE_PX",
        ),
        param(
            "narrate.bandMaxPps",
            num(narrate_screen::BAND_MAX_PPS),
            "narrate_screen::BAND_MAX_PPS",
        ),
        param(
            "narrate.clickSlopPx",
            num(narrate_screen::CLICK_SLOP_PX),
            "narrate_screen::CLICK_SLOP_PX",
        ),
        // The pitch slider (§1's number 13): §10's one row spells both ends and the step.
        param(
            "P.eng.pitchRangeSemitones",
            format!(
                "{}..+{}, step {}",
                num(narrate_screen::PITCH_MIN_SEMITONES),
                num(narrate_screen::PITCH_MAX_SEMITONES),
                num(narrate_screen::PITCH_STEP)
            ),
            "narrate_screen::PITCH_MIN_SEMITONES + PITCH_MAX_SEMITONES + PITCH_STEP",
        ),
        param(
            "narrate.tickMs",
            narrate_screen::TICK_MS.to_string(),
            "narrate_screen::TICK_MS",
        ),
        param(
            "narrate.seekDebounceMs",
            narrate_screen::SEEK_DEBOUNCE_MS.to_string(),
            "narrate_screen::SEEK_DEBOUNCE_MS",
        ),
        // §10:133's `typing debounce 400 ms`; the timer itself is the shell's.
        param(
            "narrate.autosaveMs",
            naivepost::shell::NARRATION_AUTOSAVE.as_millis().to_string(),
            "shell::NARRATION_AUTOSAVE",
        ),
        param(
            "P.eng.narrationTailSeconds",
            num(narrate_screen::SPEECH_TAIL_SECONDS),
            "narrate_screen::SPEECH_TAIL_SECONDS",
        ),
        // §C.2's fallback rate and §F4.3's clamp band in one row; a measured rate is clamped into 8..28.
        param(
            "narrate.speechCharsPerSecond",
            speech_rate_spelled(),
            "narrate_screen::SPEECH_CHARS_PER_SECOND + CHAR_RATE_MIN + CHAR_RATE_MAX",
        ),
        // F4.7: within 1 s of a line, ＋ jumps to it instead of adding one.
        param(
            "narrate.addNearSeconds",
            num(narrate_screen::ADD_NEAR_SECONDS),
            "narrate_screen::ADD_NEAR_SECONDS",
        ),
        // What F4.2's call asks for: how far a clip's block reaches, and its word budget.
        param(
            "P.machine.narrationContextSeconds",
            num(narrate_pass::CONTEXT_SECONDS),
            "narrate_pass::CONTEXT_SECONDS",
        ),
        param(
            "P.policy.narrationMinWords",
            num(narrate_pass::MIN_WORDS as f64),
            "narrate_pass::MIN_WORDS",
        ),
        param(
            "P.policy.narrationMaxWords",
            num(narrate_pass::MAX_WORDS as f64),
            "narrate_pass::MAX_WORDS",
        ),
        param(
            "P.policy.narrationWordsPerSecond",
            num(narrate_pass::WORDS_PER_SECOND),
            "narrate_pass::WORDS_PER_SECOND",
        ),
        param(
            "P.policy.ttsLanguage",
            "project language".to_string(),
            "narrate_tts::LANGUAGE_FALLBACK",
        ),
        // F4.4 sends this in `options` for every take that is not an exact emotion vector.
        param(
            "P.eng.emotionAlpha",
            narrate_tts::EMOTION_ALPHA.to_string(),
            "narrate_tts::EMOTION_ALPHA",
        ),
        // F4.5: a boundary held while a line speaks, and where ▶ drops the picture for a line.
        param(
            "P.eng.narrationMaxExtendSeconds",
            num(narrate_preview::MAX_EXTEND_SECONDS),
            "narrate_preview::MAX_EXTEND_SECONDS",
        ),
        param(
            "P.eng.narrationRunInSeconds",
            num(narrate_screen::AUDITION_LEAD_SECONDS),
            "narrate_screen::AUDITION_LEAD_SECONDS",
        ),
        // F4.1 S4's rewrite toggle; §07 §4 does not list this id, only F4.1's flow diagram does.
        param(
            "P.policy.narrationRewrite",
            if project::Policy::default().narration_rewrite.value {
                "on".to_string()
            } else {
                "off".to_string()
            },
            "project::Policy::default — narration_rewrite",
        ),
        param(
            "P.eng.refSampleRate",
            narrate_data::REF_SAMPLE_RATE.to_string(),
            "narrate_data::REF_SAMPLE_RATE",
        ),
        param(
            "P.eng.refLoudness",
            loudnorm_spelled(narrate_data::REF_LOUDNESS),
            "narrate_data::REF_LOUDNESS",
        ),
        // A line that does not fit (§07 §4): read by `produce_render::fit`, so each names that owner.
        param(
            "P.eng.narrationLeadSeconds",
            num(produce_render::LEAD_SECONDS),
            "produce_render::LEAD_SECONDS",
        ),
        param(
            "P.eng.narrationGapSeconds",
            num(produce_render::GAP_SECONDS),
            "produce_render::GAP_SECONDS",
        ),
        param(
            "P.eng.narrationMaxTempo",
            num(produce_render::MAX_TEMPO),
            "produce_render::MAX_TEMPO",
        ),
        // The automatic voice reference (§F4.6 S2), read by `voice_ref::plan_reference`.
        param(
            "P.eng.refMinTakeSeconds",
            num(voice_ref::REF_MIN_TAKE_SECONDS),
            "voice_ref::REF_MIN_TAKE_SECONDS",
        ),
        param(
            "P.eng.refMinWordsPerSecond",
            num(voice_ref::REF_MIN_WORDS_PER_SECOND),
            "voice_ref::REF_MIN_WORDS_PER_SECOND",
        ),
        param(
            "P.machine.refWantSeconds",
            num(voice_ref::REF_WANT_SECONDS),
            "voice_ref::REF_WANT_SECONDS",
        ),
        param(
            "P.machine.refTakeMax",
            voice_ref::REF_TAKE_MAX.to_string(),
            "voice_ref::REF_TAKE_MAX",
        ),
        // §08 §4's fitting bound, read where the render applies it.
        param(
            "P.eng.refPadSeconds",
            num(voice_ref::REF_PAD_SECONDS),
            "voice_ref::REF_PAD_SECONDS",
        ),
    ]
}

/// §10's `15 (8..28)`: the default estimate, and the band a measured rate is clamped into.
fn speech_rate_spelled() -> String {
    format!(
        "{} ({}..{})",
        num(narrate_screen::SPEECH_CHARS_PER_SECOND),
        num(narrate_screen::CHAR_RATE_MIN),
        num(narrate_screen::CHAR_RATE_MAX)
    )
}
