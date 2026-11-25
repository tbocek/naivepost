//! §09 §5 — every prompt is bounded.

use crate::exchanges::{Message, Part};

/// `P.machine.promptMaxChars`
pub const PROMPT_MAX_CHARS: usize = 120_000;

/// Text only: counting a picture's base64 would make the cap a frame limit, `P.machine.describeFramesPerReq`'s job.
pub fn chars(messages: &[Message]) -> usize {
    messages
        .iter()
        .map(|message| {
            message
                .parts
                .iter()
                .map(|part| match part {
                    Part::Text(text) => text.chars().count(),
                    Part::Image(_) => 0,
                    Part::Call { name, args } => name.chars().count() + args.chars().count(),
                })
                .sum::<usize>()
        })
        .sum()
}

/// Inclusive: exactly [`PROMPT_MAX_CHARS`] fits.
pub fn fits(text_chars: usize) -> bool {
    text_chars <= PROMPT_MAX_CHARS
}

pub fn check(step: &str, text_chars: usize) -> Result<(), String> {
    if fits(text_chars) {
        return Ok(());
    }
    Err(format!(
        ">>> {step}: prompt is over the budget: {text_chars} chars against {PROMPT_MAX_CHARS} -- \
         run the job in batches or let the model read the rest with get_lines/get_events"
    ))
}
