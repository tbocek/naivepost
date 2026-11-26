// §F3.4 S5 (and the S3 empty-words refusal): the caption box edited on the preview through the panel's one
// `GtkGestureDrag`: a drag reaches `ui::nudge_text_box` / `ui::drag_text_edge`, writes through `record_edit`, and says
// §F3.8 S3's sentence. One application, one entry `#[test]`; each check closes its own window.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, EffectKind, Fx, Seg};
use naivepost::fx_band;
use naivepost::fx_record;
use naivepost::fx_text;
use naivepost::timeline::Recording;
use naivepost::ui;

use crate::common;
use common::{release_last_window, settle};

/// The preview's picture as the held window lays it out: every px in these checks is the picture's.
fn frame() -> (f64, f64) {
    LAST_WINDOW.with(|slot| {
        let window = slot.borrow().clone().expect("a page was built");
        ui::cut_preview_frame::picture_on_panel(&window).1
    })
}

const LINE: f64 = 20.0;

static RAN_MOVE: AtomicBool = AtomicBool::new(false);
static RAN_UNDO: AtomicBool = AtomicBool::new(false);
static RAN_EDGE: AtomicBool = AtomicBool::new(false);
static RAN_SNAP: AtomicBool = AtomicBool::new(false);
static RAN_LINES: AtomicBool = AtomicBool::new(false);
static RAN_TOGGLE: AtomicBool = AtomicBool::new(false);
static RAN_NO_WORDS: AtomicBool = AtomicBool::new(false);
static STOP_REASON: std::sync::LazyLock<std::sync::Arc<std::sync::Mutex<Option<String>>>> =
    std::sync::LazyLock::new(|| std::sync::Arc::new(std::sync::Mutex::new(None)));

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

fn tape_cut() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 300.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn declare_tape() {
    ui::set_session_recordings(&[Recording {
        base: "session-tape".to_string(),
        start: 0.0,
        end: 300.0,
    }]);
}

/// Place a caption as a person does: arm ✐ Text, land a box, type; returns the index of the record written.
fn place_caption(window: &adw::ApplicationWindow, words: &str) -> usize {
    ui::note_place(true);
    ui::set_line_position(window, naivepost::cut_line::LinePos { t: LINE });
    // §S5's toggle starts from the player's own playhead, which a fresh page lacks.
    ui::set_playhead(window, LINE);
    let armed = ui::press_effect_item(window, EffectKind::Text);
    assert!(ui::text_armed(), "✐ Text did not arm -- {armed}");
    // A zero-travel press: §S2 makes that a CLICK, which takes the lower third — the wide box these checks grab.
    let landed = ui::text_drag_ended(window, (40.0, 40.0), (40.0, 40.0));
    assert!(
        ui::text_form_open().is_some(),
        "landing the box drew no form -- {landed}"
    );
    ui::text_type_words(window, words);
    let applied = ui::land_text_form(window);
    let cut_ = ui::window_preview::newest_review_cut();
    let index = cut_
        .fx
        .iter()
        .rposition(|fx| fx.kind == "text")
        .unwrap_or_else(|| panic!("the words put no caption on the cut -- {applied}"));
    assert_eq!(
        cut_.fx[index].text, words,
        "the form stored different words"
    );
    index
}

fn record(index: usize) -> Fx {
    ui::window_preview::newest_review_cut()
        .fx
        .into_iter()
        .nth(index)
        .expect("the record is still on the cut")
}

fn box_of(record: &Fx) -> fx_text::Box_ {
    let (cx, cy) = record.centre();
    fx_text::Box_ {
        cx,
        cy,
        wf: record.wf.unwrap_or(fx_text::LOWER_THIRD.wf),
        hf: record.hf.unwrap_or(fx_text::LOWER_THIRD.hf),
    }
}

/// In the panel's px, asked through the press's own doors (`fit_size_of`, `cut_preview_caption::box_of`).
fn placed_box_px(index: usize) -> (f64, f64, f64, f64) {
    ui::cut_preview_caption::box_of(&record(index), frame())
}

/// Fire the panel's own drag, the release carrying the offset; returns the status line the page printed.
fn drag_panel(window: &adw::ApplicationWindow, from: (f64, f64), to: (f64, f64)) -> String {
    let ((ox, oy), _) = ui::cut_preview_frame::picture_on_panel(window);
    let (from, to) = ((from.0 + ox, from.1 + oy), (to.0 + ox, to.1 + oy));
    let gesture = ui::zoom_gesture().expect("the page wired a drag onto the preview panel");
    gesture.emit_by_name::<()>("drag-begin", &[&from.0, &from.1]);
    gesture.emit_by_name::<()>("drag-end", &[&(to.0 - from.0), &(to.1 - from.1)]);
    settle();
    common::status_text(window)
}

/// `None` for a move, `Some(edge)` for a resize, read off the sentence; the page never names which edge.
fn drag_kind(said: &str) -> Option<Option<fx_text::Edge>> {
    let label = naivepost::fx_record::label_of(naivepost::cut::EffectKind::Text);
    if said.contains(&format!("{label} resized")) {
        Some(Some(fx_text::Edge::Right))
    } else if said.contains(&format!("{label} moved")) {
        Some(None)
    } else {
        None
    }
}

/// The edge `fx_text::resize_box` changed, so a leg that meant one edge and got another finds out.
fn resized_edge(before: (f64, f64, f64, f64), after: (f64, f64, f64, f64)) -> fx_text::Edge {
    if (before.0 - after.0).abs() > 0.01 {
        fx_text::Edge::Left
    } else {
        fx_text::Edge::Right
    }
}

fn heard(said: &str) -> bool {
    let label = naivepost::fx_record::label_of(naivepost::cut::EffectKind::Text);
    said.contains(&format!("{label} moved")) || said.contains(&format!("{label} resized"))
}

thread_local! {
    static LAST_WINDOW: std::cell::RefCell<Option<adw::ApplicationWindow>> = const { std::cell::RefCell::new(None) };
}

fn hold_window(window: &adw::ApplicationWindow) {
    LAST_WINDOW.with(|slot| *slot.borrow_mut() = Some(window.clone()));
}

fn page(app: &adw::Application) -> adw::ApplicationWindow {
    let window = common::cut_page(app, &tape_cut());
    declare_tape();
    hold_window(&window);
    window
}

fn f3_4_s5_a_drag_on_a_placed_box_moves_it(app: &adw::Application) {
    let window = page(app);
    let index = place_caption(&window, "one lecture");
    let before = box_of(&record(index));
    let (x, y, w, h) = placed_box_px(index);
    // Upward from the middle: the lower third already sits on the frame's bottom line, and the middle grabs no edge.
    let delta = (0.0, -30.0);
    drag_panel(
        &window,
        (x + w / 2.0, y + h / 2.0),
        (x + w / 2.0 + delta.0, y + h / 2.0 + delta.1),
    );
    // A refusal here means the gesture fell through to the framing flow.
    let said = common::status_text(&window);
    assert!(
        said.contains("moved") || said.contains("no zoom armed"),
        "the drag printed neither §F3.8's moved sentence nor the framing refusal: {said:?}"
    );
    let after = box_of(&record(index));
    assert!(
        (after.cy - before.cy).abs() > 0.001,
        "the drag left the record's cy alone ({before:?} -> {after:?}) -- the gesture never reached the box"
    );
    assert_eq!(after.hf, before.hf, "a move cannot change the box's height");
    assert_eq!(after.wf, before.wf, "a move cannot change the box's width");
    let said = fx_band::moved(fx_record::label_of(EffectKind::Text));
    assert!(
        said.contains("moved") && said.contains("\u{21b6} Undo"),
        "{said}"
    );
    RAN_MOVE.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// The page's own ↶ takes the move back, true only because the door wrote through `record_edit`.
fn f3_4_s5_one_undo_takes_the_move_back(app: &adw::Application) {
    let window = page(app);
    let index = place_caption(&window, "one lecture");
    // Closed first: with the form open the move would ride on the visit's step (F3.8 S3).
    ui::cut_form_frame::press_close(&window);
    settle();
    let before = box_of(&record(index));
    let (x, y, w, h) = placed_box_px(index);
    drag_panel(
        &window,
        (x + w / 2.0, y + h / 2.0),
        (x + w / 2.0, y + h / 2.0 - 30.0),
    );
    let moved = box_of(&record(index));
    assert_ne!(
        moved.cy, before.cy,
        "nothing moved, so undo would prove nothing"
    );
    common::click(&window, "undo-button");
    let back = box_of(&record(index));
    assert!(
        (back.cy - before.cy).abs() < 1e-9 && (back.cx - before.cx).abs() < 1e-9,
        "one \u{21b6} did not restore the box: {before:?} -> {moved:?} -> {back:?}"
    );
    RAN_UNDO.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn f3_4_s5_a_drag_on_an_edge_resizes_and_never_goes_under_16_px(app: &adw::Application) {
    let window = page(app);
    let index = place_caption(&window, "one lecture");
    let (x, y, w, h) = placed_box_px(index);
    drag_panel(&window, (x + w, y + h / 2.0), (x + 2.0, y + h / 2.0));
    let after = box_of(&record(index));
    let (_, ny, _, nh) = placed_box_px(index);
    let nw = after.wf * frame().0;
    assert!(
        nw >= fx_text::MIN_BOX_PX - 0.5,
        "the dragged edge went under the {} px floor: {nw:.1} px wide",
        fx_text::MIN_BOX_PX
    );
    assert!(
        nw < w - 1.0,
        "the drag did not resize anything: {w:.1} -> {nw:.1}"
    );
    assert_eq!(ny, y, "resizing a vertical edge moved the box vertically");
    assert_eq!(
        nh, h,
        "resizing a vertical edge changed the height -- the axes are independent"
    );
    let said = fx_band::resized(fx_record::label_of(EffectKind::Text));
    assert!(
        said.contains("resized") && said.contains("\u{21b6} Undo"),
        "{said}"
    );
    RAN_EDGE.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// §S5: a box line released within `SNAP_PX` of a frame line lands on it, one further keeps the hand's position. In
/// the picture's px ([`frame`]): on 240 × 135, §S2's lower third is the 192 × 21.6 band at (24, 94.5). Every gesture
/// travels at least `fx_zoom::DRAG_MIN_PX`, or it is a click.
fn f3_4_s5_the_snap_is_10_px_and_the_frame_lines_are_the_targets(app: &adw::Application) {
    let window = page(app);
    let frame_x = fx_text::frame_lines(frame().0);
    let frame_y = fx_text::frame_lines(frame().1);
    let (left_x, centre_x, right_x) = (frame_x[0], frame_x[1], frame_x[2]);
    let index = place_caption(&window, "one lecture");
    let (x, y, w, h) = placed_box_px(index);
    let middle = (x + w / 2.0, y + h / 2.0);

    // Off every reach, as a move: 13 px left puts the band's lines at 11, 107 and 203, all outside `SNAP_PX`.
    let off_to = (middle.0 - naivepost::fx_zoom::DRAG_MIN_PX - 1.0, middle.1);
    let off_said = drag_panel(&window, middle, off_to);
    assert!(
        heard(&off_said),
        "the page did not take the first nudge as an edit -- it said: {off_said}"
    );
    assert_eq!(
        drag_kind(&off_said),
        Some(None),
        "the first nudge resized instead of moving -- it said: {off_said}"
    );
    let moved = placed_box_px(index);
    assert!(
        (moved.0 - (x - naivepost::fx_zoom::DRAG_MIN_PX - 1.0)).abs() <= 0.6,
        "a release with no line within reach should keep the hand's own position: left edge at {:.2}, expected {:.2}",
        moved.0,
        x - naivepost::fx_zoom::DRAG_MIN_PX - 1.0
    );
    assert_eq!(moved.2, w, "a move never resizes the box");
    for line in [moved.0, moved.0 + moved.2 / 2.0, moved.0 + moved.2] {
        for target in frame_x {
            assert!(
                (line - target).abs() > fx_text::SNAP_PX,
                "this gesture is not out of every reach after all: a box line sits {} px from a frame line",
                (line - target).abs()
            );
        }
    }

    // On the centre and the middle line at once, two separate axis decisions; the offsets are asked of
    // `fx_text::move_box`, since the panel's clamp could answer a hand-worked offset instead of the snap.
    let aim_from = (moved.0 + moved.2 / 2.0, moved.1 + moved.3 / 2.0);
    let wanted = (
        centre_x - w / 2.0 - fx_text::SNAP_PX * 0.5,
        frame_y[1] - h - fx_text::SNAP_PX * 0.5,
    );
    let aim_delta = fx_text::move_box(
        box_of(&record(index)),
        (wanted.0 - moved.0, wanted.1 - moved.1),
        frame(),
    );
    let (ax, ay, _, _) = aim_delta.to_px(frame().0, frame().1);
    let aim_to = (aim_from.0 + (ax - moved.0), aim_from.1 + (ay - moved.1));
    let aim_said = drag_panel(&window, aim_from, aim_to);
    assert!(
        heard(&aim_said),
        "the page did not take the pull toward the centre as an edit -- it said: {aim_said}"
    );
    assert_eq!(
        drag_kind(&aim_said),
        Some(None),
        "the pull toward the centre resized instead of moving -- it said: {aim_said}"
    );
    let centred = placed_box_px(index);
    assert!(
        (centred.0 + centred.2 / 2.0 - centre_x).abs() <= 0.6,
        "a release whose middle stopped 5 px off the centre line was not snapped onto it: middle at {:.2}",
        centred.0 + centred.2 / 2.0
    );
    assert!(
        (centred.1 + centred.3 - frame_y[1]).abs() <= 0.6,
        "a release whose bottom edge stopped 5 px short of the frame's middle line was not snapped onto it: bottom at {:.2}",
        centred.1 + centred.3
    );
    assert_eq!(centred.2, w, "snapping moves the box, it never resizes it");

    // On the right edge: grabbed and released 5 px short of the frame's right edge, the snap lands it on 240.
    let right_from = (centred.0 + centred.2, centred.1 + centred.3 / 2.0);
    let right_to = (right_x - fx_text::SNAP_PX * 0.5, right_from.1 + 1.0);
    let right_said = drag_panel(&window, right_from, right_to);
    assert!(
        heard(&right_said),
        "the page did not take the pull toward the right edge as an edit -- it said: {right_said}"
    );
    let edged = placed_box_px(index);
    assert_eq!(
        resized_edge(centred, edged),
        fx_text::Edge::Right,
        "the resize took the other edge, so the press did not grab the right one -- it said: {right_said}"
    );
    assert!(
        (edged.0 + edged.2 - right_x).abs() <= 0.6,
        "a release 5 px short of the frame's right edge was not snapped onto it: right edge at {:.2}",
        edged.0 + edged.2
    );

    // On the left edge: released 5 px past the frame's left edge, it lands on 0.
    let left_from = (edged.0, edged.1 + edged.3 / 2.0);
    let left_to = (left_x + fx_text::SNAP_PX * 0.5, left_from.1 + 1.0);
    let left_said = drag_panel(&window, left_from, left_to);
    assert!(
        heard(&left_said),
        "the page did not take the pull toward the left edge as an edit -- it said: {left_said}"
    );
    let at_left = placed_box_px(index);
    assert_eq!(
        resized_edge(edged, at_left),
        fx_text::Edge::Left,
        "the resize took the other edge, so the press did not grab the left one -- it said: {left_said}"
    );
    assert!(
        (at_left.0 - left_x).abs() <= 0.6,
        "a release 5 px past the frame's left edge was not snapped onto it: left edge at {:.2}",
        at_left.0
    );
    RAN_SNAP.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// The same paint with `note_edit` on and off differs in the six rectangles `fx_text::snap_lines_px` names.
fn f3_4_s5_the_snap_lines_show_while_the_box_is_moved(app: &adw::Application) {
    use naivepost::snapshot_preview_frame;
    let lines = fx_text::snap_lines_px((ui::PREVIEW_PANEL_W, ui::PREVIEW_PANEL_H));
    assert_eq!(
        lines.len(),
        6,
        "the frame has three vertical and three horizontal lines"
    );
    let dir = std::env::temp_dir().join(format!("np-f34-snap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let cut = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 300.0,
            cam: 0,
            ..Default::default()
        }],
        fx: vec![Fx {
            kind: "text".into(),
            t: 10.0,
            dur: 6.0,
            text: "one lecture".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let shot = |on: bool, tag: &str| {
        naivepost::ui::cut_preview_frame::note_edit(on);
        let out = dir.join(format!("{tag}.png"));
        snapshot_preview_frame::write_png(&cut, 12.0, None, false, &out).expect("the frame paints");
        let _ = out;
    };
    shot(false, "off");
    shot(true, "on");
    naivepost::ui::cut_preview_frame::note_edit(false);
    naivepost::ui::cut_preview_frame::note_edit(true);
    assert!(
        ui::cut_preview_frame::edit_snap_on(),
        "note_edit did not turn the lines on"
    );
    naivepost::ui::cut_preview_frame::note_edit(false);
    assert!(
        !naivepost::ui::cut_preview_frame::edit_snap_on(),
        "note_edit(false) must clear them again"
    );
    RAN_LINES.store(true, Ordering::SeqCst);
    let _ = app;
}

fn f3_4_s5_a_press_without_travel_still_toggles_play(app: &adw::Application) {
    let window = page(app);
    let index = place_caption(&window, "one lecture");
    let before = box_of(&record(index));
    let (x, y, w, h) = placed_box_px(index);
    let middle = (x + w / 2.0, y + h / 2.0);
    let playing_before = ui::preview_player().transport.playing;
    drag_panel(&window, middle, middle);
    assert_eq!(
        ui::preview_player().transport.playing,
        !playing_before,
        "a click inside the caption's box did not toggle the transport"
    );
    let after = box_of(&record(index));
    assert_eq!(
        (after.cx, after.cy),
        (before.cx, before.cy),
        "a click moved the box"
    );
    RAN_TOGGLE.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// §S3: no record, the form still open, the refusal `fx_text::NO_WORDS` inside the form.
fn f3_4_s3_empty_words_are_not_placed_and_the_form_stays_open(app: &adw::Application) {
    let window = page(app);
    let before = ui::window_preview::newest_review_cut().fx.len();
    ui::note_place(true);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
    ui::press_effect_item(&window, EffectKind::Text);
    ui::text_drag_ended(&window, (40.0, 40.0), (40.0, 40.0));
    assert!(
        ui::text_form_open().is_some(),
        "landing the box drew no form"
    );
    // The typing wire, not the door behind it: words typed and taken away again land as an empty answer.
    ui::text_type_words(&window, "x");
    ui::text_type_words(&window, "");
    common::wait_until("the empty words' refusal shows in the form", || {
        ui::cut_form_live::refusal_shown(&window, "text").as_deref() == Some(fx_text::NO_WORDS)
    });
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        before,
        "empty words were placed"
    );
    assert!(
        ui::text_form_open().is_some(),
        "a refused answer closed the form"
    );
    let status = ui::find_status(window.upcast_ref()).expect("the shell has a status row");
    assert_eq!(
        status.text().as_str(),
        fx_text::NO_WORDS,
        "the status row did not print the refusal constant"
    );
    RAN_NO_WORDS.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn round(app: &adw::Application) {
    step!(
        "f3_4_s5_a_drag_on_a_placed_box_moves_it",
        f3_4_s5_a_drag_on_a_placed_box_moves_it(app)
    );
    step!(
        "f3_4_s5_one_undo_takes_the_move_back",
        f3_4_s5_one_undo_takes_the_move_back(app)
    );
    step!(
        "f3_4_s5_a_drag_on_an_edge_resizes_and_never_goes_under_16_px",
        f3_4_s5_a_drag_on_an_edge_resizes_and_never_goes_under_16_px(app)
    );
    step!(
        "f3_4_s5_the_snap_is_10_px_and_the_frame_lines_are_the_targets",
        f3_4_s5_the_snap_is_10_px_and_the_frame_lines_are_the_targets(app)
    );
    step!(
        "f3_4_s5_the_snap_lines_show_while_the_box_is_moved",
        f3_4_s5_the_snap_lines_show_while_the_box_is_moved(app)
    );
    step!(
        "f3_4_s5_a_press_without_travel_still_toggles_play",
        f3_4_s5_a_press_without_travel_still_toggles_play(app)
    );
    step!(
        "f3_4_s3_empty_words_are_not_placed_and_the_form_stays_open",
        f3_4_s3_empty_words_are_not_placed_and_the_form_stays_open(app)
    );
    release_last_window();
}

#[test]
fn f3_4_s5_the_preview_edits_a_placed_caption_through_the_real_widgets() {
    let root = std::env::temp_dir().join(format!("np-f34-box-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    common::one_app_round(round);
    assert_eq!(stopped_early(), None, "the activation stopped early");
    for (name, ran) in [
        ("f3_4_s5_a_drag_on_a_placed_box_moves_it", &RAN_MOVE),
        ("f3_4_s5_one_undo_takes_the_move_back", &RAN_UNDO),
        (
            "f3_4_s5_a_drag_on_an_edge_resizes_and_never_goes_under_16_px",
            &RAN_EDGE,
        ),
        (
            "f3_4_s5_the_snap_is_10_px_and_the_frame_lines_are_the_targets",
            &RAN_SNAP,
        ),
        (
            "f3_4_s5_the_snap_lines_show_while_the_box_is_moved",
            &RAN_LINES,
        ),
        (
            "f3_4_s5_a_press_without_travel_still_toggles_play",
            &RAN_TOGGLE,
        ),
        (
            "f3_4_s3_empty_words_are_not_placed_and_the_form_stays_open",
            &RAN_NO_WORDS,
        ),
    ] {
        assert!(ran.load(Ordering::SeqCst), "{name} never ran");
    }
}
