//! F2.12 / F3.5: a still's size and whether it has real transparency, read off its decoded pixels (an RGBA
//! screenshot whose every pixel is opaque is as opaque as a JPEG).

use std::path::Path;

/// F2.12 S2, F3.5 S1; an `.svg` is a drawing and keeps its own path.
pub const RASTER_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// By extension; a card's `?key=value` tail is not part of the name.
pub fn is_raster(path: &str) -> bool {
    let file = path.split(['?', '#']).next().unwrap_or_default();
    let Some(at) = file.rfind('.') else {
        return false;
    };
    let ext = file[at + 1..].to_lowercase();
    RASTER_EXTENSIONS.contains(&ext.as_str())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Still {
    pub width: i32,
    pub height: i32,
    pub transparent: bool,
}

impl Still {
    pub fn aspect(&self) -> f64 {
        if self.height <= 0 {
            return 0.0;
        }
        f64::from(self.width) / f64::from(self.height)
    }
}

/// `None` when it does not decode; the caller then places it over. Blocking, so the page asks on a worker.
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

/// Off the header alone, without decoding: what an edit asks on the window thread.
pub fn size_of(path: &Path) -> Option<(i32, i32)> {
    let (_, width, height) = gtk4::gdk_pixbuf::Pixbuf::file_info(path)?;
    (width > 0 && height > 0).then_some((width, height))
}

/// Alpha is the last of `channels` bytes; three channels answer false, a short buffer is read as far as it goes.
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
