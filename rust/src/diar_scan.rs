//! F1.3 S5's diarization window ladder (§02-services §2: 90 → 45 → 25 s), walked because an anchor may not fit.
//! The seconds arithmetic is [`crate::diarize`]'s; this picks rungs, asks about them and names pass 2's slots.

use crate::diarize::{self, Anchor, Scan};
use crate::requests::Turn;
use crate::transcribe::SAMPLE_RATE;

#[derive(Debug, Clone, PartialEq)]
pub struct Rung {
    pub window: f64,
    pub scan: Vec<(f64, f64)>,
    /// Flattened across windows; pass 2's slots renamed to the anchor's voices.
    pub turns: Vec<Turn>,
}

/// The first rung of [`diarize::ladder()`], biggest first, whose plan is not [`Scan::AnchorTooLong`] ([`Scan::NoVoice`]
/// serves too); every rung refusing is an `Err` naming the model and the last refusal's numbers.
pub fn run<F, G, L>(
    duration: f64,
    model: &str,
    base: &str,
    mut scan: F,
    mut place: G,
    mut log: L,
) -> Result<Rung, String>
where
    F: FnMut(&[(f64, f64)]) -> Result<Vec<Vec<Turn>>, String>,
    G: FnMut((f64, f64), &Anchor) -> Result<Vec<Turn>, String>,
    L: FnMut(&str),
{
    let mut last: Option<(f64, f64)> = None;
    for window in diarize::ladder() {
        let windows = diarize::scan_windows(duration, *window);
        if windows.is_empty() {
            // A recording under a second has no window: an error beats an empty list that reads as "nobody spoke".
            return Err(format!(
                "{model}: {duration:.1} s of audio is too short for a diarization window"
            ));
        }
        for (index, _) in windows.iter().enumerate() {
            log(&diarize::scan_log(base, index, windows.len()));
        }
        let heard = scan(&windows)?;
        match diarize::plan(duration, *window, &windows, &heard) {
            Scan::Planned {
                anchor,
                place: spans,
                ..
            } => {
                log(&diarize::anchor_log(
                    base,
                    &anchor,
                    *window,
                    diarize::anchor_per(*window),
                ));
                // Windows linked as one recording (`diarize::link`); only where a link was unsure is pass 2 asked.
                let linked = diarize::link(&windows, &heard);
                let turns = if linked.runs.len() <= 1 {
                    log(&diarize::linked_log(
                        base,
                        windows.len(),
                        linked.runs.first().map_or(0, Vec::len),
                    ));
                    linked.turns
                } else {
                    log(&diarize::unsure_log(base, &linked.unsure, windows.len()));
                    let anchored = placed(&spans, &anchor, base, &mut place, &mut log)?;
                    diarize::settle(&linked, &anchored)
                };
                return Ok(Rung {
                    window: *window,
                    scan: windows,
                    turns,
                });
            }
            Scan::NoVoice => {
                log(&diarize::no_voice_log(base));
                // An empty answer is an answer: `turns.json` written as `[]` is the resume marker for "nobody spoke".
                return Ok(Rung {
                    window: *window,
                    turns: diarize::link(&windows, &heard).turns,
                    scan: windows,
                });
            }
            Scan::AnchorTooLong {
                anchor,
                window: rung,
            } => last = Some((anchor, rung)),
        }
    }
    let (anchor, window) = last.expect("the ladder has rungs");
    Err(format!(
        "{model}: {}",
        diarize::anchor_too_long(anchor, window)
    ))
}

/// Pass 2, one request per span `plan` left to place: a slot the anchor reaches keeps that voice's slot, one it
/// never heard earns `slot_base + slot`. Turn edges come back in answer seconds.
pub fn placed<F, L>(
    spans: &[(f64, f64)],
    anchor: &Anchor,
    base: &str,
    mut ask: F,
    mut log: L,
) -> Result<Vec<Turn>, String>
where
    F: FnMut((f64, f64), &Anchor) -> Result<Vec<Turn>, String>,
    L: FnMut(&str),
{
    // Pass 1's slot numbers are the anchor's; fresh ids start above the highest.
    let slot_base = anchor
        .slots
        .iter()
        .map(|slot| slot.slot + 1)
        .max()
        .unwrap_or_default();
    let mut turns = Vec::new();
    for (index, span) in spans.iter().enumerate() {
        log(&diarize::placement_log(base, index, spans.len()));
        let heard = ask(*span, anchor)?;
        // One claim per slot in anchor-file seconds; `match_slots` decides one-to-one, strongest first.
        let claims = slot_claims(&heard, anchor);
        let named: Vec<(u32, u32)> = diarize::match_slots(&claims, anchor)
            .into_iter()
            .map(|(slot, block)| {
                (
                    slot,
                    block.map_or(slot_base + slot, |block| anchor.slots[block].slot),
                )
            })
            .collect();
        let width = (anchor.seconds() * SAMPLE_RATE as f64) as u64;
        let span_start = (span.0 * SAMPLE_RATE as f64) as u64;
        for turn in heard {
            if turn.end_sample <= width {
                continue;
            }
            let slot = named
                .iter()
                .find(|(slot, _)| *slot == turn.speaker_id)
                .map_or(slot_base + turn.speaker_id, |(_, voice)| *voice);
            turns.push(Turn {
                start_sample: span_start + turn.start_sample.max(width) - width,
                end_sample: span_start + turn.end_sample - width,
                speaker_id: slot,
            });
        }
    }
    Ok(turns)
}

/// In the anchor file's own seconds, so a claim cannot reach past the reference; a slot heard in several stretches
/// is one voice, its claim spanning all of them.
fn slot_claims(heard: &[Turn], anchor: &Anchor) -> Vec<(u32, f64, f64)> {
    let width = anchor.seconds();
    let mut claims: Vec<(u32, f64, f64)> = Vec::new();
    for turn in heard {
        if turn.start_sample as f64 / SAMPLE_RATE as f64 >= width {
            continue;
        }
        let from = (turn.start_sample as f64 / SAMPLE_RATE as f64).min(width);
        let to = (turn.end_sample as f64 / SAMPLE_RATE as f64)
            .min(width)
            .max(from);
        match claims
            .iter_mut()
            .find(|(slot, _, _)| *slot == turn.speaker_id)
        {
            Some((_, low, high)) => {
                *low = low.min(from);
                *high = high.max(to);
            }
            None => claims.push((turn.speaker_id, from, to)),
        }
    }
    claims
}
