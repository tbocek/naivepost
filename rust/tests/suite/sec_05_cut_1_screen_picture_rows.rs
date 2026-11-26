//! §05-cut §1 Screen: the picture row lays its grid out from what the folder holds, spaced by the stamp names,
//! each listed frame marking its own cell; compared against the same row painted with no frames.

use std::path::{Path, PathBuf};

use naivepost::cut::Cut;
use naivepost::fx_lane;
use naivepost::snapshot_lane;
use naivepost::ui::cut_tracks;

/// This test binary's own folder: the suite runs files in parallel.
fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("np-cutcuts-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp root created");
    dir
}

/// Decode a PNG through gdk-pixbuf from the file on disk, as a viewer would.
fn decode(path: &Path) -> Decoded {
    let pixbuf = gtk4::gdk_pixbuf::Pixbuf::from_file(path)
        .unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    assert_eq!(
        pixbuf.n_channels(),
        3,
        "cairo's opaque PNG decodes to RGB, alpha dropped"
    );
    // `pixels()`' slice lives only as long as the pixbuf, so it is copied out.
    let bytes = unsafe {
        std::slice::from_raw_parts(
            pixbuf.pixels().as_ptr(),
            (pixbuf.height() * pixbuf.rowstride()) as usize,
        )
    }
    .to_vec();
    let decoded = Decoded {
        bytes,
        stride: pixbuf.rowstride() as usize,
        width: pixbuf.width(),
        height: pixbuf.height(),
    };
    drop(pixbuf);
    decoded
}

struct Decoded {
    bytes: Vec<u8>,
    stride: usize,
    width: i32,
    height: i32,
}

impl Decoded {
    fn pixel(&self, x: i32, y: i32) -> (u32, u32, u32) {
        assert!(
            x < self.width && y < self.height,
            "sample ({x},{y}) fell off a {}x{} shot",
            self.width,
            self.height
        );
        let at = y as usize * self.stride + x as usize * 3;
        (
            self.bytes[at] as u32,
            self.bytes[at + 1] as u32,
            self.bytes[at + 2] as u32,
        )
    }
}

/// Pins the byte order R,G,B on a 1x1 red PNG: every sample below rests on it.
fn pin_channel_order(dir: &Path) {
    let path = dir.join("channel-order.png");
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).expect("a 1x1 surface");
    {
        let cr = cairo::Context::new(&surface).expect("a context");
        cr.set_source_rgb(1.0, 0.0, 0.0);
        let _ = cr.paint();
    }
    let mut file = std::fs::File::create(&path).expect("write the probe");
    surface.write_to_png(&mut file).expect("encode the probe");
    assert_eq!(
        decode(&path).pixel(0, 0),
        (255, 0, 0),
        "the decoded bytes are not R,G,B -- fix `pixel` first"
    );
}

/// The lane's own geometry, asked of the same doors `cut_tracks::paint_at` lays its rows out by.
struct LaneGeo {
    pictures: f64,
}

fn lane_geo(lane_rows: usize) -> LaneGeo {
    let top = naivepost::ui::cut_band_rows::lane_top_px(
        naivepost::cut_trim::RULER_H,
        cut_tracks::SELECTION_BAND_PX,
    );
    LaneGeo {
        pictures: naivepost::ui::cut_band_rows::pictures_top_px(top, lane_rows.max(1) as f64),
    }
}

#[test]
fn sec_05_cut_1_screen_a_listed_frame_marks_its_own_cell() {
    // A flat band shows one colour across its width, so distinct samples along the row mean pictures.
    let dir = temp_root("row-cells");
    pin_channel_order(&dir);
    let cut = snapshot_lane::staged_cut();
    let out = dir.join("row.png");
    crate::common::lane_png(&cut, &dir, &out).expect("the lane paints");
    let shot = decode(&out);
    let bars = fx_lane::lane_layout(&cut.fx);
    let geo = lane_geo(bars.iter().map(|b| b.row).max().unwrap_or(0) + 1);
    // The same row painted with no frames, asked of the painter (an empty lane shifts `pictures_top_px`).
    let bare = Cut {
        fx: Vec::new(),
        ..cut.clone()
    };
    let bare_out = dir.join("bare-row.png");
    crate::common::lane_png(&bare, &dir, &bare_out).expect("the bare lane paints");
    let bare_shot = decode(&bare_out);
    // The film part only: the wave strip owns the bottom of every row (`Rows::wave_top`).
    let film_bottom = geo.pictures + cut_tracks::THUMB_DEFAULT_PX as f64 - cut_tracks::ROW_WAVE_PX;
    let ys: Vec<i32> = ((geo.pictures + 4.0) as i32..film_bottom as i32)
        .step_by(6)
        .collect();
    let mut seen = std::collections::HashSet::new();
    let mut differing = 0usize;
    for x in (0..shot.width).step_by(4) {
        for y in &ys {
            seen.insert(shot.pixel(x, *y));
            if shot.pixel(x, *y) != bare_shot.pixel(x, *y) {
                differing += 1;
            }
        }
    }
    // How much of the row the listed frames can cover, at the lane shot's zoom, from the frames `write_png` staged.
    naivepost::ui::cut_picture::set_snapshot_dir(&dir);
    let paths = naivepost::ui::cut_picture::snapshot_frame_tree()
        .map(|tree| cut_tracks::frame_paths(&tree, "session-tape"))
        .unwrap_or_default();
    let instant = |path: &PathBuf| {
        path.file_name()
            .and_then(|n| n.to_str())
            .and_then(naivepost::clock::read_frame)
            .unwrap_or(0.0)
    };
    let span = paths.last().map(instant).unwrap_or(0.0) - paths.first().map(instant).unwrap_or(0.0);
    let covered = (span * snapshot_lane::PPS).min(shot.width as f64);
    let want = (ys.len() as f64 * covered / 4.0) as usize / 2;
    assert!(
        !paths.is_empty(),
        "the lane shot staged no frames for its own picture row"
    );
    assert!(
        seen.len() > 3,
        "the picture row shows {} distinct colour(s) across its width -- a flat band, not a row of pictures",
        seen.len()
    );
    assert!(
        differing > want,
        "only {differing} sample(s) of the row differ from the same row painted with NO frames listed; the {} \
         listed frames over {:.2} s should mark about {:.0} px of the row",
        paths.len(),
        span,
        covered
    );
    let _ = std::fs::remove_dir_all(&dir);
}
