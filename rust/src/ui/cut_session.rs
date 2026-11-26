//! §05-cut#F2.10 — the session's recordings, from what the project holds, not from the kept clips.

use std::path::{Path, PathBuf};

use crate::clock;
use crate::cut::Cut;
use crate::layout;
use crate::project::Project;
use crate::settings;
use crate::timeline::Recording;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};

/// In the order the project lists its footage sources.
pub fn session_recordings(
    project: &Project,
    cut_: &Cut,
    root: &Path,
    project_dir: &Path,
) -> Vec<Recording> {
    // One clock over the whole session, every source in project order as Prepare places them: a shorter list would
    // move zero and slide every file to another second. A clip from elsewhere sits at the session's start.
    let clock = clock::clock(
        &project
            .sources
            .iter()
            .map(|source| source.clock_name())
            .collect::<Vec<_>>(),
    );
    let configured = configured_ffmpeg();
    let mut recordings: Vec<Recording> = Vec::new();
    for (index, source) in project
        .sources
        .iter()
        .enumerate()
        .filter(|(_, source)| source.footage)
    {
        let name = base(source);
        let Some(length) = length_of(
            &configured,
            &crate::layout::resolve(root, project_dir, &source.path),
        ) else {
            continue;
        };
        let shift = cut_.shift.get(&name).copied().unwrap_or(0.0);
        // A clip from elsewhere starts where its grip was dragged to (`placed`, F2.10 S5), 0:00 until then.
        let placed = if source.clip {
            cut_.placed.get(&name).copied().unwrap_or(0.0)
        } else {
            0.0
        };
        let start = clock.offset(index) + shift + placed;
        recordings.push(Recording {
            base: name.clone(),
            start,
            end: start + length,
        });
    }
    recordings
}

/// The application root (the process cwd) and the folder this window opened.
pub fn open_roots() -> Option<(PathBuf, PathBuf)> {
    let project_dir = crate::startup::open_dir_if_set()?;
    Some((std::env::current_dir().unwrap_or_default(), project_dir))
}

/// `None` when there is no open folder to resolve paths against.
pub fn for_open_session(cut_: &Cut) -> Option<Vec<Recording>> {
    let (root, project_dir) = open_roots()?;
    let project = crate::project::load(&project_dir).ok()?;
    Some(session_recordings(&project, cut_, &root, &project_dir))
}

fn open_tree() -> Option<layout::Tree> {
    layout::Tree::new(&crate::startup::open_dir_if_set()?).ok()
}

/// Written into the page's own session slot, so every reader of `page_recordings()` sees the same spans.
pub fn refresh_page_spans(cut_: &Cut) -> Option<Vec<Recording>> {
    // §7: the page is rebuilt only when Prepare's output changed, so with `transcript/session.tsv` unmoved since the
    // last draw the whole recompute is skipped.
    if let Some(tree) = open_tree() {
        if !crate::ui::cut_rebuild::output_changed(&tree) {
            return Some(crate::ui::cut_folds::page_recordings());
        }
    }
    let spans = for_open_session(cut_)?;
    if spans.is_empty() {
        return None;
    }
    crate::ui::cut_folds::set_session_recordings(&spans);
    crate::ui::cut_clip_place::laid_with(&cut_.placed);
    Some(spans)
}

fn length_of(configured: &str, path: &Path) -> Option<f64> {
    let key = path.display().to_string();
    if let Some(known) =
        CUT_PAGE.with(|CutPage { lengths: cell, .. }| cell.borrow().get(&key).copied())
    {
        return Some(known);
    }
    if CUT_PAGE.with(
        |CutPage {
             unreadable: cell, ..
         }| cell.borrow().contains(&key),
    ) {
        return None;
    }
    ask_length(configured.to_string(), key);
    None
}

fn ask_length(configured: String, key: String) {
    let first = CUT_PAGE.with(
        |CutPage {
             measuring: cell, ..
         }| {
            let mut held = cell.borrow_mut();
            if held.0.contains(&key) {
                return None;
            }
            held.0.push(key.clone());
            Some(held.0.len() == 1)
        },
    );
    let Some(first) = first else {
        return;
    };
    if first {
        if let Some(window) = crate::ui::window::built_window() {
            let owed = crate::ui::settle::owe("footage lengths", &window);
            CUT_PAGE.with(
                |CutPage {
                     measuring: cell, ..
                 }| cell.borrow_mut().1 = Some(owed),
            );
        }
    }
    let probed = key.clone();
    super::background::run(
        "length",
        move || {
            crate::run_stages::probe_duration(
                &configured,
                std::path::Path::new(&probed),
                &mut |line| crate::ui::window::log_line(line),
            )
            .ok()
            .filter(|seconds| *seconds > 0.0)
        },
        move |answered: Option<f64>| {
            match answered {
                Some(seconds) => CUT_PAGE.with(|CutPage { lengths: cell, .. }| {
                    cell.borrow_mut().insert(key.clone(), seconds);
                }),
                None => {
                    // Said by name and reason: a missing row reads as a bug.
                    let name = std::path::Path::new(&key)
                        .file_stem()
                        .map(|stem| stem.to_string_lossy().into_owned())
                        .unwrap_or_else(|| key.clone());
                    crate::ui::window::log_line(&format!(
                        "{name}: no row \u{2014} ffprobe gave no length"
                    ));
                    CUT_PAGE.with(
                        |CutPage {
                             unreadable: cell, ..
                         }| cell.borrow_mut().push(key.clone()),
                    )
                }
            }
            let done = CUT_PAGE.with(
                |CutPage {
                     measuring: cell, ..
                 }| {
                    let mut held = cell.borrow_mut();
                    held.0.retain(|known| *known != key);
                    if held.0.is_empty() {
                        held.1.take()
                    } else {
                        None
                    }
                },
            );
            if CUT_PAGE.with(
                |CutPage {
                     measuring: cell, ..
                 }| cell.borrow().0.is_empty(),
            ) {
                repaint_measured();
                drop(done);
            }
        },
    );
}

fn repaint_measured() {
    let cut_ = crate::ui::window::newest_review_cut();
    let spans = for_open_session(&cut_).filter(|spans| !spans.is_empty());
    let Some(window) = crate::ui::window::built_window() else {
        if let Some(spans) = spans {
            crate::ui::cut_folds::set_session_recordings(&spans);
        }
        return;
    };
    if let Some(spans) = spans {
        crate::ui::cut_view::keep_line_through_layout(&window, || {
            crate::ui::cut_folds::set_session_recordings(&spans);
        });
    }
    crate::ui::refresh_camera_rows(&window);
    crate::ui::cut_folds::refresh_fold_badges(&window);
    gtk4::prelude::WidgetExt::queue_draw(&window);
}

fn configured_ffmpeg() -> String {
    settings::from_environment()
        .map(|paths| settings::read(&paths).unwrap_or_default().ffmpeg)
        .unwrap_or_default()
}

fn base(source: &crate::project::Source) -> String {
    crate::audio_task::source_lane(&source.path)
}

/// What this session filmed, asked of the open project, unioned with what the cut implies.
pub fn session_or_kept(cut_: &Cut) -> Vec<Recording> {
    let mut spans = for_open_session(cut_).unwrap_or_default();
    let mut named: Vec<String> = spans.iter().map(|span| span.base.clone()).collect();
    // The cut's camera spans (`cam<N>`) stand in only when the session named no footage file, else a phantom row.
    let files_named = !spans.is_empty();
    let implied = if !files_named {
        kept_cam_spans(cut_)
    } else {
        Vec::new()
    };
    for span in implied {
        if named.contains(&span.base) {
            continue;
        }
        named.push(span.base.clone());
        spans.push(span);
    }
    spans.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    spans
}

fn kept_cam_spans(cut_: &Cut) -> Vec<Recording> {
    let mut cams: Vec<i32> = Vec::new();
    let mut spans: Vec<Recording> = Vec::new();
    for seg in cut_
        .segs
        .iter()
        .filter(|seg| seg.ins.is_empty() && seg.e > seg.s)
    {
        match cams.iter().position(|cam| *cam == seg.cam) {
            Some(known) => spans[known].end = spans[known].end.max(seg.e),
            None => {
                cams.push(seg.cam);
                spans.push(Recording {
                    base: format!("cam{}", seg.cam),
                    start: seg.s,
                    end: seg.e,
                });
            }
        }
    }
    spans
}
