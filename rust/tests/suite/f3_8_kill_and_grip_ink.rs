// F3.8 S1/S3, the affordances an effect's bar shows (§A.9, against its drawn width): end grips from
// `fx_band::GRIP_MIN_PX` (30), and a round ✕ badge on the band at its right end from `KILL_MIN_PX` (32), which a click
// takes out. Read as pixels off the shared painters. One application, one entry `#[test]`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{Cut, EffectKind, Fx, Seg};
use naivepost::fx_band;
use naivepost::fx_lane;
use naivepost::ui;
use naivepost::ui::cut_band_marks::Mark;

use crate::common;
use common::{release_last_window, settle, status_text};

/// A row tall, the height the lane lays every bar at.
const ROW_H: f64 = 26.0;

static RAN_WIRE: AtomicBool = AtomicBool::new(false);
static STOP_REASON: LazyLock<std::sync::Arc<std::sync::Mutex<Option<String>>>> =
    LazyLock::new(|| std::sync::Arc::new(std::sync::Mutex::new(None)));

macro_rules! step {
    ($which:expr, $body:expr) => {{
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| $body)).is_err() {
            *STOP_REASON.lock().unwrap() = Some(format!("{which} panicked", which = $which));
            return;
        }
    }};
}

fn stopped_early() -> Option<String> {
    STOP_REASON.lock().unwrap().clone()
}

fn rgb(data: &[u8], width: i32, x: i32, y: i32) -> (u8, u8, u8) {
    let start = ((y * width + x) * 4) as usize;
    // cairo ARGB32 = BGRA bytes on little-endian; alpha is ignored here because every mark checked is opaque.
    (data[start + 2], data[start + 1], data[start])
}

/// The darkest ink in a painted surface (the bar's own edge and grip ticks are `colour × 0.6`, so this finds them).
fn min_channel_sum(data: &[u8], width: i32, row: i32, from: i32, to: i32) -> u32 {
    (from.max(0)..to.min(width))
        .map(|x| {
            let (r, g, b) = rgb(data, width, x, row);
            r as u32 + g as u32 + b as u32
        })
        .min()
        .unwrap_or(u32::MAX)
}

fn paint(view: &naivepost::ui::cut_lane_paint::BarView) -> (Vec<u8>, i32, i32) {
    let surface = naivepost::ui::cut_lane_paint::painted_surface_for_test(view).expect("a surface");
    let width = surface.width();
    let height = surface.height();
    let data = surface.take_data().expect("the pixels are readable");
    (data.to_vec(), width, height)
}

fn whiteish((r, g, b): (u8, u8, u8)) -> bool {
    r >= 220 && g >= 220 && b >= 220
}

fn any_white_in(data: &[u8], width: i32, row: i32, from: i32, to: i32) -> bool {
    (from.max(0)..to.min(width)).any(|x| whiteish(rgb(data, width, x, row)))
}

fn zoom_view(width: f64) -> naivepost::ui::cut_lane_paint::BarView {
    let effect = Fx {
        kind: "zoom".into(),
        t: 0.0,
        dur: width / 4.0,
        ..Default::default()
    };
    naivepost::ui::cut_lane_paint::view_for(&effect, width, ROW_H)
}

/// S3: the ✕ is the band's round badge at the bar's right end, and the caption stops short of its room.
fn f3_8_s3_a_wide_bar_has_no_cross_in_its_middle() {
    assert_eq!(fx_band::KILL_MIN_PX, 32.0);
    assert!(fx_band::kill_open(32.0), "32 px opens the kill");
    assert!(!fx_band::kill_open(31.9), "and 31.9 does not");
    let view = zoom_view(200.0);
    let (data, width, height) = paint(&view);
    let (middle, centre) = (height / 2, width / 2);
    assert!(
        !any_white_in(&data, width, middle, centre - 6, centre + 7),
        "white ink in the bar's middle: the old cross is still drawn"
    );
    let words = Fx {
        kind: "text".into(),
        t: 0.0,
        dur: 50.0,
        text: "WWWWWWWWWWWWWWWWWWWWWW".into(),
        ..Default::default()
    };
    let long = naivepost::ui::cut_lane_paint::view_for(&words, 120.0, ROW_H);
    let (data, width, height) = paint(&long);
    let room = naivepost::ui::cut_band_marks::CROSS_ROOM_PX as i32;
    assert!(
        any_white_in(&data, width, height / 2, 20, width - room),
        "the caption is drawn"
    );
    assert!(
        (0..height).all(|row| !any_white_in(&data, width, row, width - room + 1, width - 3)),
        "the caption runs under the round ✕ at the bar's right end"
    );
}

fn f3_8_s1_a_bar_with_grips_shows_two_end_ticks() {
    assert_eq!(fx_band::GRIP_MIN_PX, 30.0);
    let view = zoom_view(200.0);
    let (data, width, height) = paint(&view);
    let middle = height / 2;
    // The tick sits inside the 1 px border at x 2 and w-3 (`GRIP_TICK_PX`): compared with a bare bar's same columns,
    // not this bar's middle, whose caption ink is light.
    let bare = paint(&naivepost::ui::cut_lane_paint::BarView {
        mark: "",
        text: String::new(),
        ..zoom_view(200.0)
    });
    let at_left = min_channel_sum(&data, width, middle, 2, 3);
    let at_right = min_channel_sum(&data, width, middle, width - 3, width - 2);
    let bare_left = min_channel_sum(&bare.0, bare.1, bare.2 / 2, 2, 3);
    assert!(
        at_left <= bare_left,
        "no grip tick at the left end: {at_left} vs bare {bare_left}"
    );
    assert!(
        at_right <= bare_left,
        "no grip tick at the right end: {at_right} vs bare {bare_left}"
    );
    assert!(
        at_left < 400,
        "the left grip column reads as untouched wash: {at_left}"
    );
    assert!(
        !whiteish(rgb(&data, width, width / 2, middle)),
        "the middle row should be bare wash"
    );

    let thin = zoom_view(fx_band::GRIP_MIN_PX - 1.0);
    let (thin_data, thin_w, thin_h) = paint(&thin);
    let row = thin_h / 2;
    let thin_edge = min_channel_sum(&thin_data, thin_w, row, 1, 4);
    let thin_inside = min_channel_sum(&thin_data, thin_w, row, 8, thin_w - 8);
    assert!(
        thin_edge >= thin_inside,
        "a {} px bar marked a grip it does not have: edge {thin_edge} vs inside {thin_inside}",
        thin_w
    );
}

/// A label is §A.7's tag beside a dashed line, with no kill of its own: it wears neither mark.
fn f3_8_s3_a_label_tag_draws_neither() {
    let effect = Fx {
        kind: "label".into(),
        t: 0.0,
        dur: 50.0,
        text: "intro".into(),
        ..Default::default()
    };
    let view = naivepost::ui::cut_lane_paint::view_for(&effect, 200.0, ROW_H);
    assert_eq!(view.kind, EffectKind::Label);
    let (data, width, height) = paint(&view);
    let middle = height / 2;
    assert!(
        !any_white_in(&data, width, middle, width / 2 - 6, width / 2 + 7),
        "a label's tag drew a kill cross: {:?}",
        rgb(&data, width, width / 2, middle)
    );
    assert!(
        rgb(&data, width, 3, middle).2 > 0,
        "the label's tag stub did not paint at all"
    );
}

/// Two records on separate rows: a 50 s zoom (200 px, kill open) and a 5 s speed (20 px, kill closed).
fn two_records() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 300.0,
            cam: 0,
            ..Default::default()
        }],
        fx: vec![
            Fx {
                kind: "zoom".into(),
                t: 0.0,
                dur: 50.0,
                ..Default::default()
            },
            Fx {
                kind: "speed".into(),
                t: 0.0,
                dur: 5.0,
                rate: 2.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn band_rgb(x: f64, y: f64) -> (u8, u8, u8) {
    let scene = ui::cut_view::band_scene_for();
    let (w, h) = (x as i32 + 20, y as i32 + 20);
    let mut surface =
        gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, w, h).expect("surface");
    {
        let cr = gtk::cairo::Context::new(&surface).expect("context");
        ui::cut_tracks::paint_at(
            &cr,
            &scene,
            f64::from(w),
            f64::from(h),
            naivepost::ui::cut_tracks::THUMB_DEFAULT_PX,
        );
    }
    surface.flush();
    let stride = surface.stride();
    let data = surface.data().expect("pixels");
    rgb(&data, stride / 4, x.round() as i32, y.round() as i32)
}

fn f3_8_s3_the_cross_in_a_bar_is_the_button_that_removes_it(app: &adw::Application) {
    let cut = two_records();
    let window = common::cut_page(app, &cut);
    ui::refresh_effects_lane(&window);
    settle();

    let bar =
        common::band_mark(&window, |mark| matches!(mark, Mark::Bar(0))).expect("the zoom's bar");
    let (x, y, w, h) = bar.rect.expect("a bar is a box");
    let cross = common::band_mark(&window, |mark| matches!(mark, Mark::EffectCross(0)))
        .expect("the wide bar carries its round ✕");
    assert!(
        cross.x > x + w - 26.0 && cross.x < x + w - 6.0 && (cross.y - (y + h / 2.0)).abs() <= 1.0,
        "the ✕ stands at the bar's right end, clear of its grip: bar {:?}, ✕ at {}",
        bar.rect,
        cross.x
    );
    let narrow = common::band_mark(&window, |mark| matches!(mark, Mark::Bar(1)))
        .and_then(|placed| placed.rect)
        .map(|(_, _, w, _)| w)
        .unwrap_or(0.0);
    assert_eq!(
        common::band_mark(&window, |mark| matches!(mark, Mark::EffectCross(1))).is_some(),
        fx_band::kill_open(narrow),
        "the {narrow} px bar offers a ✕ exactly when the rule does"
    );
    // Painted: white ink on the cross's arm, a dark round plate just inside its rim.
    let arm = band_rgb(cross.x + 2.0, cross.y + 2.0);
    let plate = band_rgb(
        cross.x,
        cross.y - naivepost::ui::cut_band_marks::PLATE_R + 1.5,
    );
    assert!(whiteish(arm), "the ✕'s white arm: {arm:?}");
    assert!(
        u32::from(plate.0) + u32::from(plate.1) + u32::from(plate.2) < 360,
        "its round dark plate: {plate:?}"
    );

    let before = ui::window_preview::newest_review_cut().fx.len();
    common::band_click(cross.x, cross.y);
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        before - 1,
        "the ✕ removed nothing"
    );
    assert_eq!(
        status_text(&window),
        fx_band::removed("Zoom"),
        "not the kill sentence"
    );
    common::click(&window, "undo-button");
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        before,
        "one ↶ did not bring it back"
    );
    RAN_WIRE.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn round(app: &adw::Application) {
    step!(
        "f3_8_s3_the_cross_in_a_bar_is_the_button_that_removes_it",
        f3_8_s3_the_cross_in_a_bar_is_the_button_that_removes_it(app)
    );
    release_last_window();
}

#[test]
fn f3_8_s3_the_lane_draws_the_targets_it_answers() {
    let root = std::env::temp_dir().join(format!("np-f38-ink-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    f3_8_s3_a_wide_bar_has_no_cross_in_its_middle();
    f3_8_s1_a_bar_with_grips_shows_two_end_ticks();
    f3_8_s3_a_label_tag_draws_neither();
    common::one_app_round(round);

    assert_eq!(stopped_early(), None, "the activation stopped early");
    assert!(RAN_WIRE.load(Ordering::SeqCst), "the wire check never ran");
    assert_eq!(fx_lane::lane_height_px(1), ROW_H);
}
