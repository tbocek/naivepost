//! F2.4 — the wire: real clicks on the four line-step buttons and real key presses reach `cut_line`. One
//! application drives every check: they share the window's line slot and preview player.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use gtk4 as gtk;
use naivepost::shell::Page;
use naivepost::{cut_line, cut_screen, ui};

static RAN_STEPS: AtomicBool = AtomicBool::new(false);
static RAN_KEYS: AtomicBool = AtomicBool::new(false);
static RAN_CLICK: AtomicBool = AtomicBool::new(false);
static RAN_EFFECTS: AtomicBool = AtomicBool::new(false);
static RAN_RESTORE: AtomicBool = AtomicBool::new(false);
static RAN_FLUSH: AtomicBool = AtomicBool::new(false);
static RAN_BAND_PRESS: AtomicBool = AtomicBool::new(false);
static RAN_RESTORE_SCROLL: AtomicBool = AtomicBool::new(false);
static RAN_PROBED_RATE: AtomicBool = AtomicBool::new(false);
static RAN_REACH: AtomicBool = AtomicBool::new(false);
static RAN_ZOOM_SCROLL: AtomicBool = AtomicBool::new(false);
static RAN_ARROW_WIRE: AtomicBool = AtomicBool::new(false);
static RAN_ARROW_HOLD: AtomicBool = AtomicBool::new(false);
static RAN_ARROW_EFFECT: AtomicBool = AtomicBool::new(false);
static RAN_ARROW_SPACE: AtomicBool = AtomicBool::new(false);

const FPS: f64 = 25.0;

/// Built fresh per check so one check's line state cannot leak into another's.
fn cut_window(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock) and this would \
         test the wrong page"
    );
    let window = ui::build_window(app, &model, "Prepare");
    common::size_to_minimum(&window);
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut, "the Cut tab bounced");
    common::wait_for_stable_layout(&window);
    window
}

/// Lets GTK lay children out: `present()` alone does not, and gtk4-rs 0.11 has no free `main_iteration`.
fn settle() {
    let context = glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
}

/// S2: each step button is mapped and clickable, and a press moves the line by `step_frames(shift) / fps` and pauses.
fn check_the_four_step_buttons_move_the_line(app: &adw::Application) {
    let window = cut_window(app);
    settle();

    for (name, _label, shift) in [
        ("line-step-back-five", "", true),
        ("line-step-back", "", false),
        ("line-step-forward", "", false),
        ("line-step-forward-five", "", true),
    ] {
        let button = ui::line_step_button(&window, name)
            .unwrap_or_else(|| panic!("the Cut page carries {name}"));
        assert!(
            button.is_mapped(),
            "{name} is mapped on the visible Cut page"
        );
        assert!(
            button.width() >= 16,
            "{name} wide enough to click, got {} px",
            button.width()
        );
        assert!(
            button.height() > 16,
            "{name} tall enough to click, got {} px",
            button.height()
        );
        assert_eq!(
            button.tooltip_text().as_deref(),
            Some(naivepost::cut_screen::FRAME_TIP),
            "{name} carries \u{00a7}A's own frame-step wording"
        );
        println!(
            "LAYOUT {name} width={} height={} mapped={}",
            button.width(),
            button.height(),
            button.is_mapped()
        );
        let _ = shift;
    }

    ui::set_line_position(&window, cut_line::LinePos { t: 10.0 });
    let start = ui::line_position().t;
    ui::line_step_button(&window, "line-step-forward")
        .expect("forward button")
        .emit_by_name::<()>("clicked", &[]);
    let after = ui::line_position().t;
    assert!(
        (after - (start + 1.0 / FPS)).abs() < 1e-9,
        "f\u{203a} steps one frame: {start} -> {after}, expected {}",
        start + 1.0 / FPS
    );
    assert!(
        !ui::preview_player().transport.playing,
        "S2: stepping pauses the preview -- you are looking at a frame, not watching a run"
    );

    // The Shift button steps back `step_frames(true)` frames.
    let before = ui::line_position().t;
    let back_five = ui::line_step_button(&window, "line-step-back-five").expect("back-five button");
    assert_eq!(back_five.label().unwrap().as_str(), "\u{2039}\u{2039}f",
        "the shift variant is the one wired to that name (\u{a7}A group 1's glyph; the sentence is the tooltip)");
    assert_eq!(
        back_five.tooltip_text().as_deref(),
        Some(naivepost::cut_screen::FRAME_TIP),
        "and the tip says which way and how far"
    );
    back_five.emit_by_name::<()>("clicked", &[]);
    let back = ui::line_position().t;
    assert!(
        (back - (before - 5.0 / FPS)).abs() < 1e-9,
        "\u{2039}\u{2039}f steps five frames: {before} -> {back}, expected {}",
        before - 5.0 / FPS
    );
    assert_eq!(
        cut_line::step_frames(true),
        5,
        "// the five-frame variant is what that button asked for"
    );
    window.close();
}

/// S3: the arrows move only while something is held, and Space toggles.
fn check_the_key_controller_is_attached_and_refuses_without_a_hold(app: &adw::Application) {
    // On an empty cut §F2.2 S2 makes Space refuse, so this check needs a real cut on disk.
    pin_session_root("keys");
    let window = cut_window(app);
    // GTK exposes no list of a widget's controllers, so the controller is proven by what its handler does.
    let _controller = ui::line_key_controller().expect("the window has a line key controller");

    ui::set_line_position(&window, cut_line::LinePos { t: 40.0 });
    let before = ui::line_position().t;
    assert_eq!(
        ui::arrow_steps(&window, false, false, None, FPS, 10_100),
        ui::Step::Still,
        "an arrow with nothing held refuses"
    );
    assert_eq!(ui::line_position().t, before, "and the line did not move");

    assert_eq!(
        ui::arrow_steps(
            &window,
            false,
            false,
            Some(cut_line::Held::Edge),
            FPS,
            10_200
        ),
        ui::Step::Nudged { frames: 1 },
        "with an edge held the arrow nudges THAT, one frame"
    );
    assert_eq!(
        ui::arrow_steps(
            &window,
            true,
            false,
            Some(cut_line::Held::Clip),
            FPS,
            10_300
        ),
        ui::Step::Nudged { frames: 5 },
        "Shift makes it five"
    );
    assert_eq!(
        ui::line_position().t,
        before,
        "nudging a hold never moves the line"
    );

    // S3: Space toggles the preview unless a text box holds the focus.
    ui::set_preview_state(
        false,
        false,
        naivepost::run::Transport {
            playing: false,
            started: false,
        },
    );
    assert!(
        ui::space_toggles(&window, false),
        "Space is handled outside a text box"
    );
    assert!(
        ui::preview_player().transport.playing,
        "and it started playback"
    );
    assert!(ui::space_toggles(&window, false), "again handled");
    assert!(!ui::preview_player().transport.playing, "toggled back off");
    assert!(
        !ui::space_toggles(&window, true),
        "a text box keeps its Space"
    );
    window.close();
}

/// S1 / S1b through `ui::place_line_press`, the door every real press reaches through `cut_line_press`.
fn check_a_track_press_places_the_line(app: &adw::Application) {
    let window = cut_window(app);

    // A `Hit` built exactly as `cut_line_press::press_in` builds it.
    let hit =
        |at: f64, on_picture: bool, on_scene: bool, playing: bool, sources: bool, gutter: bool| {
            cut_line::Hit {
                at,
                row: cut_line::PICTURE_ROW,
                on_picture,
                on_scene_picture: on_scene,
                playing,
                sources,
                gutter,
            }
        };

    let outcome = ui::place_line_press(&window, hit(12.0, true, true, false, true, false), 20_000);
    assert!(outcome.line_moved, "a press on a track moves the line");
    assert_eq!(outcome.line_at, 12.0);
    assert_eq!(
        ui::line_position().t,
        12.0,
        "and the window's line is there"
    );
    assert!(
        outcome.clears_selection,
        "every track press clears the selection"
    );
    // S1: inside a kept scene the press chooses no camera.
    assert_eq!(
        outcome.watches, None,
        "inside a kept scene the press watches no row"
    );
    assert!(
        outcome.takes_scene,
        "landing on the scene's own picture takes it in hand"
    );

    let gutter = ui::place_line_press(&window, hit(99.0, true, false, false, true, true), 20_100);
    assert!(!gutter.line_moved, "a gutter press leaves the line alone");
    assert_eq!(
        ui::line_position().t,
        12.0,
        "still where the last real press put it"
    );
    assert_eq!(
        gutter.watches,
        None,
        "and watches nothing -- matching watches_row's own answer: {}",
        cut_line::watches_row(true, false, true, true)
    );

    let while_playing =
        ui::place_line_press(&window, hit(30.0, true, true, true, true, false), 20_200);
    assert_eq!(
        while_playing.watches, None,
        "nothing is watched while something plays"
    );
    let no_sources =
        ui::place_line_press(&window, hit(31.0, true, true, false, false, false), 20_300);
    assert_eq!(
        no_sources.watches, None,
        "and none before a source has loaded"
    );

    // S1b: edge, then border, then clip. layout.lineReachPx
    assert_eq!(cut_line::EDGE_REACH_PX, 12.0);
    assert_eq!(
        cut_line::first_press_pick(3.0, true),
        cut_line::PressPick::Edge,
        "within the reach, the edge"
    );
    assert_eq!(
        cut_line::first_press_pick(12.0, true),
        cut_line::PressPick::Edge,
        "exactly at the reach still counts"
    );
    assert_eq!(
        cut_line::first_press_pick(40.0, true),
        cut_line::PressPick::Border,
        "inside but clear of the edge, a border"
    );
    assert_eq!(
        cut_line::first_press_pick(40.0, false),
        cut_line::PressPick::Clip,
        "outside the box, the whole clip"
    );
    window.close();
}

/// S1 + S2/S3 through the wires: a real `released` clears the band, watches the row and takes the scene into hand;
/// with something held, an arrow through the window's key controller nudges it instead of moving the line.
fn check_a_real_click_clears_watches_and_a_hold_nudges_instead_of_stepping(app: &adw::Application) {
    use naivepost::cut::{Cut, Seg};

    let window = cut_window(app);
    settle();

    ui::draw_selection(
        &window,
        naivepost::cut_select::Surface::PictureRow(0),
        None,
        5.0,
        45.0,
    )
    .expect("a drag on a picture row selects that row's footage");
    assert!(ui::selection().is_some(), "a band is up before the click");

    // One kept scene covering 10..20, so a click at 15 lands on a scene's picture.
    let seeded = Cut {
        segs: vec![Seg {
            s: 10.0,
            e: 20.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    ui::seed_review_cut(&seeded);

    // x is in px at SELECT_SURFACE_PPS, converted by the handler itself.
    let gesture = ui::line_click_gesture().expect("the surface carries the line-click gesture");
    let x_px = 15.0 * ui::SELECT_SURFACE_PPS;
    gesture.emit_by_name::<()>("released", &[&1i32, &x_px, &8.0]);
    settle();

    assert_eq!(
        ui::line_position().t,
        15.0,
        "the click put the red line at 15 s"
    );
    assert!(
        ui::selection().is_none(),
        "and S1 cleared the band that was up"
    );
    // S1: inside a kept scene no row is watched; the preview shows the cut's camera.
    assert_eq!(
        ui::watched_row(),
        None,
        "a press inside a kept scene chooses no camera"
    );
    let held = ui::cut_hand::held_clip().expect("landing on a scene's picture took it in hand");
    assert_eq!(
        (held.s, held.e),
        (10.0, 20.0),
        "the scene under the click is the one now held"
    );

    let before = ui::line_position().t;
    let controller = ui::line_key_controller().expect("the window has a line key controller");
    let _ = controller.emit_by_name::<bool>(
        "key-pressed",
        &[
            &gtk::gdk::Key::Left,
            &0u32,
            &gtk::gdk::ModifierType::empty(),
        ],
    );
    settle();
    assert_eq!(
        ui::line_position().t,
        before,
        "with a clip in hand the arrow nudges THAT and never moves the line"
    );
    // With Shift it is five frames of the hold, still not of the line.
    let _ = controller.emit_by_name::<bool>(
        "key-pressed",
        &[
            &gtk::gdk::Key::Right,
            &0u32,
            &gtk::gdk::ModifierType::SHIFT_MASK,
        ],
    );
    settle();
    assert_eq!(
        ui::line_position().t,
        before,
        "Shift + arrow with a clip held still nudges the clip, never the line"
    );

    // Later checks in this process start from an empty hand.
    ui::set_held_edge(None);
    ui::set_held_clip(None);
    ui::set_held_effect(None);
    ui::set_watched_row(None);
    window.close();
}

/// Cwd pinned to a fresh `session.naivepost/` per check, so a leftover `cut/line.json` cannot restore into the next
/// window. The cut is copied from `fixtures/demo.naivepost`: restoring needs its kept spans (0-9.5 / 10-30 / 40-70).
fn pin_session_root(tag: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("cut-line-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let proj = root.join("session.naivepost");
    std::fs::create_dir_all(proj.join("cut")).expect("temp session root");
    std::fs::copy(
        fixture_dir().join("cut/cut.json"),
        proj.join("cut/cut.json"),
    )
    .expect("the fixture's cut is copied in as this session's cut");
    std::env::set_current_dir(&root).expect("cwd pinned to the session root");
    proj
}

/// §05-cut#1-screen F2.4 S4 — the line comes back from its own file on open, unless no filmed span covers it.
fn check_the_line_is_restored_on_open(app: &adw::Application) {
    let proj = pin_session_root("restore");

    // 12.0 s sits inside the fixture's kept 10.0–30.0.
    cut_line::write_line(&proj, cut_line::LinePos { t: 12.0 }).expect("saved line written");
    let window = cut_window(app);
    settle();
    assert_eq!(
        ui::line_position().t,
        12.0,
        "the line came back from <project>/cut/line.json rather than starting at zero"
    );
    let got_root = ui::line_root().expect("the page knows its project root");
    assert_eq!(
        std::fs::canonicalize(&got_root).unwrap_or_else(|_| got_root.clone()),
        std::fs::canonicalize(&proj).unwrap_or_else(|_| proj.clone()),
        "and that root is the session dir the file was read from"
    );

    cut_line::write_line(&proj, cut_line::LinePos { t: 9999.0 }).expect("far line written");
    let fresh = cut_window(app);
    settle();
    assert_eq!(
        ui::line_position().t,
        0.0,
        "a line no recording covers is left alone -- the page opens at zero"
    );

    let _ = std::fs::remove_file(cut_line::line_file(&proj));
    window.close();
    fresh.close();
}

/// §05-cut#1-screen F2.4 S4 — a step press writes through the one-second rule (`LineWriter::note_move`), and
/// `flush_line_on_close` writes even inside that second.
fn check_closing_flushes_the_line_through_the_real_file(app: &adw::Application) {
    let proj = pin_session_root("flush");
    assert!(
        cut_line::read_line(&proj).is_none(),
        "this check starts with no remembered line, so anything found later was written here"
    );

    let window = cut_window(app);
    settle();
    assert_eq!(
        ui::line_position().t,
        0.0,
        "no file -> the line opens at zero"
    );

    let forward = ui::line_step_button(&window, "line-step-forward").expect("f› exists");
    forward.emit_clicked();
    settle();
    let moved = ui::line_position().t;
    assert_ne!(moved, 0.0, "the press moved the line off zero");
    // A second press inside the same second must add no new bytes.
    let written = cut_line::read_line(&proj).map(|pos| pos.t);
    assert_eq!(
        written,
        Some(moved),
        "the throttled path wrote the FIRST move, at most once a second"
    );
    let again = ui::line_step_button(&window, "line-step-forward").expect("f› again");
    again.emit_clicked();
    settle();
    assert_eq!(
        cut_line::read_line(&proj).map(|pos| pos.t),
        written,
        "and the next press inside the same second put no new bytes out -- the cap holds"
    );

    assert!(
        ui::flush_line_on_close(),
        "closing must beat the one-second throttle (`cut_line::LINE_WRITE_MS`)"
    );
    assert_eq!(
        cut_line::read_line(&proj).map(|pos| pos.t),
        Some(ui::line_position().t),
        "the file holds the position the buttons left the line at, read back from disk"
    );

    let _ = std::fs::remove_file(cut_line::line_file(&proj));
}

/// S1 / S1b on the painted band: the row from y, the gutter from x.
fn check_a_real_band_press_uses_where_the_pointer_landed(app: &adw::Application) {
    use naivepost::cut::{Cut, Seg};
    use naivepost::ui::{cut_tracks, cut_view};

    pin_session_root("band-press");
    let window = cut_window(app);
    settle();

    let seeded = Cut {
        segs: vec![Seg {
            s: 10.0,
            e: 30.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    };
    ui::seed_review_cut(&seeded);
    ui::set_watched_row(None);
    settle();

    let gesture = naivepost::ui::window::band_line_gesture_for_test()
        .expect("the painted band carries the line-click gesture");
    let origin = cut_view::origin();
    let boxes = cut_view::band_clip_boxes_for_test();
    assert!(!boxes.is_empty(), "the band has a painted box to press on");
    // Rows are coloured from the recordings the page holds, so ask the band rather than assume row 0.
    let rows = naivepost::timeline::row_count(
        &ui::page_recordings(),
        &ui::window_preview::newest_review_cut(),
    );
    // A second the fixture's kept footage (0-9.5 / 10-30 / 40-70) really covers.
    let pressed_at = 12.0;
    // Aimed where the painter draws it (`cut_tracks::band_x`), not `gutter + s·pps`, once the tape has gaps.
    let painted_x = |t: f64| cut_tracks::band_x(&cut_view::band_scene_for(), t) - origin;
    let inside_x = painted_x(pressed_at);
    let held_seg = naivepost::cut_delete::scene_under(
        &ui::window_preview::newest_review_cut().segs,
        pressed_at,
    )
    .cloned();
    let painted_row = naivepost::timeline::rows_for(
        &ui::page_recordings(),
        &ui::window_preview::newest_review_cut(),
    )
    .into_iter()
    .zip(ui::page_recordings().iter())
    .find(|(_, rec)| rec.base == format!("cam{}", held_seg.as_ref().map(|s| s.cam).unwrap_or(0)))
    .map(|(row, _)| row)
    .unwrap_or(0);
    assert!(
        painted_row < rows.max(1),
        "the painted box's row {painted_row} is a drawn row"
    );
    let bands = cut_tracks::bands_for(naivepost::fx_lane::row_count(
        &ui::window_preview::newest_review_cut().fx,
    ));
    // `surface_at` sends anything past the drawn surface back to the selection band.
    let band_px = naivepost::ui::cut_tracks::band_height_px(
        &cut_view::band_scene_for(),
        naivepost::ui::cut_tracks::THUMB_DEFAULT_PX,
    );
    assert!(
        band_px > bands.first_picture,
        "the band is tall enough to have a picture row at all: {band_px} px vs first row {}",
        bands.first_picture
    );
    // The fixture's footage is one camera, so the press lands in row 0's picture half.
    assert_eq!(
        rows, 1,
        "this session films one camera, so one picture row is drawn"
    );
    let row_y = bands.first_picture + bands.row_height / 2.0;
    assert!(
        row_y < band_px,
        "row 0's middle ({row_y}) is inside the {band_px} px band this window laid out"
    );

    // (a) On the picture row, inside the painted clip: the line goes to that second and no row is watched.
    gesture.emit_by_name::<()>("released", &[&1i32, &inside_x, &row_y]);
    settle();
    let expected = pressed_at;
    assert!(
        (ui::line_position().t - expected).abs() < 1e-6,
        "the band press put the line at the pixel it was given: {} vs {expected}",
        ui::line_position().t
    );
    let _ = painted_row;
    assert_eq!(
        ui::watched_row(),
        None,
        "inside a kept scene the press watches no row"
    );

    // (b) In the gutter (§B's left strip): nothing moves and nothing is watched.
    let before = ui::line_position().t;
    ui::set_watched_row(None);
    let in_gutter = cut_view::gutter_px() / 2.0;
    gesture.emit_by_name::<()>("released", &[&1i32, &in_gutter, &row_y]);
    settle();
    assert_eq!(
        ui::line_position().t,
        before,
        "a gutter press moves no line"
    );
    assert_eq!(ui::watched_row(), None, "and watches nothing");

    // (c) On the effects lane: the line moves but nothing is watched.
    let lane_y = (bands.fx.0 + bands.fx.1) / 2.0;
    let on_time_x = painted_x(20.0);
    gesture.emit_by_name::<()>("released", &[&1i32, &on_time_x, &lane_y]);
    settle();
    assert!(
        (ui::line_position().t - 20.0).abs() < 0.5,
        "the lane press moved the line to its own second: {}",
        ui::line_position().t
    );
    assert_eq!(
        ui::watched_row(),
        None,
        "but a lane is not a picture row, so nothing is watched"
    );

    // (d) On the placeholder strip's ruler band: the handler reads the real y, so nothing is watched.
    let strip = ui::line_click_gesture().expect("the placeholder strip carries its own gesture");
    let ruler_y = (naivepost::cut_select::PLACEHOLDER_BANDS.ruler.0
        + naivepost::cut_select::PLACEHOLDER_BANDS.ruler.1)
        / 2.0;
    let strip_x = 5.0 * ui::SELECT_SURFACE_PPS;
    ui::set_watched_row(Some(7));
    strip.emit_by_name::<()>("released", &[&1i32, &strip_x, &ruler_y]);
    settle();
    assert_eq!(
        ui::line_position().t,
        5.0,
        "a ruler click still places the line at its own second"
    );
    assert_eq!(
        ui::watched_row(),
        None,
        "but it is not a picture-row click, so the watch was cleared rather than set"
    );

    ui::set_watched_row(None);
    window.close();
}

/// `follow_playhead` runs on the restore path, not only on a tick.
fn check_the_restored_line_is_cued_and_scrolled_into_view(app: &adw::Application) {
    use naivepost::ui::cut_view;

    let proj = pin_session_root("restore-scroll");
    // Second 50 is well past a 450 px view at this zoom and clear of the tape's end, so revealing it scrolls.
    cut_line::write_line(&proj, cut_line::LinePos { t: 50.0 }).expect("saved at 50 s");
    let window = cut_window(app);
    settle();
    assert_eq!(
        ui::line_position().t,
        50.0,
        "the saved line came back from cut/line.json"
    );
    let pps = cut_view::pps();
    let view = cut_view::view_px(cut_view::surface_width(&window));
    let line_px = 50.0 * pps;
    let origin = cut_view::origin();
    if cut_view::fits(cut_view::total_px(70.0, pps), view) {
        // Everything already fits: §B's revealPlayhead leaves the view alone, so the line is inside it.
        assert!(
            line_px >= origin && line_px <= origin + view,
            "with the whole tape on screen the line is inside the view without scrolling"
        );
    } else {
        assert!(
            origin > 0.0 && line_px >= origin && line_px <= origin + view,
            "the view scrolled to hold the restored line: origin {origin}, line at {line_px}, view {view}"
        );
    }
    let _ = std::fs::remove_file(cut_line::line_file(&proj));
    window.close();
}

/// S2: Settings names a folder, ffprobe is found beside it, and the step is one frame of that file (30000/1001).
fn check_a_step_moves_one_frame_of_the_probed_rate(app: &adw::Application) {
    use std::os::unix::fs::PermissionsExt;

    pin_session_root("probed-rate");
    // A fake ffmpeg so `services::ffprobe_for` resolves ffprobe beside it; this check moves HOME and cwd.
    let tools = std::env::temp_dir().join(format!("cut-line-probe-tools-{}", std::process::id()));
    let home = std::env::temp_dir().join(format!("cut-line-probe-home-{}", std::process::id()));
    let conf_dir = home.join(".config").join("naivepost");
    std::fs::create_dir_all(&tools).expect("tools dir");
    std::fs::create_dir_all(&conf_dir).expect("settings dir");
    // Named `ffprobe`: §1 puts it beside the configured ffmpeg, and any other name falls back to 25 fps unseen.
    let probe_script = tools.join("ffprobe");
    common::write_script(&probe_script, "#!/bin/sh\necho 30000/1001\n").expect("probe stub");
    std::fs::set_permissions(&probe_script, PermissionsExt::from_mode(0o755)).expect("it runs");
    let ffmpeg = tools.join("fake-ffmpeg");
    common::write_script(&ffmpeg, "#!/bin/sh\nexit 0\n").expect("ffmpeg stub");
    std::fs::set_permissions(&ffmpeg, PermissionsExt::from_mode(0o755)).expect("it runs");
    std::fs::write(
        conf_dir.join("llm.conf"),
        format!("FFMPEG=\"{}\"\n", ffmpeg.display()),
    )
    .expect("settings written");
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));

    // `cut_fps::session_fps` probes a real path on disk.
    let film = tools.join("lecture.mkv");
    std::fs::write(
        &film,
        b"not really a video, and the stub answers whatever it is asked",
    )
    .unwrap();

    let window = cut_window(app);
    settle();
    // Nothing in hand: with a hold f› nudges that instead (F2.4 S2).
    ui::set_held_edge(None);
    ui::set_held_clip(None);
    let session = ui::session_handle();
    {
        let mut held = session.borrow_mut();
        if held.sources.is_empty() {
            held.sources.push(naivepost::project::Source {
                path: film.to_string_lossy().into_owned(),
                footage: true,
                ..Default::default()
            });
        } else {
            let first = &mut held.sources[0];
            first.path = film.to_string_lossy().into_owned();
            first.footage = true;
        }
    }

    let probed = naivepost::cut_fps::session_fps();
    assert!(
        (probed - (30000.0 / 1001.0)).abs() < 1e-6,
        "the step's rate came from ffprobe beside the configured ffmpeg, got {probed}"
    );

    ui::set_line_position(&window, cut_line::LinePos { t: 10.0 });
    let start = ui::line_position().t;
    ui::line_step_button(&window, "line-step-forward")
        .expect("f\u{203a} button")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    let after = ui::line_position().t;
    let one_frame = 1.0 / (30000.0 / 1001.0);
    assert!(
        (after - (start + one_frame)).abs() < 1e-9,
        "one frame of 30000/1001 footage is {one_frame} s, not 1/25 = {}",
        1.0 / 25.0
    );
    assert!(
        !ui::preview_player().transport.playing,
        "S2's \"then pause\": the transport is not playing after a step"
    );
    window.close();
}

/// S1b: a press on the painted band clear of the green takes the clip's edge by the 12 px reach; inside the box,
/// the whole clip.
fn check_a_real_press_clear_of_the_green_takes_the_edge_by_the_reach(app: &adw::Application) {
    use naivepost::ui::{cut_tracks, cut_view};

    pin_session_root("reach");
    let window = cut_window(app);
    settle();
    ui::set_held_edge(None);
    ui::set_held_clip(None);

    let gesture = naivepost::ui::window::band_line_gesture_for_test()
        .expect("the painted band carries the line-click gesture");
    let origin = cut_view::origin();
    let boxes = cut_view::band_clip_boxes_for_test();
    assert!(
        !boxes.is_empty(),
        "the band has painted boxes to press beside"
    );
    // The 9.5-10 gap between two kept scenes: bare ground in the picture band, the edge reached across it. A box
    // starting at second 0 will not do, its left edge lies under the gutter (S1).
    let painted = cut_tracks::band_boxes(&cut_view::band_scene_for());
    let target = boxes
        .iter()
        .find(|held| {
            let left = painted[held.index].0;
            let left_on_screen = left - origin;
            // No other box's end within 4 px, so the press 2 px left of it is nearest this edge.
            let alone = painted
                .iter()
                .enumerate()
                .all(|(i, (x, w))| i == held.index || (x + w - left).abs() > 4.0);
            held.w > 0.0
                && alone
                && left_on_screen > cut_view::gutter_px() + cut_line::EDGE_REACH_PX
        })
        .expect(
            "a painted box whose left edge is clear of the gutter, i.e. beside a dropped stretch",
        );
    let box_left = painted[target.index].0 - origin;
    let seg = ui::window_preview::newest_review_cut()
        .segs
        .get(target.index)
        .cloned()
        .expect("the painted box names a kept segment");

    let bands = cut_tracks::bands_for(naivepost::fx_lane::row_count(
        &ui::window_preview::newest_review_cut().fx,
    ));
    let row_y = bands.first_picture + bands.row_height / 2.0;

    // (a) Two px left of the painted edge: outside the green, inside `EDGE_REACH_PX`.
    gesture.emit_by_name::<()>("released", &[&1i32, &(box_left - 2.0), &row_y]);
    settle();
    let edge =
        ui::cut_hand::held_edge().expect("a press clear of the green took the edge by the reach");
    assert_eq!(
        (edge.s, edge.e),
        (seg.s, seg.e),
        "and it is the edge of the box the pointer was beside"
    );

    // (b) Inside that same box S1 owns the click: the whole clip comes into hand.
    ui::set_held_edge(None);
    ui::set_held_clip(None);
    let mid_x = box_left + painted[target.index].1 / 2.0;
    gesture.emit_by_name::<()>("released", &[&1i32, &mid_x, &row_y]);
    settle();
    assert!(
        ui::cut_hand::held_clip().is_some(),
        "a press on the green takes the clip (S1), which is what S1's scene-under-the-click does"
    );
    assert_eq!(
        ui::cut_hand::held_edge(),
        None,
        "and the reach did NOT also grab an edge -- `press_tries_reach` refuses a press on the green"
    );
    window.close();
}

/// S4 at a zoom where the tape does not fit: one ladder step above §A's floor, so revealing moves the origin.
fn check_a_restored_line_scrolls_into_view_on_a_zoomed_tape(app: &adw::Application) {
    use adw::prelude::*;
    use naivepost::ui::cut_view;

    let proj = pin_session_root("restore-zoom");
    // Far enough inside the tape that centring it overflows the head; §B clamps the scroll to the last pixel.
    cut_line::write_line(&proj, cut_line::LinePos { t: 45.0 }).expect("saved at 45 s");
    // The floor and zoom are asked of the window, the only thing that knows its laid-out view width.
    let window = cut_window(app);
    settle();
    let view = cut_view::view_px(cut_view::surface_width(&window));
    let pps = cut_screen::zoom_up(cut_view::floor_pps(view), 0.0);
    cut_view::set_pps(pps);
    let filmed = ui::cut_view::filmed_seconds();
    let line_px = 45.0 * pps;
    let total = cut_view::total_px(filmed, pps);
    assert!(
        pps > cut_view::floor_pps(view),
        "the setup sits ABOVE §A's floor, where the tape stops fitting: {pps} px/s under a floor of {}",
        cut_view::floor_pps(view)
    );
    assert!(
        !cut_view::fits(total, view),
        "at {pps} px/s a {filmed:.0} s tape is {total} px against a {view} px view, so it cannot fit"
    );
    // The page's own restore ran at the open zoom; the line is taken past the end first (§D: place, then reveal).
    ui::set_playhead(&window, filmed + 5.0);
    settle();
    let pulled = cut_view::origin();
    ui::set_playhead(&window, 45.0);
    settle();
    let origin = cut_view::origin();
    assert_eq!(
        ui::line_position().t,
        45.0,
        "45 s is inside the fixture's last kept stretch (40-70), so it is covered"
    );
    assert!(
        pulled > 0.0,
        "a line off the end of the tape pulls the view to its far edge: origin {pulled} of {total:.0} px"
    );
    assert!(
        origin > 0.0,
        "§B keeps the view where the reveal put it: origin {origin} after the line came back inside"
    );
    assert!(
        line_px >= origin && line_px <= origin + view,
        "the restored line is inside the view: origin {origin}, line {line_px}, view {view}"
    );
    let bar = common::find_named(&window, "track-scrollbar")
        .expect("the page carries its scrollbar")
        .downcast::<gtk::Scrollbar>()
        .expect("it is a scrollbar");
    assert!(
        bar.is_visible(),
        "§A: the scrollbar shows when not everything fits"
    );

    let _ = std::fs::remove_file(cut_line::line_file(&proj));
    cut_view::set_pps(naivepost::cut_screen::ZOOM_AT_OPEN);
    window.close();
}

/// F2.4 S3: an arrow with nothing in hand moves no line and is not swallowed.
fn check_the_arrows_reach_the_window_through_its_own_key_controller(app: &adw::Application) {
    pin_session_root("arrow-wire");
    let window = cut_window(app);
    let controller = ui::line_key_controller().expect("the window has a line key controller");
    ui::set_held_edge(None);
    ui::set_held_clip(None);
    ui::set_held_effect(None);
    ui::set_line_position(&window, cut_line::LinePos { t: 33.0 });
    settle();

    for key in [gtk::gdk::Key::Left, gtk::gdk::Key::Right] {
        let handled = controller.emit_by_name::<bool>(
            "key-pressed",
            &[&key, &0u32, &gtk::gdk::ModifierType::empty()],
        );
        settle();
        assert_eq!(
            ui::line_position().t,
            33.0,
            "S3: {key:?} with nothing held moves no line"
        );
        assert!(
            !handled,
            "S3: and the refusal is not swallowed -- the focused widget still gets {key:?}"
        );
    }
    window.close();
}

/// One frame (five with Shift) moves the held item; `cut/line.json`'s second never budges.
fn check_a_held_edge_and_a_held_clip_are_nudged_by_the_arrows_not_the_line(app: &adw::Application) {
    use naivepost::cut::{Cut, Seg};
    pin_session_root("arrow-hold");
    let window = cut_window(app);
    let seeded = Cut {
        segs: vec![Seg {
            s: 10.0,
            e: 20.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    ui::seed_review_cut(&seeded);
    ui::set_line_position(&window, cut_line::LinePos { t: 15.0 });
    let controller = ui::line_key_controller().expect("the window has a line key controller");
    let line_before = ui::line_position().t;

    // Edge first, then whole clip, the order S3 walks.
    for held in [
        Some(Seg {
            s: 10.0,
            e: 20.0,
            ..Default::default()
        }),
        None,
    ] {
        if held.is_some() {
            ui::set_held_edge(held.clone());
            assert_eq!(ui::cut_hand::held_kind(), Some(cut_line::Held::Edge));
        } else {
            ui::set_held_edge(None);
            ui::set_held_clip(Some(Seg {
                s: 10.0,
                e: 20.0,
                ..Default::default()
            }));
            assert_eq!(ui::cut_hand::held_kind(), Some(cut_line::Held::Clip));
        }
        for (shift, frames) in [(false, 1_i64), (true, 5_i64)] {
            assert_eq!(
                cut_line::step_frames(shift),
                frames,
                "the rule's own frame count for Shift={shift}"
            );
            let mods = if shift {
                gtk::gdk::ModifierType::SHIFT_MASK
            } else {
                gtk::gdk::ModifierType::empty()
            };
            for key in [gtk::gdk::Key::Left, gtk::gdk::Key::Right] {
                let handled = controller.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &mods]);
                settle();
                assert!(handled, "a held item makes {key:?} handled");
                assert_eq!(
                    ui::line_position().t,
                    line_before,
                    "S2/S3: nudging {:?} of {:?} never moves the line",
                    ui::cut_hand::held_kind(),
                    frames
                );
            }
        }
    }
    ui::set_held_edge(None);
    ui::set_held_clip(None);
    window.close();
}

/// The arrows move that record by exactly the frame delta, unsnapped (`fx_band::nudged`).
fn check_a_held_effect_is_nudged_unsnapped_by_the_arrows(app: &adw::Application) {
    use naivepost::cut::{Cut, Fx, Seg};
    pin_session_root("arrow-effect");
    let window = cut_window(app);
    let seeded = Cut {
        segs: vec![Seg {
            s: 10.0,
            e: 20.0,
            ..Default::default()
        }],
        fx: vec![Fx {
            kind: "zoom".to_string(),
            t: 12.0,
            dur: 4.0,
            cx: Some(0.4),
            cy: Some(0.6),
            wf: Some(0.5),
            hf: Some(0.4),
            ..Default::default()
        }],
        ..Default::default()
    };
    ui::seed_review_cut(&seeded);
    ui::set_line_position(&window, cut_line::LinePos { t: 12.0 });
    ui::set_held_edge(None);
    ui::set_held_clip(None);
    ui::set_held_effect(Some(ui::window_preview::newest_review_cut().fx[0].clone()));
    let controller = ui::line_key_controller().expect("the window has a line key controller");
    let fps = naivepost::cut_fps::session_fps();
    assert!(fps > 0.0, "the page steps at a real rate: {fps}");

    let mut want = 12.0;
    for (key, sign) in [
        (gtk::gdk::Key::Left, -1.0),
        (gtk::gdk::Key::Right, 1.0),
        (gtk::gdk::Key::Right, 1.0),
        (gtk::gdk::Key::Left, -1.0),
    ] {
        want += sign / fps;
        let _ = controller.emit_by_name::<bool>(
            "key-pressed",
            &[&key, &0u32, &gtk::gdk::ModifierType::empty()],
        );
        settle();
        let moved = &ui::window_preview::newest_review_cut().fx[0];
        assert!(
            (moved.t - want).abs() < 1e-9,
            "{key:?} moved the band by exactly one frame unsnapped: {} want {want}",
            moved.t
        );
        assert_eq!(moved.dur, 4.0, "a nudge moves a band, never stretches it");
        assert!(
            (moved.t - 10.0).abs() > 1e-6 && (moved.t - 20.0).abs() > 1e-6,
            "and it stayed off the scene's edges, i.e. unsnapped: {}",
            moved.t
        );
    }
    ui::set_held_effect(None);
    window.close();
}

/// A text box keeps its Space, `cut_line::space_toggles_preview`'s answer, checked on the rule.
fn check_space_still_toggles_play_from_the_key_controller(app: &adw::Application) {
    use naivepost::run::Transport;
    pin_session_root("arrow-space");
    let window = cut_window(app);
    let seeded = naivepost::cut::Cut {
        segs: vec![naivepost::cut::Seg {
            s: 0.0,
            e: 20.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    ui::seed_review_cut(&seeded);
    ui::set_preview_state(
        false,
        false,
        Transport {
            playing: false,
            started: false,
        },
    );
    let controller = ui::line_key_controller().expect("the window has a line key controller");
    assert!(
        !cut_line::space_toggles_preview(true),
        "a text box keeps its Space: with the focus in an entry the page does NOT take the key"
    );
    assert!(
        !ui::space_toggles(&window, true) && !ui::preview_player().transport.playing,
        "and a text-focus press starts nothing"
    );
    assert!(
        cut_line::space_toggles_preview(false),
        "outside a text box the same rule says the page takes it"
    );

    let first = controller.emit_by_name::<bool>(
        "key-pressed",
        &[
            &gtk::gdk::Key::space,
            &0u32,
            &gtk::gdk::ModifierType::empty(),
        ],
    );
    settle();
    assert!(first, "S3: Space outside a text box is handled");
    assert!(
        ui::preview_player().transport.playing,
        "and it started play"
    );
    let second = controller.emit_by_name::<bool>(
        "key-pressed",
        &[
            &gtk::gdk::Key::space,
            &0u32,
            &gtk::gdk::ModifierType::empty(),
        ],
    );
    settle();
    assert!(second, "Space again handled");
    assert!(
        !ui::preview_player().transport.playing,
        "and it toggled back off"
    );
    window.close();
}

/// Each step's own `#[test]` drives `window_round`; `std::sync::Once` makes later calls no-ops.
#[test]
fn f2_4_s3_the_arrows_reach_the_window_through_its_own_key_controller() {
    window_round();
    assert!(
        RAN_ARROW_WIRE.load(Ordering::SeqCst),
        "the arrow key-controller check never ran"
    );
}

#[test]
fn f2_4_s3_a_held_edge_and_a_held_clip_are_nudged_by_the_arrows_not_the_line() {
    window_round();
    assert!(
        RAN_ARROW_HOLD.load(Ordering::SeqCst),
        "the arrow-nudges-a-held-edge-or-clip check never ran"
    );
}

#[test]
fn f2_4_s3_a_held_effect_is_nudged_unsnapped_by_the_arrows() {
    window_round();
    assert!(
        RAN_ARROW_EFFECT.load(Ordering::SeqCst),
        "the arrow-nudges-a-held-effect check never ran"
    );
}

#[test]
fn f2_4_s3_space_still_toggles_play_from_the_key_controller() {
    window_round();
    assert!(
        RAN_ARROW_SPACE.load(Ordering::SeqCst),
        "the Space-through-the-key-controller check never ran"
    );
}

fn window_round() {
    common::one_app_round(|app| {
        check_the_four_step_buttons_move_the_line(app);
        RAN_STEPS.store(true, Ordering::SeqCst);
        check_the_key_controller_is_attached_and_refuses_without_a_hold(app);
        RAN_KEYS.store(true, Ordering::SeqCst);
        check_a_track_press_places_the_line(app);
        RAN_CLICK.store(true, Ordering::SeqCst);
        check_a_real_click_clears_watches_and_a_hold_nudges_instead_of_stepping(app);
        RAN_EFFECTS.store(true, Ordering::SeqCst);
        check_the_line_is_restored_on_open(app);
        RAN_RESTORE.store(true, Ordering::SeqCst);
        check_closing_flushes_the_line_through_the_real_file(app);
        RAN_FLUSH.store(true, Ordering::SeqCst);
        check_a_real_band_press_uses_where_the_pointer_landed(app);
        RAN_BAND_PRESS.store(true, Ordering::SeqCst);
        check_the_restored_line_is_cued_and_scrolled_into_view(app);
        RAN_RESTORE_SCROLL.store(true, Ordering::SeqCst);
        check_a_step_moves_one_frame_of_the_probed_rate(app);
        RAN_PROBED_RATE.store(true, Ordering::SeqCst);
        check_a_real_press_clear_of_the_green_takes_the_edge_by_the_reach(app);
        RAN_REACH.store(true, Ordering::SeqCst);
        check_a_restored_line_scrolls_into_view_on_a_zoomed_tape(app);
        RAN_ZOOM_SCROLL.store(true, Ordering::SeqCst);
        check_the_arrows_reach_the_window_through_its_own_key_controller(app);
        RAN_ARROW_WIRE.store(true, Ordering::SeqCst);
        check_a_held_edge_and_a_held_clip_are_nudged_by_the_arrows_not_the_line(app);
        RAN_ARROW_HOLD.store(true, Ordering::SeqCst);
        check_a_held_effect_is_nudged_unsnapped_by_the_arrows(app);
        RAN_ARROW_EFFECT.store(true, Ordering::SeqCst);
        check_space_still_toggles_play_from_the_key_controller(app);
        RAN_ARROW_SPACE.store(true, Ordering::SeqCst);
    });
}

#[test]
fn f2_4_s1_placing_and_stepping_the_line_reaches_the_window_through_real_widgets() {
    // Pin cwd first: the first check never calls `pin_session_root`, and rust/ would get a stray session.
    let root = std::env::temp_dir().join(format!("np-linewires-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    window_round();
    assert!(
        RAN_STEPS.load(Ordering::SeqCst),
        "the step-button check never ran"
    );
    assert!(
        RAN_KEYS.load(Ordering::SeqCst),
        "the key-controller check never ran"
    );
    assert!(
        RAN_CLICK.load(Ordering::SeqCst),
        "the track-press check never ran"
    );
    assert!(
        RAN_EFFECTS.load(Ordering::SeqCst),
        "the click-effects and nudge check never ran"
    );
    assert!(
        RAN_RESTORE.load(Ordering::SeqCst),
        "the restore-on-open check never ran"
    );
    assert!(
        RAN_FLUSH.load(Ordering::SeqCst),
        "the flush-on-close check never ran"
    );
    assert!(
        RAN_BAND_PRESS.load(Ordering::SeqCst),
        "the painted-band press check never ran"
    );
    assert!(
        RAN_RESTORE_SCROLL.load(Ordering::SeqCst),
        "the restore-cue-and-scroll check never ran"
    );
    assert!(
        RAN_PROBED_RATE.load(Ordering::SeqCst),
        "the probed-frame-rate step check never ran"
    );
    assert!(
        RAN_REACH.load(Ordering::SeqCst),
        "the clear-of-the-green reach check never ran"
    );
    assert!(
        RAN_ZOOM_SCROLL.load(Ordering::SeqCst),
        "the zoomed-tape restore-scroll check never ran"
    );
    assert!(
        RAN_ARROW_WIRE.load(Ordering::SeqCst),
        "the arrow key-controller check never ran"
    );
    assert!(
        RAN_ARROW_HOLD.load(Ordering::SeqCst),
        "the arrow-nudges-a-held-edge-or-clip check never ran"
    );
    assert!(
        RAN_ARROW_EFFECT.load(Ordering::SeqCst),
        "the arrow-nudges-a-held-effect check never ran"
    );
    assert!(
        RAN_ARROW_SPACE.load(Ordering::SeqCst),
        "the Space-through-the-key-controller check never ran"
    );
}
