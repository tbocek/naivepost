//! F5.7 Page runs — the legs a Produce-page click hands a `produce_presses` walk, built per press so each reads
//! the world at call time.

use adw::prelude::*;

use crate::produce_runs as runs;
use crate::ui::produce_page;
use crate::ui::produce_page_state::{ProducePage, PAGE};

/// The folder listing (a worker may do it); inside a scene only the camera the cut shows there.
fn frames_of(stems: &[String], cut: &crate::cut::Cut) -> Vec<(f64, std::path::PathBuf)> {
    let tree = crate::ui::produce_languages::session_tree();
    let zero = crate::frames_run::session_zero(&tree);
    let cameras: Vec<(String, Vec<(f64, std::path::PathBuf)>)> = stems
        .iter()
        .map(|base| {
            let frames = crate::produce_upload_media::listed_frames(&tree.frames_dir(base), zero);
            (base.clone(), frames)
        })
        .collect();
    let out = crate::produce_upload_media::shown_frames(cut, &cameras);
    crate::produce_upload_media::frame_files(&out)
}

/// One per footage recording, named by the file's stem as Prepare names them (it never writes a `cam0` folder).
pub fn frame_source_stems() -> Vec<String> {
    crate::ui::window::live_project()
        .sources
        .iter()
        .filter(|source| source.footage)
        .map(|source| crate::ui::produce_languages::source_stem(&source.path))
        .collect()
}

/// The choice is recorded and drawn at once; the crop and the print walk on a worker (§03-shell §1).
pub fn set_thumbnail_from_button(window: &adw::ApplicationWindow, index: usize) {
    let state = produce_page::read_state();
    let Some(path) = state.frames.get(index).cloned() else {
        report(window, "there is no such slot to set from".to_string());
        return;
    };
    produce_page::set_own_thumbnail();
    produce_page::refresh(window);
    let stems = frame_source_stems();
    let cut = crate::ui::window_preview::newest_review_cut();
    let size = thumb_size();
    on_worker(
        window,
        "",
        move |legs| set_thumbnail_walk(&path, &frames_of(&stems, &cut), size, legs),
        land_outcome,
    );
}

fn set_thumbnail_walk(
    path: &str,
    files: &[(f64, std::path::PathBuf)],
    (wide, high): (u32, u32),
    legs: &crate::produce_presses::Legs,
) -> crate::produce_presses::Outcome {
    // Crop at the thumbnail tier (S6), looking the file up as the request does.
    let tree = crate::ui::produce_languages::session_tree();
    let record = crate::project::Publish {
        frames: vec![path.to_string()],
        ..Default::default()
    };
    if let Err(why) = crate::produce_upload_media::write_own_picture(
        &tree,
        &record,
        files,
        wide,
        high,
        crate::ui::window::log_line,
    ) {
        // The press asked for this picture: one that could not be cropped is not taken.
        crate::ui::window::log_line(&format!("!!! {why}"));
        return crate::produce_presses::Outcome {
            status: runs::ending("the thumbnail", "", false, false),
            error: Some(why),
            ..Default::default()
        };
    }
    crate::produce_presses::press_set_thumbnail(path, legs, crate::ui::window::log_line)
}

/// The cut's aspect at the thumbnail tier, else the first footage frame's measured shape when the cut says "source".
pub fn thumb_size() -> (u32, u32) {
    let tree = crate::ui::produce_languages::session_tree();
    let (w, h) = crate::ui::produce_snapshot::first_footage_shape(
        &tree,
        &crate::ui::cut_folds::page_recordings(),
    );
    let aspect = produce_page::held_window()
        .map(|_| crate::ui::window_preview::newest_review_cut().aspect)
        .unwrap_or_default();
    crate::produce_screen::thumb_box(&aspect, w.max(1) as u32, h.max(1) as u32)
}

/// A headless run has no dialog to answer, so a stand-in at this seam lets the press run the real copy.
pub fn asked_path() -> Option<String> {
    PAGE.with(
        |ProducePage {
             asked_path: held, ..
         }| held.borrow().clone(),
    )
}

pub fn answer_path(answer: Option<&str>) {
    PAGE.with(
        |ProducePage {
             asked_path: held, ..
         }| *held.borrow_mut() = answer.map(str::to_string),
    );
}

pub fn offered_save_name() -> String {
    runs::save_default(&project_name(), produce_page::container_of_row())
}

pub fn offered_export_name() -> String {
    crate::ui::produce_languages::session_tree()
        .export_jpg()
        .display()
        .to_string()
}

pub fn export_path(asked: Option<&str>) -> String {
    match asked.filter(|typed| !typed.trim().is_empty()) {
        Some(typed) => runs::force_suffix(typed, runs::EXPORT_SUFFIX),
        None => offered_export_name(),
    }
}

fn with_run(
    run: Option<&crate::produce_flow::Run>,
    walk: impl FnOnce(&crate::produce_flow::Run) -> Result<(), String>,
) -> Result<(), String> {
    run.map_or(Ok(()), walk)
}

fn land_written(window: &adw::ApplicationWindow, out: crate::produce_presses::Outcome) -> String {
    crate::ui::produce_languages::report(&out);
    produce_page::take_written_publish(window);
    report(window, out.status)
}

pub fn save_video_on_worker(window: &adw::ApplicationWindow) {
    let to = save_destination();
    let bytes = std::fs::metadata(produce_page::rendered_video())
        .map(|m| m.len())
        .unwrap_or(0);
    on_worker(
        window,
        "transcode-save",
        move |legs| {
            crate::produce_presses::press_save_video(&to, bytes, legs, crate::ui::window::log_line)
        },
        land_outcome,
    );
}

pub(crate) fn save_destination() -> String {
    match asked_path().filter(|typed| !typed.trim().is_empty()) {
        Some(typed) => typed,
        None => crate::ui::produce_languages::session_tree()
            .produce_dir()
            .join(offered_save_name())
            .display()
            .to_string(),
    }
}

fn project_name() -> String {
    let dir = crate::startup::open_dir();
    match crate::layout::Tree::new(dir) {
        Ok(tree) => tree.name().unwrap_or("naivepost").to_string(),
        Err(_) => "naivepost".to_string(),
    }
}

struct Found {
    has_cut: bool,
    rendering: bool,
}

fn found() -> Found {
    let has_cut = produce_page::held_window()
        .map(|_| {
            !crate::ui::window_preview::newest_review_cut()
                .segs
                .is_empty()
        })
        .unwrap_or(false);
    let rendering = produce_page::held_window().is_some_and(|_| {
        crate::ui::window_doors::running_step() == Some(crate::run::Step::Produce)
    });
    Found { has_cut, rendering }
}

fn worker_legs(
    found: Found,
) -> (
    crate::produce_presses::Legs,
    std::rc::Rc<std::cell::Cell<bool>>,
) {
    let Found { has_cut, rendering } = found;
    let mut pressed = crate::ui::produce_languages::legs(
        move || has_cut,
        move || rendering,
        produce_page::container_word,
    );
    pressed.count_prints = true;
    let cleared = std::rc::Rc::new(std::cell::Cell::new(false));
    let noted = std::rc::Rc::clone(&cleared);
    pressed.clear_own = Box::new(move || {
        noted.set(true);
        produce_page::clear_own_thumbnail();
        Ok(())
    });
    (pressed, cleared)
}

/// The button greys while `work` walks, `land` takes the answer on the window thread; ignored while another walks.
fn on_worker<T: Send + 'static>(
    window: &adw::ApplicationWindow,
    button: &str,
    work: impl FnOnce(&crate::produce_presses::Legs) -> T + Send + 'static,
    land: impl FnOnce(&adw::ApplicationWindow, T) + 'static,
) {
    let found = found();
    let w = window.clone();
    crate::ui::produce_worker::press(
        crate::ui::line_step_button(window, button),
        move || {
            let (legs, cleared) = worker_legs(found);
            let answer = work(&legs);
            (answer, cleared.get())
        },
        move |(answer, cleared)| {
            if cleared {
                produce_page::clear_own_thumbnail();
            }
            land(&w, answer);
        },
    );
}

fn land_outcome(window: &adw::ApplicationWindow, out: crate::produce_presses::Outcome) {
    crate::ui::produce_languages::report(&out);
    // The picture on disk is new: repainted, or the plate keeps the one it replaced.
    produce_page::refresh(window);
    report(window, out.status);
}

pub fn reword_from_button(window: &adw::ApplicationWindow) {
    let run = produce_page::press_run();
    on_worker(
        window,
        "title-suggest",
        move |legs| {
            crate::produce_presses::press_reword(
                legs,
                || with_run(run.as_ref(), crate::ui::produce_languages::reword_half),
                crate::ui::window::log_line,
            )
        },
        |window, out| {
            land_written(window, out);
        },
    );
}

pub fn redraw_from_button(window: &adw::ApplicationWindow) {
    let run = produce_page::press_run();
    on_worker(
        window,
        "thumbnail-redraw",
        move |legs| {
            crate::produce_presses::press_redraw_thumbnail(
                legs,
                || {
                    run.as_ref().map_or_else(
                        || Err(runs::REDRAW_NO_CUT.to_string()),
                        crate::ui::produce_languages::redraw_half,
                    )
                },
                crate::ui::window::log_line,
            )
        },
        |window, out| {
            land_written(window, out);
        },
    );
}

pub fn export_from_button(window: &adw::ApplicationWindow) {
    let path = export_path(asked_path().as_deref());
    on_worker(
        window,
        "thumbnail-export",
        move |legs| {
            if !(legs.has_picture)() {
                return Err(runs::EXPORT_NO_PICTURE.to_string());
            }
            Ok(crate::produce_presses::press_export(&path, legs).status)
        },
        |window, said: Result<String, String>| {
            report(window, said.unwrap_or_else(|refused| refused));
        },
    );
}

pub fn transcode_from_button(window: &adw::ApplicationWindow) {
    let settings = produce_page::row_settings();
    let video = crate::ui::produce_languages::session_tree()
        .final_video(produce_page::container_word().as_str())
        .display()
        .to_string();
    on_worker(
        window,
        "transcode-again",
        move |legs| {
            crate::produce_presses::press_transcode(
                &video,
                &video,
                &settings,
                legs,
                crate::ui::window::log_line,
            )
        },
        land_outcome,
    );
}

fn report(window: &adw::ApplicationWindow, said: String) -> String {
    if let Some(status) = crate::ui::window::find_status(window.upcast_ref()) {
        status.set_text(&said);
    }
    crate::ui::window::log_line(&said);
    said
}
