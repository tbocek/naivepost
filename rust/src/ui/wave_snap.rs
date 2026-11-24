//! §02-services.md §4.1 — where the Cut page's ＋ Add gets its snap points with no aligner. Split out of
//! `window.rs`, which is at its size budget: this holds the reading side (which project, which lane,
//! which cached envelope) and nothing else; the rules are [`crate::cut_wave_edges`]'s.

use crate::cut_select;
use crate::layout;
use crate::startup;

/// The folder the open project lives in, the same stand-in Rescan, New and Save use (§the window's
/// `session_reads`): the project file's own folder, so a source path and a `cache/waves` file read
/// from the tree built on it belong to the same project.
fn open_project_dir() -> Option<std::path::PathBuf> {
    let dir = startup::open_dir();
    dir.join(crate::project::PROJECT_FILE)
        .is_file()
        .then_some(dir)
}

fn session_project() -> Option<(layout::Tree, crate::project::Project)> {
    let dir = open_project_dir()?;
    let tree = layout::Tree::new(&dir).ok()?;
    let project = crate::project::load(&dir).ok()?;
    Some((tree, project))
}

/// §02-services.md §4.1 — the snap points ＋ Add may use with no aligner: the dragged band's own two
/// ends, each moved onto the near end of a silence in the row's cached envelope.
pub fn snap_points(band: Option<&cut_select::Selection>) -> Vec<f64> {
    let Some(band) = band else {
        return Vec::new();
    };
    let cut_select::Scope::Footage { row } = band.scope else {
        return Vec::new();
    };
    if !crate::cut_wave_edges::waveform_mode(&crate::cut_wave_edges::aligner_from_settings()) {
        return Vec::new();
    }
    let Some((tree, project)) = session_project() else {
        return Vec::new();
    };
    let recordings = crate::ui::page_recordings();
    let rows = crate::timeline::rows_for(&recordings, &crate::ui::window::newest_review_cut());
    let lane = crate::cut_wave_edges::lane_for_band(&recordings, &rows, row, band.start, band.end)
        .or_else(|| {
            // No tape on the page yet: one recording per camera, in source order.
            recordings
                .is_empty()
                .then(|| crate::cut_wave_edges::lane_for_row(&project.sources, row as i32))
                .flatten()
        });
    let Some(lane) = lane else {
        return Vec::new();
    };
    let envs = crate::cut_wave_edges::read_lanes(
        &tree,
        &project.sources,
        &crate::ui::window::newest_review_cut().placed,
    );
    let (start, end) = crate::cut_wave_edges::band_edges(&envs, &lane, band.start, band.end);
    [start, end].into_iter().flatten().collect()
}
