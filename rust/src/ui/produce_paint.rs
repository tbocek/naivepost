//! §08-produce#1-screen, numbers **2** and **7**: the draw funcs of the Produce page's plates (bare
//! `gtk::DrawingArea`s with the `.produce-plate` class).

use adw::prelude::*;
use gtk4 as gtk;

use crate::produce_screen;
use crate::project::{TextMark, TitleBox};
use crate::ui::produce_page::ProduceState;
use crate::ui::produce_page_state::{ProducePage, PAGE};

pub type PaintedBox = (f64, f64, f64, f64, String);

/// One box per word mark, plus the title band while it prints, in plate pixels (§1 item 7, §A's marks).
pub fn layout_marks(
    marks: &[TextMark],
    title: &str,
    title_printed: bool,
    band: &TitleBox,
    w: f64,
    h: f64,
) -> Vec<PaintedBox> {
    let mut boxes = Vec::new();
    if title_printed && !title.is_empty() {
        let (x, y, bw, bh) = place(band.cx, band.cy, band.wf, band.hf, w, h);
        boxes.push((x, y, bw, bh, title.to_string()));
    }
    for mark in marks {
        let (x, y, bw, bh) = place(mark.cx, mark.cy, mark.wf, mark.hf, w, h);
        boxes.push((x, y, bw, bh, mark.text.clone()));
    }
    boxes
}

/// Clamped inside the plate: a box hanging off the edge prints nothing.
fn place(cx: f64, cy: f64, wf: f64, hf: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
    let bw = (wf * w).max(1.0);
    let bh = (hf * h).max(1.0);
    let x = (cx * w - bw / 2.0).clamp(0.0, (w - bw).max(0.0));
    let y = (cy * h - bh / 2.0).clamp(0.0, (h - bh).max(0.0));
    (x, y, bw, bh)
}

pub fn place_overlay_box(box_on_picture: gtk::Box, mark: &TextMark) {
    let Some(root) = crate::ui::produce_page::page_root() else {
        return;
    };
    let (Some(holder), Some(plate)) = (
        find_named(&root, "thumbnail-word-boxes"),
        find_named(&root, "thumbnail-picture"),
    ) else {
        return;
    };
    overlay_over_plate(&plate);
    let holder = holder_fixed(&holder);
    let (x, y, w, h) = box_px(mark);
    box_on_picture.set_size_request(w, h);
    holder.put(&box_on_picture, x, y);
}

/// §A's box is a fraction of the picture; the plate's requested size stands in until allocated.
fn box_px(mark: &TextMark) -> (f64, f64, i32, i32) {
    let (wide, high) = plate_px();
    let (px, py, pw, ph) = picture_on_plate(wide, high);
    let (x, y, w, h, _) = layout_marks(
        std::slice::from_ref(mark),
        "",
        false,
        &TitleBox::default(),
        pw,
        ph,
    )
    .pop()
    .unwrap_or((0.0, 0.0, 28.0, 28.0, String::new()));
    (px + x, py + y, w.max(28.0) as i32, h.max(28.0) as i32)
}

/// The plate has its real size only after GTK lays the column out. A move during that allocation would resize
/// inside a resize, so it runs once it is done and is owed until then (`ui::settle`).
pub fn follow_plate(plate: &gtk::DrawingArea) {
    plate.connect_resize(|plate, _, _| {
        let owed = crate::ui::settle::owe("the thumbnail's word boxes on their marks", plate);
        glib::idle_add_local_once(move || {
            let _owed = owed;
            let Some(holder) = word_box_holder() else {
                return;
            };
            let marks = crate::ui::produce_page::read_state().texts;
            let mut child = holder.first_child();
            while let Some(node) = child {
                child = node.next_sibling();
                let index = node
                    .widget_name()
                    .strip_prefix("words-box-")
                    .and_then(|i| i.parse::<usize>().ok());
                if let Some(mark) = index.and_then(|i| marks.get(i)) {
                    let (x, y, w, h) = box_px(mark);
                    node.set_size_request(w, h);
                    holder.move_(&node, x, y);
                }
            }
        });
    });
}

fn find_named(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if node.widget_name() == name {
        return Some(node.clone());
    }
    let mut cursor = node.first_child();
    while let Some(current) = cursor {
        if let Some(found) = find_named(&current, name) {
            return Some(found);
        }
        cursor = current.next_sibling();
    }
    None
}

fn word_box_holder() -> Option<gtk::Fixed> {
    let root = crate::ui::produce_page::page_root()?;
    find_named(&root, "thumbnail-word-boxes").map(|holder| holder_fixed(&holder))
}

pub fn clear_overlay_boxes() {
    if let Some(holder) = word_box_holder() {
        while let Some(child) = holder.first_child() {
            holder.remove(&child);
        }
    }
}

fn holder_fixed(holder: &gtk::Widget) -> gtk::Fixed {
    holder
        .clone()
        .downcast::<gtk::Fixed>()
        .expect("the word-box holder is a Fixed")
}

fn overlay_over_plate(plate: &gtk::Widget) -> gtk::Overlay {
    if let Some(existing) = plate
        .parent()
        .and_then(|p| p.downcast::<gtk::Overlay>().ok())
    {
        return existing;
    }
    panic!("the thumbnail plate is not inside its overlay - build_left_column must wrap it")
}

fn plate_px() -> (f64, f64) {
    // By name from the page's root: `widget_in_root` answers only `gtk::Box`es, and the plate is a `DrawingArea`.
    let plate = crate::ui::produce_page::page_root()
        .and_then(|root| find_named(&root, "thumbnail-picture"));
    match plate {
        Some(widget) if widget.width() > 0 && widget.height() > 0 => {
            (widget.width() as f64, widget.height() as f64)
        }
        _ => (PLATE_W, PLATE_H),
    }
}

const PLATE_W: f64 = 320.0;
const PLATE_H: f64 = 180.0;

/// Called again from `refresh`: `draw_slots` rebuilds the slot widgets, and a new `DrawingArea` has no draw func.
pub fn install(window: &adw::ApplicationWindow) {
    if let Some(area) = plate(window, "thumbnail-picture") {
        area.set_draw_func(move |area, cr, width, height| {
            paint_thumbnail(area, cr, width.max(1) as f64, height.max(1) as f64);
        });
        area.queue_draw();
    }
    for index in 0..crate::produce_screen::MAX_IMAGES {
        let name = format!("image-picture-{index}");
        let Some(area) = plate(window, &name) else {
            continue;
        };
        area.set_draw_func(move |area, cr, width, height| {
            paint_slot(area, cr, width.max(1) as f64, height.max(1) as f64, index);
        });
        area.queue_draw();
    }
}

fn plate(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::DrawingArea> {
    crate::ui::produce_page::widget_in(window, name)?
        .downcast::<gtk::DrawingArea>()
        .ok()
}

fn ground(cr: &cairo::Context, w: f64, h: f64) {
    cr.set_source_rgb(0.16, 0.16, 0.18);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
    cr.rectangle(0.0, 0.0, w, h / 2.0);
    let _ = cr.fill();
}

fn missing(cr: &cairo::Context, w: f64, h: f64) {
    let cell = (w / 8.0).max(6.0);
    let mut row = 0.0;
    while row < h {
        let mut col = 0.0;
        while col < w {
            if ((row / cell) + (col / cell)).rem_euclid(2.0) < 1.0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
                cr.rectangle(col, row, cell.min(w - col), cell.min(h - row));
                let _ = cr.fill();
            }
            col += cell;
        }
        row += cell;
    }
}

enum Photo {
    Painted((f64, f64, f64, f64)),
    Coming,
    Missing,
}

/// Aspect-preserved (the crop box shows the difference in shape), from [`decoded`]'s cache (§03-shell §1).
fn photo_rect(
    area: &gtk::DrawingArea,
    cr: &cairo::Context,
    path: &std::path::Path,
    w: f64,
    h: f64,
) -> Photo {
    if path.as_os_str().is_empty() {
        return Photo::Missing;
    }
    let (surface, wide, high) = match decoded(area, path) {
        Decoded::Ready(surface, wide, high) => (surface, wide.max(1), high.max(1)),
        Decoded::Coming => return Photo::Coming,
        Decoded::Missing => return Photo::Missing,
    };
    let (x, y, _, _) = fit(wide as f64, high as f64, w, h);
    let scale = (w / wide as f64).min(h / high as f64);
    let _ = cr.save();
    cr.translate(x, y);
    if scale != 1.0 {
        cr.scale(scale, scale);
    }
    let _ = cr.set_source_surface(&surface, 0.0, 0.0);
    let painted = cr.paint().is_ok();
    let _ = cr.restore();
    if painted {
        Photo::Painted((x, y, wide as f64 * scale, high as f64 * scale))
    } else {
        Photo::Missing
    }
}

const KEPT_SIDE: i32 = 1280;

pub(crate) type Stamp = (u64, Option<std::time::SystemTime>);

enum Decoded {
    Ready(cairo::ImageSurface, i32, i32),
    Coming,
    Missing,
}

pub(crate) type Held = Option<(cairo::ImageSurface, i32, i32)>;

pub(crate) type SessionFrames = std::rc::Rc<Vec<(f64, std::path::PathBuf)>>;

/// Decoded by a worker, else asked for once ([`Decoded::Coming`]); the file's stamp is a paint's only disk work.
fn decoded(area: &gtk::DrawingArea, path: &std::path::Path) -> Decoded {
    let Ok(meta) = std::fs::metadata(path) else {
        return Decoded::Missing;
    };
    let stamp: Stamp = (meta.len(), meta.modified().ok());
    if let Some((held_at, held)) =
        PAGE.with(|ProducePage { pictures, .. }| pictures.borrow().get(path).cloned())
    {
        if held_at == stamp {
            return match held {
                Some((surface, wide, high)) => Decoded::Ready(surface, wide, high),
                None => Decoded::Missing,
            };
        }
    }
    let asked_now = PAGE.with(|ProducePage { asked, .. }| {
        let mut asked = asked.borrow_mut();
        if asked.get(path) == Some(&stamp) {
            return false;
        }
        asked.insert(path.to_path_buf(), stamp);
        true
    });
    if asked_now {
        // Owed until it lands, so a snapshot waits for the picture rather than shooting the ground.
        let owed = crate::ui::settle::owe("a Produce plate's picture", area);
        let file = path.to_path_buf();
        crate::ui::background::run(
            "produce-plate",
            {
                let file = file.clone();
                move || {
                    gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&file, KEPT_SIDE, KEPT_SIDE, true)
                        .ok()
                        .and_then(|pixbuf| crate::ui::cut_picture_rows::frame_pixels(&pixbuf))
                }
            },
            move |answer| {
                let held = answer.and_then(|(bytes, wide, high)| {
                    surface_of(&bytes, wide, high).map(|surface| (surface, wide, high))
                });
                PAGE.with(|ProducePage { asked, .. }| asked.borrow_mut().remove(&file));
                PAGE.with(|ProducePage { pictures, .. }| {
                    pictures.borrow_mut().insert(file, (stamp, held))
                });
                drop(owed);
                redraw_plates();
            },
        );
    }
    Decoded::Coming
}

fn redraw_plates() {
    let Some(window) = crate::ui::produce_page::held_window() else {
        return;
    };
    if let Some(area) = plate(&window, "thumbnail-picture") {
        area.queue_draw();
    }
    for index in 0..crate::produce_screen::MAX_IMAGES {
        if let Some(area) = plate(&window, &format!("image-picture-{index}")) {
            area.queue_draw();
        }
    }
}

pub fn picture_held_for_test(path: &std::path::Path) -> bool {
    PAGE.with(|ProducePage { pictures, .. }| {
        pictures
            .borrow()
            .get(path)
            .is_some_and(|(_, held)| held.is_some())
    })
}

pub fn paint_slot_for_test(window: &adw::ApplicationWindow, index: usize) -> bool {
    let Some(area) = plate(window, &format!("image-picture-{index}")) else {
        return false;
    };
    let Ok(surface) = cairo::ImageSurface::create(cairo::Format::ARgb32, 320, 180) else {
        return false;
    };
    let Ok(cr) = cairo::Context::new(&surface) else {
        return false;
    };
    let state = crate::ui::produce_page::read_state();
    let path = frame_path(state.frames.get(index));
    matches!(
        photo_rect(&area, &cr, &path, 320.0, 180.0),
        Photo::Painted(_)
    )
}

fn surface_of(bytes: &[u8], wide: i32, high: i32) -> Option<cairo::ImageSurface> {
    // A copy: `create_for_data`'s `data()` came back empty in this cairo version and painted nothing.
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, wide, high).ok()?;
    {
        let mut target = surface.data().ok()?;
        if target.len() < bytes.len() {
            return None;
        }
        target[..bytes.len()].copy_from_slice(bytes);
    }
    surface.status().ok()?;
    Some(surface)
}

fn draw_words(cr: &cairo::Context, boxes: &[PaintedBox]) {
    for (x, y, bw, bh, text) in boxes {
        cr.set_line_width(2.0);
        cr.set_dash(&[6.0, 4.0], 0.0);
        cr.set_source_rgb(0.54, 0.37, 0.82);
        cr.rectangle(*x, *y, *bw, *bh);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
        if text.is_empty() {
            continue;
        }
        crate::produce_upload_print::draw_thumbnail_words(cr, text, *x, *y, *bw, *bh);
    }
}

pub fn title_band() -> TitleBox {
    // A title being dragged is painted where the pointer has it; then the page's own box; then the record's.
    if let Some((crate::ui::produce_words_press::Hold::Title, dragged)) =
        crate::ui::produce_words_press::dragging()
    {
        return dragged;
    }
    if let Some(held) = crate::ui::produce_page::read_state().title_box {
        return held;
    }
    crate::layout::Tree::new(session_dir())
        .ok()
        .and_then(|tree| crate::publish::load(&tree).ok())
        .and_then(|record| record.title_box)
        .unwrap_or_default()
}

fn texts_now(texts: &[crate::project::TextMark]) -> Vec<crate::project::TextMark> {
    let mut out = texts.to_vec();
    if let Some((crate::ui::produce_words_press::Hold::Mark(index), dragged)) =
        crate::ui::produce_words_press::dragging()
    {
        if let Some(mark) = out.get_mut(index) {
            mark.cx = dragged.cx;
            mark.cy = dragged.cy;
            mark.wf = dragged.wf;
            mark.hf = dragged.hf;
        }
    }
    out
}

/// The video-shape rectangle the thumbnail keeps, centred on §10's `publish.crop`, laid over the frame (not the
/// slot's letterbox).
fn draw_crop(cr: &cairo::Context, state: &ProduceState, picture: (f64, f64, f64, f64)) {
    if !produce_screen::shows_crop_box(state.base_shape, state.video_shape) {
        return;
    }
    let (left, top, w, h) = picture;
    let (vw, vh) = (state.video_shape.0 as f64, state.video_shape.1 as f64);
    let scale = (w / vw).min(h / vh);
    let bw = vw * scale;
    let bh = vh * scale;
    // §A S8: the crop centre is read from the record (§10's fractions of the frame), not guessed.
    let tree = crate::layout::Tree::new(session_dir()).ok();
    let crop = match tree.as_ref().map(crate::publish::load) {
        Some(Ok(record)) => (record.crop.x, record.crop.y),
        Some(Err(err)) => {
            eprintln!("produce plate: {err}");
            (0.5, 0.5)
        }
        None => (0.5, 0.5),
    };
    let centre_x = left + crop.0.clamp(0.0, 1.0) * (w - bw).max(0.0);
    let centre_y = top + crop.1.clamp(0.0, 1.0) * (h - bh).max(0.0);
    cr.set_line_width(2.0);
    cr.set_source_rgba(0.82, 0.64, 0.08, 0.2);
    cr.rectangle(centre_x, centre_y, bw, bh);
    let _ = cr.fill();
    cr.set_source_rgb(0.82, 0.64, 0.08);
    cr.rectangle(centre_x, centre_y, bw, bh);
    let _ = cr.stroke();
}

fn fit(wide: f64, high: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
    let scale = (w / wide.max(1.0)).min(h / high.max(1.0));
    let (pw, ph) = (wide * scale, high * scale);
    (((w - pw) / 2.0).max(0.0), ((h - ph) / 2.0).max(0.0), pw, ph)
}

/// The drawn `thumbnail-plain.png` with the marks printed here (`true`), else the printed `thumbnail.png`, else
/// nothing. Never the image row's base: that is what the model edits.
fn thumbnail_shown() -> Option<(std::path::PathBuf, bool)> {
    let tree = crate::layout::Tree::new(session_dir()).ok()?;
    let plain = tree.thumbnail_plain_png();
    if plain.is_file() {
        return Some((plain, true));
    }
    let printed = tree.thumbnail_png();
    printed.is_file().then_some((printed, false))
}

/// `(x, y, width, height)`: word marks are fractions of the picture (§A), so paint, boxes and drag measure from it.
pub fn picture_on_plate(w: f64, h: f64) -> (f64, f64, f64, f64) {
    thumbnail_shown()
        .and_then(|(path, _)| gtk::gdk_pixbuf::Pixbuf::file_info(&path))
        .map_or((0.0, 0.0, w, h), |(_, wide, high)| {
            fit(f64::from(wide), f64::from(high), w, h)
        })
}

fn paint_thumbnail(area: &gtk::DrawingArea, cr: &cairo::Context, w: f64, h: f64) {
    let state = crate::ui::produce_page::read_state();
    ground(cr, w, h);
    let shown = thumbnail_shown();
    let photo = match shown.as_ref() {
        Some((path, _)) => photo_rect(area, cr, path, w, h),
        None => Photo::Missing,
    };
    let rect = match photo {
        Photo::Painted(rect) => Some(rect),
        Photo::Coming => None,
        Photo::Missing => {
            missing(cr, w, h);
            None
        }
    };
    // No crop box: the thumbnail is already the video's shape. A printed `thumbnail.png` already has its words.
    let Some((x, y, pw, ph)) = rect.filter(|_| shown.as_ref().is_some_and(|(_, live)| *live))
    else {
        return;
    };
    let _ = cr.save();
    cr.translate(x, y);
    draw_words(
        cr,
        &layout_marks(
            &texts_now(&state.texts),
            &state.thumb_title,
            state.title_seeded,
            &title_band(),
            pw,
            ph,
        ),
    );
    let _ = cr.restore();
}

fn paint_slot(area: &gtk::DrawingArea, cr: &cairo::Context, w: f64, h: f64, index: usize) {
    let state = crate::ui::produce_page::read_state();
    ground(cr, w, h);
    let path = frame_path(state.frames.get(index));
    let photo = photo_rect(area, cr, &path, w, h);
    PAGE.with(
        |ProducePage {
             slot_shown: shown, ..
         }| {
            shown.borrow_mut().insert(
                index,
                matches!(photo, Photo::Painted(_)).then(|| path.clone()),
            )
        },
    );
    match photo {
        Photo::Painted(picture) if index == 0 => draw_crop(cr, &state, picture),
        Photo::Painted(_) | Photo::Coming => {}
        Photo::Missing => missing(cr, w, h),
    }
}

pub fn slot_shown_for_test(index: usize) -> Option<std::path::PathBuf> {
    PAGE.with(
        |ProducePage {
             slot_shown: shown, ..
         }| shown.borrow().get(&index).cloned().flatten(),
    )
}

/// A `frame:<seconds>` entry is the extracted frame nearest that second
/// ([`crate::produce_upload_media::entry_file`]); otherwise a path. Unresolvable answers a path that cannot exist.
fn frame_path(entry: Option<&String>) -> std::path::PathBuf {
    let Some(stored) = entry else {
        return std::path::PathBuf::new();
    };
    let dir = session_dir();
    if crate::produce_details::frame_line(stored).is_none() {
        return crate::layout::resolve(&dir, &dir, stored);
    }
    let Ok(tree) = crate::layout::Tree::new(&dir) else {
        return std::path::PathBuf::new();
    };
    session_frames(&tree)
        .and_then(|frames| crate::produce_upload_media::entry_file(&tree, stored, &frames))
        .unwrap_or_default()
}

fn session_frames(tree: &crate::layout::Tree) -> Option<SessionFrames> {
    let stems = crate::ui::produce_press_wiring::frame_source_stems();
    // Each folder's stamp says whether the frames can have changed: walking them all per paint took 65 ms.
    let stamps = crate::ui::cut_picture_cache::folder_stamps(tree, &stems);
    let cut = crate::ui::window_preview::newest_review_cut();
    let cameras_now = scene_cameras(&cut);
    let held = PAGE.with(|ProducePage { session_frames, .. }| session_frames.borrow().clone());
    if let Some((at, shown_from, frames)) = held {
        if at == stamps && shown_from == cameras_now {
            return Some(frames);
        }
    }
    let project = crate::ui::window::live_project();
    let names: Vec<&str> = project
        .sources
        .iter()
        .map(|source| source.clock_name())
        .collect();
    let zero = crate::clock::clock(&names).zero;
    let mut cameras: Vec<(String, Vec<(f64, std::path::PathBuf)>)> = Vec::new();
    let mut complete = true;
    for stem in &stems {
        let Some(paths) = crate::ui::cut_picture_cache::frames_or_coming(tree, stem) else {
            complete = false;
            continue;
        };
        let mut frames = Vec::new();
        for path in paths {
            let Some(name) = path.file_stem().and_then(|n| n.to_str()) else {
                continue;
            };
            if let Some(seconds) = crate::clock::frame_session_seconds(name, zero) {
                frames.push((seconds, path));
            }
        }
        frames.sort_by(|a, b| a.0.total_cmp(&b.0));
        cameras.push((stem.clone(), frames));
    }
    if !complete {
        return None;
    }
    let frames = crate::produce_upload_media::shown_frames(&cut, &cameras);
    let frames: SessionFrames = std::rc::Rc::new(frames);
    PAGE.with(|ProducePage { session_frames, .. }| {
        *session_frames.borrow_mut() = Some((stamps, cameras_now, frames.clone()))
    });
    Some(frames)
}

fn scene_cameras(cut: &crate::cut::Cut) -> String {
    let mut key: String = cut
        .segs
        .iter()
        .filter(|seg| !seg.is_insert())
        .map(|seg| format!("{}-{}@{};", seg.s, seg.e, seg.cam))
        .collect();
    let mut pins: Vec<_> = cut.rows.iter().collect();
    pins.sort();
    key.push_str(&format!("{pins:?}"));
    key
}

pub fn repaint_plates() {
    if let Some(window) = crate::ui::produce_page::held_window() {
        install(&window);
    }
}

fn session_dir() -> std::path::PathBuf {
    open_project()
        .or_else(crate::startup::open_dir_if_set)
        .unwrap_or_else(crate::startup::open_dir)
}

fn open_project() -> Option<std::path::PathBuf> {
    PAGE.with(
        |ProducePage {
             open_project: slot, ..
         }| slot.borrow().clone(),
    )
}

pub fn note_open_project(dir: &std::path::Path) {
    PAGE.with(
        |ProducePage {
             open_project: slot, ..
         }| *slot.borrow_mut() = Some(dir.to_path_buf()),
    );
}
