// §06-effects §2 S2: the files the spec's three pictures are compared against, painted by the snapshot's own
// painters and read back off disk, every expected colour computed from the painter's doors. No GTK app.

use std::path::{Path, PathBuf};

use naivepost::cut::{Cut, EffectKind, Fx, Seg};
use naivepost::fx_lane;
use naivepost::snapshot_face;
use naivepost::snapshot_lane;
use naivepost::snapshot_preview_frame;

/// This test binary's own folder — never a fixed path, since the suite runs files in parallel.
fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("np-s06e2shot-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp root created");
    dir
}

/// Decode a PNG through gdk-pixbuf from the file on disk; the probe file's red pixel pins the R,G,B order.
fn decode(path: &Path) -> (Vec<u8>, usize, i32, i32) {
    let pixbuf = gtk4::gdk_pixbuf::Pixbuf::from_file(path)
        .unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    assert_eq!(
        pixbuf.n_channels(),
        3,
        "cairo's opaque PNG decodes to RGB, alpha dropped"
    );
    assert!(!pixbuf.has_alpha(), "and any alpha it carried is gone");
    // `pixels()`' slice lives only as long as the pixbuf, so it is copied out.
    let bytes = unsafe {
        std::slice::from_raw_parts(
            pixbuf.pixels().as_ptr(),
            (pixbuf.height() * pixbuf.rowstride()) as usize,
        )
    }
    .to_vec();
    let (width, height, stride) = (pixbuf.width(), pixbuf.height(), pixbuf.rowstride() as usize);
    drop(pixbuf);
    if path.file_name().is_some_and(|name| name == PROBE_FILE) {
        let first = (0..3).map(|i| bytes[i]).collect::<Vec<_>>();
        assert_eq!(
            first,
            vec![255, 0, 0],
            "the decoded bytes are not R,G,B -- fix `pixel` before trusting a colour"
        );
    }
    (bytes, stride, width, height)
}

/// The scratch file the byte-order assertion reads.
const PROBE_FILE: &str = "channel-order.png";

fn write_red_probe(dir: &Path) -> PathBuf {
    let path = dir.join(PROBE_FILE);
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).expect("a 1x1 surface");
    {
        let cr = cairo::Context::new(&surface).expect("a context");
        cr.set_source_rgb(1.0, 0.0, 0.0);
        cr.paint().expect("paint red");
    }
    let mut file = std::fs::File::create(&path).expect("write the probe");
    surface.write_to_png(&mut file).expect("encode the probe");
    path
}

/// The RGB at `(x, y)` as gdk-pixbuf stored it, 3 bytes a pixel: a decoded PNG is straight R,G,B, not cairo's
/// premultiplied BGRA.
fn pixel(bytes: &[u8], stride: usize, x: i32, y: i32) -> (u32, u32, u32) {
    let at = y as usize * stride + x as usize * 3;
    (bytes[at] as u32, bytes[at + 1] as u32, bytes[at + 2] as u32)
}

fn near(a: (u32, u32, u32), b: (u32, u32, u32), within: u32) -> bool {
    let one = |t: (u32, u32, u32)| [t.0, t.1, t.2];
    let (x, y) = (one(a), one(b));
    (0..3).all(|i| x[i].abs_diff(y[i]) <= within)
}

/// `colour` at `alpha` over `onto`, rounded to bytes: the composite every assert compares against.
fn over(colour: (f64, f64, f64), alpha: f64, onto: (f64, f64, f64)) -> (u32, u32, u32) {
    let mix = |c: f64, o: f64| ((c * alpha + o * (1.0 - alpha)) * 255.0).round() as u32;
    (
        mix(colour.0, onto.0),
        mix(colour.1, onto.1),
        mix(colour.2, onto.2),
    )
}

/// A second past the last staged bar whose lane pixel is bare ground, asked of the layout.
fn clear_second(cut: &Cut, painted_width: i32) -> f64 {
    let last = cut
        .fx
        .iter()
        .map(|effect| effect.spans().1)
        .fold(0.0_f64, f64::max);
    let after = last + 1.0;
    assert!(
        after * snapshot_lane::PPS < painted_width as f64,
        "the sample must sit inside the painted tape"
    );
    after
}

/// The lane's geometry from the painter's doors: ruler, selection band, one row per overlapping group.
struct LaneGeo {
    top: f64,
    row_h: f64,
}

fn lane_geo() -> LaneGeo {
    LaneGeo {
        top: naivepost::ui::cut_band_rows::lane_top_px(
            naivepost::cut_trim::RULER_H,
            naivepost::ui::cut_tracks::SELECTION_BAND_PX,
        ),
        row_h: fx_lane::lane_height_px(1),
    }
}

/// A bar's bare wash: mid-span from `band_span_px` (folds make `t * pps` wrong), a few px under the row's top,
/// since the centre line carries the glyph and caption.
fn bar_sample(
    scene: &naivepost::ui::cut_tracks::Scene,
    cut: &Cut,
    index: usize,
    row: usize,
) -> (i32, i32) {
    let geo = lane_geo();
    let (from, to) = cut.fx[index].spans();
    let (x0, width) = naivepost::ui::cut_tracks::band_span_px(scene, from, to);
    (
        (x0 + width / 2.0) as i32,
        (geo.top + row as f64 * geo.row_h + 4.0) as i32,
    )
}

/// §2's paused half, "rect stroked white WITH A PLATE": the debt sentence (`fx_lane::plate_debt_at`,
/// `plate_shown`) painted on the artifact.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_frame_file_carries_the_debt_plate() {
    let dir = temp_root("plate").join("session.naivepost");
    std::fs::create_dir_all(&dir).expect("project folder");
    let t = 30.0;
    let frame = snapshot_face::seed_structured_frame(&dir, "session-tape", t)
        .expect("a staged frame is written");
    // A ×0.5 speed whose sound runs to the scene's end, started 4 s before the line, owes a debt worth a line;
    // the zoom beside it leaves a surround to dim.
    let cut = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 300.0,
            cam: 0,
            ..Default::default()
        }],
        fx: vec![
            Fx {
                kind: "zoom".to_string(),
                t: t - 4.0,
                dur: 12.0,
                trans: 0.0,
                tout: 0.0,
                cx: Some(0.3),
                cy: Some(0.35),
                hf: Some(0.5),
                ..Default::default()
            },
            Fx {
                kind: "speed".to_string(),
                t: t - 4.0,
                dur: 8.0,
                trans: 0.0,
                tout: 0.0,
                rate: 0.5,
                snd: "scene".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let out = dir.join("plate.png");
    let said = snapshot_preview_frame::write_png(&cut, t, Some(&frame), false, &out)
        .expect("the frame paints");
    // The words from the painter's doors, at the room the shot's painter passes (`FRAME_W`).
    let want = fx_lane::plate_for(
        fx_lane::plate_debt_at(&cut.fx, t),
        fx_lane::room_px(960.0, 0.0),
    )
    .expect("this second owes a debt wide enough for a plate");
    assert!(
        said.contains(&want),
        "the shot's log does not name the plate {want}: {said}"
    );
    let (bytes, stride, width, height) = decode(&out);
    let fit = naivepost::ui::cut_preview_frame::fit_size(
        snapshot_face::STRUCTURED_FRAME_W as f64,
        snapshot_face::STRUCTURED_FRAME_H as f64,
        snapshot_face::STRUCTURED_FRAME_W as f64,
        snapshot_face::STRUCTURED_FRAME_H as f64,
    );
    let camera = naivepost::fx_zoom::camera_at(&cut.fx, t);
    let (rx, ry, rw, rh) = naivepost::ui::cut_preview_frame::camera_rect_px(&camera, fit);
    // Dark ground and white words at the rect's centre row: the dim outside is dark too but has no letters.
    let cy = (ry + rh / 2.0) as i32;
    let dark = |x: i32, y: i32| {
        let (r, g, b) = pixel(&bytes, stride, x, y);
        r < 40 && g < 40 && b < 40
    };
    let white = |x: i32, y: i32| {
        let (r, g, b) = pixel(&bytes, stride, x, y);
        r > 235 && g > 235 && b > 235
    };
    let band = (rx as i32 + 4)..(rx as i32 + rw as i32 - 4);
    let dark_cols = band.clone().filter(|x| dark(*x, cy)).count();
    let white_cols = band.clone().filter(|x| white(*x, cy)).count();
    assert!(
        dark_cols > 60 && white_cols > 10,
        "no plated sentence across the stroked rect's middle row (y={cy}) of a {width}x{height} file: \
         {dark_cols} dark column(s), {white_cols} white column(s) -- §2 pairs the plate with the rect"
    );
}

/// The cut with only effect `keep` left, painted and decoded, so a neighbour's wash cannot touch the assert.
fn alone_shot(cut: &Cut, dir: &Path, keep: usize, tag: &str) -> (Vec<u8>, usize) {
    let only = Cut {
        fx: vec![cut.fx[keep].clone()],
        ..cut.clone()
    };
    let out = dir.join(format!("only-{tag}.png"));
    crate::common::lane_png(&only, dir, &out).expect("one bar paints");
    let (bytes, stride, _, _) = decode(&out);
    (bytes, stride)
}

/// The band's backdrop for every x: the same scene painted with no effects, read at the lane row.
fn painted_grounds(cut: &Cut, dir: &Path, width: i32) -> Vec<(u32, u32, u32)> {
    let bare = Cut {
        fx: Vec::new(),
        ..cut.clone()
    };
    let out = dir.join("bare-lane.png");
    crate::common::lane_png(&bare, dir, &out).expect("the empty lane paints");
    let (bytes, stride, _, height) = decode(&out);
    let geo = lane_geo();
    assert!(height > 60, "the empty lane still costs its rows");
    let y = (geo.top + geo.row_h / 2.0) as i32;
    (0..width).map(|x| pixel(&bytes, stride, x, y)).collect()
}

/// A ground back in 0..1 for [`over`].
fn ground_to_f64(ground: (u32, u32, u32)) -> (f64, f64, f64) {
    let one = |c: u32| c as f64 / 255.0;
    (one(ground.0), one(ground.1), one(ground.2))
}

/// `snapshot_lane`'s scene rebuilt (one take, no thumbnails, origin 0), so a check can ask where an effect lands.
fn probe_scene(cut: &Cut, width: i32) -> naivepost::ui::cut_tracks::Scene {
    naivepost::ui::cut_tracks::Scene {
        pps: snapshot_lane::PPS,
        origin: 0.0,
        segs: if cut.segs.is_empty() {
            vec![Seg {
                s: 0.0,
                e: width as f64 / snapshot_lane::PPS,
                cam: 0,
                ..Default::default()
            }]
        } else {
            cut.segs.clone()
        },
        fx: Vec::new(),
        recordings: vec![naivepost::timeline::Recording {
            base: "session-tape".into(),
            start: 0.0,
            end: 400.0,
        }],
        recording_rows: Vec::new(),
        marks: Default::default(),
        folds: Vec::new(),
        selection: None,
        watched_row: None,
        row_count: 1,
        shift: Default::default(),
        thumbs: Vec::new(),
        line: 0.0,
    }
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_lane_shot_is_the_lane_the_spec_pictures() {
    // Two doors claiming one screen would paint two subjects into one name, so disjointness is the property.
    assert!(
        snapshot_lane::is_lane_subject("06-lane"),
        "§2's first picture IS the lane"
    );
    assert!(
        snapshot_preview_frame::is_frame_subject("06-preview"),
        "and its second IS the framed preview"
    );
    for other in ["06-effect-menu", "06-preview", "05-cut", "03-window"] {
        assert!(
            !snapshot_lane::is_lane_subject(other),
            "{other}'s picture is not the lane"
        );
    }
    for other in ["06-lane", "05-cut", "03-window"] {
        assert!(
            !snapshot_preview_frame::is_frame_subject(other),
            "{other}'s picture is not the frame"
        );
    }
    for screen in [
        "06-lane",
        "06-preview",
        "06-effect-menu",
        "05-cut",
        "03-window",
    ] {
        let claimed = [
            snapshot_lane::is_lane_subject(screen),
            snapshot_preview_frame::is_frame_subject(screen),
            naivepost::snapshot_effect_menu::is_menu_subject(screen),
        ]
        .iter()
        .filter(|takes| **takes)
        .count();
        assert!(
            claimed <= 1,
            "{screen} claims {claimed} subjects at once -- the shot could not pick one"
        );
    }
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_renamed_lane_file_keeps_the_page_shot_beside_it(
) {
    // `snapshot::run`'s naming rule: a subject taking `<name>.png` pushes the page to `<name>-page.png`; the
    // Effect menu's shot is its page (§06 answer 3(b)).
    for subject in ["06-lane", "06-preview"] {
        assert!(
            naivepost::snapshot_subjects::subject_takes_the_name(subject),
            "{subject}'s subject must hold the asked filename"
        );
    }
    assert!(
        !naivepost::snapshot_subjects::subject_takes_the_name("06-effect-menu"),
        "the menu is painted over the page now, so the page keeps its asked filename"
    );
    assert_eq!(
        naivepost::snapshot_subjects::subject_sidecar("06-lane"),
        Some("lane-shot"),
        "the lane is staged under `-lane-shot.png` and renamed from there"
    );
    assert_eq!(
        naivepost::snapshot_subjects::subject_sidecar("06-preview"),
        Some("frame"),
        "and the frame under `-frame.png`"
    );
    assert_eq!(
        naivepost::snapshot_subjects::subject_sidecar("06-effect-menu"),
        None,
        "the menu has no sidecar to rename: it is painted onto the page shot itself"
    );
    for ordinary in ["05-cut", "03-window", "07-narrate"] {
        assert!(
            !naivepost::snapshot_subjects::subject_takes_the_name(ordinary),
            "{ordinary} is a picture OF THE PAGE, so the window keeps its asked name"
        );
        assert_eq!(
            naivepost::snapshot_subjects::subject_sidecar(ordinary),
            None
        );
    }
    let asked = Path::new("shots").join("06-lane.png");
    // `-page.png` sorts before `<name>.png`, so the subject stays the file a viewer puts beside the spec's picture.
    assert_eq!(
        asked.with_extension("page.png"),
        Path::new("shots").join("06-lane.page.png")
    );
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_lane_file_shows_a_wash_per_effect() {
    // The artifact `spec/img/06-lane.png` is put beside, written by the band's own painter.
    let dir = temp_root("lane");
    write_red_probe(&dir); // pins the decode's channel order before any colour is trusted
    let out = dir.join("06-lane.png");
    let cut = snapshot_lane::staged_cut();
    let said = crate::common::lane_png(&cut, &dir, &out).expect("the lane paints");
    assert!(out.is_file(), "{out:?} was never written");
    assert!(
        out.metadata().expect("read it").len() > 2000,
        "a lane with bars is not a blank plate: {said}"
    );

    let (bytes, stride, width, height) = decode(&out);
    assert!(
        width > 1000,
        "the lane shot is the spec image's own width, got {width}"
    );
    assert!(height > 100, "the band asks its rows' height: {said}");

    let geo = lane_geo();
    let bars = fx_lane::lane_layout(&cut.fx);
    assert!(!bars.is_empty(), "the staged cut carries effects");

    let grounds = painted_grounds(&cut, &dir, width);
    // Every bar painted on its own: the staged lane overlaps, so the finished lane would compare two washes.
    let mut alone = Vec::with_capacity(cut.fx.len());
    for keep in 0..cut.fx.len() {
        alone.push(alone_shot(&cut, &dir, keep, &format!("lane{keep}")));
    }
    let mut checked = 0;
    let scene = probe_scene(&cut, width);
    for bar in &bars {
        // A label is a tag (a stub plus a dashed line): sampled elsewhere.
        if bar.kind == EffectKind::Label {
            continue;
        }
        let (x, y) = bar_sample(&scene, &cut, bar.index, bar.row);
        assert!(
            x < width && y < height,
            "the sample for bar {} fell off the shot",
            bar.index
        );
        let ground = grounds[x as usize];
        let want = over(
            bar.colour,
            fx_lane::bar_wash_alpha(bar.kind),
            ground_to_f64(ground),
        );
        let (alone_bytes, alone_stride) = &alone[bar.index];
        let got = pixel(alone_bytes, *alone_stride, x, y);
        assert!(
            near(got, want, 3),
            "bar {} ({:?}) at its own middle reads {got:?} on its own; the wash over the ground there would be {want:?}",
            bar.index,
            bar.kind
        );
        // And the finished lane shows ink at the same place, so the assert is about the file that ships.
        let whole = pixel(&bytes, stride, x, y);
        assert!(
            !near(whole, ground, 3),
            "bar {} ({:?}) leaves no ink in the finished lane: {whole:?} is the bare ground there",
            bar.index,
            bar.kind
        );
        checked += 1;
    }
    assert!(
        checked >= 4,
        "only {checked} bars were sampled; the lane lost kinds"
    );

    // The negative half: a second with no effect is plain ground, or a flat image would pass.
    let empty_x =
        (naivepost::cut_screen::GUTTER_PX + clear_second(&cut, width) * snapshot_lane::PPS) as i32;
    let bare = pixel(&bytes, stride, empty_x, (geo.top + geo.row_h / 2.0) as i32);
    assert_eq!(
        bare, grounds[empty_x as usize],
        "at a second with no effect the lane must read exactly as the lane with no effects at all"
    );
}

/// One stop standing on `t`, plus the zoom whose camera frames it: the minimum cut that can show §2's still.
fn stop_cut(t: f64) -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 300.0,
            cam: 0,
            ..Default::default()
        }],
        fx: vec![
            Fx {
                kind: "zoom".to_string(),
                t: t - 4.0,
                dur: 12.0,
                trans: 0.0,
                tout: 0.0,
                cx: Some(0.3),
                cy: Some(0.35),
                hf: Some(0.5),
                ..Default::default()
            },
            Fx {
                kind: "speed".to_string(),
                t: t - 1.0,
                dur: 3.0,
                trans: 0.0,
                tout: 0.0,
                rate: 0.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_frame_file_shows_the_still_and_the_dim() {
    let dir = temp_root("frame").join("session.naivepost");
    std::fs::create_dir_all(&dir).expect("project folder");
    let t = 20.0;
    let frame = snapshot_face::seed_structured_frame(&dir, "session-tape", t)
        .expect("a staged frame is written");
    assert!(frame.is_file(), "the staged frame landed at {frame:?}");

    let cut = stop_cut(t);
    let out = dir.join("06-preview.png");
    let said = snapshot_preview_frame::write_png(&cut, t, Some(&frame), false, &out)
        .expect("the frame paints");
    assert!(
        said.contains("stop still: true"),
        "the log says no still: {said}"
    );
    let (bytes, stride, width, height) = decode(&out);
    assert_eq!(
        (width, height),
        (
            snapshot_face::STRUCTURED_FRAME_W,
            snapshot_face::STRUCTURED_FRAME_H
        )
    );

    let fit = naivepost::ui::cut_preview_frame::fit_size(
        snapshot_face::STRUCTURED_FRAME_W as f64,
        snapshot_face::STRUCTURED_FRAME_H as f64,
        snapshot_face::STRUCTURED_FRAME_W as f64,
        snapshot_face::STRUCTURED_FRAME_H as f64,
    );
    let camera = naivepost::fx_zoom::camera_at(&cut.fx, t);
    let (rx, ry, rw, rh) = naivepost::ui::cut_preview_frame::camera_rect_px(&camera, fit);
    assert!(
        rw < fit.0 - 10.0,
        "a camera that fills the frame leaves nothing to dim: {camera:?}"
    );
    // `stop_px` borrows the scene's camera, so the still's box is the rect above, not the full frame.
    let still = naivepost::ui::cut_preview_frame::stop_px(&cut.fx, t, fit)
        .expect("a stop stands on this second");
    assert_eq!(
        still,
        (rx, ry, rw, rh),
        "the still is not the scene's own camera box"
    );

    // Inside the rect, away from its stroke: one of the staged bands, not letterbox black.
    let inside = pixel(
        &bytes,
        stride,
        (rx + rw * 0.4) as i32,
        (ry + rh * 0.4) as i32,
    );
    let sky: (f64, f64, f64) = snapshot_face::BAND_SKY;
    let mid: (f64, f64, f64) = snapshot_face::BAND_MID;
    let lower: (f64, f64, f64) = snapshot_face::BAND_LOWER;
    let bright: (f64, f64, f64) = snapshot_face::BLOCK_BRIGHT;
    let a_band = [sky, mid, lower, bright]
        .iter()
        .any(|band| near(inside, over(*band, 1.0, *band), 3));
    assert!(
        a_band,
        "inside the camera rect should be the record undimmed, got {inside:?}"
    );
    assert!(
        !near(inside, (0, 0, 0), 12),
        "the still's region came out letterbox black, so no still is on it: {inside:?}"
    );

    // Outside it: dimmed at `fx_lane::DIM_ALPHA`.
    let outside_y = (ry + rh + (fit.1 - ry - rh) / 2.0) as i32;
    let outside = pixel(&bytes, stride, (rx + rw / 2.0) as i32, outside_y);
    let band_under = [(0usize, sky), (1, mid), (2, lower)]
        .iter()
        .find(|(index, _)| {
            let top = (*index) as f64 * fit.1 / 3.0;
            (outside_y as f64) >= top && (outside_y as f64) < top + fit.1 / 3.0
        })
        .map(|(_, band)| *band)
        .unwrap_or(mid);
    let dimmed = over((0.0, 0.0, 0.0), fx_lane::DIM_ALPHA, band_under);
    assert!(
        near(outside, dimmed, 4),
        "outside the camera rect must be the record dimmed black at {}, got {outside:?}, expected {dimmed:?}",
        fx_lane::DIM_ALPHA
    );
    assert!(
        !near(outside, over(band_under, 1.0, band_under), 6),
        "the surround is undimmed, so the crop reads as the whole frame: {outside:?}"
    );

    let stroke = pixel(&bytes, stride, rx as i32, (ry + rh / 2.0) as i32);
    assert!(
        stroke.0 > 200 && stroke.1 > 200 && stroke.2 > 200,
        "the camera rect is not stroked white: {stroke:?}"
    );
}

/// The band's geometry from the painter's doors: ruler, selection band, lane rows, picture row and wave strip.
struct StackGeo {
    pictures: f64,
    row_h: f64,
    wave: f64,
}

fn stack_geo(cut: &Cut) -> StackGeo {
    let lane_top = naivepost::ui::cut_band_rows::lane_top_px(
        naivepost::cut_trim::RULER_H,
        naivepost::ui::cut_tracks::SELECTION_BAND_PX,
    );
    let rows = fx_lane::row_count(&cut.fx) as f64;
    StackGeo {
        pictures: naivepost::ui::cut_band_rows::pictures_top_px(lane_top, rows),
        row_h: naivepost::ui::cut_tracks::THUMB_DEFAULT_PX as f64
            + naivepost::ui::cut_tracks::PICTURE_ROW_EXTRA_PX,
        wave: naivepost::ui::cut_tracks::ROW_WAVE_PX,
    }
}

/// §06 answer 3(a): the shot ends where the track stack ends, and its last ink is the wave strip's.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_lane_file_ends_below_the_wave_strip() {
    let dir = temp_root("stack-bottom");
    write_red_probe(&dir);
    let cut = snapshot_lane::staged_cut();
    let out = dir.join("stack.png");
    crate::common::lane_png(&cut, &dir, &out).expect("the lane paints");
    let (bytes, stride, width, height) = decode(&out);
    let geo = stack_geo(&cut);
    // (a) The file is at least as tall as ruler + lane + one picture row + its wave strip.
    let stack = geo.pictures + geo.row_h;
    assert!(
        f64::from(height) >= stack,
        "the file is {height} px tall but its own rows cost {stack:.0} px (pictures top {:.0}, row {:.0}): \
         the shot stops inside the stack",
        geo.pictures,
        geo.row_h
    );
    // (b) The wave strip is inked: count the rows carrying blue.
    let wave_top = (geo.pictures + geo.row_h - geo.wave) as i32;
    let blue = |x: i32, y: i32| {
        let (r, _, b) = pixel(&bytes, stride, x, y);
        b > r + 10 && b > 120
    };
    let inked: usize = (wave_top..height)
        .map(|y| (60..width - 4).filter(|x| blue(*x, y)).count())
        .filter(|n| *n > 0)
        .count();
    assert!(
        inked >= 4,
        "only {inked} row(s) of the wave strip carry any blue ink between y={wave_top} and {height}: the strip \
         that §2 puts under the picture row is not on the shot"
    );
    // (c) The peaks vary along the tape: a cache-less strip has no column differing from the median.
    let per_column: Vec<usize> = (60..width - 4)
        .map(|x| (wave_top..height).filter(|y| blue(x, *y)).count())
        .collect();
    let quiet = per_column.iter().copied().min().unwrap_or(0);
    let loud = per_column.iter().copied().max().unwrap_or(0);
    assert!(
        loud > quiet + 2,
        "the wave strip is a flat line: every column between y={wave_top} and {height} shows {quiet}..{loud} \
         lit row(s), so no peak cache was read -- §2's picture is a waveform, not a baseline"
    );
}

/// §2's picture row is one cell per extracted frame at its stamped second: neither piled at x = 0 nor a flat plate.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_lane_file_shows_film_across_the_row() {
    let dir = temp_root("film-across");
    write_red_probe(&dir);
    let cut = snapshot_lane::staged_cut();
    // A row's worth of frames, one per 5 s across the tape, planted where Prepare puts them.
    for second in (0..300).step_by(5) {
        crate::common::stage_lane_frame(&dir, "session-tape", second as f64)
            .expect("a frame is planted where the band lists them");
    }
    let out = dir.join("film.png");
    crate::common::lane_png(&cut, &dir, &out).expect("the lane paints");
    let (bytes, stride, width, height) = decode(&out);
    let geo = stack_geo(&cut);
    // The film part only: the wave strip owns the row's bottom.
    let film_top = (geo.pictures + 4.0) as i32;
    let film_bottom = (geo.pictures + geo.row_h - geo.wave) as i32;
    assert!(film_bottom > film_top && height > film_bottom);
    // The bare ground, asked of the painter: the same surface with no frames staged.
    let bare = Cut {
        fx: Vec::new(),
        ..cut.clone()
    };
    let bare_out = dir.join("bare-film.png");
    crate::common::lane_png(&bare, &dir, &bare_out).expect("the bare lane paints");
    let (bare_bytes, bare_stride, _, _) = decode(&bare_out);
    let ground = pixel(&bare_bytes, bare_stride, width / 2, film_top + 2);
    let is_ground = |x: i32, y: i32| {
        let got = pixel(&bytes, stride, x, y);
        let each = [got.0, got.1, got.2];
        let want = [ground.0, ground.1, ground.2];
        (0..3).all(|i| each[i].abs_diff(want[i]) <= 4)
    };
    // Right of the rail: frames all landed at x = 0 would leave this the bare ground.
    let far: Vec<(i32, i32)> = (width / 2..width - 40)
        .step_by(3)
        .flat_map(|x| (film_top..film_bottom).step_by(4).map(move |y| (x, y)))
        .collect();
    let not_ground = far.iter().filter(|(x, y)| !is_ground(*x, *y)).count();
    assert!(
        not_ground * 3 >= far.len(),
        "only {not_ground} of {} samples in the RIGHT HALF of the picture row differ from the bare ground: the \
         staged frames are not laid along the tape (they are piled under the gutter, or not drawn at all)",
        far.len()
    );
    // Not a single block either: many colours across and down the row (every staged frame is banded).
    let mut seen = std::collections::HashSet::new();
    for x in (40..width - 4).step_by(2) {
        for y in (film_top..film_bottom).step_by(5) {
            seen.insert(pixel(&bytes, stride, x, y));
        }
    }
    assert!(
        seen.len() > 12,
        "the picture row shows {} distinct colour(s) along its width -- a plate, not a row of pictures",
        seen.len()
    );
}
