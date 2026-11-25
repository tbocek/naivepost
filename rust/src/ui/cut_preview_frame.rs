//! §06-effects#2-the-lane-and-the-preview: the preview's frame painted on cairo — outside the camera rect dimmed,
//! the rect over the picture, overlays on top. The rules (alpha, strokes, camera) live in [`fx_lane`] and [`fx_zoom`].

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut::{self, Cut};
use crate::fx_lane::{self, PausedScene};
use crate::fx_svg;
use crate::fx_text;
use crate::fx_zoom::{self, Camera};
use crate::preview;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};

pub const FRAME_NAME: &str = "preview-frame";

pub fn css() -> String {
    ".zoom-camera-down { }\n".to_string()
}

pub fn frame_of(window: &adw::ApplicationWindow) -> Option<gtk::DrawingArea> {
    let content = window.content()?;
    crate::ui::window::find_widget_by_name(&content, FRAME_NAME)?
        .downcast::<gtk::DrawingArea>()
        .ok()
}

pub fn build() -> gtk::DrawingArea {
    let frame = gtk::DrawingArea::new();
    frame.set_widget_name(FRAME_NAME);
    // The surface covers the whole picture; a fixed size plus clip-overlay clipped the camera rect.
    frame.set_hexpand(true);
    frame.set_vexpand(true);
    // No size request: the floor belongs to `preview-panel` (§A "min height 160").
    frame
}

pub fn repaint(window: &adw::ApplicationWindow) {
    if let Some(frame) = frame_of(window) {
        frame.queue_draw();
    }
}

pub fn install_draw(window: &adw::ApplicationWindow) {
    let held = window.clone();
    if let Some(frame) = frame_of(&held) {
        frame.set_draw_func(move |_, cr, width, height| {
            let panel = (width as f64, height as f64);
            let fit = fit_size_of(panel.0, panel.1);
            let cut = crate::ui::window_preview::newest_review_cut();
            // The box arrives in panel px; the frame draws in the picture's, which starts after the letterbox bars.
            let (ox, oy) = picture_offset(panel, fit);
            let drawn = drawn_box().map(|(x, y, w, h)| (x - ox, y - oy, w, h));
            let frame = describe(fit, &held_frame(&cut, drawn));
            let seen = observe(&frame, live_of());
            paint_in_panel(cr, &frame, &seen, panel);
        });
    }
}

pub fn drawn_box() -> Option<(f64, f64, f64, f64)> {
    CUT_PAGE.with(
        |CutPage {
             drawn_box: slot, ..
         }| slot.get(),
    )
}

/// No repaint here: the caller repaints once.
pub fn note_edit(active: bool) {
    CUT_PAGE.with(
        |CutPage {
             edit_snap: slot, ..
         }| slot.set(active),
    );
}

pub fn edit_snap_on() -> bool {
    CUT_PAGE.with(
        |CutPage {
             edit_snap: slot, ..
         }| slot.get(),
    )
}

/// A box in panel px; corners are normalised since a negative width paints an invisible outline.
pub fn note_box(box_: Option<(f64, f64, f64, f64)>, window: &adw::ApplicationWindow) {
    CUT_PAGE.with(
        |CutPage {
             drawn_box: slot, ..
         }| {
            slot.set(box_.map(|(x, y, w, h)| {
                (
                    x.min(x + w),
                    y.min(y + h),
                    w.abs().max(1.0),
                    h.abs().max(1.0),
                )
            }))
        },
    );
    repaint(window);
}

pub fn held_frame(cut: &Cut, box_px: Option<(f64, f64, f64, f64)>) -> Held {
    let index = crate::ui::cut_hand::held_effect().and_then(|held| {
        cut.fx
            .iter()
            .position(|effect| effect.kind == held.kind && effect.t == held.t)
    });
    // §2's "a box being drawn dashed": only while an arm that draws one is up (⊕ Zoom, ▨ Image, ❝ Text).
    let box_px = if crate::ui::zoom_armed()
        || crate::ui::cut_svg::svg_armed()
        || crate::ui::cut_text_hand::text_armed()
    {
        box_px
    } else {
        None
    };
    Held { index, box_px }
}

pub fn fit_size_of(width: f64, height: f64) -> (f64, f64) {
    let (w, h) = crate::ui::window::preview_picture_px();
    // §9: fractions multiply by the plate's agreed shape, not the watched camera. The one place fractions become px.
    let (sw, sh) = crate::ui::cut_picture::plate_shape();
    let (w, h) = if sw > 0 && sh > 0 {
        (sw as f64, sh as f64)
    } else {
        (w, h)
    };
    // The floor is the panel's pinned shape, never the footage's, or the painter and pointer measure past the panel.
    let (floor_w, floor_h) = crate::ui::window::preview_picture_px();
    fit_size(w, h, width.max(floor_w), height.max(floor_h))
}

pub fn panel_px(window: &adw::ApplicationWindow) -> (f64, f64) {
    frame_of(window)
        .map(|frame| (f64::from(frame.width()), f64::from(frame.height())))
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
        .unwrap_or_else(crate::ui::window::preview_picture_px)
}

pub fn picture_on_panel(window: &adw::ApplicationWindow) -> ((f64, f64), (f64, f64)) {
    let panel = panel_px(window);
    let fit = fit_size_of(panel.0, panel.1);
    (picture_offset(panel, fit), fit)
}

pub fn drag_on_picture(
    window: &adw::ApplicationWindow,
    from: (f64, f64),
    to: (f64, f64),
) -> ((f64, f64), (f64, f64), (f64, f64)) {
    let panel = window
        .content()
        .and_then(|content| crate::ui::window::find_widget_by_name(&content, "preview-panel"));
    let (from, fit) = pointer_on_picture(window, panel.as_ref(), from);
    let (to, _) = pointer_on_picture(window, panel.as_ref(), to);
    (from, to, fit)
}

pub fn pointer_on_picture(
    window: &adw::ApplicationWindow,
    panel: Option<&gtk::Widget>,
    at: (f64, f64),
) -> ((f64, f64), (f64, f64)) {
    let on_frame = match (panel, frame_of(window)) {
        (Some(panel), Some(frame)) => panel
            .compute_point(&frame, &gtk::graphene::Point::new(at.0 as f32, at.1 as f32))
            .map(|p| (f64::from(p.x()), f64::from(p.y())))
            .unwrap_or(at),
        _ => at,
    };
    let ((ox, oy), fit) = picture_on_panel(window);
    ((on_frame.0 - ox, on_frame.1 - oy), fit)
}

#[derive(Debug, Default, Clone)]
pub struct Held {
    pub index: Option<usize>,
    pub box_px: Option<(f64, f64, f64, f64)>,
}

pub fn describe(fit: (f64, f64), held: &Held) -> Frame {
    let cut = crate::ui::window_preview::newest_review_cut();
    let line = crate::ui::line_position().t;
    describe_at(
        &cut,
        line,
        crate::ui::preview_player().transport.playing,
        crate::ui::zoom_armed(),
        fit,
        held,
    )
}

pub fn describe_at(
    cut: &Cut,
    line: f64,
    playing: bool,
    camera_down: bool,
    fit: (f64, f64),
    held: &Held,
) -> Frame {
    Frame {
        t: line,
        held: held.index,
        drawing_box: held.box_px.is_some(),
        box_px: held.box_px,
        playing,
        camera_down,
        fit,
        cut: cut.clone(),
    }
}

/// §2's smoothed clock at the flat rate of the second the line left, else the mask slides under a hand-drawn speed.
pub fn live_of() -> Option<f64> {
    let player = crate::ui::preview_player();
    if !player.transport.playing {
        return None;
    }
    player.playhead.map(|at| {
        preview::live_clock(
            at,
            0,
            crate::cut_speed_play::flat_rate_at(&crate::ui::window::newest_review_cut().fx, at),
        )
    })
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub cut: Cut,
    pub t: f64,
    pub held: Option<usize>,
    pub drawing_box: bool,
    pub box_px: Option<(f64, f64, f64, f64)>,
    pub playing: bool,
    pub camera_down: bool,
    pub fit: (f64, f64),
}

pub fn camera_clock(playing: bool, live: Option<f64>, line: f64) -> f64 {
    match (playing, live) {
        (true, Some(at)) if fx_lane::camera_clock_is_smoothed() => at,
        _ => line,
    }
}

/// A stop's still borrows the scene camera ([`fx_record::is_stop`]) so it is framed by the same number as the mask.
pub struct Observed {
    pub held: PausedScene,
    pub titles: Vec<(usize, cut::EffectKind, f64)>,
    pub camera: Camera,
}

pub fn observe(frame: &Frame, live: Option<f64>) -> Observed {
    let at = camera_clock(frame.playing, live, frame.t);
    Observed {
        held: fx_lane::paused_scene(&frame.cut.fx, frame.t, frame.held, frame.drawing_box),
        titles: fx_lane::playing_scene(&frame.cut.fx, frame.t),
        camera: crate::effect_overlap::camera_shown(&frame.cut, at),
    }
}

pub fn camera_rect_px(camera: &Camera, fit: (f64, f64)) -> (f64, f64, f64, f64) {
    camera_rect_px_shaped(camera, fit, output_aspect())
}

fn output_aspect() -> Option<f64> {
    let aspect = crate::ui::window::newest_review_cut().aspect;
    if aspect.is_empty() || aspect == crate::fx_aspect::SOURCE {
        return None;
    }
    let (w, h) = crate::render_fx::frame_box(&aspect, 1600, 1600);
    (h > 0).then(|| f64::from(w) / f64::from(h))
}

/// Where the output's shape is not the picture's, the window takes the output's shape, as the render does (§06 §4).
pub fn camera_rect_px_shaped(
    camera: &Camera,
    fit: (f64, f64),
    out_a: Option<f64>,
) -> (f64, f64, f64, f64) {
    if let Some(out_a) = out_a.filter(|a| fit.1 > 0.0 && (a - fit.0 / fit.1).abs() > 1e-3) {
        let (x, y, w, h) =
            crate::render_fx::window_on_picture(camera.cx, camera.cy, camera.hf, fit, out_a);
        let k = crate::render_fx::shaped_weight(camera.hf);
        return (
            k * x,
            k * y,
            (fit.0 + k * (w - fit.0)).max(1.0),
            (fit.1 + k * (h - fit.1)).max(1.0),
        );
    }
    let share = camera.hf.min(1.0);
    let w = share * fit.0;
    let h = share * fit.1;
    (
        (camera.cx * fit.0 - w / 2.0).max(0.0),
        (camera.cy * fit.1 - h / 2.0).max(0.0),
        w.max(1.0),
        h.max(1.0),
    )
}

pub fn fit_size(source_w: f64, source_h: f64, panel_w: f64, panel_h: f64) -> (f64, f64) {
    if source_w <= 0.0 || source_h <= 0.0 {
        return (panel_w, panel_h);
    }
    let scale = (panel_w / source_w).min(panel_h / source_h);
    (source_w * scale, source_h * scale)
}

pub fn stop_px(fx: &[crate::cut::Fx], at: f64, fit: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
    fx.iter()
        .any(|effect| {
            crate::fx_record::is_stop(effect) && effect.spans().0 <= at && at < effect.spans().1
        })
        .then(|| camera_rect_px(&fx_zoom::camera_at(fx, at), fit))
}

pub fn stop_box(cut: &Cut, at: f64, fit: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
    stop_px(&crate::effect_overlap::drawn_at(cut, at), at, fit)
}

pub fn playing_mask_px(camera: &Camera, fit: (f64, f64)) -> Vec<(f64, f64, f64, f64)> {
    let (width, height) = fit;
    let (x, y, w, h) = camera_rect_px(camera, fit);
    let mut bands = Vec::new();
    if x > 0.0 {
        bands.push((0.0, 0.0, x, height));
    }
    if x + w < width {
        bands.push((x + w, 0.0, width - (x + w), height));
    }
    if y > 0.0 {
        bands.push((x, 0.0, w, y));
    }
    if y + h < height {
        bands.push((x, y + h, w, height - (y + h)));
    }
    bands
}

pub fn picture_offset(panel: (f64, f64), fit: (f64, f64)) -> (f64, f64) {
    (
        ((panel.0 - fit.0) / 2.0).max(0.0),
        ((panel.1 - fit.1) / 2.0).max(0.0),
    )
}

pub fn paint_in_panel(cr: &cairo::Context, frame: &Frame, seen: &Observed, panel: (f64, f64)) {
    let (ox, oy) = picture_offset(panel, frame.fit);
    let _ = cr.save();
    cr.translate(ox, oy);
    paint(cr, frame, seen);
    let _ = cr.restore();
}

pub fn paint(cr: &cairo::Context, frame: &Frame, seen: &Observed) {
    if frame.camera_down {
        // ⊕ Zoom armed: the camera layer is down, so no dim over what is being framed (§2/F3.1 S1).
        return;
    }
    if frame.playing {
        paint_playing(cr, frame, seen);
        paint_titles(cr, frame, &seen.titles);
        return;
    }
    paint_paused(cr, frame, seen);
}

pub fn paint_paused(cr: &cairo::Context, frame: &Frame, seen: &Observed) {
    let fit = frame.fit;
    let (x, y, w, h) = camera_rect_px(&seen.camera, fit);
    if let Some(still) = stop_box(&frame.cut, frame.t, fit) {
        paint_still(cr, still, crate::ui::cut_picture::frame_shown().as_deref());
    }
    if edit_snap_on() {
        let violet = fx_lane::HELD_OUTLINE;
        cr.set_source_rgba(violet[0], violet[1], violet[2], 0.45);
        cr.set_line_width(1.0);
        cr.set_dash(&[3.0, 3.0], 0.0);
        for (x, y, w, h) in crate::fx_text::snap_lines_px(fit) {
            cr.rectangle(x, y, w, h);
        }
        let _ = cr.fill();
        cr.set_dash(&[], 0.0);
    }
    cr.set_source_rgba(0.0, 0.0, 0.0, seen.held.dim_alpha);
    for band in playing_mask_px(&seen.camera, fit) {
        cr.rectangle(band.0, band.1, band.2, band.3);
    }
    let _ = cr.fill();
    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
    cr.set_line_width(seen.held.rect_stroke_px);
    cr.rectangle(x, y, w, h);
    let _ = cr.stroke();
    for (index, _kind, alpha) in &seen.held.overlays {
        paint_overlay(cr, frame, *index, *alpha, false);
    }
    if let Some(index) = frame.held {
        paint_overlay(
            cr,
            frame,
            index,
            if seen.held.held_full { 1.0 } else { 0.0 },
            seen.held.held_outline_dashed,
        );
    }
    if let Some((x, y, w, h)) = frame.box_px {
        draw_box_outline(cr, (x, y, w, h), seen.held.box_dashed, [1.0, 1.0, 1.0], 1.0);
    }
}

pub fn paint_still(
    cr: &cairo::Context,
    box_: (f64, f64, f64, f64),
    frame_path: Option<&std::path::Path>,
) {
    let (x, y, w, h) = box_;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let Some(path) = frame_path else { return };
    let Some(surface) = still_surface(path) else {
        return;
    };
    let _ = cr.save();
    cr.translate(x, y);
    cr.scale(w / surface.width() as f64, h / surface.height() as f64);
    let _ = cr.set_source_surface(&surface, 0.0, 0.0);
    let _ = cr.paint();
    let _ = cr.restore();
}

pub fn paint_playing(cr: &cairo::Context, frame: &Frame, seen: &Observed) {
    if let Some(still) = stop_box(&frame.cut, frame.t, frame.fit) {
        // A stop's still is drawn even when nothing is hidden (§2); a solid outline, since a dash means "unfinished".
        paint_still(cr, still, crate::ui::cut_picture::frame_shown().as_deref());
        draw_box_outline(cr, still, false, [1.0, 1.0, 1.0], 1.0);
    }
    if seen.camera.hf >= fx_zoom::SETTLED.hf {
        return;
    }
    cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
    for band in playing_mask_px(&seen.camera, frame.fit) {
        cr.rectangle(band.0, band.1, band.2, band.3);
    }
    let _ = cr.fill();
}

pub fn raster_surface_for_test(path: &std::path::Path) -> Option<cairo::ImageSurface> {
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_file(path).ok()?;
    raster_surface(&pixbuf)
}

fn svg_box_px(effect: &cut::Fx, fit: (f64, f64)) -> (f64, f64, f64, f64) {
    let (cx, cy) = effect.centre();
    fx_text::Box_ {
        cx,
        cy,
        wf: effect.wf.unwrap_or(fx_svg::MIDDLE.wf),
        hf: effect.hf.unwrap_or(fx_svg::MIDDLE.hf),
    }
    .to_px(fit.0, fit.1)
}

/// Decoded once per file version; otherwise a worker is asked and the window repaints when it lands.
fn still_surface(path: &std::path::Path) -> Option<cairo::ImageSurface> {
    if crate::ui::cut_picture_rows::frame_decoding_allowed() {
        let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_file(path).ok()?;
        return raster_surface(&pixbuf);
    }
    let stamp = std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok());
    let held = CUT_PAGE.with(|CutPage { still, .. }| {
        still
            .borrow()
            .as_ref()
            .filter(|(file, at, _)| file == path && *at == stamp)
            .map(|(_, _, surface)| surface.clone())
    });
    if let Some(surface) = held {
        return surface;
    }
    let key = (path.to_path_buf(), stamp);
    if CUT_PAGE.with(
        |CutPage {
             still_asked: asked, ..
         }| asked.borrow().as_ref() == Some(&key),
    ) {
        return None;
    }
    CUT_PAGE.with(
        |CutPage {
             still_asked: asked, ..
         }| *asked.borrow_mut() = Some(key.clone()),
    );
    let file = path.to_path_buf();
    crate::ui::background::run(
        "still",
        move || {
            gtk::gdk_pixbuf::Pixbuf::from_file(&file)
                .ok()
                .and_then(|pixbuf| raster_pixels(&pixbuf))
        },
        move |pixels| {
            let surface = pixels.and_then(|(bytes, w, h, stride)| {
                cairo::ImageSurface::create_for_data(bytes, cairo::Format::ARgb32, w, h, stride)
                    .ok()
            });
            CUT_PAGE.with(|CutPage { still, .. }| {
                *still.borrow_mut() = Some((key.0.clone(), key.1, surface))
            });
            CUT_PAGE.with(
                |CutPage {
                     still_asked: asked, ..
                 }| {
                    let mut asked = asked.borrow_mut();
                    if asked.as_ref() == Some(&key) {
                        *asked = None;
                    }
                },
            );
            if let Some(window) = crate::ui::window::built_window() {
                gtk::prelude::WidgetExt::queue_draw(&window);
            }
        },
    );
    None
}

fn raster_surface(pixbuf: &gtk::gdk_pixbuf::Pixbuf) -> Option<cairo::ImageSurface> {
    let (pixels, w, h, stride) = raster_pixels(pixbuf)?;
    cairo::ImageSurface::create_for_data(pixels, cairo::Format::ARgb32, w, h, stride).ok()
}

fn raster_pixels(pixbuf: &gtk::gdk_pixbuf::Pixbuf) -> Option<(Vec<u8>, i32, i32, i32)> {
    let (w, h) = (pixbuf.width(), pixbuf.height());
    if w <= 0 || h <= 0 {
        return None;
    }
    let channels = pixbuf.n_channels().max(3) as usize;
    let stride = pixbuf.rowstride() as usize;
    let bytes = pixbuf.read_pixel_bytes();
    let src = &bytes[..];
    let has_alpha = pixbuf.has_alpha();
    let out_stride = (w * 4) as usize;
    let mut pixels = vec![0u8; out_stride * h as usize];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let from = y * stride + x * channels;
            if from + 2 >= src.len() {
                break;
            }
            let (r, g, b) = (src[from] as u32, src[from + 1] as u32, src[from + 2] as u32);
            let a = if has_alpha { src[from + 3] as u32 } else { 255 };
            let word = (b * a / 255) | ((g * a / 255) << 8) | ((r * a / 255) << 16) | (a << 24);
            let at = y * out_stride + x * 4;
            pixels[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    Some((pixels, w, h, out_stride as i32))
}

fn paint_overlay(cr: &cairo::Context, frame: &Frame, index: usize, alpha: f64, outline: bool) {
    if alpha <= 0.0 {
        return;
    }
    let Some(effect) = frame.cut.fx.get(index) else {
        return;
    };
    if !fx_lane::drawn_paused(effect.effect_kind().expect("filtered by paused_scene")) {
        return;
    }
    if effect.effect_kind() == Some(cut::EffectKind::Text) {
        crate::ui::cut_preview_caption::draw(cr, effect, frame.fit, alpha);
        if outline {
            let box_ = crate::ui::cut_preview_caption::box_of(effect, frame.fit);
            draw_box_outline(cr, box_, true, fx_lane::HELD_OUTLINE, alpha);
        }
        return;
    }
    // F3.5 S5: a drawing is its raster; with none (§A.5 failure path) the box is still outlined.
    if effect.effect_kind() == Some(cut::EffectKind::Svg) {
        let box_ = svg_box_px(effect, frame.fit);
        let copy = crate::ui::cut_svg::raster_of(&effect.src);
        if copy.is_none() && !effect.src.trim().is_empty() {
            crate::ui::cut_svg::request_svg_raster(&effect.src);
        }
        let raster = copy.and_then(|file| gtk::gdk_pixbuf::Pixbuf::from_file(file).ok());
        let aspect = raster
            .as_ref()
            .map(|pixbuf| pixbuf.width() as f64 / (pixbuf.height().max(1)) as f64)
            .unwrap_or(0.0);
        let (dx, dy, dw, dh) = fx_svg::fit_inside(box_.2, box_.3, aspect);
        let drawn = (box_.0 + dx, box_.1 + dy, dw, dh);
        if effect.fill {
            // F2.12 S5: a still filling the frame hides the camera: black behind it at its alpha, as the render pads.
            cr.set_source_rgba(0.0, 0.0, 0.0, alpha);
            cr.rectangle(box_.0, box_.1, box_.2, box_.3);
            let _ = cr.fill();
        }
        if let Some(pixbuf) = raster.filter(|_| dw > 0.0 && dh > 0.0) {
            // gdk-pixbuf gives RGBA; cairo wants premultiplied BGRA, so a transparent card stays transparent (§S5).
            if let Some(surface) = raster_surface(&pixbuf) {
                let _ = cr.save();
                cr.translate(drawn.0, drawn.1);
                cr.scale(dw / surface.width() as f64, dh / surface.height() as f64);
                let _ = cr.set_source_surface(&surface, 0.0, 0.0);
                let _ = cr.paint_with_alpha(alpha);
                let _ = cr.restore();
            }
        }
        if outline {
            draw_box_outline(cr, drawn, true, fx_lane::HELD_OUTLINE, alpha);
        }
        return;
    }
    let (width, height) = frame.fit;
    let cx = effect.cx.unwrap_or(0.5);
    let cy = effect.cy.unwrap_or(0.85);
    let box_ = (
        cx * width - width * 0.35,
        cy * height - 12.0,
        width * 0.7,
        24.0,
    );
    cr.set_source_rgba(1.0, 1.0, 1.0, alpha);
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    cr.set_font_size(13.0);
    let words = &effect.text;
    if let Ok(extents) = cr.text_extents(words) {
        if !words.is_empty() {
            cr.move_to(
                box_.0 + box_.2 / 2.0 - extents.width() / 2.0 - extents.x_bearing(),
                box_.1 + 16.0,
            );
            let _ = cr.show_text(words);
        }
    }
    if outline {
        draw_box_outline(cr, box_, true, fx_lane::HELD_OUTLINE, alpha);
    }
}

fn paint_titles(cr: &cairo::Context, frame: &Frame, titles: &[(usize, cut::EffectKind, f64)]) {
    for (index, _kind, alpha) in titles {
        paint_overlay(cr, frame, *index, *alpha, false);
    }
}

fn draw_box_outline(
    cr: &cairo::Context,
    (x, y, w, h): (f64, f64, f64, f64),
    dashed: bool,
    colour: [f64; 3],
    alpha: f64,
) {
    cr.set_source_rgba(colour[0], colour[1], colour[2], alpha);
    cr.set_line_width(fx_lane::RECT_STROKE_PX);
    if dashed {
        cr.set_dash(&[4.0, 3.0], 0.0);
    }
    cr.rectangle(x, y, w, h);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
}
