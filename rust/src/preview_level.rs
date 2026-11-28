//! 05 F2.5 S6a: the Cut preview plays a quiet recording louder, near what Produce's `loudnorm` writes.
//! One gain per recording, from its cached envelope, read once per project.

use std::cell::RefCell;
use std::path::PathBuf;

use crate::layout::Tree;
use crate::project::Project;

#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub from: f64,
    pub to: f64,
    pub gain: f64,
}

/// What the held levels were read for: project, source count, clip placement, and where its groups put their files.
type Read = (PathBuf, usize, Placement, GroupPlaces);
type Placement = std::collections::BTreeMap<String, f64>;
type GroupPlaces = (
    std::collections::BTreeMap<String, String>,
    std::collections::BTreeMap<String, u32>,
);

thread_local! {
    static HELD: RefCell<Option<(Read, Vec<Level>)>> = const { RefCell::new(None) };
}

/// Off the envelopes the timeline drew; a clip from elsewhere sits where the cut places it (05 F2.10 S5).
pub fn levels(tree: &Tree, project: &Project, placed: &Placement) -> Vec<Level> {
    crate::cut_wave_edges::read_lanes_as_stored(tree, project, placed)
        .into_iter()
        .map(|env| Level {
            from: env.at,
            to: env.at + env.peaks.len() as f64 / env.hz.max(1.0),
            gain: crate::wave_build::preview_gain(&env.peaks),
        })
        .collect()
}

/// The latest-started recording running at `t` decides; 1 where none does.
pub fn gain_in(levels: &[Level], t: f64) -> f64 {
    levels
        .iter()
        .filter(|level| level.from <= t && t < level.to)
        .max_by(|a, b| a.from.total_cmp(&b.from))
        .map_or(1.0, |level| level.gain)
}

/// [`gain_in`] for the open project; levels are re-read only when the project, its list or the placement changes.
pub fn gain_at(project: &Project, placed: &Placement, t: f64) -> f64 {
    let Some(dir) = crate::startup::open_dir_if_set() else {
        return 1.0;
    };
    let read: Read = (
        dir,
        project.sources.len(),
        placed.clone(),
        (project.group_starts.clone(), project.group_after.clone()),
    );
    HELD.with(|held| {
        let fresh = held
            .borrow()
            .as_ref()
            .is_some_and(|(was, levels)| *was == read && !levels.is_empty());
        if !fresh {
            let levels = Tree::new(&read.0)
                .map(|tree| levels(&tree, project, placed))
                .unwrap_or_default();
            *held.borrow_mut() = Some((read, levels));
        }
        held.borrow()
            .as_ref()
            .map_or(1.0, |(_, levels)| gain_in(levels, t))
    })
}

/// The one gain rule for both previews, so ▶ and ▶✂ are raised alike; held under the ceiling.
pub fn levelled(project: &Project, placed: &Placement, gain: f64, t: f64) -> f64 {
    (gain * gain_at(project, placed, t)).clamp(0.0, crate::fx_record::gain_ceiling())
}
