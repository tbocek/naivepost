//! F3.1 zoom by hand: the drag on a paused preview, the arm, the form, and §2's plate beside the box.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut::Cut;
use crate::fx_text;
use crate::fx_zoom;
use crate::ui::cut_preview_frame;
use crate::ui::window::{self, record_edit, selection, set_held_effect};

#[derive(Debug, Clone, PartialEq)]
pub enum Pressed {
    Held { status: String },
    Framed { status: String },
    Silent,
}

/// F3.1, after S5: `drawn` is the covered rectangle, `None` under `fx_zoom::DRAG_MIN_PX`. While ⊕ Zoom is armed
/// the gesture is the arm's (§S2).
pub fn preview_press(
    win: &adw::ApplicationWindow,
    at: f64,
    box_under_pointer: Option<usize>,
    drawn: Option<fx_zoom::Rect>,
    fit: (f64, f64),
) -> Pressed {
    if zoom_armed() {
        return Pressed::Silent;
    }
    let cut_ = crate::ui::window_preview::newest_review_cut();
    // The hand goes on the existing record so §F3.8's hold, grip and nudge work it; no write, no Undo step.
    if let Some(index) = box_under_pointer {
        if let Some(effect) = cut_.fx.get(index) {
            let said = fx_zoom::re_frame_status(effect.t);
            set_held_effect(Some(effect.clone()));
            window::refresh_effects_lane(win);
            settle_plate(win, effect.t);
            return Pressed::Held { status: said };
        }
    }
    let paused = !window::preview_player().transport.playing;
    match fx_zoom::preview_press(true, paused, true, None) {
        Some(fx_zoom::PressPreview::DrawsNew) => {}
        _ => return Pressed::Silent,
    }
    let Some(drawn) = drawn else {
        return Pressed::Silent;
    };
    let marked = marked_band_at(at);
    let form = fx_zoom::form_from_drag(
        drawn,
        fit.0,
        fit.1,
        at,
        marked,
        &cut_.fx,
        fx_zoom::aspect_is_set(&cut_),
        ui::press_row(win),
    );
    window::show_zoom_form(win, &form);
    let status = window::land_zoom_form(win);
    settle_plate(win, at);
    Pressed::Framed { status }
}

/// Empty when this is not a framing question (playing, or under the floor): the page falls back to its §S2 refusal.
pub fn press_on_release(
    win: &adw::ApplicationWindow,
    from: (f64, f64),
    to: (f64, f64),
    fit: (f64, f64),
) -> String {
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let at = crate::ui::cut_paste_line::paste_line();
    let drawn = fx_zoom::free_rectangle(from, to);
    match preview_press(win, at, box_under_pointer(&cut_, at, fit, from), drawn, fit) {
        Pressed::Silent => String::new(),
        Pressed::Held { status } | Pressed::Framed { status } => status,
    }
}

pub fn framed_boxes(cut_: &Cut, at: f64, fit: (f64, f64)) -> Vec<(usize, (f64, f64, f64, f64))> {
    let camera = crate::effect_overlap::camera_shown(cut_, at);
    cut_.fx
        .iter()
        .enumerate()
        .filter(|(_, effect)| effect.effect_kind() == Some(crate::cut::EffectKind::Zoom))
        .filter(|(_, effect)| effect.t <= at && at < effect.t + effect.dur)
        .filter(|(_, effect)| crate::effect_overlap::acts_at(cut_, effect, at))
        .map(|(index, _)| (index, cut_preview_frame::camera_rect_px(&camera, fit)))
        .collect()
}

pub fn box_under_pointer(cut_: &Cut, at: f64, fit: (f64, f64), at_px: (f64, f64)) -> Option<usize> {
    framed_boxes(cut_, at, fit)
        .into_iter()
        .find(|(_, box_)| {
            at_px.0 >= box_.0
                && at_px.0 <= box_.0 + box_.2
                && at_px.1 >= box_.1
                && at_px.1 <= box_.1 + box_.3
        })
        .map(|(index, _)| index)
}

/// F3.8 S3: the release of a drag that began on a placed zoom's rectangle; `None` when armed, a lane effect is
/// held, or under [`fx_zoom::DRAG_MIN_PX`]. An open zoom form on the record takes it (the visit's one ↶).
pub fn zoom_box_edit_on_release(
    window: &adw::ApplicationWindow,
    at: f64,
    fit: (f64, f64),
    from: (f64, f64),
    to: (f64, f64),
) -> Option<String> {
    if zoom_armed() || crate::ui::cut_hand::held_effect().is_some() {
        return None;
    }
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    if !fx_zoom::travel_one_axis(dx.abs(), dy.abs()) {
        return None;
    }
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let index = box_under_pointer(&cut_, at, fit, from)?;
    let record = cut_.fx.get(index)?;
    let box_px = cut_preview_frame::camera_rect_px(&fx_zoom::rect_of(record), fit);
    let camera = fx_zoom::rect_of(record);
    let edge = fx_text::grab_edge(box_px, from);
    let moved = match edge {
        Some(fx_text::Edge::Top) | Some(fx_text::Edge::Bottom) => {
            let was_y = box_px.1;
            let was_bottom = box_px.1 + box_px.3;
            let target = match edge {
                Some(fx_text::Edge::Top) => was_y + dy,
                _ => was_bottom + dy,
            };
            let kept = match edge {
                Some(fx_text::Edge::Top) => target.max(0.0).min(was_bottom),
                _ => target.max(was_y).min(fit.1),
            };
            let height = (kept
                - match edge {
                    Some(fx_text::Edge::Top) => was_bottom,
                    _ => was_y,
                })
            .abs();
            let hf = (height / fit.1).max(0.0);
            let cy = (kept
                + match edge {
                    Some(fx_text::Edge::Top) => was_bottom,
                    _ => was_y,
                })
                / (2.0 * fit.1);
            fx_zoom::keep_inside(hf, camera.cx, cy)
        }
        Some(_) => fx_zoom::keep_inside(camera.hf, camera.cx + dx / fit.0, camera.cy),
        None => fx_zoom::keep_inside(camera.hf, camera.cx + dx / fit.0, camera.cy + dy / fit.1),
    };
    let (hf, cx, cy) = moved;
    let unchanged = (record.hf, record.cx, record.cy) == (Some(hf), Some(cx), Some(cy));
    if !unchanged && !land_box_in_open_form(window, record, (hf, cx, cy)) {
        let mut edited = cut_.clone();
        let mut changed = record.clone();
        changed.hf = Some(hf);
        changed.cx = Some(cx);
        changed.cy = Some(cy);
        edited.fx[index] = changed;
        record_edit(window, &edited);
        crate::ui::refresh_effects_lane(window);
    }
    let label = crate::fx_record::label_of(crate::cut::EffectKind::Zoom);
    let said = match edge {
        Some(fx_text::Edge::Top) | Some(fx_text::Edge::Bottom) => crate::fx_band::resized(label),
        _ => crate::fx_band::moved(label),
    };
    crate::ui::window_logs::log_line(&said);
    Some(said)
}

/// F3.8 S5: the open zoom form on `record` takes the box, so the visit keeps its one ↶; `false` when none is open.
fn land_box_in_open_form(
    window: &adw::ApplicationWindow,
    record: &crate::cut::Fx,
    (hf, cx, cy): (f64, f64, f64),
) -> bool {
    let aimed = crate::ui::cut_form_live::target()
        .filter(|target| target.kind == "zoom")
        .and_then(|target| target.record)
        .is_some_and(|aimed| aimed == *record);
    let Some(mut form) = zoom_form_open().filter(|_| aimed && ui::zoom_form_owner(window)) else {
        return false;
    };
    form.cx = cx;
    form.cy = cy;
    form.hf = hf;
    set_zoom_form(Some(form));
    let _ = ui::land_zoom_form(window);
    true
}

pub const PLATE_NAME: &str = "preview-zoom-plate";

/// F3.1 §2: the zoom's plate beside the box. Built once and reused (a plate per refresh trips `gtk_box_append`'s
/// parent assertion). Returns whether a plate is showing.
pub fn settle_plate(win: &adw::ApplicationWindow, at: f64) -> bool {
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let Some(effect) = cut_.fx.iter().find(|effect| {
        effect.effect_kind() == Some(crate::cut::EffectKind::Zoom)
            && effect.t <= at
            && at < effect.t + effect.dur
            && crate::effect_overlap::acts_at(&cut_, effect, at)
    }) else {
        hide_plate(win);
        return false;
    };
    let (trans, tout) = if effect.stay {
        (0.0, 0.0)
    } else {
        (effect.trans, effect.tout)
    };
    let text = fx_zoom::zoom_plate(effect.t, effect.dur, trans, tout);
    let Some(stack) = overlay_stack(win) else {
        return false;
    };
    let plate = ensure_plate(&stack);
    plate.set_label(&text);
    let fit = cut_preview_frame::fit_size_of(
        crate::ui::window::PREVIEW_PANEL_W,
        crate::ui::window::PREVIEW_PANEL_H,
    );
    let (_x, _y, w, _h) =
        cut_preview_frame::camera_rect_px(&crate::effect_overlap::camera_shown(&cut_, at), fit);
    plate.set_margin_start(w.clamp(0.0, PREVIEW_PANEL_W - 8.0) as i32);
    plate.set_visible(true);
    true
}

const OVERLAYS_NAME: &str = "preview-overlays";

fn overlay_stack(win: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = win.content()?;
    window::find_widget_by_name(&content, OVERLAYS_NAME)?
        .downcast::<gtk::Box>()
        .ok()
}

fn plate_widget(win: &adw::ApplicationWindow) -> Option<gtk::Label> {
    let stack = overlay_stack(win)?;
    plate_in(&stack)
}

fn ensure_plate(stack: &gtk::Box) -> gtk::Label {
    if let Some(existing) = plate_in(stack) {
        return existing;
    }
    let plate = gtk::Label::new(None);
    plate.set_widget_name(PLATE_NAME);
    plate.set_wrap(true);
    plate.set_max_width_chars(18);
    plate.set_valign(gtk::Align::Start);
    plate.set_margin_top(4);
    stack.append(&plate);
    plate
}

fn plate_in(stack: &gtk::Box) -> Option<gtk::Label> {
    window::find_widget_by_name(stack.upcast_ref(), PLATE_NAME)
        .and_then(|w| w.downcast::<gtk::Label>().ok())
}

fn hide_plate(win: &adw::ApplicationWindow) {
    if let Some(plate) = plate_widget(win) {
        plate.set_visible(false);
    }
}

fn marked_band_at(at: f64) -> Option<(f64, f64)> {
    let band = selection()?;
    if band.start <= at && at < band.end {
        return Some((band.start, band.end));
    }
    None
}

use crate::fx_lane;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_preview_press;
use crate::ui::window as ui;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub fn note_zoom_place(placed: bool) {
    CUT_PAGE.with(
        |CutPage {
             zoom_line_known: cell,
             ..
         }| *cell.borrow_mut() = Some(placed),
    );
}

/// F3.1 S1: what pressing ⊕ Zoom did. Arming records nothing on the cut (the drawn box is the effect).
pub fn press_zoom_item(window: &adw::ApplicationWindow) -> String {
    let known = CUT_PAGE.with(
        |CutPage {
             zoom_line_known: cell,
             ..
         }| *cell.borrow(),
    ) == Some(true)
        || WINDOW_PAGE.with(
            |WindowPage {
                 window_insert_place_known: cell,
                 ..
             }| *cell.borrow(),
        ) == Some(true);
    let line = if known {
        Some(crate::ui::cut_paste_line::paste_line())
    } else {
        None
    };
    match fx_zoom::arm(line, zoom_armed()) {
        fx_zoom::Press::Refused(reason) => {
            set_zoom_armed(false);
            reason.to_string()
        }
        fx_zoom::Press::Armed => {
            set_zoom_armed(true);
            set_camera_layer_down(window, true);
            format!("{}{}", fx_zoom::ARM_WORDS, fx_zoom::arm_tail(None))
        }
        fx_zoom::Press::Disarmed => {
            set_zoom_armed(false);
            set_camera_layer_down(window, false);
            "zoom disarmed \u{2014} the picture stops waiting for a box".to_string()
        }
    }
}

pub fn zoom_armed() -> bool {
    CUT_PAGE.with(
        |CutPage {
             zoom_armed: cell, ..
         }| cell.get(),
    )
}

pub fn set_zoom_armed(armed: bool) {
    CUT_PAGE.with(
        |CutPage {
             zoom_armed: cell, ..
         }| cell.set(armed),
    );
}

pub fn zoom_form_open() -> Option<fx_zoom::Form> {
    CUT_PAGE.with(
        |CutPage {
             zoom_form: cell, ..
         }| cell.borrow().clone(),
    )
}

pub fn set_zoom_form(form: Option<fx_zoom::Form>) {
    CUT_PAGE.with(
        |CutPage {
             zoom_form: cell, ..
         }| *cell.borrow_mut() = form,
    );
}

pub const PREVIEW_PANEL_W: f64 = 240.0;
pub const PREVIEW_PANEL_H: f64 = 135.0;

pub fn preview_panel(window: &adw::ApplicationWindow) -> Option<gtk::Widget> {
    let content = window.content()?;
    ui::find_widget_by_name(&content, "preview-panel")
}

pub fn zoom_drag_ended_with_source(
    window: &adw::ApplicationWindow,
    from: (f64, f64),
    to: (f64, f64),
    source: (f64, f64),
) -> String {
    if !zoom_armed() {
        let threshold = f64::from(window.settings().gtk_dnd_drag_threshold());
        let travelled = (to.0 - from.0).abs() > threshold || (to.1 - from.1).abs() > threshold;
        if !travelled {
            return cut_preview_press::play_toggle_on_click(window).unwrap_or_default();
        }
        if crate::ui::cut_hand::held_effect().is_some() {
            return "no zoom armed \u{2014} pick \u{2295} Zoom first".to_string();
        }
        let said = press_on_release(window, from, to, source);
        if !said.is_empty() {
            return said;
        }
        return "no zoom armed \u{2014} pick \u{2295} Zoom first".to_string();
    }
    let width = (to.0 - from.0).abs();
    let height = (to.1 - from.1).abs();
    if !fx_zoom::drag_counts(width, height) {
        set_zoom_armed(false);
        set_camera_layer_down(window, false);
        return fx_zoom::too_small();
    }
    let at = crate::ui::cut_paste_line::paste_line();
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let box_ = match fx_zoom::free_rectangle(from, to) {
        Some(box_) => box_,
        None => return fx_zoom::too_small(),
    };
    let form = fx_zoom::form_from_drag(
        box_,
        source.0,
        source.1,
        at,
        None,
        &cut_.fx,
        fx_zoom::aspect_is_set(&cut_),
        ui::press_row(window),
    );
    set_zoom_armed(false);
    set_camera_layer_down(window, false);
    show_zoom_form(window, &form);
    ui::land_zoom_form(window)
}

fn zoom_form_box_raw(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    ui::find_widget_by_name(&content, &cut_zoom_form_name())?
        .downcast::<gtk::Box>()
        .ok()
}

fn cut_zoom_form_name() -> String {
    format!("zoom-form-{}", crate::shell::Page::Cut.label())
}

pub fn zoom_form_box(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    // Only the owning window: every tab builds a `zoom-form` and a closed window's tree survives parented.
    if !ui::zoom_form_owner(window) {
        return None;
    }
    let content = window.content()?;
    ui::find_widget_by_name(&content, &cut_zoom_form_name())?
        .downcast::<gtk::Box>()
        .ok()
}

/// F3.1 S4: draw `Zoom at m:ss`; children are cleared from the holder, never by name.
pub fn show_zoom_form(window: &adw::ApplicationWindow, form: &fx_zoom::Form) {
    if let Some(holder) = zoom_form_box_raw(window) {
        holder.set_visible(false);
        let stale: Vec<gtk::Widget> = holder
            .observe_children()
            .iter::<glib::Object>()
            .flatten()
            .filter_map(|child| child.downcast::<gtk::Widget>().ok())
            .collect();
        for old in stale {
            holder.remove(&old);
        }
    }
    // Built into locals and appended last in one pass (GTK asserts on appending a parented widget).
    CUT_PAGE.with(
        |CutPage {
             last_zoom_window: cell,
             ..
         }| *cell.borrow_mut() = Some(window.clone()),
    );
    let Some(holder) = zoom_form_box(window) else {
        return;
    };
    let stale: Vec<gtk::Widget> = holder
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .collect();
    for old in stale {
        holder.remove(&old);
    }

    let heading = gtk::Label::new(Some(&fx_zoom::form_title(form.at)));
    heading.set_widget_name("zoom-heading");
    heading.set_xalign(0.0);

    let length = zoom_field_row(
        fx_zoom::FORM_FIELDS[0],
        fx_zoom::LENGTH_HELP,
        "zoom-field-length",
        &trim_seconds(form.dur),
    );

    let end_row = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let [first_label, second_label] = fx_zoom::end_choices(form.stay);
    let (first_name, second_name) = if form.stay {
        ("zoom-end-stay-on-it", "zoom-end-pull-back")
    } else {
        ("zoom-end-pull-back", "zoom-end-stay-on-it")
    };
    let first_button = gtk::CheckButton::with_label(first_label);
    first_button.set_widget_name(first_name);
    first_button.set_tooltip_text(Some(if form.stay {
        fx_zoom::STAY_ON_IT_HELP
    } else {
        fx_zoom::PULL_BACK_HELP
    }));
    let second_button = gtk::CheckButton::with_label(second_label);
    second_button.set_widget_name(second_name);
    second_button.set_tooltip_text(Some(if form.stay {
        fx_zoom::PULL_BACK_HELP
    } else {
        fx_zoom::STAY_ON_IT_HELP
    }));
    first_button.set_group(Some(&second_button));
    first_button.set_active(true);

    let fade_in = zoom_field_row(
        fx_zoom::FORM_FIELDS[2],
        fx_zoom::FADE_IN_HELP,
        "zoom-field-fade-in",
        &trim_seconds(form.trans),
    );
    if let Some(entry) = find_named(fade_in.upcast_ref(), "zoom-field-fade-in")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
    {
        entry.set_sensitive(!form.stay);
        if form.stay {
            entry.set_tooltip_text(Some(fx_zoom::NO_GLIDE_IN));
        }
    }
    let fade_out = zoom_field_row(
        fx_zoom::FORM_FIELDS[3],
        fx_zoom::FADE_OUT_HELP,
        "zoom-field-fade-out",
        &trim_seconds(form.tout),
    );
    if let Some(entry) = find_named(fade_out.upcast_ref(), "zoom-field-fade-out")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
    {
        let greyed = fx_zoom::fade_out_greyed(form.stay);
        entry.set_sensitive(!greyed);
        if greyed {
            entry.set_tooltip_text(Some(fx_zoom::NO_WAY_BACK));
        }
    }

    let curve_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let curve_key = gtk::Label::new(Some(fx_zoom::FORM_FIELDS[4]));
    curve_key.set_xalign(0.0);
    let curve_value = gtk::DropDown::from_strings(&fx_zoom::ZOOM_CURVES);
    curve_value.set_widget_name("zoom-field-curve");
    curve_value.set_tooltip_text(Some(fx_zoom::CURVE_HELP));
    let shown = fx_zoom::curve_shown(&form.curve);
    curve_value.set_selected(
        fx_zoom::ZOOM_CURVES
            .iter()
            .position(|name| *name == shown)
            .unwrap_or(0) as u32,
    );
    curve_row.append(&curve_key);
    curve_row.append(&curve_value);
    {
        let owner = window.clone();
        curve_value.connect_selected_notify(move |choice| {
            if CUT_PAGE.with(
                |CutPage {
                     zoom_form_refresh: cell,
                     ..
                 }| cell.get(),
            ) || !ui::zoom_form_owner(&owner)
            {
                return;
            }
            let Some(name) = fx_zoom::ZOOM_CURVES.get(choice.selected() as usize) else {
                return;
            };
            if let Some(mut form) = zoom_form_open() {
                form.curve = name.to_string();
                set_zoom_form(Some(form));
            }
            let _ = ui::land_zoom_form(&owner);
        });
    }

    let footer = super::cut_form_buttons::form_note("zoom");

    // Handlers go on before parenting: `set_active(true)` fires `toggled`, which would write `stay` unchosen.
    let owner = window.clone();
    for (name, button) in [(first_name, &first_button), (second_name, &second_button)] {
        let wants_stay = name.ends_with("stay-on-it");
        let owner = owner.clone();
        button.connect_toggled(move |check| {
            if CUT_PAGE.with(
                |CutPage {
                     zoom_form_refresh: cell,
                     ..
                 }| cell.get(),
            ) || !check.is_active()
            {
                return;
            }
            if !ui::zoom_form_owner(&owner) {
                return;
            }
            CUT_PAGE.with(
                |CutPage {
                     zoom_form_refresh: cell,
                     ..
                 }| cell.set(true),
            );
            store_zoom_stay(wants_stay);
            CUT_PAGE.with(
                |CutPage {
                     zoom_form_refresh: cell,
                     ..
                 }| cell.set(false),
            );
            let _ = ui::land_zoom_form(&owner);
        });
    }

    holder.append(&heading);
    holder.append(&length);
    end_row.append(&first_button);
    end_row.append(&second_button);
    holder.append(&end_row);
    holder.append(&fade_in);
    holder.append(&fade_out);
    holder.append(&curve_row);
    holder.append(&footer);
    holder.set_visible(true);
    set_zoom_form(Some(form.clone()));
    crate::ui::cut_form_live::begin(window, "zoom");
    super::cut_form_buttons::wire_live_fields(window, "zoom", |win| {
        let _ = ui::land_zoom_form(win);
    });
    crate::ui::cut_form_frame::set_pinned(
        window,
        crate::ui::cut_form_frame::open_form_title().as_deref(),
    );
}

pub fn zoom_field_row(label: &str, help: &str, name: &str, value: &str) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let key = gtk::Label::new(Some(label));
    key.set_xalign(0.0);
    row.append(&key);
    let entry = gtk::Entry::new();
    entry.set_widget_name(name);
    entry.set_text(value);
    entry.set_tooltip_text(Some(help));
    entry.set_width_chars(6);
    row.append(&entry);
    row
}

pub fn trim_seconds(seconds: f64) -> String {
    if (seconds - seconds.round()).abs() < 1e-9 {
        format!("{}", seconds.round() as i64)
    } else {
        format!("{seconds}")
    }
}

fn find_named(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if node.widget_name() == name {
        return Some(node.clone());
    }
    let mut child = node.first_child();
    while let Some(current) = child {
        if let Some(found) = find_named(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

fn store_zoom_stay(stay: bool) {
    let Some(mut form) = zoom_form_open() else {
        return;
    };
    form.stay = stay;
    let (trans, tout) = fx_zoom::fades(stay);
    form.trans = trans;
    form.tout = tout;
    set_zoom_form(Some(form));
    if let Some(entry) = zoom_entry("zoom-field-fade-out") {
        entry.set_sensitive(!fx_zoom::fade_out_greyed(stay));
        entry.set_tooltip_text(Some(if stay {
            fx_zoom::NO_WAY_BACK
        } else {
            fx_zoom::FADE_OUT_HELP
        }));
        entry.set_text(&trim_seconds(tout));
    }
    if let Some(entry) = zoom_entry("zoom-field-fade-in") {
        entry.set_sensitive(!stay);
        entry.set_tooltip_text(Some(if stay {
            fx_zoom::NO_GLIDE_IN
        } else {
            fx_zoom::FADE_IN_HELP
        }));
        entry.set_text(&trim_seconds(trans));
    }
}

pub fn zoom_entry(name: &str) -> Option<gtk::Entry> {
    CUT_PAGE.with(
        |CutPage {
             last_zoom_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| ui::find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
        },
    )
}

/// F3.1 S2: the box's size in the picture's pixels: always the pinned frame, never the realized allocation (which
/// varies between a lone test and a loaded suite and puts hf on the clamp).
pub fn preview_picture_px() -> (f64, f64) {
    (PREVIEW_PANEL_W, PREVIEW_PANEL_H)
}

/// F3.1 S1: lower or raise the camera layer (§S1), nothing else. Not `refresh_effects_lane`, which logs
/// `gtk_box_append` criticals.
pub fn set_camera_layer_down(window: &adw::ApplicationWindow, down: bool) {
    if let Some(panel) = ui::preview_widget(window, "preview-panel") {
        ui::set_class(&panel, "zoom-camera-down", down);
    }
    if let Some(rect) = ui::preview_widget(window, "preview-camera-rect") {
        rect.set_opacity(if down || fx_lane::RECT_STROKE_PX <= 0.0 {
            0.0
        } else {
            1.0
        });
    }
}

pub fn zoom_drag_ended(
    window: &adw::ApplicationWindow,
    from: (f64, f64),
    to: (f64, f64),
) -> String {
    let (from, to, fit) = cut_preview_frame::drag_on_picture(window, from, to);
    zoom_drag_ended_with_source(window, from, to, fit)
}
