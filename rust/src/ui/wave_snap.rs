//! §02-services §4.1: the reading side of the Cut page's ＋ Add snap points with no aligner (rules: `cut_wave_edges`).

use crate::cut_select;
use crate::layout;
use crate::startup;

/// The open project's folder, as Rescan, New and Save use, so a source path and its `cache/waves` file agree.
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

/// The dragged band's two ends, each moved onto the near end of a silence in the row's cached envelope.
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
