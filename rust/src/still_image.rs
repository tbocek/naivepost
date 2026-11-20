//! F2.12 / F3.5 (2026-11-19): what a still picture is made of, read off its decoded pixels: its size and whether it
//! has REAL transparency. A file with an alpha channel whose every pixel is opaque (a screenshot saved as RGBA) is
//! as opaque as a JPEG, so the pixel format alone is never the answer. Decoding is gdk-pixbuf's; the scan is
//! [`any_see_through`], a plain function over the bytes so it is testable without a file.

use std::path::Path;

/// The raster kinds a still picture comes as (F2.12 S2, F3.5 S1). An `.svg` is a drawing and keeps its own path.
pub const RASTER_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// Whether `path` names a raster picture by its extension (a card's `?key=value` tail is not part of the name).
pub fn is_raster(path: &str) -> bool {
    let file = path.split(['?', '#']).next().unwrap_or_default();
    let Some(at) = file.rfind('.') else {
        return false;
    };
    let ext = file[at + 1..].to_lowercase();
    RASTER_EXTENSIONS.contains(&ext.as_str())
}

/// One decoded still: its size in pixels and whether any pixel lets what is under it show through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Still {
    pub width: i32,
    pub height: i32,
    pub transparent: bool,
}

impl Still {
    /// Width over height; 0 for a picture with no height.
    pub fn aspect(&self) -> f64 {
        if self.height <= 0 {
            return 0.0;
        }
        f64::from(self.width) / f64::from(self.height)
    }
}

/// Decode `path` and read it. `None` when it does not decode (a format this machine has no loader for, a broken
/// file): the caller treats that as opaque, which places it OVER, the reading that hides nothing it cannot see.
/// Blocking — a 4K picture takes a tenth of a second — so the page asks it on a worker (03 §1).
pub fn read(path: &Path) -> Option<Still> {
    let pixbuf = gtk4::gdk_pixbuf::Pixbuf::from_file(path).ok()?;
    let (width, height) = (pixbuf.width(), pixbuf.height());
    if width <= 0 || height <= 0 {
        return None;
    }
    let transparent = pixbuf.has_alpha() && {
        let bytes = pixbuf.read_pixel_bytes();
        any_see_through(
            &bytes,
            width as usize,
            height as usize,
            pixbuf.rowstride() as usize,
            pixbuf.n_channels() as usize,
        )
    };
    Some(Still {
        width,
        height,
        transparent,
    })
}

/// A picture's size off its header alone, without decoding it: what an edit asks on the window thread.
pub fn size_of(path: &Path) -> Option<(i32, i32)> {
    let (_, width, height) = gtk4::gdk_pixbuf::Pixbuf::file_info(path)?;
    (width > 0 && height > 0).then_some((width, height))
}

/// Whether any pixel of an RGBA buffer (alpha the last of `channels` bytes) has alpha under 255. A buffer of three
/// channels has no alpha and answers false; a short buffer is read as far as it goes.
pub fn any_see_through(
    bytes: &[u8],
    width: usize,
    height: usize,
    rowstride: usize,
    channels: usize,
) -> bool {
    if channels < 4 {
        return false;
    }
    (0..height).any(|y| {
        let row = y * rowstride;
        (0..width).any(|x| {
            bytes
                .get(row + x * channels + channels - 1)
                .is_some_and(|alpha| *alpha < 255)
        })
    })
}
