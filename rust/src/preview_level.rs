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

/// What the held levels were read for: the project, how many sources it lists, and where the cut places its clips.
type Read = (PathBuf, usize, Placement);
type Placement = std::collections::BTreeMap<String, f64>;

thread_local! {
    static HELD: RefCell<Option<(Read, Vec<Level>)>> = const { RefCell::new(None) };
}

/// Every footage recording's level, off the envelopes the timeline already drew; a clip from elsewhere where the cut
/// places it (`placed`, 05 F2.10 S5).
pub fn levels(tree: &Tree, sources: &[Source], placed: &Placement) -> Vec<Level> {
    crate::cut_wave_edges::read_lanes_as_stored(tree, sources, placed)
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

/// [`gain_in`] for the open project, its levels read once and kept until the project, its list or the placement of
/// its clips changes.
pub fn gain_at(sources: &[Source], placed: &Placement, t: f64) -> f64 {
    let Some(dir) = crate::startup::open_dir_if_set() else {
        return 1.0;
    };
    let read: Read = (dir, sources.len(), placed.clone());
    HELD.with(|held| {
        let fresh = held
            .borrow()
            .as_ref()
            .is_some_and(|(was, levels)| *was == read && !levels.is_empty());
        if !fresh {
            let levels = Tree::new(&read.0)
                .map(|tree| levels(&tree, sources, placed))
                .unwrap_or_default();
            *held.borrow_mut() = Some((read, levels));
        }
        held.borrow()
            .as_ref()
            .map_or(1.0, |(_, levels)| gain_in(levels, t))
    })
}

/// A gain a preview is about to hand a player at session second `t`, with the recording's own level in it and
/// held under the ceiling. The ONE spelling of the rule: the recording preview's mix and the cut preview's gain
/// both come through here, so ▶ and ▶✂ are raised alike.
pub fn levelled(sources: &[Source], placed: &Placement, gain: f64, t: f64) -> f64 {
    (gain * gain_at(sources, placed, t)).clamp(0.0, crate::fx_record::gain_ceiling())
}
