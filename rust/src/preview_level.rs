//! 05 F2.5 S6a: the Cut preview plays a quiet recording louder, so what is heard while cutting is near what
//! Produce writes (its `loudnorm` brings every video to one loudness; the preview played the files as recorded).
//!
//! One gain per recording, from its cached envelope ([`crate::wave_build::preview_gain`]), read once per project
//! and asked every tick of the preview.

use std::cell::RefCell;
use std::path::PathBuf;

use crate::layout::Tree;
use crate::project::Source;

/// One recording on the session clock and the gain its sound is played at.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub from: f64,
    pub to: f64,
    pub gain: f64,
}

thread_local! {
    static HELD: RefCell<Option<(PathBuf, usize, Vec<Level>)>> = const { RefCell::new(None) };
}

/// Every footage recording's level, off the envelopes the timeline already drew.
pub fn levels(tree: &Tree, sources: &[Source]) -> Vec<Level> {
    crate::cut_wave_edges::read_lanes_as_stored(tree, sources)
        .into_iter()
        .map(|env| Level {
            from: env.at,
            to: env.at + env.peaks.len() as f64 / env.hz.max(1.0),
            gain: crate::wave_build::preview_gain(&env.peaks),
        })
        .collect()
}

/// The gain for session second `t`: the recording that runs there (the latest started, where two overlap), or
/// 1 where none does.
pub fn gain_in(levels: &[Level], t: f64) -> f64 {
    levels
        .iter()
        .filter(|level| level.from <= t && t < level.to)
        .max_by(|a, b| a.from.total_cmp(&b.from))
        .map_or(1.0, |level| level.gain)
}

/// [`gain_in`] for the open project, its levels read once and kept until the project or its list changes.
pub fn gain_at(sources: &[Source], t: f64) -> f64 {
    let Some(dir) = crate::startup::open_dir_if_set() else {
        return 1.0;
    };
    HELD.with(|held| {
        let fresh = held
            .borrow()
            .as_ref()
            .is_some_and(|(at, count, levels)| *at == dir && *count == sources.len() && !levels.is_empty());
        if !fresh {
            let levels = Tree::new(&dir)
                .map(|tree| levels(&tree, sources))
                .unwrap_or_default();
            *held.borrow_mut() = Some((dir.clone(), sources.len(), levels));
        }
        held.borrow()
            .as_ref()
            .map_or(1.0, |(_, _, levels)| gain_in(levels, t))
    })
}

/// A gain a preview is about to hand a player at session second `t`, with the recording's own level in it and
/// held under the ceiling. The ONE spelling of the rule: the recording preview's mix and the cut preview's gain
/// both come through here, so ▶ and ▶✂ are raised alike.
pub fn levelled(sources: &[Source], gain: f64, t: f64) -> f64 {
    (gain * gain_at(sources, t)).clamp(0.0, crate::fx_record::gain_ceiling())
}
