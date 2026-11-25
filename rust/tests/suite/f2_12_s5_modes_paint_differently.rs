// F2.12 S5: the three insert modes are told apart on the painted band: each check paints a `Scene` and reads bytes.

use naivepost::{
    cut::Seg,
    cut_screen, fx_lane,
    timeline::Recording,
    ui::cut_tracks::{self as tracks, Scene},
};

const PPS: f64 = 2.0;
const WIDTH: i32 = 300;

/// Where second `t` is painted: after the 30 px gutter (§B), at the scene's zoom.
fn x_at(t: f64) -> i32 {
    (cut_screen::GUTTER_PX + t * PPS) as i32
}

fn head_px(scene: &Scene) -> i32 {
    (naivepost::cut_trim::RULER_H
        + tracks::SELECTION_BAND_PX
        + fx_lane::lane_height_px(fx_lane::row_count(&scene.fx))) as i32
}

/// One take, 0–100 s, so every x below sits on filmed material.
fn tape() -> Vec<Recording> {
    vec![Recording {
        base: "take-a".into(),
        start: 0.0,
        end: 100.0,
    }]
}

fn scene() -> Scene {
    Scene {
        pps: PPS,
        origin: 0.0,
        segs: vec![Seg {
            s: 0.0,
            e: 100.0,
            ..Default::default()
        }],
        fx: Vec::new(),
        recordings: tape(),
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

/// Paint `scene` and hand back a pixel reader: (x, y) -> (r, g, b) plus the surface's height.
fn painted(scene: &Scene) -> (Vec<u8>, usize, i32) {
    let height = tracks::band_height_px(scene, tracks::THUMB_DEFAULT_PX).ceil() as i32;
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, WIDTH, height).expect("a surface");
    {
        let cr = cairo::Context::new(&surface).expect("a context");
        tracks::paint_at(
            &cr,
            scene,
            WIDTH as f64,
            height as f64,
            tracks::THUMB_DEFAULT_PX,
        );
    }
    let data = surface.data().expect("read the pixels back").to_vec();
    let stride = surface.stride() as usize;
    (data, stride, height)
}

fn rgb(data: &[u8], stride: usize, x: i32, y: i32) -> (u8, u8, u8) {
    // ARgb32 is stored B,G,R,A on little-endian.
    let base = y as usize * stride + x as usize * 4;
    (data[base + 2], data[base + 1], data[base])
}

/// A card laid OVER footage: `s != e`, no `dur` of its own (`Seg::is_overwrite_insert`).
fn over_card(from: f64, to: f64, path: &str) -> Seg {
    Seg {
        s: from,
        e: to,
        ins: path.into(),
        ..Default::default()
    }
}

fn spliced(at: f64, dur: f64, path: &str) -> Seg {
    Seg {
        s: at,
        e: at,
        dur,
        ins: path.into(),
        ..Default::default()
    }
}

/// A card laid OVER footage is a violet frame round its seconds with its plate on top, nothing filled inside; one over
/// two scenes is one frame with no edge where the scenes meet.
#[test]
fn f2_12_s5_an_over_card_is_a_frame_with_its_name_not_a_filled_block() {
    let plain = scene();
    // The cut as Insert writes it: the card's seconds replace the footage's, one piece per scene it covers.
    let mut over = scene();
    over.segs = vec![
        Seg {
            s: 0.0,
            e: 40.0,
            ..Default::default()
        },
        over_card(40.0, 50.0, "assets/tier.svg"),
        Seg {
            cam: 0,
            split: true,
            ..over_card(50.0, 60.0, "assets/tier.svg")
        },
        Seg {
            s: 60.0,
            e: 100.0,
            ..Default::default()
        },
    ];
    // The same seconds with nothing kept on them: the row's own ground, which the frame must leave alone inside it.
    let mut bare_row = scene();
    bare_row.segs = vec![over.segs[0].clone(), over.segs[3].clone()];
    let (plain_px, plain_stride, _) = painted(&plain);
    let (bare_px, bare_stride, _) = painted(&bare_row);
    let (over_px, over_stride, height) = painted(&over);
    let top = head_px(&over);
    let plate_y = top + 7;
    let body_y = top + 30;
    assert!(body_y < height, "the sample sits on the picture row");
    let violet = |(r, g, b): (u8, u8, u8)| r > g + 30 && b > g + 50;
    // Inside the frame: the picture row itself, untinted, with no scene edge where its pieces meet at 50 s.
    for t in [43.0, 45.0, 50.0, 55.0, 57.0] {
        let inside = rgb(&over_px, over_stride, x_at(t), body_y);
        let bare = rgb(&bare_px, bare_stride, x_at(t), body_y);
        assert_eq!(
            inside, bare,
            "no fill inside the frame at {t} s: {inside:?} where the row is {bare:?}"
        );
        assert!(!violet(inside), "not violet inside at {t} s: {inside:?}");
    }
    // Its two side edges are violet, top to bottom of the row; the scene boundary at 50 s inside it is not an edge.
    for x in [x_at(40.0) + 1, x_at(60.0) - 2] {
        let edge = rgb(&over_px, over_stride, x, body_y);
        assert!(violet(edge), "a violet edge at x {x}: {edge:?}");
    }
    let middle = rgb(&over_px, over_stride, x_at(50.0), body_y);
    assert!(
        !violet(middle),
        "one frame across the two scenes: {middle:?}"
    );
    let plate = rgb(&over_px, over_stride, x_at(40.0) + 30, plate_y - 4);
    assert!(violet(plate), "the plate is violet: {plate:?}");
    let lettered = (x_at(40.0) + 4..x_at(40.0) + 40)
        .flat_map(|x| (plate_y - 5..plate_y + 5).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let (r, g, b) = rgb(&over_px, over_stride, x, y);
            r > 220 && g > 220 && b > 220
        })
        .count();
    assert!(lettered > 10, "white letters on the plate: {lettered} px");
    // On the kept bar its seconds are one violet bar, not a green section, with no grip where its pieces meet.
    let bar_y = (naivepost::cut_trim::RULER_H + tracks::SELECTION_BAND_PX / 2.0) as i32;
    let green = |(r, g, b): (u8, u8, u8)| g > r + 20 && g > b + 20;
    assert!(
        green(rgb(&plain_px, plain_stride, x_at(45.0), bar_y)),
        "a kept scene is green on the bar"
    );
    for t in [43.0, 49.8, 50.0, 50.2, 57.0] {
        let bar = rgb(&over_px, over_stride, x_at(t), bar_y);
        assert!(
            violet(bar) && !green(bar),
            "violet on the bar at {t} s: {bar:?}"
        );
    }
    assert_eq!(
        rgb(&over_px, over_stride, x_at(10.0), body_y),
        rgb(&plain_px, plain_stride, x_at(10.0), body_y),
        "only the frame and its plate were drawn"
    );
}

/// A spliced card costs no session time, so at the same x a spliced cut and an over cut differ.
#[test]
fn f2_12_s5_a_spliced_card_leaves_the_footage_intact() {
    let mut spliced_scene = scene();
    spliced_scene
        .segs
        .push(spliced(42.0, 4.0, "assets/tier.svg"));
    let mut over_scene = scene();
    over_scene
        .segs
        .push(over_card(40.0, 45.0, "assets/tier.svg"));
    let y = head_px(&spliced_scene) + 20;
    let splice_px = rgb(
        &painted(&spliced_scene).0,
        painted(&spliced_scene).1,
        x_at(42.5),
        y,
    );
    let over_px = rgb(
        &painted(&over_scene).0,
        painted(&over_scene).1,
        x_at(42.5),
        y,
    );
    assert_ne!(
        splice_px, over_px,
        "the same second must read differently for the two modes: splice {splice_px:?} over {over_px:?}"
    );
    // Beside a spliced card the footage is exactly as with no card: the video grew by the card's seconds.
    let plain = scene();
    let beside = rgb(
        &painted(&spliced_scene).0,
        painted(&spliced_scene).1,
        x_at(10.0),
        y,
    );
    assert_eq!(
        beside,
        rgb(&painted(&plain).0, painted(&plain).1, x_at(10.0), y),
        "footage elsewhere is intact"
    );
    assert!(
        (tracks::band_height_px(&spliced_scene, cut_screen::THUMB_AT_OPEN)
            - tracks::band_height_px(&plain, cut_screen::THUMB_AT_OPEN))
        .abs()
            < 1.0
    );
}
