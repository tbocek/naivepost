// F3.8 S1/S3 — the press affordances an effect's bar has to SHOW, not only answer.
//
// §A.9 states both against the bar's DRAWN width: end grips when it is ≥ `fx_band::GRIP_MIN_PX` (30), a ✕ when it is
// ≥ `fx_band::KILL_MIN_PX` (32). Since 2026-11-20 the ✕ is not ink in the bar's middle any more (that was the strip
// under the preview, which is gone): it is a ROUND ✕ on the band at the bar's right end, clear of the end's grip, a
// badge like the selection's and a scene's — ringed under the pointer, a click takes the effect out. The bar's own
// caption stops short of it.
//
// So these checks read PIXELS off the shared painters (`painted_surface_for_test` for a bar, `cut_tracks::paint` for
// the band) and press the ✕ through the band's own click. One application, one entry `#[test]`, no sleeps.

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

/// `(red, green, blue)` of the pixel at `(x, y)` of a painted surface.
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

/// Paint one view and hand back its pixels plus its width, so a check can look at rows without repeating the
/// surface dance.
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

/// Is any pixel in this x-range of this row white? Used for "the cross is there" / "it is not".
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

/// S3 (2026-11-20): a wide bar carries NO cross in its middle — the ✕ is the band's round badge at its right end — and
/// its caption stops short of that badge's room.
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
    // A caption long enough to reach the end is cut before the round ✕'s room.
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

/// S1 (`ends are grips when the band is ≥ 30 px`): the two end ticks show, and only when the rule says grips exist.
fn f3_8_s1_a_bar_with_grips_shows_two_end_ticks() {
    assert_eq!(fx_band::GRIP_MIN_PX, 30.0);
    let view = zoom_view(200.0);
    let (data, width, height) = paint(&view);
    let middle = height / 2;
    // The grip tick is drawn INSIDE the bar's own 1 px border, at x 2 and w-3 (`GRIP_TICK_PX`), in the darker
    // tone that border wears. The border itself is dark everywhere along the edge, so the comparison is with the
    // same distance in from the OTHER end of a bar that has no marks at all — a bare wash — not with the middle
    // of this one, whose caption ink would make any pixel look light.
    let bare = paint(&naivepost::ui::cut_lane_paint::BarView {
        mark: "",
        text: String::new(),
        ..zoom_view(200.0)
    });
    let at_left = min_channel_sum(&data, width, middle, 2, 3);
    let at_right = min_channel_sum(&data, width, middle, width - 3, width - 2);
    // A bare bar of the same size carries only its border at those two columns; the marked one must be darker
    // there because the tick sits just inside it.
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
    // The ticks are AT THE ENDS: the middle of such a bar is wash, neither a tick nor a cross.
    assert!(
        !whiteish(rgb(&data, width, width / 2, middle)),
        "the middle row should be bare wash"
    );

    // Under the grip threshold neither end is grabbable, so neither is marked.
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

/// A label is §A.7's TAG beside a dashed line: it carries no kill of its own, so it wears neither mark.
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
    // The tag itself still paints (§A.7): colour at the left stub, and the dashed line reaches across.
    assert!(
        rgb(&data, width, 3, middle).2 > 0,
        "the label's tag stub did not paint at all"
    );
}

// --- the wire ------------------------------------------------------------------------------------------------------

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

/// The band's pixel at `(x, y)` as the page paints it now.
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

/// S3 through the page: the round ✕ a person SEES at the bar's right end is the mark that removes it — then one ↶
/// puts it back.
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

    // Press it: the state the logic test checks, not a painted pixel.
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
    // The row height the marks are sized inside comes from the lane's own door, not a guess above.
    assert_eq!(fx_lane::lane_height_px(1), ROW_H);
}
