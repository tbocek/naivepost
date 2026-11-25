//! §05-cut.md §1 badge **31** and the wheel's three gestures: what part of the timeline is on screen.

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::find_widget_by_name;
use crate::{cut_screen, timeline, ui::cut_folds};

pub const DRAG_PER_SCREENFUL_PX: f64 = 40.0;

/// The seconds the band lays out: the filmed runs less what is folded, so the scroll ends where the tape does.
pub fn filmed_seconds() -> f64 {
    let runs = timeline::filmed_runs(&cut_folds::page_recordings());
    let filmed: f64 = runs.iter().map(|(start, end)| end - start).sum();
    let folds = crate::ui::window::newest_review_cut().folds;
    let folded: f64 = folds
        .iter()
        .map(|fold| {
            runs.iter()
                .map(|(start, end)| (fold[1].min(*end) - fold[0].max(*start)).max(0.0))
                .sum::<f64>()
        })
        .sum();
    (filmed - folded).max(0.0)
}

pub fn surface_width(window: &adw::ApplicationWindow) -> f64 {
    let content = match window.content() {
        Some(content) => content,
        None => return STRIP_FALLBACK_PX,
    };
    ["track-band", "track-playhead"]
        .iter()
        .find_map(|name| find_widget_by_name(&content, name))
        .map(|widget| f64::from(widget.width()))
        .filter(|px| *px > 0.0)
        .unwrap_or_else(|| zoom_surface_width(window))
}

pub fn zoom_surface_width(window: &adw::ApplicationWindow) -> f64 {
    let content = match window.content() {
        Some(content) => content,
        None => return STRIP_FALLBACK_PX,
    };
    ["track-strip"]
        .iter()
        .find_map(|name| find_widget_by_name(&content, name))
        .map(|widget| f64::from(widget.width()))
        .filter(|px| *px > 0.0)
        .unwrap_or(STRIP_FALLBACK_PX)
}

const STRIP_FALLBACK_PX: f64 = crate::ui::window::STRIP_WIDTH as f64;

pub fn extents(surface_width: f64) -> (f64, f64) {
    let total = total_px(filmed_seconds(), pps());
    (total, view_px(surface_width))
}

pub fn refresh_scrollbar(bar: &gtk::Scrollbar, surface_width: f64) {
    let measured = f64::from(bar.width());
    let gear_from = if measured > 0.0 {
        measured
    } else {
        view_px(surface_width).max(0.0)
    };
    CUT_PAGE.with(
        |CutPage {
             bar_width: cell, ..
         }| cell.set(gear_from),
    );
    let (total, view) = extents(surface_width);
    paint_scrollbar(bar, total, view);
}

/// Asked of `cut_screen`, which draws the gutter, so the band and the fold badges agree where the timeline starts.
pub fn gutter_px() -> f64 {
    cut_screen::GUTTER_PX
}

pub fn pps() -> f64 {
    CUT_PAGE.with(|CutPage { pps: cell, .. }| cell.get())
}

pub fn set_pps(pps: f64) {
    CUT_PAGE.with(
        |CutPage {
             fits_the_band: cell,
             ..
         }| cell.set(false),
    );
    CUT_PAGE.with(|CutPage { pps: cell, .. }| cell.set(pps.max(0.0)));
}

/// The whole filmed session across the view minus the gutter (§A), never the placeholder strip's constant.
pub fn floor_pps(view: f64) -> f64 {
    timeline::floor_pps(&timeline::filmed_runs(&cut_folds::page_recordings()), view)
}

pub fn live_pps(view: f64) -> f64 {
    pps().clamp(
        floor_pps(view).min(cut_screen::ZOOM_MAX),
        cut_screen::ZOOM_MAX,
    )
}

pub fn origin() -> f64 {
    CUT_PAGE.with(|CutPage { origin: cell, .. }| cell.get())
}

pub fn strip_pps() -> f64 {
    live_pps(view_px(f64::from(crate::ui::window::STRIP_WIDTH)))
}

pub fn strip_clip_boxes_for_test() -> Vec<crate::cut_trim::Box_> {
    crate::cut_trim::clip_boxes(&crate::ui::window::newest_review_cut().segs, strip_pps())
}

pub fn band_clip_boxes_for_test() -> Vec<crate::cut_trim::Box_> {
    let scene = band_scene_for();
    crate::ui::cut_tracks::band_boxes(&scene)
        .into_iter()
        .zip(&scene.segs)
        .enumerate()
        .map(|(index, ((x, w), seg))| crate::cut_trim::Box_ {
            x,
            w,
            index,
            insert: !seg.ins.is_empty(),
        })
        .collect()
}

pub fn total_px(filmed_seconds: f64, pps: f64) -> f64 {
    gutter_px() + filmed_seconds.max(0.0) * pps
}

pub fn view_px(surface_width: f64) -> f64 {
    (surface_width - gutter_px()).max(0.0)
}

fn clamp_origin(px: f64, total: f64, view: f64) -> f64 {
    px.clamp(0.0, (total - gutter_px() - view).max(0.0))
}

pub fn set_origin(px: f64, total: f64, view: f64) -> f64 {
    let clamped = clamp_origin(px, total, view);
    CUT_PAGE.with(|CutPage { origin: cell, .. }| cell.set(clamped));
    clamped
}

pub fn fits(total: f64, view: f64) -> bool {
    total - gutter_px() <= view + 1e-9
}

/// Tape pixels per pixel of geared thumb drag, or `None` while GTK's own drag costs at least
/// [`DRAG_PER_SCREENFUL_PX`] per screenful (§1's gear engages at high zoom only).
pub fn drag_gear(total: f64, view: f64, bar_px: f64) -> Option<f64> {
    if bar_px <= 0.0 || view <= 0.0 {
        return None;
    }
    let geared = view / DRAG_PER_SCREENFUL_PX;
    (total / bar_px > geared).then_some(geared)
}

pub fn scroll_by(total: f64, view: f64, px: f64) -> f64 {
    set_origin(origin() + px, total, view)
}

pub fn zoom_step(inward: bool, runs: &[(f64, f64)], total: f64, view: f64) -> (f64, f64) {
    let floor = timeline::floor_pps(runs, view);
    // Zoom about the middle of the view (§A); the anchor is read at the old zoom, hence a factor.
    let centre = view / 2.0;
    // + never stops under the fit; − never widens a tape already showing the whole session.
    let current = pps().min(cut_screen::ZOOM_MAX);
    let lowest = if inward { floor } else { floor.min(current) };
    let (next, scrolled) = cut_screen::zoom_around(
        current,
        next_of(current, inward, lowest) / current,
        centre,
        origin(),
        lowest,
    );
    set_pps(next);
    keep_zoom();
    (next, set_origin(scrolled, total, view))
}

fn next_of(pps: f64, inward: bool, floor: f64) -> f64 {
    if inward {
        cut_screen::zoom_up(pps, floor)
    } else {
        cut_screen::zoom_down(pps, floor)
    }
}

/// Zoom keeping the second under the cursor where it is (§A), with the buttons' floor. Returns `(new_pps, new_origin)`.
pub fn zoom_around(
    anchor_x: f64,
    factor: f64,
    runs: &[(f64, f64)],
    total: f64,
    view: f64,
) -> (f64, f64) {
    let floor = timeline::floor_pps(runs, view);
    // The anchor is in page pixels; the timeline starts after the pinned gutter.
    let current = pps().min(cut_screen::ZOOM_MAX);
    let lowest = if factor < 1.0 {
        floor.min(current)
    } else {
        floor
    };
    let (next, scrolled) =
        cut_screen::zoom_around(current, factor, anchor_x - gutter_px(), origin(), lowest);
    // `set_pps` first: the clamped scroll below is measured at the new zoom.
    set_pps(next);
    keep_zoom();
    // `total` was measured at the old zoom: the film part scales with it, the gutter does not.
    let film = (total - gutter_px()).max(0.0);
    let total = gutter_px() + film * next / current;
    (next, set_origin(scrolled, total, view))
}

pub const LINE_HOLD_FRACTION: f64 = 0.75;

pub fn reveal_playhead(playhead_px: f64, total: f64, view: f64) -> f64 {
    let held = origin();
    if playhead_px < held {
        set_origin(playhead_px - view / 2.0, total, view)
    } else if playhead_px > held + view * LINE_HOLD_FRACTION {
        set_origin(playhead_px - view * LINE_HOLD_FRACTION, total, view)
    } else {
        held
    }
}

pub fn follow_playhead(window: &adw::ApplicationWindow, at: f64) {
    let view = view_px(surface_width(window));
    let total = total_px(filmed_seconds(), pps());
    let runs = timeline::filmed_runs(&cut_folds::page_recordings());
    let folds = crate::ui::window_preview::newest_review_cut().folds;
    reveal_playhead(line_px(&runs, &folds, pps(), at), total, view);
    repaint_page(window);
}

pub fn keep_line_through_layout(window: &adw::ApplicationWindow, layout: impl FnOnce()) {
    let at = crate::ui::window::line_position().t;
    let view = view_px(surface_width(window));
    let runs = timeline::filmed_runs(&cut_folds::page_recordings());
    let folds = crate::ui::window_preview::newest_review_cut().folds;
    let on_screen = (origin()..=origin() + view).contains(&line_px(&runs, &folds, pps(), at));
    layout();
    settle_view(window);
    if on_screen {
        follow_playhead(window, at);
    }
}

pub fn settle_view(window: &adw::ApplicationWindow) {
    open_zoom();
    let view = view_px(surface_width(window));
    if CUT_PAGE.with(|page| page.fits_the_band.get()) {
        CUT_PAGE
            .with(|CutPage { pps: cell, .. }| cell.set(floor_pps(view).min(cut_screen::ZOOM_MAX)));
    }
    set_origin(origin(), total_px(filmed_seconds(), pps()), view);
    repaint_page(window);
}

static OPEN_ZOOM_HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn hold_open_zoom_for_test(held: bool) {
    OPEN_ZOOM_HELD.store(held, std::sync::atomic::Ordering::SeqCst);
}

fn open_zoom() {
    if OPEN_ZOOM_HELD.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let Some(tree) =
        crate::ui::window::line_root().and_then(|dir| crate::layout::Tree::new(dir).ok())
    else {
        return;
    };
    if CUT_PAGE.with(
        |CutPage {
             zoom_project: slot, ..
         }| slot.borrow().as_ref().map(|open| open.dir().to_path_buf()),
    ) == Some(tree.dir().to_path_buf())
    {
        return;
    }
    let saved = std::fs::read_to_string(tree.zoom_txt())
        .ok()
        .and_then(|text| text.trim().parse::<f64>().ok())
        .filter(|zoom| *zoom > 0.0);
    match saved {
        Some(zoom) => set_pps(zoom.min(cut_screen::ZOOM_MAX)),
        None => CUT_PAGE.with(
            |CutPage {
                 fits_the_band: cell,
                 ..
             }| cell.set(true),
        ),
    }
    CUT_PAGE.with(
        |CutPage {
             zoom_project: slot, ..
         }| *slot.borrow_mut() = Some(tree),
    );
}

fn keep_zoom() {
    CUT_PAGE.with(
        |CutPage {
             zoom_project: slot, ..
         }| {
            if let Some(tree) = slot.borrow().as_ref() {
                let rel = tree.zoom_txt();
                let rel = rel.strip_prefix(tree.dir()).unwrap_or(&rel).to_path_buf();
                if let Err(why) = tree.write_file(&rel, format!("{:.4}", pps()).as_bytes()) {
                    crate::ui::window::log_line(&format!("!!! could not save the zoom -- {why}"));
                }
            }
        },
    );
}

pub fn line_px(runs: &[(f64, f64)], folds: &[[f64; 2]], pps: f64, at: f64) -> f64 {
    let span = timeline::Span::new(timeline::cells(runs, folds), pps, 0.0);
    span.x_of(at)
}

pub fn apply_wheel_at<S: Fn(i64)>(
    window: &adw::ApplicationWindow,
    over: cut_screen::WheelOver,
    shift: bool,
    dy: f64,
    dx: f64,
    pointer_x: f64,
    on_step: S,
) -> Option<String> {
    let view = wheel_gestures_view(window);
    match cut_screen::wheel(over, shift, dy, dx, view) {
        cut_screen::Wheel::StepFrames { frames } => {
            on_step(frames);
            None
        }
        cut_screen::Wheel::Zoom { factor, .. } => apply_wheel_result(
            window,
            cut_screen::Wheel::Zoom {
                factor,
                at_x: pointer_x,
            },
        ),
        action => apply_wheel_result(window, action),
    }
}

/// Move the view `px` over a few frames. A notch during a glide adds to the target; anything else moving the view
/// ends it.
fn glide_pan(window: &adw::ApplicationWindow, px: f64) {
    let view = wheel_gestures_view(window);
    let total = total_px(filmed_seconds(), pps());
    let running = CUT_PAGE.with(|CutPage { glide, .. }| glide.get());
    let from = running.map_or_else(origin, |(target, _)| target);
    CUT_PAGE.with(|CutPage { glide, .. }| {
        glide.set(Some((
            clamp_origin(from + px, total, view),
            running.map_or_else(origin, |(_, left)| left),
        )))
    });
    if running.is_some() {
        return;
    }
    let held = window.clone();
    window.add_tick_callback(move |_, _| {
        let Some((target, left)) = CUT_PAGE.with(|CutPage { glide, .. }| glide.get()) else {
            return glib::ControlFlow::Break;
        };
        if (origin() - left).abs() > 0.01 {
            CUT_PAGE.with(|CutPage { glide, .. }| glide.set(None));
            return glib::ControlFlow::Break;
        }
        let total = total_px(filmed_seconds(), pps());
        let moved = set_origin(
            cut_screen::glide_step(left, target),
            total,
            wheel_gestures_view(&held),
        );
        repaint_page(&held);
        if (moved - target).abs() < 0.01 {
            CUT_PAGE.with(|CutPage { glide, .. }| glide.set(None));
            return glib::ControlFlow::Break;
        }
        CUT_PAGE.with(|CutPage { glide, .. }| glide.set(Some((target, moved))));
        glib::ControlFlow::Continue
    });
}

fn pointer_x_on(ctrl: &gtk::EventControllerScroll, widget: &gtk::Widget, hovered: f64) -> f64 {
    let (Some(event), Some(native)) = (ctrl.current_event(), widget.native()) else {
        return hovered;
    };
    let Some((x, y)) = event.position() else {
        return hovered;
    };
    let (sx, sy) = native.surface_transform();
    native
        .compute_point(
            widget,
            &gtk::graphene::Point::new((x - sx) as f32, (y - sy) as f32),
        )
        .map(|point| f64::from(point.x()))
        .unwrap_or(0.0)
}

pub fn attach_wheel<S>(
    window: &adw::ApplicationWindow,
    targets: &[(&'static str, cut_screen::WheelOver)],
    on_step: S,
) where
    S: Fn(&adw::ApplicationWindow, i64) + 'static,
{
    let on_step = std::rc::Rc::new(on_step);
    let mut grounds: Vec<(&'static str, cut_screen::WheelOver)> = targets.to_vec();
    // `track-band` is built later by `cut_tracks::install`; the loop skips a widget that already has a controller.
    grounds.push(("track-band", cut_screen::WheelOver::Tracks));
    for (name, over) in grounds {
        let (name, over) = (name, over);
        let Some(widget) = find_widget_by_name(window.upcast_ref(), name) else {
            continue;
        };
        if carries_scroll_controller(&widget) {
            continue;
        }
        let controller =
            gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        controller.set_name(Some(&format!("wheel-{name}")));
        let hovered = std::rc::Rc::new(std::cell::Cell::new(0.0_f64));
        let motion = gtk::EventControllerMotion::new();
        let seen = hovered.clone();
        motion.connect_motion(move |_, x, _| seen.set(x));
        let seen = hovered.clone();
        motion.connect_enter(move |_, x, _| seen.set(x));
        widget.add_controller(motion);
        let win = window.clone();
        let step = on_step.clone();
        controller.connect_scroll(move |ctrl, dx, dy| {
            let shift = ctrl
                .current_event_state()
                .contains(gtk::gdk::ModifierType::SHIFT_MASK);
            if let cut_screen::Wheel::Pan { px } =
                cut_screen::wheel(over, shift, dy, dx, wheel_gestures_view(&win))
            {
                let delta = if dx.abs() > dy.abs() { dx } else { dy };
                glide_or_follow(
                    &win,
                    ctrl.unit() == gtk::gdk::ScrollUnit::Surface,
                    delta,
                    px,
                );
                return glib::Propagation::Stop;
            }
            let step2 = step.clone();
            let for_step = win.clone();
            let at = match ctrl.widget() {
                Some(widget) if name == "track-band" => pointer_x_on(ctrl, &widget, hovered.get()),
                _ => 0.0,
            };
            apply_wheel_at(&win, over, shift, dy, dx, at, move |frames| {
                step2(&for_step, frames)
            });
            glib::Propagation::Stop
        });
        widget.add_controller(controller);
    }
}

fn glide_or_follow(window: &adw::ApplicationWindow, pixels: bool, delta: f64, notch_px: f64) {
    if pixels {
        CUT_PAGE.with(|CutPage { glide, .. }| glide.set(None));
        apply_wheel_result(window, cut_screen::Wheel::Pan { px: delta });
    } else {
        glide_pan(window, notch_px * delta.abs().max(1.0));
    }
}

fn carries_scroll_controller(widget: &gtk::Widget) -> bool {
    let held = widget.observe_controllers();
    (0..held.n_items())
        .filter_map(|index| held.item(index))
        .any(|controller| controller.is::<gtk::EventControllerScroll>())
}

pub fn wheel_gestures_view(window: &adw::ApplicationWindow) -> f64 {
    view_px(surface_width(window))
}

fn apply_wheel_result(
    window: &adw::ApplicationWindow,
    action: cut_screen::Wheel,
) -> Option<String> {
    let runs = timeline::filmed_runs(&cut_folds::page_recordings());
    let filmed = filmed_seconds();
    let view = wheel_gestures_view(window);
    let total = total_px(filmed, pps());
    let said = match action {
        cut_screen::Wheel::StepFrames { .. } => None,
        cut_screen::Wheel::Zoom { factor, at_x } => {
            // The red line stays while it is on screen; off screen the zoom goes around `at_x` (0.0: the middle).
            let folds = crate::ui::window_preview::newest_review_cut().folds;
            let at = crate::ui::window::line_position().t;
            let line = line_px(&runs, &folds, pps(), at);
            let anchor = if (origin()..=origin() + view).contains(&line) {
                line - origin() + gutter_px()
            } else if at_x == 0.0 {
                view / 2.0 + gutter_px()
            } else {
                at_x
            };
            let (next, _) = zoom_around(anchor, factor, &runs, total, view);
            Some(format!("zoom {:.1} px a second", next))
        }
        cut_screen::Wheel::Pan { px } => {
            let moved = scroll_by(total, view, px);
            Some(format!("scrolled to {:.0} px", moved))
        }
    };
    repaint_page(window);
    said
}

pub fn repaint_targets() -> [&'static str; 3] {
    ["track-band", "track-playhead", "track-strip"]
}

pub fn repaint_page(window: &adw::ApplicationWindow) {
    let Some(content) = window.content() else {
        return;
    };
    // The band was sized before the page had a cut, so every redraw asks whether the scene still fits.
    crate::ui::cut_tracks::fit_band_height_for_window(window, &band_scene_for());
    for name in repaint_targets() {
        if let Some(band) = find_widget_by_name(&content, name) {
            band.queue_draw();
        }
    }
    if let Some(bar) = find_widget_by_name(&content, "track-scrollbar") {
        if let Ok(bar) = bar.downcast::<gtk::Scrollbar>() {
            paint_scrollbar(
                &bar,
                total_px(filmed_seconds(), pps()),
                view_px(surface_width(window)),
            );
        }
    }
}

pub fn paint_scrollbar(bar: &gtk::Scrollbar, total: f64, view: f64) {
    bar.adjustment().configure(
        origin(),
        0.0,
        total.max(view),
        cut_screen::pan_px(view),
        view * 0.9,
        view,
    );
    bar.set_visible(!fits(total, view));
}

fn bar_width(bar: &gtk::Scrollbar) -> f64 {
    let measured = f64::from(bar.width());
    if measured > 0.0 {
        measured
    } else {
        CUT_PAGE.with(
            |CutPage {
                 bar_width: cell, ..
             }| cell.get(),
        )
    }
}

pub fn gear_px_for_test() -> f64 {
    CUT_PAGE.with(
        |CutPage {
             bar_width: cell, ..
         }| cell.get(),
    )
}

/// The scrollbar's `value-changed` wire (§A). A `Scrollbar` is not a `Range` in GTK 4, so this takes the adjustment.
pub fn on_scroll_changed<F: Fn(f64) + 'static>(
    adjustment: &gtk::Adjustment,
    on_scroll: F,
) -> glib::SignalHandlerId {
    adjustment.connect_value_changed(move |a| on_scroll(a.value()))
}

pub fn refresh_page_scrollbar(window: &adw::ApplicationWindow) {
    let Some(content) = window.content() else {
        return;
    };
    crate::ui::cut_tracks::fit_band_height_for_window(window, &band_scene_for());
    if let Some(bar) = find_widget_by_name(&content, "track-scrollbar")
        .and_then(|bar| bar.downcast::<gtk::Scrollbar>().ok())
    {
        refresh_scrollbar(&bar, surface_width(window));
    }
    for name in ["track-band", "track-strip"] {
        if let Some(band) = find_widget_by_name(&content, name) {
            band.queue_draw();
        }
    }
}

fn naivepost_length_of(bar: &gtk::Widget, window: &adw::ApplicationWindow) {
    let Some(scrollbar) = bar.downcast_ref::<gtk::Scrollbar>() else {
        return;
    };
    refresh_scrollbar(scrollbar, surface_width(window));
}

pub fn band_scene_for() -> crate::ui::cut_tracks::Scene {
    use crate::ui::cut_tracks;
    let recordings = cut_folds::page_recordings();
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let held = crate::ui::window::selection();
    cut_tracks::scene_from(
        &cut_,
        &recordings,
        held.map(|band| (band.start, band.end)),
        crate::ui::window::watched_row(),
        crate::ui::window::preview_player().playhead.unwrap_or(0.0),
    )
}

pub fn attach_scrollbar(window: &adw::ApplicationWindow) {
    let Some(content) = window.content() else {
        return;
    };
    let Some(widget) = find_widget_by_name(&content, "track-scrollbar") else {
        return;
    };
    let bar = widget.clone();
    let win = window.clone();
    widget.connect_realize(move |_| {
        naivepost_length_of(&bar, &win);
    });
    let Ok(bar) = widget.downcast::<gtk::Scrollbar>() else {
        return;
    };
    let adjustment = bar.adjustment();
    let win = window.clone();
    on_scroll_changed(&adjustment, move |value| {
        if (value - origin()).abs() < 0.5 {
            return;
        }
        let view = view_px(surface_width(&win));
        set_origin(value, total_px(filmed_seconds(), pps()), view);
        repaint_page(&win);
    });
    // §1's gear: a press claims the drag only while GTK's drag would cross a screenful in under 40 px, then moves
    // the view `view / 40` per pixel.
    let gear = gtk::GestureDrag::new();
    gear.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pressed_at: std::rc::Rc<std::cell::Cell<Option<f64>>> = Default::default();
    let (held, win, measured) = (pressed_at.clone(), window.clone(), bar.clone());
    gear.connect_drag_begin(move |gesture, _x, _y| {
        let (total, view) = extents(surface_width(&win));
        if drag_gear(total, view, bar_width(&measured)).is_some() {
            held.set(Some(origin()));
            gesture.set_state(gtk::EventSequenceState::Claimed);
        } else {
            held.set(None);
            gesture.set_state(gtk::EventSequenceState::Denied);
        }
    });
    let (held, win, measured) = (pressed_at, window.clone(), bar.clone());
    gear.connect_drag_update(move |_gesture, dx, _dy| {
        let Some(from) = held.get() else {
            return;
        };
        let (total, view) = extents(surface_width(&win));
        if let Some(per_px) = drag_gear(total, view, bar_width(&measured)) {
            set_origin(from + dx * per_px, total, view);
            repaint_page(&win);
        }
    });
    bar.add_controller(gear);
}
