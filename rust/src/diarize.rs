//! Diarization's two-pass anchored scan (spec/04-prepare.md F1.3 S5, confirmed by §6).

use crate::requests::Turn;
use crate::roles::{ANCHOR_PER_SECONDS, DIAR_HOP_SHARE, DIAR_WINDOWS_SECONDS};
use crate::transcribe::SAMPLE_RATE;

pub const ANCHOR_MIN_SECONDS: f64 = 4.0;

pub const ANCHOR_CUT_SECONDS: f64 = 0.3;

/// Anchor-block overlap that claims a slot; below it two voices merely happen to be near each other.
pub const MIN_ANCHOR_OVERLAP: f64 = 0.5;

pub const WINDOW_MIN_SECONDS: f64 = 10.0;

pub const WINDOW_SLACK_SECONDS: f64 = 1.0;

pub const NEW_AUDIO_MIN_SECONDS: f64 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    /// The server's id inside its window, never a session-wide speaker.
    pub slot: u32,
    pub speech: f64,
    pub from: f64,
    pub to: f64,
    /// Offset inside the anchor file, which a pass-2 overlap is measured against.
    pub anchor_from: f64,
    pub anchor_to: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Anchor {
    pub window: usize,
    pub from: f64,
    pub to: f64,
    /// Longest speech first: the order the cuts are concatenated in.
    pub slots: Vec<Slot>,
}

impl Anchor {
    /// What pass 2 prepends, and what a window loses from its own length.
    pub fn seconds(&self) -> f64 {
        self.slots.iter().map(|slot| slot.to - slot.from).sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Scan {
    NoVoice,
    AnchorTooLong {
        anchor: f64,
        window: f64,
    },
    Planned {
        scan: Vec<(f64, f64)>,
        anchor: Anchor,
        place: Vec<(f64, f64)>,
    },
}

pub fn scan_windows(duration: f64, window: f64) -> Vec<(f64, f64)> {
    let window = window.max(WINDOW_MIN_SECONDS);
    let hop = (window * DIAR_HOP_SHARE.0 as f64 / DIAR_HOP_SHARE.1 as f64).max(1.0);
    let mut windows = Vec::new();
    let mut from = 0.0;
    while from < duration {
        let to = (from + window).min(duration);
        // Under a second holds no sentence worth asking about; the last window ends at the recording's end, unpadded.
        if to - from < 1.0 {
            break;
        }
        windows.push((from, to));
        // A window reaching the end is the last one; another would only re-cover its seconds and count in "i/n".
        if duration - to < 1.0 {
            break;
        }
        from += hop;
    }
    windows
}

pub fn anchor_per(window: f64) -> f64 {
    ANCHOR_PER_SECONDS.min(window / 4.0)
}

pub fn pick_window(windows: &[&[Turn]]) -> Option<usize> {
    let mut best: Option<(usize, usize, f64)> = None;
    for (index, turns) in windows.iter().enumerate() {
        let mut heard: Vec<(u32, f64)> = Vec::new();
        for turn in *turns {
            let seconds = speech(turn);
            if seconds < ANCHOR_MIN_SECONDS {
                continue;
            }
            match heard.iter_mut().find(|(slot, _)| *slot == turn.speaker_id) {
                Some((_, held)) => *held += seconds,
                None => heard.push((turn.speaker_id, seconds)),
            }
        }
        let held = heard.len();
        if held == 0 {
            continue;
        }
        let quietest = heard
            .iter()
            .map(|(_, seconds)| *seconds)
            .fold(f64::INFINITY, f64::min);
        // More voices wins; then the window whose least-represented voice has more of it.
        if best.is_none_or(|(_, best_held, best_quiet)| {
            held > best_held || (held == best_held && quietest > best_quiet)
        }) {
            best = Some((index, held, quietest));
        }
    }
    best.map(|(index, _, _)| index)
}

pub fn plan(duration: f64, window: f64, windows: &[(f64, f64)], per_window: &[Vec<Turn>]) -> Scan {
    let borrowed: Vec<&[Turn]> = per_window.iter().map(Vec::as_slice).collect();
    let Some(chosen) = pick_window(&borrowed) else {
        return Scan::NoVoice;
    };
    let (from, to) = windows[chosen];
    let per = anchor_per(to - from);

    // Turns longest first, so a flicker never stands in for a long stretch the cut has room for.
    struct Voice {
        slot: u32,
        speech: f64,
        cuts: Vec<(f64, f64)>,
    }
    let mut voices: Vec<Voice> = Vec::new();
    for turn in &per_window[chosen] {
        let start = (turn.start_sample as f64 / SAMPLE_RATE as f64).clamp(from, to);
        let end = (turn.end_sample as f64 / SAMPLE_RATE as f64).clamp(from, to);
        // Only speech inside this window counts: the server was not sent the rest, and the cut must not run past it.
        let seconds = (end - start).max(0.0);
        if seconds <= 0.0 {
            continue;
        }
        match voices
            .iter_mut()
            .find(|voice| voice.slot == turn.speaker_id)
        {
            Some(voice) => {
                voice.speech += seconds;
                if end - start >= ANCHOR_CUT_SECONDS {
                    voice.cuts.push((start, end));
                }
            }
            None => voices.push(Voice {
                slot: turn.speaker_id,
                speech: seconds,
                cuts: if end - start >= ANCHOR_CUT_SECONDS {
                    vec![(start, end)]
                } else {
                    Vec::new()
                },
            }),
        }
    }
    // Most speech first: the order anchor.list is written in, so decided, not the map's.
    voices.retain(|voice| voice.speech >= ANCHOR_MIN_SECONDS);
    if voices.is_empty() {
        return Scan::NoVoice;
    }
    voices.sort_by(|a, b| {
        b.speech
            .partial_cmp(&a.speech)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut slots = Vec::new();
    let mut at = 0.0;
    for voice in voices {
        let mut cuts = voice.cuts;
        cuts.sort_by(|a, b| {
            (b.1 - b.0)
                .partial_cmp(&(a.1 - a.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut taken = 0.0;
        // `to` is start plus what was cut, not the last turn's end (they differ for a voice heard twice).
        let mut start = 0.0;
        let mut opened = false;
        for (cut_from, cut_to) in cuts {
            if taken >= per {
                break;
            }
            let keep = (per - taken).min(cut_to - cut_from);
            if keep < ANCHOR_CUT_SECONDS {
                continue; // too short to identify anything, and it would only add a seam
            }
            if !opened {
                start = cut_from;
                opened = true;
            }
            taken += keep;
        }
        if !opened {
            continue;
        }
        slots.push(Slot {
            slot: voice.slot,
            speech: voice.speech,
            from: start,
            to: start + taken,
            anchor_from: at,
            anchor_to: at + taken,
        });
        at += taken;
    }
    if slots.is_empty() {
        return Scan::NoVoice;
    }

    let anchor = Anchor {
        window: chosen,
        from,
        to,
        slots,
    };
    let span = (window - anchor.seconds() - WINDOW_SLACK_SECONDS).max(0.0);
    if span < NEW_AUDIO_MIN_SECONDS {
        return Scan::AnchorTooLong {
            anchor: anchor.seconds(),
            window,
        };
    }
    // Pass 2 strides without overlap so each second is placed once; a tail under a second rides on the window before.
    let mut place = Vec::new();
    let mut from = 0.0;
    while from < duration {
        let to = (from + span).min(duration);
        if to - from < 1.0 {
            break;
        }
        place.push((from, to));
        from += span;
    }
    Scan::Planned {
        scan: windows.to_vec(),
        anchor,
        place,
    }
}

pub fn anchor_log(base: &str, anchor: &Anchor, window: f64, per_window: f64) -> String {
    format!(
        ">>> [{base}] anchor: {} voice(s) in {} s of a {} s window -- {} s of new audio each",
        anchor.slots.len(),
        crate::tools::short_seconds(anchor.seconds()),
        crate::tools::short_seconds(window),
        crate::tools::short_seconds(per_window),
    )
}

pub fn scan_log(base: &str, index: usize, total: usize) -> String {
    format!(">>> [{base}] finding voices {}/{}", index + 1, total)
}

pub fn placement_log(base: &str, index: usize, total: usize) -> String {
    format!(">>> [{base}] placing speakers {}/{}", index + 1, total)
}

pub fn no_voice_log(base: &str) -> String {
    format!(">>> [{base}] diarization: no voice long enough to anchor -- no turns")
}

pub fn anchor_too_long(anchor: f64, window: f64) -> String {
    format!(
        "anchor too long ({} s of {} s window)",
        crate::tools::short_seconds(anchor),
        crate::tools::short_seconds(window)
    )
}

pub fn match_slots(claims: &[(u32, f64, f64)], anchor: &Anchor) -> Vec<(u32, Option<usize>)> {
    // Strongest claim first; a tie keeps the answer's order. Owners are recorded per slot, not per rank.
    let mut order: Vec<usize> = (0..claims.len()).collect();
    order.sort_by(|a, b| {
        strength(claims[*b], anchor)
            .partial_cmp(&strength(claims[*a], anchor))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Keyed by slot: a pass-2 answer may name one slot in several turns, all the same voice.
    let mut winners: Vec<(u32, usize)> = Vec::new();
    let mut taken: Vec<bool> = vec![false; anchor.slots.len()];
    for index in order {
        let (slot, _, _) = claims[index];
        // The block overlapped most, past MIN_ANCHOR_OVERLAP and untaken; else a voice the anchor never held.
        let best = anchor
            .slots
            .iter()
            .enumerate()
            .filter(|(block, _)| !taken[*block])
            .map(|(block, held)| (block, overlap(claims[index], held)))
            .filter(|(_, seconds)| *seconds >= MIN_ANCHOR_OVERLAP)
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((block, _)) = best {
            taken[block] = true;
            winners.push((slot, block));
        }
    }
    let owners: Vec<(u32, Option<usize>)> = claims
        .iter()
        .map(|(slot, from, to)| {
            let claim = (*slot, *from, *to);
            let matched = anchor
                .slots
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| {
                    overlap(claim, a)
                        .partial_cmp(&overlap(claim, b))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .filter(|(_, held)| overlap(claim, held) >= MIN_ANCHOR_OVERLAP)
                .map(|(block, _)| block);
            // A loser is only named after a block that was actually taken; otherwise it is nobody's.
            let named = matched.filter(|block| {
                winners.iter().any(|(_, won)| won == block)
                    || winners.iter().any(|(id, _)| id == slot)
            });
            (*slot, named)
        })
        .collect();
    // In the answer's order: the caller rewrites its own turns by position.
    owners
}

fn overlap(claim: (u32, f64, f64), block: &Slot) -> f64 {
    (claim.2.min(block.anchor_to) - claim.1.max(block.anchor_from)).max(0.0)
}

fn strength(claim: (u32, f64, f64), anchor: &Anchor) -> f64 {
    anchor.slots.iter().map(|block| overlap(claim, block)).sum()
}

fn speech(turn: &Turn) -> f64 {
    let start = turn.start_sample as f64 / SAMPLE_RATE as f64;
    let end = turn.end_sample as f64 / SAMPLE_RATE as f64;
    (end - start).max(0.0)
}

pub fn ladder() -> &'static [f64] {
    &DIAR_WINDOWS_SECONDS
}

/// Agreement a link between neighbouring windows needs, and its margin over the next best naming.
pub const LINK_MIN_SECONDS: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Linked {
    /// Each window gives the stretch it holds best (to the middle of what it shares), with session-wide ids.
    pub turns: Vec<Turn>,
    /// Ids per run of linked windows; more than one run means the runs are not yet the same people ([`settle`]).
    pub runs: Vec<Vec<u32>>,
    pub unsure: Vec<usize>,
}

fn span_of(turn: &Turn) -> (f64, f64) {
    (
        turn.start_sample as f64 / SAMPLE_RATE as f64,
        turn.end_sample as f64 / SAMPLE_RATE as f64,
    )
}

fn shared(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.1.min(b.1) - a.0.max(b.0)).max(0.0)
}

fn namings(
    locals: usize,
    globals: usize,
    score: &dyn Fn(usize, usize) -> f64,
) -> Vec<(f64, Vec<Option<usize>>)> {
    fn walk(
        at: usize,
        locals: usize,
        globals: usize,
        used: &mut Vec<bool>,
        picked: &mut Vec<Option<usize>>,
        total: f64,
        score: &dyn Fn(usize, usize) -> f64,
        out: &mut Vec<(f64, Vec<Option<usize>>)>,
    ) {
        if at == locals {
            out.push((total, picked.clone()));
            return;
        }
        for global in 0..globals {
            if used[global] || score(at, global) <= 0.0 {
                continue;
            }
            used[global] = true;
            picked.push(Some(global));
            walk(
                at + 1,
                locals,
                globals,
                used,
                picked,
                total + score(at, global),
                score,
                out,
            );
            picked.pop();
            used[global] = false;
        }
        picked.push(None);
        walk(at + 1, locals, globals, used, picked, total, score, out);
        picked.pop();
    }
    let mut out = Vec::new();
    walk(
        0,
        locals,
        globals,
        &mut vec![false; globals],
        &mut Vec::new(),
        0.0,
        score,
        &mut out,
    );
    out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// F1.3 S5: windows overlap by a third, so a window's speakers are the previous window's they talk over in the
/// shared stretch; a link under [`LINK_MIN_SECONDS`] of agreement or margin is unsure and starts a new run.
pub fn link(windows: &[(f64, f64)], per_window: &[Vec<Turn>]) -> Linked {
    let mut linked = Linked::default();
    let mut named: Vec<Vec<(f64, f64, u32)>> = Vec::new();
    let mut next_id = 0u32;
    let mut previous: Option<usize> = None;
    for (index, turns) in per_window.iter().enumerate() {
        let mut locals: Vec<u32> = Vec::new();
        for turn in turns {
            if !locals.contains(&turn.speaker_id) {
                locals.push(turn.speaker_id);
            }
        }
        if locals.is_empty() {
            named.push(Vec::new());
            continue;
        }
        let fresh = |count: usize, next_id: &mut u32| -> Vec<u32> {
            let ids: Vec<u32> = (0..count as u32).map(|n| *next_id + n).collect();
            *next_id += count as u32;
            ids
        };
        let names: Vec<u32> = match previous {
            None => {
                let ids = fresh(locals.len(), &mut next_id);
                linked.runs.push(ids.clone());
                ids
            }
            Some(before) => {
                let run = linked.runs.last().cloned().unwrap_or_default();
                let score = |local: usize, global: usize| -> f64 {
                    turns
                        .iter()
                        .filter(|turn| turn.speaker_id == locals[local])
                        .map(|turn| {
                            named[before]
                                .iter()
                                .filter(|(_, _, id)| *id == run[global])
                                .map(|(s, e, _)| shared(span_of(turn), (*s, *e)))
                                .sum::<f64>()
                        })
                        .sum()
                };
                // A crowd is cut to its first voices rather than walked in every order.
                let ranked = namings(locals.len().min(6), run.len().min(6), &score);
                let best = ranked.first().cloned().unwrap_or((0.0, Vec::new()));
                // The best naming that contradicts it; one that only leaves a voice unnamed says nothing against it.
                let runner_up = ranked
                    .iter()
                    .find(|(_, naming)| {
                        naming
                            .iter()
                            .zip(&best.1)
                            .any(|(other, chosen)| other.is_some() && other != chosen)
                    })
                    .map_or(0.0, |(total, _)| *total);
                let sure = best.0 >= LINK_MIN_SECONDS && best.0 - runner_up >= LINK_MIN_SECONDS;
                if sure {
                    let mut names: Vec<Option<u32>> = (0..locals.len())
                        .map(|local| {
                            best.1
                                .get(local)
                                .copied()
                                .flatten()
                                .map(|global| run[global])
                        })
                        .collect();
                    // Not in the shared stretch: the one session voice left open, if exactly one is; else somebody new.
                    let open: Vec<u32> = run
                        .iter()
                        .copied()
                        .filter(|id| !names.contains(&Some(*id)))
                        .collect();
                    let unnamed = names.iter().filter(|name| name.is_none()).count();
                    for name in names.iter_mut().filter(|name| name.is_none()) {
                        if unnamed == 1 && open.len() == 1 {
                            *name = Some(open[0]);
                        } else {
                            let id = fresh(1, &mut next_id)[0];
                            if let Some(run) = linked.runs.last_mut() {
                                run.push(id);
                            }
                            *name = Some(id);
                        }
                    }
                    names.into_iter().flatten().collect()
                } else {
                    linked.unsure.push(index);
                    let ids = fresh(locals.len(), &mut next_id);
                    linked.runs.push(ids.clone());
                    ids
                }
            }
        };
        named.push(
            turns
                .iter()
                .map(|turn| {
                    let (s, e) = span_of(turn);
                    let at = locals
                        .iter()
                        .position(|id| *id == turn.speaker_id)
                        .unwrap_or(0);
                    (s, e, names[at])
                })
                .collect(),
        );
        previous = Some(index);
    }
    for (index, turns) in named.iter().enumerate() {
        let (from, to) = windows.get(index).copied().unwrap_or((0.0, f64::MAX));
        let low = match index.checked_sub(1).and_then(|before| windows.get(before)) {
            Some((_, before_to)) if *before_to > from => (from + before_to) / 2.0,
            _ => from,
        };
        let high = match windows.get(index + 1) {
            Some((after_from, _)) if *after_from < to => (after_from + to) / 2.0,
            _ => to,
        };
        for (s, e, id) in turns {
            let (s, e) = (s.max(low), e.min(high));
            if e > s {
                linked.turns.push(Turn {
                    start_sample: (s * SAMPLE_RATE as f64).round() as u64,
                    end_sample: (e * SAMPLE_RATE as f64).round() as u64,
                    speaker_id: *id,
                });
            }
        }
    }
    linked
}

/// Each run's voices named after the anchored voices they talk over most, one-to-one; the rest numbered above.
pub fn settle(linked: &Linked, placed: &[Turn]) -> Vec<Turn> {
    let seconds = |id: u32, other: u32| -> f64 {
        linked
            .turns
            .iter()
            .filter(|turn| turn.speaker_id == id)
            .map(|turn| {
                placed
                    .iter()
                    .filter(|heard| heard.speaker_id == other)
                    .map(|heard| shared(span_of(turn), span_of(heard)))
                    .sum::<f64>()
            })
            .sum()
    };
    let mut anchored: Vec<u32> = placed.iter().map(|turn| turn.speaker_id).collect();
    anchored.sort_unstable();
    anchored.dedup();
    let mut spare = anchored.iter().max().map_or(0, |id| id + 1);
    let mut renamed: Vec<(u32, u32)> = Vec::new();
    for run in &linked.runs {
        let mut pairs: Vec<(f64, u32, u32)> = run
            .iter()
            .flat_map(|id| anchored.iter().map(move |other| (*id, *other)))
            .map(|(id, other)| (seconds(id, other), id, other))
            .filter(|(agreed, _, _)| *agreed > 0.0)
            .collect();
        pairs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut taken: Vec<u32> = Vec::new();
        for (_, id, other) in pairs {
            if taken.contains(&other) || renamed.iter().any(|(named, _)| *named == id) {
                continue;
            }
            taken.push(other);
            renamed.push((id, other));
        }
        for id in run {
            if !renamed.iter().any(|(named, _)| named == id) {
                renamed.push((*id, spare));
                spare += 1;
            }
        }
    }
    linked
        .turns
        .iter()
        .map(|turn| Turn {
            speaker_id: renamed
                .iter()
                .find(|(id, _)| *id == turn.speaker_id)
                .map_or(turn.speaker_id, |(_, name)| *name),
            ..turn.clone()
        })
        .collect()
}

pub fn linked_log(base: &str, windows: usize, voices: usize) -> String {
    format!(">>> [{base}] speakers: {voices} voice(s), {windows} window(s) linked by the speech they share")
}

pub fn unsure_log(base: &str, unsure: &[usize], windows: usize) -> String {
    format!(
        ">>> [{base}] speakers: {} of {windows} window(s) share too little speech with the one before to link -- asking with a reference of each voice in front",
        unsure.len()
    )
}
