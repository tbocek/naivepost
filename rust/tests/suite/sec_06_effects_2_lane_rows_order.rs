//! §06-effects §2, the lane's rows as painted: row 0 nearest the top, the lane between the selection band and
//! the first picture row, painted through `tracks::paint_at` onto an `ImageSurface` and read back.

use naivepost::{
    cut::{EffectKind, Fx, Seg},
    fx_lane,
    ui::cut_band_rows,
    ui::cut_tracks::{self as tracks, Scene},
};

const PPS: f64 = 20.0;
const WIDTH: i32 = 300;

fn key(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::Zoom => "zoom",
        EffectKind::Speed => "speed",
        EffectKind::Text => "text",
        EffectKind::Svg => "svg",
        EffectKind::Volume => "volume",
        EffectKind::Label => "label",
        EffectKind::AudioShift => "audioshift",
    }
}

/// An effect long enough to clear the packing floor and wide enough at this zoom to find pixels in.
fn fx(kind: EffectKind, from: f64, dur: f64) -> Fx {
    Fx {
        kind: key(kind).to_string(),
        t: from,
        dur,
        ..Default::default()
    }
}

fn scene(fx: Vec<Fx>) -> Scene {
    Scene {
        pps: PPS,
        origin: 0.0,
        segs: vec![Seg {
            s: 0.0,
            e: 20.0,
            ..Default::default()
        }],
        fx,
        recordings: vec![naivepost::timeline::Recording {
            base: "take-a".into(),
            start: 0.0,
            end: 50.0,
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

/// Paint `scene` and return its bytes, stride and height.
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

fn lane_top() -> f64 {
    cut_band_rows::lane_top_px(naivepost::cut_trim::RULER_H, tracks::SELECTION_BAND_PX)
}

/// The colour a bar leaves over the band's ground at `alpha` (cairo OVER), the alpha being the lane's own wash.
fn bar_ink(colour: (f64, f64, f64), alpha: f64) -> (u8, u8, u8) {
    let ground = naivepost::ui::cut_colours::GROUND;
    let mix = |c: f64| ((c * alpha + ground.0 * (1.0 - alpha)) * 255.0).round() as u8;
    (mix(colour.0), mix(colour.1), mix(colour.2))
}

/// The first y in `[from, to)` holding the bar's ink: `first` asks the topmost, `last` the bottommost.
fn row_with(
    painted: &(Vec<u8>, usize, i32),
    colour: (f64, f64, f64),
    kind: EffectKind,
    from: i32,
    to: i32,
    first: bool,
) -> Option<i32> {
    let (data, stride, _) = painted;
    let want = bar_ink(colour, fx_lane::bar_wash_alpha(kind));
    let range = if first {
        Box::new(from.max(0)..to) as Box<dyn Iterator<Item = i32>>
    } else {
        Box::new((from.max(0)..to).rev())
    };
    for y in range {
        for x in 10..WIDTH - 10 {
            let got = rgb(data, *stride, x, y);
            // cairo's blend rounds each channel, so allow a couple of levels rather than an exact match.
            let near = (got.0 as i32 - want.0 as i32).abs() <= 3
                && (got.1 as i32 - want.1 as i32).abs() <= 3
                && (got.2 as i32 - want.2 as i32).abs() <= 3;
            if near {
                return Some(y);
            }
        }
    }
    None
}

fn first_row_with(
    painted: &(Vec<u8>, usize, i32),
    colour: (f64, f64, f64),
    kind: EffectKind,
    from: i32,
    to: i32,
) -> Option<i32> {
    row_with(painted, colour, kind, from, to, true)
}

fn last_row_with(
    painted: &(Vec<u8>, usize, i32),
    colour: (f64, f64, f64),
    kind: EffectKind,
    from: i32,
    to: i32,
) -> Option<i32> {
    row_with(painted, colour, kind, from, to, false)
}

/// §2: the lane sits between the selection band above and the picture rows below, in arithmetic and in ink.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s3_the_lane_sits_between_the_selection_band_and_the_pictures(
) {
    let single = scene(vec![fx(EffectKind::Zoom, 0.0, 5.0)]);
    let top = lane_top();
    let row_h = fx_lane::lane_height_px(1);
    println!("lane top {top}, one row {row_h}");
    assert_eq!(
        top,
        naivepost::cut_trim::RULER_H + tracks::SELECTION_BAND_PX,
        "the lane begins right under the selection band (§2)"
    );
    let pictures = cut_band_rows::pictures_top_px(top, fx_lane::row_count(&single.fx) as f64);
    assert!(
        pictures >= top + row_h,
        "the picture rows begin below the lane's last row: pictures {pictures}, lane bottom {}",
        top + row_h
    );

    let painted_band = painted(&single);
    let zoom = fx_lane::bar_colour(EffectKind::Zoom, false);
    let lane_bottom = (top + row_h) as i32;
    let in_lane = first_row_with(
        &painted_band,
        zoom,
        EffectKind::Zoom,
        top as i32,
        lane_bottom,
    );
    assert!(
        in_lane.is_some(),
        "the zoom bar is painted inside the lane's own rows [{top}, {lane_bottom})"
    );
    let above = first_row_with(
        &painted_band,
        zoom,
        EffectKind::Zoom,
        naivepost::cut_trim::RULER_H as i32,
        top as i32,
    );
    assert_eq!(
        above, None,
        "no bar ink in the selection band above the lane (found at {above:?})"
    );
    let below = first_row_with(
        &painted_band,
        zoom,
        EffectKind::Zoom,
        lane_bottom,
        painted_band.2,
    );
    assert_eq!(
        below, None,
        "no bar ink in the picture rows below the lane (found at {below:?})"
    );
}

/// §2: a bar exactly on the span floor gets its own row (at `t = 1.0, dur = 0.4`, `(t + dur) - t` is
/// 0.3999999999999999).
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s3_a_bar_at_the_floor_is_inked_on_its_own_row() {
    // At this zoom 0.4 s is 8 px, too narrow to sample, so what is measured is which row each kind's ink lands on.
    let pair = scene(vec![
        fx(EffectKind::Zoom, 1.0, fx_lane::PACK_MIN_SECONDS),
        fx(EffectKind::Text, 1.0, 5.0),
    ]);
    assert!(
        (pair.fx[0].t + pair.fx[0].dur) - pair.fx[0].t < fx_lane::PACK_MIN_SECONDS,
        "the floor test on a recomputed span would call this sub-floor: {:?}",
        (pair.fx[0].t + pair.fx[0].dur) - pair.fx[0].t
    );
    let top = lane_top();
    let row_h = fx_lane::lane_height_px(1);
    assert_eq!(
        fx_lane::row_count(&pair.fx),
        2,
        "the floor bar reserves a row, so the lane is two rows deep"
    );

    let painted_band = painted(&pair);
    let text = fx_lane::bar_colour(EffectKind::Text, false);
    let row_one = cut_band_rows::lane_row_top_px(top, 1) as i32;
    let text_y = first_row_with(
        &painted_band,
        text,
        EffectKind::Text,
        top as i32,
        (top + 2.0 * row_h) as i32,
    )
    .expect("the overlapping caption is painted somewhere in the lane");
    println!("floor bar holds row 0; caption ink first seen at y={text_y}, row 1 begins {row_one}");
    assert!(
        text_y >= row_one,
        "§2 gives an effect the topmost row where it FITS, and the 0.4 s zoom fits row 0 because it claims \
         it: the caption over those seconds belongs to the row below (row 1 begins {row_one}), found its \
         ink at y={text_y}"
    );
}

/// §2: a bar the span floor refuses is still drawn but reserves nothing: it shares row 0 with the zoom over it.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s3_a_bar_the_floor_refuses_is_never_painted_as_if_it_reserved(
) {
    let short = fx(EffectKind::Label, 1.0, fx_lane::PACK_MIN_SECONDS - 0.01);
    assert!(
        short.dur < fx_lane::PACK_MIN_SECONDS,
        "the label is under the floor: {:?} s",
        short.dur
    );
    let pair = vec![short, fx(EffectKind::Zoom, 1.0, 5.0)];
    // `rows_for_effects` and `lane_layout` are both `pack`'s rows and its reservation flag.
    let bars = fx_lane::lane_layout(&pair);
    assert_eq!(
        (bars[0].row, bars[0].reserves_a_row),
        (0, false),
        "a sub-floor bar is drawn at the lane's top and claims nothing: {bars:?}"
    );
    assert!(
        bars[1].reserves_a_row,
        "the overlapping effect owns its row"
    );
    assert_eq!(
        bars.iter().map(|bar| bar.row).collect::<Vec<_>>(),
        fx_lane::rows_for_effects(&pair),
        "one door answers the row for both surfaces"
    );
    assert_eq!(
        fx_lane::row_count(&pair),
        1,
        "a refused bar reserves nothing, so it never grows the lane"
    );

    let painted_scene = scene(pair.clone());
    let bytes = painted(&painted_scene);
    let top = lane_top();
    let row_h = fx_lane::lane_height_px(1);
    let row_zero_end = cut_band_rows::lane_row_top_px(top, 1) as i32;
    let lane_end = (top + 2.0 * row_h) as i32;
    // The label lies under the zoom's seconds, so its ink is found as what the lane gains when it is added.
    let zoom_only = painted(&scene(vec![fx(EffectKind::Zoom, 1.0, 5.0)]));
    let label_y = (top as i32..lane_end)
        .find(|y| {
            (10..WIDTH - 10)
                .any(|x| rgb(&bytes.0, bytes.1, x, *y) != rgb(&zoom_only.0, zoom_only.1, x, *y))
        })
        .expect("the refused bar is still drawn");
    let zoom_y = first_row_with(
        &bytes,
        fx_lane::bar_colour(EffectKind::Zoom, false),
        EffectKind::Zoom,
        top as i32,
        lane_end,
    )
    .expect("the zoom is drawn too");
    println!(
        "sub-floor label ink at y={label_y}, zoom ink at y={zoom_y}; row 0 ends {row_zero_end}"
    );
    // The lane stays one row deep, so no ink below row 0.
    assert!(
        label_y < row_zero_end && zoom_y < row_zero_end,
        "both sit on the one row the lane has: label y={label_y}, zoom y={zoom_y}, row 0 ends {row_zero_end}"
    );
}

/// §2: three overlapping effects, one on the span floor, stack as rows 0, 1, 2 from the top.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s3_three_rows_stack_past_the_floor_bar() {
    // The zoom is exactly the floor at `t = 1.0`; the three spans overlap in pairs so first-fit reaches a third row.
    let triple = scene(vec![
        fx(EffectKind::Zoom, 1.0, fx_lane::PACK_MIN_SECONDS),
        fx(EffectKind::Text, 1.0, 5.0),
        fx(EffectKind::Svg, 1.2, 4.0),
    ]);
    assert!(
        (triple.fx[0].t + triple.fx[0].dur) - triple.fx[0].t < fx_lane::PACK_MIN_SECONDS,
        "the floor test on a recomputed span would call the first bar sub-floor: {:?}",
        (triple.fx[0].t + triple.fx[0].dur) - triple.fx[0].t
    );
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        let (sa, ea) = triple.fx[a].spans();
        let (sb, eb) = triple.fx[b].spans();
        assert!(
            sa < eb && sb < ea,
            "bars {a} and {b} must overlap ([{sa}, {ea}) vs [{sb}, {eb})) or the lane cannot be three deep"
        );
    }
    let top = lane_top();
    let row_h = fx_lane::lane_height_px(1);
    assert_eq!(
        fx_lane::row_count(&triple.fx),
        3,
        "three effects over one another make the lane three rows deep"
    );

    let painted_band = painted(&triple);
    // The floor bar is too narrow to sample, so its row is read through `lane_layout`, as `draw_effects_lane` does.
    let layout = fx_lane::lane_layout(&triple.fx);
    let mut seen = Vec::new();
    for kind in [EffectKind::Text, EffectKind::Svg] {
        let y = first_row_with(
            &painted_band,
            fx_lane::bar_colour(kind, false),
            kind,
            top as i32,
            (top + 3.0 * row_h) as i32,
        )
        .unwrap_or_else(|| panic!("{} carries no ink anywhere in the lane", key(kind)));
        seen.push(y);
    }
    println!(
        "three-row stack: zoom row {} text y={} svg y={} (rows begin {}, {}, {})",
        layout[0].row,
        seen[0],
        seen[1],
        cut_band_rows::lane_row_top_px(top, 0),
        cut_band_rows::lane_row_top_px(top, 1),
        cut_band_rows::lane_row_top_px(top, 2)
    );
    // The floor bar owns the top row and claims its seconds.
    assert_eq!(
        (layout[0].row, layout[0].reserves_a_row),
        (0, true),
        "the 0.4 s floor bar fits the topmost row and CLAIMS those seconds"
    );
    for (index, kind) in [EffectKind::Text, EffectKind::Svg].iter().enumerate() {
        let from = cut_band_rows::lane_row_top_px(top, index + 1) as i32;
        let to = cut_band_rows::lane_row_top_px(top, index + 2) as i32;
        assert!(
            seen[index] >= from && seen[index] < to,
            "{} sits in row {} [{from}, {to}) — its ink first appears at y={}",
            key(*kind),
            index + 1,
            seen[index]
        );
    }
    assert!(
        seen[0] < seen[1],
        "row numbers grow DOWNWARD, so the second and third bars print at ascending y: {seen:?}"
    );
}

/// §2: "the topmost row where it fits" is the smallest painted y, and packing by seconds survives a zoom.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s3_the_topmost_row_is_the_smallest_y() {
    let pair = scene(vec![
        fx(EffectKind::Zoom, 0.0, 5.0),
        fx(EffectKind::Text, 2.0, 5.0),
    ]);
    let top = lane_top();
    let row_h = fx_lane::lane_height_px(1);
    assert_eq!(
        cut_band_rows::lane_row_top_px(top, 0),
        top,
        "row 0 IS the lane's top row"
    );
    assert!(
        cut_band_rows::lane_row_top_px(top, 0) < cut_band_rows::lane_row_top_px(top, 1),
        "a bigger row number is a lower row: {} vs {}",
        cut_band_rows::lane_row_top_px(top, 0),
        cut_band_rows::lane_row_top_px(top, 1)
    );
    assert!(
        (row_h - 26.0).abs() < 0.01,
        "one lane row is 26 px ({row_h})"
    );

    let painted_band = painted(&pair);
    let zoom = fx_lane::bar_colour(EffectKind::Zoom, false);
    let text = fx_lane::bar_colour(EffectKind::Text, false);
    let zoom_y = last_row_with(
        &painted_band,
        zoom,
        EffectKind::Zoom,
        top as i32,
        (top + 2.0 * row_h) as i32,
    )
    .expect("the zoom bar is painted");
    let text_y = first_row_with(
        &painted_band,
        text,
        EffectKind::Text,
        top as i32,
        (top + 2.0 * row_h) as i32,
    )
    .expect("the text bar is painted");
    println!(
        "lane top {top}: zoom row y={zoom_y}, text row y={text_y}, second row starts {}",
        cut_band_rows::lane_row_top_px(top, 1)
    );
    assert!(
        zoom_y < text_y,
        "the zoom took the TOP row and the overlapping text the one below it: zoom y={zoom_y}, text y={text_y}"
    );

    // Packed by seconds (`rows_for_effects`): the same two effects keep their rows at another zoom.
    let mut far = pair.clone();
    far.pps = 240.0;
    assert_eq!(
        fx_lane::rows_for_effects(&far.fx),
        fx_lane::rows_for_effects(&pair.fx),
        "zooming does not repack the lane (§2 packs by seconds)"
    );
    let mut small = pair.clone();
    small.pps = 2.0;
    assert_eq!(
        fx_lane::rows_for_effects(&small.fx),
        fx_lane::rows_for_effects(&pair.fx),
        "nor does zooming out: the row numbers are the same {small:?}"
    );
}
