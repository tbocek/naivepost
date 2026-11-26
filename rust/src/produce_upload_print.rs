//! F5.6 S7: printing the words onto the picture locally with cairo (no model, no GPU; decision 34).

use std::path::Path;

use crate::project::{TextMark, TitleBox};

/// Marked texts then the title band, in one pass so a reprint never overprints; boxes are fractions of the picture.
pub fn print_words(
    png_in: &Path,
    png_out: &Path,
    texts: &[TextMark],
    title: &str,
    band: &TitleBox,
) -> Result<(), String> {
    let surface = read_png(png_in)?;
    let (wide, high) = (f64::from(surface.width()), f64::from(surface.height()));
    if wide <= 0.0 || high <= 0.0 {
        return Err(format!("{} has no pixels", png_in.display()));
    }
    {
        let context = cairo::Context::new(&surface).map_err(|why| format!("{why}"))?;
        for text in texts.iter().filter(|t| !t.text.trim().is_empty()) {
            let (x, y, w, h) = box_px(text.cx, text.cy, text.wf, text.hf, wide, high);
            draw_thumbnail_words(&context, &text.text, x, y, w, h);
        }
        if !title.trim().is_empty() {
            let (x, y, w, h) = box_px(band.cx, band.cy, band.wf, band.hf, wide, high);
            draw_thumbnail_words(&context, title.trim(), x, y, w, h);
        }
    }
    write_png(&surface, png_out)
}

fn box_px(cx: f64, cy: f64, wf: f64, hf: f64, wide: f64, high: f64) -> (f64, f64, f64, f64) {
    crate::fx_text::Box_ { cx, cy, wf, hf }.to_px(wide, high)
}

/// The lettering of a Text effect; the edge copies form ONE group composited once at [`crate::fx_text::EDGE_ALPHA`],
/// else overlaps compound. Edge then fill over all lines, so a descender never lands on the next line's edge.
pub fn draw_text_box(cr: &cairo::Context, text: &str, x: f64, y: f64, w: f64, h: f64, alpha: f64) {
    let (size, lines) = crate::fx_text::fit(text, w, h);
    draw_lines(cr, &lines, size, x, y, w, h, alpha);
}

/// The Text effect's lettering, brought down until the widest line, measured in the font, fits the box with its edge
/// ([`crate::fx_text::fit`]'s average letter lets bold capitals run off the picture).
pub fn draw_thumbnail_words(cr: &cairo::Context, text: &str, x: f64, y: f64, w: f64, h: f64) {
    let (size, lines) = crate::fx_text::fit(text, w, h);
    if size <= 0.0 || lines.is_empty() {
        return;
    }
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(size);
    let widest = lines
        .iter()
        .filter_map(|line| cr.text_extents(line).ok())
        .map(|extents| extents.x_advance())
        .fold(0.0, f64::max);
    let room = w - 2.0 * crate::fx_text::edge_radius(size);
    let size = if widest > room && widest > 0.0 {
        size * room / widest
    } else {
        size
    };
    draw_lines(cr, &lines, size, x, y, w, h, 1.0);
}

#[allow(clippy::too_many_arguments)]
fn draw_lines(
    cr: &cairo::Context,
    lines: &[String],
    size: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    alpha: f64,
) {
    if size <= 0.0 || lines.is_empty() || alpha <= 0.01 {
        return;
    }
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(size);
    let base = crate::fx_text::baselines(y, h, size, lines.len());
    let mid = x + w / 2.0;
    let d = crate::fx_text::edge_radius(size);
    let left = |line: &str| match cr.text_extents(line) {
        Ok(extents) => mid - extents.x_advance() / 2.0,
        Err(_) => x,
    };
    cr.push_group();
    cr.set_source_rgb(0.0, 0.0, 0.0);
    for (line, &baseline) in lines.iter().zip(base.iter()) {
        if line.trim().is_empty() {
            continue;
        }
        let at = left(line);
        for step in 0..crate::fx_text::EDGE_STEPS {
            let angle = std::f64::consts::TAU * step as f64 / crate::fx_text::EDGE_STEPS as f64;
            cr.move_to(at + d * angle.cos(), baseline + d * angle.sin());
            let _ = cr.show_text(line);
        }
    }
    if cr.pop_group_to_source().is_ok() {
        let _ = cr.paint_with_alpha(crate::fx_text::EDGE_ALPHA * alpha);
    }
    cr.set_source_rgba(1.0, 1.0, 1.0, alpha);
    for (line, &baseline) in lines.iter().zip(base.iter()) {
        if line.trim().is_empty() {
            continue;
        }
        cr.move_to(left(line), baseline);
        let _ = cr.show_text(line);
    }
}

fn read_png(path: &Path) -> Result<cairo::ImageSurface, String> {
    let file = std::fs::File::open(path).map_err(|why| format!("{}: {why}", path.display()))?;
    cairo::ImageSurface::create_from_png(&mut std::io::BufReader::new(file))
        .map_err(|why| format!("{}: {why}", path.display()))
}

fn write_png(surface: &cairo::ImageSurface, path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    }
    let file = std::fs::File::create(path).map_err(|why| format!("{}: {why}", path.display()))?;
    let mut writer = std::io::BufWriter::new(file);
    surface
        .write_to_png(&mut writer)
        .map_err(|why| format!("{}: {why}", path.display()))
}

pub fn flat_png_for_test(path: &Path, wide: u32, high: u32, shade: f64) -> Result<(), String> {
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, wide as i32, high as i32)
        .map_err(|why| format!("{why}"))?;
    {
        let context = cairo::Context::new(&surface).map_err(|why| format!("{why}"))?;
        context.set_source_rgb(shade, shade, shade);
        let _ = context.paint();
    }
    write_png(&surface, path)
}

pub fn png_shape_for_test(path: &Path) -> Option<(u32, u32)> {
    let surface = read_png(path).ok()?;
    Some((
        surface.width().max(0) as u32,
        surface.height().max(0) as u32,
    ))
}
