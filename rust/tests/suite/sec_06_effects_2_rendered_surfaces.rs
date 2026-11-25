// §06-effects §2 S2/S3, the lane and the paused preview as artifacts: painted through the doors `just snapshot`
// uses and read back off disk with gdk-pixbuf, every expected colour computed from the painter's own doors.

use std::path::{Path, PathBuf};

use naivepost::cut::{Cut, EffectKind, Fx, Seg};
use naivepost::fx_lane;
use naivepost::snapshot_face;
use naivepost::snapshot_lane;
use naivepost::snapshot_preview_frame;
use naivepost::ui::cut_tracks::Scene;
use naivepost::ui::{cut_preview_frame, cut_tracks};

/// This test binary's own folder — never a fixed path, since the suite runs files in parallel.
fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("np-s06e2surf-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp root created");
    dir
}

/// Decode a PNG through gdk-pixbuf from the file on disk: 3 channels, the alpha dropped.
fn decode(path: &Path) -> Decoded {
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

/// Pins the byte order R,G,B on a 1x1 red PNG: every colour below rests on it.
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

/// A ground back in 0..1 for [`over`].
fn ground_to_f64(ground: (u32, u32, u32)) -> (f64, f64, f64) {
    let one = |c: u32| c as f64 / 255.0;
    (one(ground.0), one(ground.1), one(ground.2))
}

/// `snapshot_lane`'s scene rebuilt, so a check can ask `band_span_px` where an effect lands.
fn probe_scene(cut: &Cut, width: i32) -> Scene {
    Scene {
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

/// The lane's own geometry, asked of the same doors `cut_tracks::paint_at` lays its rows out by.
struct LaneGeo {
    top: f64,
    row_h: f64,
    pictures: f64,
}

fn lane_geo(lane_rows: usize) -> LaneGeo {
    let top = naivepost::ui::cut_band_rows::lane_top_px(
        naivepost::cut_trim::RULER_H,
        cut_tracks::SELECTION_BAND_PX,
    );
    LaneGeo {
        top,
        row_h: fx_lane::lane_height_px(1),
        pictures: naivepost::ui::cut_band_rows::pictures_top_px(top, lane_rows.max(1) as f64),
    }
}

/// The band's backdrop for every x: the same scene painted with no effects, read at the lane row.
fn painted_grounds(cut: &Cut, dir: &Path, width: i32, lane_rows: usize) -> Vec<(u32, u32, u32)> {
    let bare = Cut {
        fx: Vec::new(),
        ..cut.clone()
    };
    let out = dir.join("bare-lane.png");
    crate::common::lane_png(&bare, dir, &out).expect("the empty lane paints");
    let shot = decode(&out);
    let geo = lane_geo(lane_rows);
    let y = (geo.top + geo.row_h / 2.0) as i32;
    (0..width).map(|x| shot.pixel(x, y)).collect()
}

/// The cut with only effect `keep` left, painted and decoded, so a neighbour's wash cannot touch the assert.
fn alone_shot(cut: &Cut, dir: &Path, keep: usize, tag: &str) -> Decoded {
    let only = Cut {
        fx: vec![cut.fx[keep].clone()],
        ..cut.clone()
    };
    let out = dir.join(format!("only-{tag}.png"));
    crate::common::lane_png(&only, dir, &out).expect("one bar paints");
    decode(&out)
}

/// A bar's bare wash: mid-span along the tape, a few px under its row's top (the centre line carries glyphs).
fn bar_sample(scene: &Scene, cut: &Cut, index: usize, row: usize) -> (i32, i32) {
    let geo = lane_geo(1);
    let (from, to) = cut.fx[index].spans();
    let (x0, width) = cut_tracks::band_span_px(scene, from, to);
    (
        (x0 + width / 2.0) as i32,
        (geo.top + row as f64 * geo.row_h + 4.0) as i32,
    )
}

/// §2 Rows and Colours: the 06-lane shot shows one bar per kind, in its own colour, under the selection band.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s19_the_lane_file_shows_every_kind_in_its_colour() {
    let dir = temp_root("lane-colours");
    pin_channel_order(&dir);
    let cut = snapshot_lane::staged_cut();
    let out = dir.join("06-lane.png");
    let said = crate::common::lane_png(&cut, &dir, &out).expect("the lane paints");
    let shot = decode(&out);
    let bars = fx_lane::lane_layout(&cut.fx);
    assert!(!bars.is_empty(), "the staged cut carries effects: {said}");
    let scene = probe_scene(&cut, shot.width);
    let grounds = painted_grounds(
        &cut,
        &dir,
        shot.width,
        bars.iter().map(|b| b.row).max().unwrap_or(0) + 1,
    );

    let mut seen_kinds = 0;
    for bar in &bars {
        // A label is a tag whose wash covers only its stub: the sibling file samples it.
        if bar.kind == EffectKind::Label {
            continue;
        }
        let alone = alone_shot(&cut, &dir, bar.index, &format!("k{}", bar.index));
        let (x, y) = bar_sample(&scene, &cut, bar.index, bar.row);
        let ground = grounds[x as usize];
        let want = over(
            bar.colour,
            fx_lane::bar_wash_alpha(bar.kind),
            ground_to_f64(ground),
        );
        assert!(
            near(alone.pixel(x, y), want, 3),
            "bar {} ({:?}) at its own middle reads {:?}; the wash over the ground there would be {want:?}",
            bar.index,
            bar.kind,
            alone.pixel(x, y),
        );
        assert!(
            !near(shot.pixel(x, y), ground, 3),
            "bar {} ({:?}) leaves no ink in the finished lane",
            bar.index,
            bar.kind
        );
        seen_kinds += 1;
    }
    assert!(
        seen_kinds >= 5,
        "only {seen_kinds} bars were sampled; the lane lost kinds"
    );

    // A staying zoom is the orange neighbour of the cyan one; a speed's rose is the wash over the pictures.
    let zoom = bars
        .iter()
        .find(|b| b.kind == EffectKind::Zoom && !b.staying)
        .expect("a zoom bar");
    let staying = bars.iter().find(|b| b.staying).expect("a staying zoom");
    let speed = bars
        .iter()
        .find(|b| b.kind == EffectKind::Speed)
        .expect("a speed bar");
    assert_eq!(zoom.colour, fx_lane::bar_colour(EffectKind::Zoom, false));
    assert_eq!(staying.colour, fx_lane::bar_colour(EffectKind::Zoom, true));
    assert_ne!(
        zoom.colour, staying.colour,
        "a staying zoom and a zoom are the same bar colour"
    );
    assert_eq!(speed.colour, fx_lane::bar_colour(EffectKind::Speed, false));
}

/// §2: the lane's bar lands between selection band and pictures, and its wash reaches down onto the picture row.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s20_the_wash_lies_between_the_band_and_the_pictures() {
    let dir = temp_root("lane-rows");
    pin_channel_order(&dir);
    let cut = snapshot_lane::staged_cut();
    let out = dir.join("06-lane.png");
    crate::common::lane_png(&cut, &dir, &out).expect("the lane paints");
    let shot = decode(&out);
    let bars = fx_lane::lane_layout(&cut.fx);
    let geo = lane_geo(bars.iter().map(|b| b.row).max().unwrap_or(0) + 1);
    let scene = probe_scene(&cut, shot.width);
    let grounds = painted_grounds(
        &cut,
        &dir,
        shot.width,
        bars.iter().map(|b| b.row).max().unwrap_or(0) + 1,
    );

    let band_bottom = naivepost::cut_trim::RULER_H + cut_tracks::SELECTION_BAND_PX;
    assert_eq!(
        geo.top, band_bottom,
        "the lane must begin where the selection band ends"
    );
    assert!(
        geo.pictures > geo.top,
        "the picture rows must begin below the lane"
    );

    let speed = bars
        .iter()
        .find(|b| b.kind == EffectKind::Speed)
        .expect("a speed bar");
    let (x, y) = bar_sample(&scene, &cut, speed.index, speed.row);
    assert!(
        (y as f64) >= geo.top && (y as f64) < geo.pictures,
        "the speed bar's sample y {y} fell outside the lane ({} .. {})",
        geo.top,
        geo.pictures
    );
    let alone = alone_shot(&cut, &dir, speed.index, "speed");
    let want = over(
        speed.colour,
        fx_lane::bar_wash_alpha(EffectKind::Speed),
        ground_to_f64(grounds[x as usize]),
    );
    assert!(
        near(alone.pixel(x, y), want, 3),
        "the speed's wash is not over its own span: {:?}",
        alone.pixel(x, y)
    );

    // A direction check, not an exact blend: other painters ink that row too, so there is no single ground.
    let (from, to) = cut.fx[speed.index].spans();
    let (x0, width) = cut_tracks::band_span_px(&scene, from, to);
    let picture_x = (x0 + width / 2.0) as i32;
    let picture_y = (geo.pictures + 4.0) as i32;
    let bare = decode(&dir.join("bare-lane.png"));
    let washed = alone.pixel(picture_x, picture_y);
    let ground = bare.pixel(picture_x, picture_y);
    // Changed at all, and moved toward rose: red up, green down.
    assert!(
        !near(washed, ground, 6),
        "the speed's wash leaves the picture row untouched: {washed:?} == {ground:?}"
    );
    assert!(
        washed.0 > ground.0 && washed.1 < ground.1,
        "the change on the picture row is not rose-tinted: {ground:?} -> {washed:?}"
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

/// §2 Preview (paused): the 06-preview shot shows the crop undimmed, the surround dimmed, the white rect, and the
/// still as a crop of the staged frame.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s21_the_preview_file_shows_crop_dim_and_still() {
    let dir = temp_root("frame-crop").join("session.naivepost");
    std::fs::create_dir_all(&dir).expect("project folder");
    pin_channel_order(&dir);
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
    let shot = decode(&out);

    let fit = cut_preview_frame::fit_size(
        snapshot_face::STRUCTURED_FRAME_W as f64,
        snapshot_face::STRUCTURED_FRAME_H as f64,
        snapshot_face::STRUCTURED_FRAME_W as f64,
        snapshot_face::STRUCTURED_FRAME_H as f64,
    );
    let camera = naivepost::fx_zoom::camera_at(&cut.fx, t);
    let (rx, ry, rw, rh) = cut_preview_frame::camera_rect_px(&camera, fit);
    assert!(
        rw < fit.0 - 10.0,
        "a camera that fills the frame leaves nothing to dim: {camera:?}"
    );
    let still = cut_preview_frame::stop_px(&cut.fx, t, fit).expect("a stop stands on this second");
    assert_eq!(
        still,
        (rx, ry, rw, rh),
        "the still is not the scene's own camera box"
    );

    let sky: (f64, f64, f64) = snapshot_face::BAND_SKY;
    let mid: (f64, f64, f64) = snapshot_face::BAND_MID;
    let lower: (f64, f64, f64) = snapshot_face::BAND_LOWER;
    let bright: (f64, f64, f64) = snapshot_face::BLOCK_BRIGHT;

    // Inside the rect, away from its stroke: one of the staged bands, not letterbox black.
    let inside = shot.pixel((rx + rw * 0.4) as i32, (ry + rh * 0.4) as i32);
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
    let outside = shot.pixel((rx + rw / 2.0) as i32, outside_y);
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

    let stroke = shot.pixel(rx as i32, (ry + rh / 2.0) as i32);
    assert!(
        stroke.0 > 200 && stroke.1 > 200 && stroke.2 > 200,
        "the camera rect is not stroked white: {stroke:?}"
    );
}

/// §2 "visible overlays at real alpha": a caption paints words inside the crop over its seconds and none outside.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s22_the_caption_shows_inside_and_not_outside() {
    let dir = temp_root("caption").join("session.naivepost");
    std::fs::create_dir_all(&dir).expect("project folder");
    pin_channel_order(&dir);
    let t = 30.0;
    let frame = snapshot_face::seed_structured_frame(&dir, "session-tape", t)
        .expect("a staged frame is written");
    let caption = Fx {
        kind: "text".to_string(),
        t: t - 2.0,
        dur: 6.0,
        trans: 0.0,
        tout: 0.0,
        text: "Ethereum in one lecture".to_string(),
        ..Default::default()
    };
    let cut = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 300.0,
            cam: 0,
            ..Default::default()
        }],
        fx: vec![caption.clone()],
        ..Default::default()
    };
    let scene_paused = fx_lane::paused_scene(&cut.fx, t, None, false);
    assert!(
        scene_paused
            .overlays
            .iter()
            .any(|(_, _, alpha)| *alpha > 0.9),
        "the caption is not visible at its own second: {:?}",
        scene_paused.overlays
    );

    let on = dir.join("caption-on.png");
    snapshot_preview_frame::write_png(&cut, t, Some(&frame), false, &on).expect("the frame paints");
    let off = dir.join("caption-off.png");
    snapshot_preview_frame::write_png(&cut, t + 40.0, Some(&frame), false, &off)
        .expect("the frame paints");
    let (on_shot, off_shot) = (decode(&on), decode(&off));
    assert_eq!(
        (on_shot.width, on_shot.height),
        (off_shot.width, off_shot.height)
    );

    // The caption's default box (§F3.4 S2's lower third) in the shot's px: any differing pixel is the caption.
    let fit = cut_preview_frame::fit_size(
        snapshot_face::STRUCTURED_FRAME_W as f64,
        snapshot_face::STRUCTURED_FRAME_H as f64,
        snapshot_face::STRUCTURED_FRAME_W as f64,
        snapshot_face::STRUCTURED_FRAME_H as f64,
    );
    let box_ = naivepost::fx_text::LOWER_THIRD.to_px(fit.0, fit.1);
    let mut ink = 0;
    for y in (box_.1 as i32..(box_.1 + box_.3) as i32).step_by(2) {
        for x in (box_.0 as i32..(box_.0 + box_.2) as i32).step_by(2) {
            if !near(on_shot.pixel(x, y), off_shot.pixel(x, y), 6) {
                ink += 1;
            }
        }
    }
    assert!(ink > 40, "the caption drew {ink} inked samples inside its box; §2 wants visible overlays at real alpha");
}

/// §2's menu shot claims no subject of its own; the lane and the framed preview each claim their own filename.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s23_each_subject_holds_its_own_spec_filename() {
    use naivepost::snapshot_subjects;
    for screen in ["06-lane", "06-preview"] {
        assert!(
            snapshot_subjects::subject_takes_the_name(screen),
            "{screen}'s subject must hold the asked filename"
        );
    }
    assert!(
        !snapshot_subjects::subject_takes_the_name("06-effect-menu"),
        "the Effect-menu shot IS the page, so the page holds its asked filename"
    );
    for ordinary in ["05-cut", "03-window", "07-narrate"] {
        assert!(
            !snapshot_subjects::subject_takes_the_name(ordinary),
            "{ordinary} is a picture OF THE PAGE"
        );
        assert_eq!(snapshot_subjects::subject_sidecar(ordinary), None);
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

/// §2's paused half on the cut `06-preview` stages: dim 0.45, the white stroke, the plate past 60 px
/// (`effects.plateMinPx`), and overlays at their real alpha, through the painter's own doors.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_staged_frame_states_crop_plate_and_alpha() {
    let cut = naivepost::snapshot_preview::staged_cut();
    let t = naivepost::snapshot_preview::SHOT_SECONDS;
    let fit = cut_preview_frame::fit_size(
        snapshot_face::STRUCTURED_FRAME_W as f64,
        snapshot_face::STRUCTURED_FRAME_H as f64,
        960.0,
        540.0,
    );
    // Nothing held, paused, settled: the state §2's screenshot stands in.
    let held = cut_preview_frame::Held {
        index: None,
        box_px: None,
    };
    let state = cut_preview_frame::describe_at(&cut, t, false, false, fit, &held);
    let seen = cut_preview_frame::observe(&state, None);

    assert!(
        seen.held.rect_stroke_px > 0.0,
        "the paused frame asks for no stroked rect, so the crop would be invisible"
    );
    assert_eq!(
        seen.held.dim_alpha,
        fx_lane::DIM_ALPHA,
        "the surround is not dimmed by the alpha §2 names"
    );

    // "with a plate": the plate is the debt sentence, shown once the rect is wider than 60 px.
    let rect = cut_preview_frame::camera_rect_px(&seen.camera, fit);
    let room = fx_lane::room_px(rect.2, 0.0);
    let debt = fx_lane::plate_debt_at(&cut.fx, t);
    assert!(
        debt > 0.0,
        "nothing at the shot's second owes a sound sentence"
    );
    assert!(
        fx_lane::plate_shown(room),
        "the rect leaves {:.1} px of room, under the 60 px §2 sets for the plate",
        room
    );
    let said = fx_lane::plate_for(debt, room).expect("the plate is drawn over its own rect");
    assert!(
        said.contains("behind") || said.contains("ahead"),
        "the plate does not read as §2's \"sound X s behind|ahead\": {said:?}"
    );
    // The same debt earns nothing on a narrower bar.
    assert!(
        fx_lane::plate_for(debt, fx_lane::PLATE_MIN_PX).is_none(),
        "a plate appeared at exactly the 60 px §2 says is too narrow"
    );

    // Overlays carry the alpha their fades answer (`fx_lane::visibility_at`), so mid-fade shows the fraction.
    let caption = Fx {
        kind: "text".to_string(),
        t: t - 1.0,
        dur: 6.0,
        trans: 4.0,
        tout: 0.3,
        text: "Ethereum in one lecture".to_string(),
        ..Default::default()
    };
    assert!(
        (t - caption.t) < caption.trans,
        "the staged caption must sit inside its own fade-in for this check to be about alpha"
    );
    let with_caption = Cut {
        fx: [cut.fx.clone(), vec![caption.clone()]].concat(),
        ..cut.clone()
    };
    let listed = fx_lane::paused_scene(&with_caption.fx, t, None, false);
    let alphas: Vec<f64> = listed.overlays.iter().map(|(_, _, a)| *a).collect();
    assert!(
        !alphas.is_empty() && alphas.iter().all(|a| (0.0..=1.0).contains(a)),
        "an overlay carries an alpha outside the real range: {alphas:?}"
    );
    assert!(
        alphas
            .iter()
            .any(|a| (*a - fx_lane::visibility_at(&caption, t)).abs() < 1e-9),
        "no overlay is drawn at the alpha its own fades answer: {alphas:?}, expected {}",
        fx_lane::visibility_at(&caption, t)
    );
    assert!(
        alphas.iter().any(|a| *a < 1.0),
        "every overlay is at full alpha, so the fades were flattened rather than shown: {alphas:?}"
    );
    assert!(
        listed
            .overlays
            .iter()
            .any(|(_, kind, _)| *kind == EffectKind::Text),
        "the placed caption is not among the visible overlays: {:?}",
        listed.overlays
    );
}

/// §2's "rect stroked white" on a panel wider than the picture: the rect is stroked around the centred picture.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_the_camera_rect_sits_on_the_centred_picture() {
    let panel = (846.0, 320.0);
    let fit = cut_preview_frame::fit_size(1920.0, 1080.0, panel.0, panel.1);
    let frame = cut_preview_frame::Frame {
        cut: Cut::default(),
        t: 0.0,
        held: None,
        drawing_box: false,
        box_px: None,
        playing: false,
        camera_down: false,
        fit,
    };
    let seen = cut_preview_frame::observe(&frame, None);
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, panel.0 as i32, panel.1 as i32)
            .expect("a surface");
    {
        let cr = cairo::Context::new(&surface).expect("a context");
        cut_preview_frame::paint_in_panel(&cr, &frame, &seen, panel);
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().expect("pixels");
    // White within a pixel of `x`: the stroke straddles the edge it is drawn on.
    let white_at = |x: f64| {
        let row = (panel.1 as usize / 2) * stride;
        (x.floor() as usize - 1..=x.ceil() as usize).any(|px| {
            let i = row + px.min(panel.0 as usize - 1) * 4;
            data[i] > 200 && data[i + 1] > 200 && data[i + 2] > 200 && data[i + 3] > 200
        })
    };
    let left = (panel.0 - fit.0) / 2.0;
    let right = left + fit.0;
    assert!(
        white_at(left) && white_at(right),
        "the rect is stroked on the picture's own edges, {left:.0} and {right:.0}"
    );
    assert!(
        !white_at(fit.0),
        "and not where the picture's width ends counted from the panel's corner ({:.0})",
        fit.0
    );
}
