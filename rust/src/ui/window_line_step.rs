//! §F2.4: the red line and its frame stepping, the four step buttons and their keys; the rules are `cut_line`'s.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut_delete;
use crate::cut_line;
use crate::cut_play_leg;
use crate::fx_band;
use crate::ui::cut_picture;
use crate::ui::window as ui;
use crate::ui::window_insert::place_known;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};
use crate::ui::window_selection::{clear_selection, nudge_held_effect};
use crate::ui::window_trim_strip::note_place;

/// The four step buttons: glyph labels, the sentence in the tooltip (words pushed §1 items 13-16 off the bar).
pub(crate) const LINE_STEP_BUTTONS: [(&str, &str, i64); 4] = [
    ("line-step-back-five", "\u{2039}\u{2039}f", -5),
    ("line-step-back", "\u{2039}f", -1),
    ("line-step-forward", "f\u{203a}", 1),
    ("line-step-forward-five", "f\u{203a}\u{203a}", 5),
];

pub const NO_RECORDING_STATUS: &str = "nothing was filmed \u{2014} there is no recording to play";

pub(crate) type WindowFolders = std::cell::RefCell<Vec<std::path::PathBuf>>;
pub(crate) type WindowTrees = std::cell::RefCell<Vec<Option<crate::layout::Tree>>>;

pub fn push_session_tree(tree: Option<crate::layout::Tree>) {
    WINDOW_PAGE.with(
        |WindowPage {
             session_trees: held,
             ..
         }| held.borrow_mut().push(tree),
    );
}

/// `None` when no window has taken one on.
pub(crate) fn last_session_tree() -> Option<Option<crate::layout::Tree>> {
    WINDOW_PAGE.with(
        |WindowPage {
             session_trees: held,
             ..
         }| held.borrow().last().cloned(),
    )
}

/// §2 S6 on close: write the live session into this window's folder; returns whether a file was written.
pub(crate) fn flush_session_on_close() -> bool {
    let Some(dir) = WINDOW_PAGE.with(
        |WindowPage {
             session_dirs: held, ..
         }| held.borrow().last().cloned(),
    ) else {
        return false;
    };
    crate::project_autosave::flush_on_close(&ui::live_project(), &dir)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Something was held: THAT moved by `frames` frames rather than the line.
    Nudged { frames: i64 },
    /// Nothing held: the recording under the line seeked to `t` and paused.
    SteppedTo { t: f64 },
    /// Nothing happened: S3's arrows with nothing held.
    Still,
}

/// `None` when the page was built outside a project.
pub fn line_root() -> Option<std::path::PathBuf> {
    WINDOW_PAGE.with(
        |WindowPage {
             line_roots: slots, ..
         }| slots.borrow().last().cloned(),
    )
}

pub fn line_position() -> cut_line::LinePos {
    WINDOW_PAGE
        .with(
            |WindowPage {
                 line_states: slots, ..
             }| slots.borrow().last().map(|slot| slot.borrow().0),
        )
        .unwrap_or(cut_line::LinePos { t: 0.0 })
}

/// F0.10 S3/S4: Save as moved the project to `dir`; every per-window folder slot follows it.
pub(crate) fn rehome_window(dir: &std::path::Path) {
    let moved = |slots: &WindowFolders| {
        if let Some(last) = slots.borrow_mut().last_mut() {
            *last = dir.to_path_buf();
        }
    };
    WINDOW_PAGE.with(|page| moved(&page.line_roots));
    WINDOW_PAGE.with(|page| moved(&page.session_dirs));
    WINDOW_PAGE.with(
        |WindowPage {
             session_trees: slots,
             ..
         }| {
            if let Some(last) = slots.borrow_mut().last_mut() {
                *last = crate::layout::Tree::new(dir).ok();
            }
        },
    );
    crate::ui::plan_proto_window::rehome(dir);
}

pub(crate) fn hold_line_at(t: f64) {
    WINDOW_PAGE.with(
        |WindowPage {
             line_states: slots, ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                slot.borrow_mut().0 = cut_line::LinePos { t };
            }
        },
    );
}

/// Set the line without saving: a setup call that used the throttle would block the next real write for a second.
pub fn set_line_position(window: &adw::ApplicationWindow, pos: cut_line::LinePos) {
    // F2.12 S1: a placed line IS a target for Insert; this is where the page learns one exists.
    note_place(true);
    hold_line_at(pos.t);
    // The other slot of the one red line: the player's, which ▶ plays from and the band paints.
    if let Some(player) = crate::ui::window_preview::live_player() {
        player.borrow_mut().playhead = Some(pos.t);
    }
    crate::ui::window_preview::show_playhead_reading(window, pos.t);
    // F3.6 S5: a line a person put down on a still frame sends that second's loudness now (a playing tick does it).
    if place_known() && !ui::preview_player().transport.playing {
        crate::ui::cut_volume_hear::apply_paused_gain(pos.t);
    }
    release_held_effect_off_band(window, pos.t);
}

/// F3.8 S2: the one door every line move passes; off the band by > 1/24 s the hold drops as Esc drops it.
pub fn release_held_effect_off_band(window: &adw::ApplicationWindow, line_t: f64) {
    let Some(held) = crate::ui::cut_hand::held_effect() else {
        return;
    };
    if fx_band::hold_survives(line_t, held.t, held.dur) {
        return;
    }
    ui::set_held_effect(None);
    ui::refresh_effects_lane(window);
    ui::log_line(fx_band::CANCELLED);
}

/// A user moved the line: store it, save at most once a second (`cut_line::LINE_WRITE_MS`); returns whether it wrote.
pub fn move_line_and_save(
    window: &adw::ApplicationWindow,
    pos: cut_line::LinePos,
    now_ms: u64,
) -> bool {
    let root = line_root();
    let wrote = WINDOW_PAGE.with(
        |WindowPage {
             line_states: slots, ..
         }| {
            let Some(slot) = slots.borrow().last().cloned() else {
                return false;
            };
            slot.borrow_mut().0 = pos;
            let Some(root) = root else {
                let owed = cut_line::may_write_line(slot.borrow().1.last_write_ms(), now_ms, false);
                if owed {
                    slot.borrow_mut().1.note_throttled(now_ms);
                }
                return owed;
            };
            slot.borrow_mut().1.note_move(pos, &root, now_ms);
            true
        },
    );
    release_held_effect_off_band(window, pos.t);
    wrote
}

/// F2.4 S4: the close path; a position reached just after the last save still lands. Returns whether it wrote.
pub fn flush_line_on_close() -> bool {
    let Some(root) = line_root() else {
        return false;
    };
    WINDOW_PAGE.with(
        |WindowPage {
             line_states: slots, ..
         }| {
            let Some(slot) = slots.borrow().last().cloned() else {
                return false;
            };
            let pos = line_position();
            // Bound to a `let` so the RefMut drops before `slot` does.
            let wrote = slot.borrow_mut().1.flush(pos, &root, now_ms());
            wrote
        },
    )
}

/// F2.4 S1: a press places the line, clears the selection and watches the row it landed on.
pub fn place_line_press(
    window: &adw::ApplicationWindow,
    hit: cut_line::Hit,
    now_ms: u64,
) -> cut_line::ClickOutcome {
    let mut outcome = cut_line::click_outcome_in_row(
        hit.at,
        hit.on_picture,
        hit.on_scene_picture,
        hit.playing,
        hit.sources,
        hit.gutter,
        hit.row,
    );
    if outcome.line_moved {
        move_line_and_save(window, cut_line::LinePos { t: outcome.line_at }, now_ms);
    }
    if outcome.clears_selection {
        clear_selection(window);
    }
    let in_kept_scene = outcome.line_moved
        && cut_delete::scene_under(&ui::newest_review_cut().segs, outcome.line_at).is_some();
    outcome.watches = cut_line::watch_after_press(outcome.watches, in_kept_scene);
    ui::set_watched_row(outcome.watches);
    if outcome.takes_scene {
        let under =
            cut_delete::scene_under(&ui::newest_review_cut().segs, outcome.line_at).cloned();
        ui::set_held_clip(under);
    }
    outcome
}

/// F2.4 S2: ‹f / f› steps one frame (Shift five); a hold moves, else the recording seeks and pauses.
pub fn step_the_line(
    window: &adw::ApplicationWindow,
    shift: bool,
    backward: bool,
    held: Option<cut_line::Held>,
    fps: f64,
    now_ms: u64,
) -> Step {
    let frames = cut_line::step_frames(shift) * if backward { -1 } else { 1 };
    if let Some(held) = held {
        nudge_held(window, held, frames, fps);
        return Step::Nudged { frames };
    }
    let from = line_position().t;
    let to = cut_line::step_line(from, frames, fps);
    move_line_and_save(window, cut_line::LinePos { t: to }, now_ms);
    pause_for_step(window);
    cut_picture::note_line_moved(window, to);
    crate::ui::cut_view::follow_playhead(window, to);
    Step::SteppedTo { t: to }
}

pub fn arrow_steps(
    window: &adw::ApplicationWindow,
    shift: bool,
    backward: bool,
    held: Option<cut_line::Held>,
    fps: f64,
    now_ms: u64,
) -> Step {
    if !cut_line::arrow_moves_line(held) {
        return Step::Still;
    }
    step_the_line(window, shift, backward, held, fps, now_ms)
}

/// F2.4 S2/S3: nudge what is held by `frames` at `fps`, unsnapped, one undo step each.
pub fn nudge_held(window: &adw::ApplicationWindow, held: cut_line::Held, frames: i64, fps: f64) {
    let delta = frames as f64 / fps.max(1.0);
    let said = match held {
        cut_line::Held::Effect => nudge_held_effect(window, delta),
        cut_line::Held::Edge | cut_line::Held::Clip => {
            match nudge_held_segment(window, held, delta) {
                Some(said) => said,
                None => return,
            }
        }
    };
    if let Some(status) = ui::find_status(window.upcast_ref()) {
        status.set_text(&said);
    }
}

/// `None` when the held segment is no longer on the cut.
fn nudge_held_segment(
    window: &adw::ApplicationWindow,
    held: cut_line::Held,
    delta: f64,
) -> Option<String> {
    let seg = crate::ui::cut_hand::held_clip_or_edge()?;
    let mut cut_ = ui::newest_review_cut();
    let index = cut_.segs.iter().position(|candidate| *candidate == seg)?;
    // An insert laid over the footage moves as one, or the seconds it left would drop from the cut.
    if let Some(span) = crate::cut_over_span::span_of(&cut_.segs, index) {
        let line = line_position().t;
        let (from, to, edge) = if held == cut_line::Held::Edge {
            if (line - span.from).abs() <= (line - span.to).abs() {
                (span.from + delta, span.to, true)
            } else {
                (span.from, span.to + delta, true)
            }
        } else {
            (span.from + delta, span.to + delta, false)
        };
        let landed = crate::cut_over_span::relay(&mut cut_, &span, from, to);
        let said = match landed {
            Ok(landed) => {
                ui::record_edit(window, &cut_);
                let moved = cut_.segs.get(landed.first()).cloned();
                if edge {
                    ui::set_held_edge(moved);
                    crate::cut_over_span::resized_status(&seg.ins, landed.from, landed.to)
                } else {
                    ui::set_held_clip(moved);
                    crate::cut_over_span::moved_status(&seg.ins, landed.from, landed.to)
                }
            }
            Err(reason) => reason,
        };
        return Some(said);
    }
    if held == cut_line::Held::Edge {
        let line = line_position().t;
        let border = if (line - seg.s).abs() <= (line - seg.e).abs() {
            crate::cut_trim::Border::Start
        } else {
            crate::cut_trim::Border::End
        };
        let at = match border {
            crate::cut_trim::Border::Start => seg.s,
            crate::cut_trim::Border::End => seg.e,
        };
        // `first` = true: a nudge is a whole edit, one ↶ each.
        crate::ui::cut_trim_press::press_border_move(window, index, border, at + delta, true);
        crate::ui::cut_trim_press::land_trim(window);
        let moved = ui::newest_review_cut().segs.get(index).cloned();
        ui::set_held_edge(moved.clone());
        let moved = moved?;
        return Some(crate::cut_trim::trim_status(index + 1, moved.s, moved.e));
    }
    let length = seg.e - seg.s;
    let landed = crate::cut_trim::slide_scene(
        &cut_.segs,
        index,
        seg.s + delta,
        0.0,
        crate::ui::window_trim_strip::session_wall(),
        f64::MAX,
    );
    let moved = {
        let target = cut_.segs.get_mut(index)?;
        target.s = landed;
        target.e = landed + length;
        target.clone()
    };
    ui::record_edit(window, &cut_);
    ui::save_insert_cut(&cut_);
    ui::set_held_clip(Some(moved.clone()));
    Some(crate::cut_trim::trim_status(index + 1, moved.s, moved.e))
}

/// F2.4 S3: Space toggles the preview unless a text box has the focus; on an empty cut it says what to do instead.
pub fn space_toggles(window: &adw::ApplicationWindow, text_focus: bool) -> bool {
    let toggle = cut_line::space_toggles_preview(text_focus);
    if toggle && !text_focus {
        crate::ui::cut_form_live::flush(window);
        if let Some(refusal) =
            cut_play_leg::other_way_in(&crate::ui::window_preview::newest_review_cut())
        {
            if let Some(status) = ui::find_status(window.upcast_ref()) {
                status.set_text(refusal);
            }
            return false;
        }
        // F2.3: Space presses the lit one of ▶, ▶✂, ▶✂✂ through its own door, so the media follows the face.
        let player = ui::preview_player();
        let lits = crate::tab_states::preview_lits(&crate::cut_screen::Preview {
            cut_only: player.cut_only,
            reviewing: player.reviewing,
        });
        let buttons = [
            ui::play_recording_button(window),
            ui::play_cut_button(window),
            ui::review_cuts_button(window),
        ];
        if let Some(lit) = buttons
            .into_iter()
            .zip(lits)
            .find_map(|(button, lit)| button.filter(|_| lit))
        {
            lit.emit_clicked();
        }
    }
    toggle
}

pub fn line_step_button(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Button> {
    ui::find_widget_by_name(window.upcast_ref(), name)?
        .downcast()
        .ok()
}

pub fn line_key_controller() -> Option<gtk::EventControllerKey> {
    WINDOW_PAGE.with(
        |WindowPage {
             line_keys: cell, ..
         }| cell.borrow().clone(),
    )
}

pub(crate) fn wire_line_step(button: &gtk::Button, window: &adw::ApplicationWindow, frames: i64) {
    let window = window.clone();
    button.connect_clicked(move |_| {
        let _ = step_frames_of(&window, frames);
    });
}

/// F2.4 S2: move the line by signed frames and pause; the rate comes from [`crate::cut_fps`] (ffprobe).
pub fn step_frames_of(window: &adw::ApplicationWindow, frames: i64) -> Step {
    if let Some(held) = crate::ui::cut_hand::held_kind() {
        nudge_held(window, held, frames, crate::cut_fps::session_fps());
        return Step::Nudged { frames };
    }
    let from = line_position().t;
    let to = cut_line::step_line(from, frames, crate::cut_fps::session_fps());
    move_line_and_save(window, cut_line::LinePos { t: to }, now_ms());
    pause_for_step(window);
    cut_picture::note_line_moved(window, to);
    crate::ui::cut_view::follow_playhead(window, to);
    Step::SteppedTo { t: to }
}

/// S2's "then pause", all three ways something can play; a review paused this way is over (F2.3 S5).
pub(crate) fn pause_for_step(window: &adw::ApplicationWindow) {
    let mut ended_review = false;
    if let Some(player) = ui::live_player() {
        let mut held = player.borrow_mut();
        held.transport.playing = false;
        ended_review = std::mem::replace(&mut held.reviewing, false);
    }
    if ended_review {
        crate::ui::cut_review_play::clear();
    }
    if crate::play_back::running() {
        crate::play_back::halt();
    }
    crate::ui::cut_record_play::paint_transport(window);
}
/// A coarse millisecond clock for the write throttle (it only asks whether a second has passed).
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn wire_line_keys(window: &adw::ApplicationWindow) {
    let controller = gtk::EventControllerKey::new();
    let win = window.clone();
    controller.connect_key_pressed(move |_ctrl, key, _code, mods| line_key(&win, key, mods));
    window.add_controller(controller.clone());
    WINDOW_PAGE.with(
        |WindowPage {
             line_keys: cell, ..
         }| *cell.borrow_mut() = Some(controller),
    );
}

/// The line keys (←/→, comma/period, Space), on the Cut page only.
pub fn line_key(
    window: &adw::ApplicationWindow,
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> glib::Propagation {
    if !crate::ui::window_doors::cut_page_shown(window) {
        return glib::Propagation::Proceed;
    }
    let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    let held = crate::ui::cut_hand::held_kind();
    let fps = crate::cut_fps::session_fps();
    let response = match key {
        gtk::gdk::Key::Left => arrow_steps(window, shift, true, held, fps, now_ms()),
        gtk::gdk::Key::Right => arrow_steps(window, shift, false, held, fps, now_ms()),
        gtk::gdk::Key::comma => step_the_line(window, shift, true, held, fps, now_ms()),
        gtk::gdk::Key::period => step_the_line(window, shift, false, held, fps, now_ms()),
        gtk::gdk::Key::space => {
            // Space answers the propagation directly; handled means the focused widget never sees it.
            return if space_toggles(window, false) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            };
        }
        _ => return glib::Propagation::Proceed,
    };
    // `Still` propagates, so an unheld arrow does what the focused widget would.
    if matches!(response, Step::Still) {
        glib::Propagation::Proceed
    } else {
        glib::Propagation::Stop
    }
}
