//! The pieces every snapshot shares: read the ▶ back, paint a widget to PNG, open the log, seed a frame.

use std::path::Path;

use adw::prelude::*;
use glib::translate::ToGlibPtr;
use gtk4 as gtk;

use crate::layout;
use crate::ui;

/// Read back off the widgets, not [`crate::run::controls`], so a missed repaint shows as a wrong face.
pub(crate) fn face_of(window: &adw::ApplicationWindow) -> (String, String, bool) {
    let play = ui::play_button(window).expect("the run bar has a ▶");
    (
        play.icon_name().unwrap_or_default().to_string(),
        play.tooltip_text().unwrap_or_default().to_string(),
        ui::stop_button(window)
            .expect("the run bar has a ⏹")
            .is_sensitive(),
    )
}

pub(crate) fn pump_context(rounds: usize) {
    let context = glib::MainContext::default();
    for _ in 0..rounds {
        while context.pending() {
            context.iteration(false);
        }
    }
}

/// The ▶ at a legible size, on its own top level: in a full window shot the icon is a ~16 px blob.
pub(crate) fn write_face_png(face: &gtk::Button, out: &Path) -> Result<(), String> {
    // A copy: reparenting a widget out of a mapped window leaves it with no render node.
    let glyph = gtk::Button::from_icon_name(face.icon_name().unwrap_or_default().as_str());
    if let Some(tip) = face.tooltip_text() {
        glyph.set_tooltip_text(Some(tip.as_str()));
    }
    for class in face.css_classes() {
        glyph.add_css_class(class.as_str());
    }
    let holder = gtk::Window::new();
    holder.set_default_size(96, 72);
    holder.set_child(Some(&glyph));
    holder.present();
    pump_context(64);
    let result = write_png(glyph.upcast_ref(), out);
    holder.close();
    result
}

/// Through `paint_progress`, the only thing that both expands the expander and fills its body.
pub(crate) fn show_the_log(window: &adw::ApplicationWindow) -> Result<(), String> {
    let progress = ui::progress_bar(window).ok_or("the shell has no progress bar")?;
    let expander = ui::log_expander(window).ok_or("the shell has no log expander")?;
    let view = ui::log_view(window).ok_or("the shell's log has no text view")?;
    let queue = ui::run_queue(window).ok_or("the shell has no run queue")?;
    let status = ui::find_status(window.upcast_ref()).ok_or("the shell has no status line")?;
    ui::window::paint_progress(
        &progress,
        &expander,
        &view,
        &queue.borrow(),
        crate::ui::shell_beats::StatusLine {
            status: &status,
            owned: false,
        },
        true,
    );
    // The open log needs the divider too: a snapshot window is never dragged (`window_shot::opened_px`).
    if let Some(divider) =
        ui::find_source_widget(window, "main-divider").and_then(|w| w.downcast::<gtk::Paned>().ok())
    {
        crate::ui::window_shot::opened_px(&divider);
    }
    Ok(())
}

/// PNG bytes under the `.jpg` name `cut_tracks::frame_paths` lists: gdk-pixbuf decodes by content.
pub(crate) fn seed_snapshot_frame(dir: &std::path::Path, base: &str, second: f64) {
    let Ok(tree) = layout::Tree::new(dir) else {
        return;
    };
    let dir = tree.frames_dir(base);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join(format!("{}.jpg", crate::clock::frame_name(second)));
    // A frame Prepare really extracted is the better picture; write only when absent.
    if path.exists() {
        return;
    }
    let Ok(surface) = cairo::ImageSurface::create(cairo::Format::ARgb32, 160, 90) else {
        return;
    };
    {
        let Ok(cr) = cairo::Context::new(&surface) else {
            return;
        };
        cr.set_source_rgb(0.08, 0.35, 0.6);
        let _ = cr.paint();
    }
    let Ok(mut file) = std::fs::File::create(&path) else {
        return;
    };
    let _ = surface.write_to_png(&mut file);
}

/// §06's preview image shape (960 x 540), so `fit_size` is a no-op and the still's box shows.
pub const STRUCTURED_FRAME_W: i32 = 960;
pub const STRUCTURED_FRAME_H: i32 = 540;
pub const BAND_SKY: (f64, f64, f64) = (0.78, 0.86, 0.94);
pub const BAND_MID: (f64, f64, f64) = (0.42, 0.5, 0.44);
pub const BAND_LOWER: (f64, f64, f64) = (0.12, 0.14, 0.18);
pub const BLOCK_BRIGHT: (f64, f64, f64) = (0.98, 0.82, 0.2);

/// Like [`seed_snapshot_frame`] but banded at [`STRUCTURED_FRAME_W`] x [`STRUCTURED_FRAME_H`]: a stop's still is
/// a fraction of the footage, indistinguishable from the whole over a flat frame.
pub fn seed_structured_frame(
    dir: &std::path::Path,
    base: &str,
    second: f64,
) -> Option<std::path::PathBuf> {
    let tree = layout::Tree::new(dir).ok()?;
    let folder = tree.frames_dir(base);
    std::fs::create_dir_all(&folder).ok()?;
    let path = folder.join(format!("{}.jpg", crate::clock::frame_name(second)));
    // Overwrites the flat 160x90 stand-in: the structure is what makes this frame the still's input.
    let surface = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        STRUCTURED_FRAME_W,
        STRUCTURED_FRAME_H,
    )
    .ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        let (w, h) = (STRUCTURED_FRAME_W as f64, STRUCTURED_FRAME_H as f64);
        for (band, (r, g, b)) in [BAND_SKY, BAND_MID, BAND_LOWER].iter().enumerate() {
            cr.set_source_rgb(*r, *g, *b);
            cr.rectangle(0.0, band as f64 * h / 3.0, w, h / 3.0 + 1.0);
            let _ = cr.fill();
        }
        cr.set_source_rgb(BLOCK_BRIGHT.0, BLOCK_BRIGHT.1, BLOCK_BRIGHT.2);
        cr.rectangle(w * 0.1, h * 0.08, w * 0.22, h * 0.2);
        let _ = cr.fill();
    }
    let mut file = std::fs::File::create(&path).ok()?;
    surface.write_to_png(&mut file).ok()?;
    Some(path)
}

/// Packed width/height; zero means the widget's own size. Shell shots are at §1's minimum even where xvfb
/// allocates a little under it.
static SHOT_SIZE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

pub fn set_shot_size(width: i32, height: i32) {
    // The shift happens on u32: `700 << 16` overflows i32 and makes a wide sidecar 1x1.
    SHOT_SIZE.store(
        (i64::from(u32::try_from(width).unwrap_or(0)) << 16)
            | i64::from(u32::try_from(height).unwrap_or(0)),
        std::sync::atomic::Ordering::SeqCst,
    );
}

pub(crate) fn asked_shot_wh() -> (i32, i32) {
    let packed = SHOT_SIZE.load(std::sync::atomic::Ordering::SeqCst);
    ((packed >> 16) as i32, (packed & 0xffff) as i32)
}

fn shot_size(widget: &gtk::Widget) -> (u32, u32) {
    let packed = SHOT_SIZE.load(std::sync::atomic::Ordering::SeqCst);
    let (width, height) = ((packed >> 16) as i32, (packed & 0xffff) as i32);
    if width > 0 && height > 0 {
        return (width as u32, height as u32);
    }
    (
        u32::try_from(widget.width()).unwrap_or(1).max(1),
        u32::try_from(widget.height()).unwrap_or(1).max(1),
    )
}

/// A widget's top-left in its window's coordinates, in whole pixels: the offset a crop of the render node needs.
pub fn widget_offset(
    window: &adw::ApplicationWindow,
    widget: &gtk::Widget,
) -> Result<(i32, i32), String> {
    let bounds = widget
        .compute_bounds(window.upcast_ref::<gtk::Widget>())
        .ok_or_else(|| format!("{} has no box to crop", widget.widget_name()))?;
    Ok((bounds.x().round() as i32, bounds.y().round() as i32))
}

pub(crate) fn render_surface(
    widget: &gtk::Widget,
    width: i32,
    height: i32,
) -> Result<cairo::ImageSurface, String> {
    let paintable = gtk::WidgetPaintable::new(Some(widget.upcast_ref::<gtk::Widget>()));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, width as f64, height as f64);
    let node = snapshot.to_node().ok_or("widget produced no render node")?;
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)
        .map_err(|err| err.to_string())?;
    let cr = cairo::Context::new(&surface).map_err(|err| err.to_string())?;
    unsafe { gsk::ffi::gsk_render_node_draw(node.as_ref().to_glib_none().0, cr.to_raw_none()) };
    Ok(surface)
}

/// Read from the file's IHDR, not the last size asked (`spec/00-principles` §5).
pub fn png_size(path: &Path) -> (i32, i32) {
    let bytes = std::fs::read(path).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    assert!(
        bytes.len() > 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n",
        "{} is not a PNG",
        path.display()
    );
    let number =
        |at: usize| i32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    assert_eq!(
        &bytes[12..16],
        b"IHDR",
        "{} has no IHDR where a PNG's must be",
        path.display()
    );
    (number(16), number(20))
}

pub(crate) fn write_png(widget: &gtk::Widget, out: &Path) -> Result<(), String> {
    let (width, height) = shot_size(widget);

    let paintable = gtk::WidgetPaintable::new(Some(widget.upcast_ref::<gtk::Widget>()));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, width as f64, height as f64);
    let node = snapshot.to_node().ok_or("window produced no render node")?;

    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width as i32, height as i32)
        .map_err(|err| err.to_string())?;
    {
        let cr = cairo::Context::new(&surface).map_err(|err| err.to_string())?;
        // The one call that paints a render node onto any cairo context; no realized renderer needed.
        unsafe { gsk::ffi::gsk_render_node_draw(node.as_ref().to_glib_none().0, cr.to_raw_none()) };
    }
    let mut file = std::fs::File::create(out).map_err(|err| err.to_string())?;
    surface
        .write_to_png(&mut file)
        .map_err(|err| err.to_string())
}
