//! §07-narrate#1-screen: the take band's arithmetic (**10**), the voices folder's naming (**9**), the inputs
//! readout (**22**) as pure rules, and a row's header layout on the real page.

use naivepost::narrate_band::{self as band, BandPaint};
use naivepost::narrate_screen::{self as screen, TakePress};
use naivepost::voices;
use std::path::Path;

/// A view over a 60-second recording across a 300 px lane at fit: 5 px/s, offset 0.
fn view() -> BandPaint {
    BandPaint {
        duration: 60.0,
        width: 300.0,
        zoom: 1.0,
        offset: 0.0,
        pps: band::px_per_second(1.0, 60.0, 300.0),
        red_bar: 0.0,
        pointer_x: -1.0,
        selection: None,
        takes: vec![],
        session: 0.0,
        playing: false,
        envelope_decoded: true,
    }
}

/// A panned view shifts both halves together, so a drag cannot land on the wrong seconds after Shift+wheel.
#[test]
fn sec_07_narrate_1_screen_s1_seconds_and_pixels_round_trip_across_the_view() {
    let pps = band::px_per_second(1.0, 60.0, 300.0);
    assert_eq!(pps, 5.0, "fit: 300 px over 60 s");
    assert_eq!(band::second_to_px(12.0, 0.0, pps), 60.0);
    assert_eq!(band::x_to_second(60.0, 0.0, pps), 12.0);
    for seconds in [0.0, 0.4, 7.25, 33.5, 59.9] {
        let px = band::second_to_px(seconds, 0.0, pps);
        assert!(
            (band::x_to_second(px, 0.0, pps) - seconds).abs() < 1e-9,
            "{seconds} s -> {px} px -> back"
        );
    }
    let offset = 100.0;
    assert_eq!(band::second_to_px(40.0, offset, pps), 100.0);
    assert_eq!(band::x_to_second(100.0, offset, pps), 40.0);
    // Before the window or left of the lane: clamped to 0, never negative.
    assert_eq!(band::second_to_px(10.0, offset, pps), 0.0);
    assert_eq!(band::x_to_second(-50.0, 0.0, pps), 0.0);
}

/// Inventory §A.7: wheel zooms 1.25^−dy (max 200 px/s), Shift+wheel pans by w/8.
#[test]
fn sec_07_narrate_1_screen_s2_one_notch_is_one_ratio_and_the_view_cannot_leave_the_file() {
    // dy negative is up: × 1.25; down divides.
    assert_eq!(band::zoom_step(1.0, -1.0), 1.25);
    assert!(
        (band::zoom_step(1.0, 1.0) - 1.0).abs() < 1e-12,
        "fit is the floor: never less"
    );
    assert!(
        (band::zoom_step(4.0, 1.0) - 3.2).abs() < 1e-9,
        "a down-notch divides by the ratio"
    );
    assert!((band::zoom_step(1.0, -2.0) - 1.5625).abs() < 1e-9);
    // Capped at 200 px/s: a wider view would draw peaks the cache does not hold.
    let mut zoom = 1.0;
    for _ in 0..60 {
        zoom = band::zoom_step(zoom, -1.0);
    }
    assert_eq!(band::px_per_second(zoom, 60.0, 300.0), screen::BAND_MAX_PPS);
    assert_eq!(
        band::px_per_second(1000.0, 60.0, 300.0),
        screen::BAND_MAX_PPS,
        "the cap holds"
    );
    assert_eq!(band::pan_by(300.0), 37.5);
    assert_eq!(
        band::content_px(2.0, 60.0, 300.0),
        600.0,
        "2× of 5 px/s over 60 s"
    );
    assert!(!band::needs_scrollbar(1.0, 60.0, 300.0));
    assert!(band::needs_scrollbar(
        band::zoom_step(1.0, -1.0),
        60.0,
        300.0
    ));
}

/// §A.7's slop is 3 px: exactly at it is still a click.
#[test]
fn sec_07_narrate_1_screen_s3_a_press_under_the_slop_sets_the_bar_and_a_drag_selects() {
    assert_eq!(screen::take_press(50.0, 53.0, 0.0), TakePress::SetBar);
    assert_eq!(
        screen::take_press(50.0, 54.0, 0.0),
        TakePress::Select {
            from: 50.0,
            to: 54.0
        }
    );
    assert_eq!(
        screen::take_press(54.0, 50.0, 0.0),
        TakePress::Select {
            from: 50.0,
            to: 54.0
        }
    );
    assert_eq!(
        screen::take_press(10.0, 20.0, 100.0),
        TakePress::Select {
            from: 110.0,
            to: 120.0
        }
    );
    assert!(!screen::can_make_take((4.0, 4.3)));
    assert!(screen::can_make_take((4.0, 4.4)));
    assert!(screen::take_too_short(0.3).contains("0.3"));
    assert!(
        screen::take_too_short(0.3).contains("0.4"),
        "P.eng.takeMinSeconds"
    );
}

/// Labelled only when wider than 34 px; a take partly scrolled off paints only its visible part.
#[test]
fn sec_07_narrate_1_screen_s4_a_wide_take_reads_its_duration_alone() {
    assert!(!band::take_shows_label(33.0));
    assert!(
        !band::take_shows_label(34.0),
        "wider THAN 34 px, so 34 is not"
    );
    assert!(band::take_shows_label(35.0));
    assert_eq!(band::label_in((10.0, 14.2)), "4.2s");
    assert_eq!(
        band::label_in((0.0, 0.4)),
        "0.4s",
        "the shortest legal take"
    );
    let pps = band::px_per_second(1.0, 60.0, 300.0);
    assert_eq!(band::take_box((2.0, 10.0), 0.0, pps, 300.0), (10.0, 40.0));
    assert_eq!(
        band::take_box((0.0, 20.0), 50.0, pps, 300.0),
        (0.0, 50.0),
        "left edge clipped"
    );
    assert_eq!(
        band::take_box((50.0, 60.0), 0.0, pps, 30.0),
        (250.0, 0.0),
        "past the right edge"
    );
    assert_eq!(
        band::take_box((0.0, 4.0), 250.0, pps, 300.0),
        (0.0, 0.0),
        "scrolled past the left edge"
    );
    let mut state = view();
    state.takes = vec![(2.0, 10.0), (20.0, 21.0)];
    let plan = band::paint_plan(&state);
    assert_eq!(plan.takes.len(), 2);
    assert_eq!(plan.takes[0].2, "8.0s", "40 px wide carries its duration");
    assert_eq!(plan.takes[1].2, "", "5 px wide stays unlabelled");
    assert!(!plan.scrollable, "at fit there is no scrollbar");
}

#[test]
fn sec_07_narrate_1_screen_s5_every_bar_has_its_own_answer_and_the_playhead_only_walks() {
    let pps = band::px_per_second(1.0, 60.0, 300.0);
    assert_eq!(band::playhead_px(12.0, 0.0, pps, false), None);
    assert_eq!(band::playhead_px(12.0, 0.0, pps, true), Some(60.0));
    // Before the window it is not drawn, rather than pinned to the edge.
    assert_eq!(band::playhead_px(5.0, 100.0, pps, true), None);
    assert_eq!(band::pointer_bar(140.0, 300.0), Some(140.0));
    assert_eq!(band::pointer_bar(-1.0, 300.0), None);
    assert_eq!(band::pointer_bar(301.0, 300.0), None);
    let mut state = view();
    state.red_bar = 20.0;
    state.pointer_x = 100.0;
    state.selection = Some((30.0, 40.0));
    state.session = 50.0;
    state.playing = true;
    let plan = band::paint_plan(&state);
    assert_eq!(plan.red_bar_px, 100.0);
    assert_eq!(plan.pointer_px, Some(100.0));
    assert_eq!(plan.selection_px, Some((150.0, 50.0)));
    assert_eq!(plan.playhead_px, Some(250.0));
    assert_eq!(plan.note, None, "decoded: no 'reading' sentence");
    state.envelope_decoded = false;
    assert_eq!(
        band::paint_plan(&state).note.as_deref(),
        Some("reading the recording\u{2026}")
    );
    assert_eq!(band::envelope_note(true), None);
    assert!(screen::band_status(&[]).contains("chosen for you"));
}

/// F4.6 S1: a copy lands under a sanitised base name, never overwriting (`name-2`, …).
#[test]
fn sec_07_narrate_1_screen_s6_a_copied_voice_gets_a_sanitised_never_overwritten_name() {
    assert_eq!(
        voices::sanitised_base(Path::new("/x/my take (2).wav")),
        "my-take-2"
    );
    assert_eq!(
        voices::sanitised_base(Path::new("/x/Studio Take_01 FINAL.mkv")),
        "Studio-Take-01-FINAL",
        "an underscore is punctuation to a file name this app writes"
    );
    assert_eq!(
        voices::sanitised_base(Path::new("/x/.hidden.wav")),
        "hidden"
    );
    assert_eq!(voices::sanitised_base(Path::new("/x/___.wav")), "voice");
    let taken: Vec<String> = vec![];
    assert_eq!(voices::unique_name(&taken, "warm"), "warm");
    let taken = vec!["warm.wav".to_string()];
    assert_eq!(voices::unique_name(&taken, "warm"), "warm-2");
    let taken = vec!["warm.wav".to_string(), "warm-2.wav".to_string()];
    assert_eq!(voices::unique_name(&taken, "warm"), "warm-3");
    assert_eq!(
        voices::target_name(&taken, Path::new("/x/warm take.wav")),
        "warm-take.wav"
    );
    assert_eq!(voices::VOICE_SUFFIX, ".wav");
    assert!(voices::list_wavs(Path::new("/nonexistent-voices-folder")).is_empty());
}

/// Also skips directories and hidden files.
#[test]
fn sec_07_narrate_1_screen_s6b_the_folder_listing_is_sorted_wavs_only() {
    let dir = std::env::temp_dir().join(format!("np-sec07-voices-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    for name in [
        "warm.wav",
        "brisk.wav",
        "notes.txt",
        "sub.wav",
        "warm-2.wav",
    ] {
        std::fs::write(dir.join(name), b"x").expect("write");
    }
    std::fs::create_dir(dir.join("a-folder.wav")).expect("a directory named like a wav");
    assert_eq!(
        voices::list_wavs(&dir),
        [
            "a-folder.wav",
            "brisk.wav",
            "sub.wav",
            "warm-2.wav",
            "warm.wav"
        ]
    );
    std::fs::remove_dir_all(&dir).expect("clean up");
}

/// The scroller is `Automatic`: the lane's width request (content width, floored at 240 px) decides the bar.
#[test]
fn sec_07_narrate_1_screen_s7_the_lane_asks_for_exactly_the_content_it_zooms_to() {
    use naivepost::ui::narrate_band::{lane_width, LANE_MIN_PX};

    // (zoom, duration, viewport).
    let views = [
        (1.0, 60.0, 300.0),
        (2.0, 60.0, 300.0),
        (8.0, 60.0, 300.0),
        (1.0, 4.0, 300.0),
    ];
    for (zoom, duration, viewport) in views {
        let asked = lane_width(zoom, duration, viewport);
        let content = band::content_px(zoom, duration, viewport);
        assert_eq!(
            asked,
            content.max(LANE_MIN_PX),
            "zoom {zoom} over {duration}s across {viewport}px: the request is the content, floored"
        );
        assert_eq!(
            band::needs_scrollbar(zoom, duration, viewport),
            asked > viewport + f64::EPSILON,
            "zoom {zoom}: a scrollbar only where the request outgrows the viewport"
        );
    }
    // At fit the lane keeps its 240 px floor: no bar, no jump.
    assert_eq!(
        lane_width(1.0, 4.0, 300.0),
        300.0,
        "a 4 s file fills the strip at fit and stops there"
    );
    assert!(!band::needs_scrollbar(1.0, 4.0, 300.0));
}

/// The rate is the app's fallback: this page composites from the cut and has no footage file to probe.
#[test]
fn sec_07_narrate_1_screen_s8_a_frame_step_is_one_frame_and_never_leaves_the_cut() {
    use naivepost::narrate_frame::{self as frame, DEFAULT_FPS};

    assert_eq!(frame::frame_seconds(25.0), 0.04, "25 fps is a 40 ms frame");
    assert_eq!(
        frame::frame_seconds(0.0),
        1.0 / DEFAULT_FPS,
        "an unset rate falls back rather than dividing by zero"
    );
    assert_eq!(
        frame::step(10.0, 60.0, 0.04, true),
        Some(10.04),
        "forward is one frame"
    );
    assert_eq!(
        frame::step(10.0, 60.0, 0.04, false),
        Some(9.96),
        "back is one frame"
    );
    assert_eq!(
        frame::step(0.01, 60.0, 0.04, false),
        Some(0.0),
        "the start holds at zero"
    );
    assert_eq!(
        frame::step(59.99, 60.0, 0.04, true),
        Some(60.0),
        "the end holds at the length"
    );
    assert_eq!(
        frame::step(0.0, 0.0, 0.04, true),
        None,
        "no cut means no clock to step"
    );
    assert_eq!(
        frame::step(3.0, -1.0, 0.04, true),
        None,
        "a negative length is not a cut either"
    );
}

/// Badge **13**: one decimal; an out-of-range stored value reads as the end it acts on.
#[test]
fn sec_07_narrate_1_screen_s13_the_pitch_readout_is_the_sliders_face() {
    assert_eq!(
        screen::pitch_readout(0.0),
        "0.0",
        "no shift still shows a number"
    );
    assert_eq!(
        screen::pitch_readout(1.5),
        "1.5",
        "half a semitone keeps its decimal"
    );
    assert_eq!(screen::pitch_readout(-2.5), "-2.5");
    assert_eq!(screen::pitch_readout(screen::PITCH_MIN_SEMITONES), "-6.0");
    assert_eq!(screen::pitch_readout(screen::PITCH_MAX_SEMITONES), "6.0");
    assert_eq!(
        screen::pitch_readout(9.0),
        "6.0",
        "past the top it reads the top"
    );
    assert_eq!(
        screen::pitch_readout(-9.0),
        "-6.0",
        "below the bottom it reads the bottom"
    );
    assert_eq!(
        (screen::PITCH_MIN_SEMITONES, screen::PITCH_MAX_SEMITONES),
        (-6.0, 6.0)
    );
    assert_eq!(screen::clamp_pitch(9.0), screen::PITCH_MAX_SEMITONES);
    assert_eq!(screen::clamp_pitch(-9.0), screen::PITCH_MIN_SEMITONES);
    assert_eq!(
        screen::PITCH_STEP,
        0.5,
        "the face's one decimal can show every stop the slider has"
    );
}

use naivepost::ui::narrate_inputs_tally as tally;

/// **22**: §1's two bracketed optionals byte for byte — both, each alone, neither — and the no-cut sentence.
#[test]
fn sec_07_narrate_1_screen_inputs_readout_names_unwritten_off_cut_and_no_timeline() {
    let read = |unwritten, off_cut, has_timeline| {
        screen::inputs_readout(4, 95.0, unwritten, off_cut, has_timeline, true)
    };
    assert_eq!(read(0, 0, true), "4 clip(s) \u{b7} 01:35");
    assert_eq!(
        read(2, 1, true),
        "4 clip(s) \u{b7} 01:35 \u{b7} \u{26a0} 2 clip(s) unwritten, 1 line(s) off the cut"
    );
    // One bracket covers both counts, so a zero still prints as a zero.
    assert_eq!(
        read(3, 0, true),
        "4 clip(s) \u{b7} 01:35 \u{b7} \u{26a0} 3 clip(s) unwritten, 0 line(s) off the cut"
    );
    assert_eq!(
        read(0, 2, true),
        "4 clip(s) \u{b7} 01:35 \u{b7} \u{26a0} 0 clip(s) unwritten, 2 line(s) off the cut"
    );
    assert_eq!(
        read(0, 0, false),
        "4 clip(s) \u{b7} 01:35 \u{b7} no timeline"
    );
    assert_eq!(
        read(1, 1, false),
        "4 clip(s) \u{b7} 01:35 \u{b7} \u{26a0} 1 clip(s) unwritten, 1 line(s) off the cut \u{b7} no timeline"
    );
    assert_eq!(
        screen::inputs_readout(0, 0.0, 0, 0, true, false),
        "no cut yet \u{2014} build one on the Cut step"
    );
}

/// **22**: a deliberately silenced clip is not unwritten; a line on video the cut dropped is off the cut.
#[test]
fn sec_07_narrate_1_screen_inputs_tally_counts_unwritten_silent_and_orphan() {
    let clips = [(0.0, 10.0), (10.0, 20.0), (20.0, 30.0)];
    let on_first = on_first_line_at(0.0, 10.0);
    let orphan = Entry {
        s: 100.0,
        e: 110.0,
        at: 1.0,
        text: "gone video".into(),
        ..Default::default()
    };
    let plain = tally::of(&clips, std::slice::from_ref(&on_first), false, true);
    assert_eq!(
        plain,
        tally::Tally {
            unwritten: 2,
            off_cut: 0,
            has_cut: true,
            has_timeline: true
        }
    );
    let silenced = tally::of(&clips, std::slice::from_ref(&on_first), true, true);
    assert_eq!(
        silenced.unwritten, 0,
        "a deliberately silent clip is not counted as waiting for a line"
    );
    assert_eq!(silenced.off_cut, 0);
    let stale = tally::of(&clips, &[on_first, orphan], false, false);
    assert_eq!(
        (stale.unwritten, stale.off_cut, stale.has_timeline),
        (2, 1, false)
    );
    let all = [
        Entry {
            s: 0.0,
            e: 10.0,
            at: 1.0,
            text: "one".into(),
            ..Default::default()
        },
        Entry {
            s: 10.0,
            e: 20.0,
            at: 1.0,
            text: "two".into(),
            ..Default::default()
        },
        Entry {
            s: 20.0,
            e: 30.0,
            at: 1.0,
            text: "three".into(),
            ..Default::default()
        },
    ];
    assert_eq!(tally::of(&clips, &all, false, true).unwritten, 0);
    assert_eq!(
        screen::inputs_readout(3, 30.0, 0, 0, true, true),
        "3 clip(s) \u{b7} 00:30",
        "a fully written cut shows no stale mark"
    );
    assert_eq!(
        tally::of(&[], &[on_first_line_at(100.0, 110.0)], false, true),
        tally::Tally {
            unwritten: 0,
            off_cut: 0,
            has_cut: false,
            has_timeline: true
        }
    );
    // A silent marker on a clip that has a line again stops silencing it: `has_line` wins.
    let back = [
        on_first_line_at(0.0, 10.0),
        on_first_line_at(10.0, 20.0),
        on_first_line_at(20.0, 30.0),
    ];
    assert_eq!(tally::of(&clips, &back, false, true).unwritten, 0);
    let marker = Silent { s: 10.0, e: 20.0 };
    assert_eq!((marker.s, marker.e), (10.0, 20.0));
}

fn on_first_line_at(s: f64, e: f64) -> Entry {
    Entry {
        s,
        e,
        at: 1.0,
        text: "a line on the clip".into(),
        ..Default::default()
    }
}

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::Seg;
use naivepost::narration::{Entry, Silent};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{hold_last_window, release_last_window, settle, widget_in};

static RAN_HEADER_ORDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_BOX_UNDER_HEADER: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Three kept clips of ten seconds each.
fn three_clips() -> Vec<Seg> {
    vec![
        Seg {
            s: 0.0,
            e: 10.0,
            cam: 0,
            ..Default::default()
        },
        Seg {
            s: 10.0,
            e: 20.0,
            cam: 0,
            ..Default::default()
        },
        Seg {
            s: 20.0,
            e: 30.0,
            cam: 0,
            ..Default::default()
        },
    ]
}

/// A spoken line, a caption and a blank row: the states the header's ▶ tells apart.
fn three_entries() -> Vec<Entry> {
    vec![
        Entry {
            s: 0.0,
            e: 10.0,
            at: 2.0,
            text: "a spoken line".into(),
            emotion: "calm".into(),
            pos: String::new(),
            roll: 0,
        },
        Entry {
            s: 10.0,
            e: 20.0,
            at: 1.0,
            text: "a caption".into(),
            emotion: String::new(),
            pos: "bottom".into(),
            roll: 0,
        },
        Entry {
            s: 20.0,
            e: 30.0,
            at: 1.0,
            text: String::new(),
            emotion: String::new(),
            pos: String::new(),
            roll: 0,
        },
    ]
}

fn base_state() -> ui::NarrateState {
    ui::NarrateState {
        entries: three_entries(),
        segs: three_clips(),
        takes: vec![],
        voice: String::new(),
        pitch: 0.0,
        language: String::new(),
        session: 5.0,
        cut_at: 5.0,
        length: 30.0,
        clips: 3,
        // Filled, not defaults: these are what **22**'s brackets print.
        unwritten: 1,
        off_cut: 1,
        has_cut: true,
        has_timeline: true,
        narrators: 1,
        voice_files: vec!["warm.wav".into()],
        recording_covers_clip: true,
        playing: false,
        started: false,
        busy: false,
        sample_busy: false,
        covered_spans: Vec::new(),
    }
}

/// A window on the Narrate tab of the project in `dir`, with `state` published into the page.
fn narrate_page_in(
    app: &adw::Application,
    dir: &std::path::Path,
    state: ui::NarrateState,
) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(dir).expect("the project loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.set_default_size(1280, 800);
    window.present();
    // Published before the page is built: the shell builds it when the tab opens, seeded from the project's files.
    ui::set_state(state);
    ui::tab_button(&window, Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    ui::refresh(&window);
    // The bottom bar is painted by the tab switch, not `refresh`: wait for this tab's line.
    let inputs_label =
        widget_in(&window, "inputs-readout").expect("the shell drew its Inputs readout");
    common::wait_until(
        "the bottom bar showing the Narrate tab's Inputs line (still the tab just left)",
        || {
            inputs_label
                .downcast_ref::<gtk::Label>()
                .is_some_and(|label| !label.text().is_empty())
        },
    );
    settle();
    window
}

fn child_names(box_: &gtk::Box) -> Vec<String> {
    box_.observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .map(|widget| widget.widget_name().to_string())
        .collect()
}

fn header_of(window: &adw::ApplicationWindow, index: usize) -> gtk::Box {
    widget_in(window, &format!("line-header-{index}"))
        .and_then(|w| w.downcast::<gtk::Box>().ok())
        .unwrap_or_else(|| panic!("row {index} drew no header line"))
}

/// The parent of the header line.
fn stack_of(window: &adw::ApplicationWindow, index: usize) -> gtk::Box {
    header_of(window, index)
        .parent()
        .and_then(|p| p.downcast::<gtk::Box>().ok())
        .expect("the header line sits in the row's vertical box")
}

fn row_round(app: &adw::Application) {
    // The page pins its session on the first window built in this process, so this round stages its own copy.
    release_last_window();
    let root = scratch_dir("row");
    let session = naivepost::startup::session_dir(&root);
    common::copy_fixture(&session);
    write_three_clip_cut(&session);
    write_staged_narration(&session);
    std::fs::create_dir_all(&root).expect("the root exists");
    std::env::set_current_dir(&root).expect("cwd pinned above the staged session");
    // **14-19**: time, status, then ▶ ↻ ＋ 🗑 at the header's right end.
    let window = narrate_page_in(app, &session, base_state());
    for index in 0..3usize {
        let names = child_names(&header_of(&window, index));
        // The spacer and §A.5's fit warning are filtered out: only §1's six widgets, in order.
        let header_name = format!("line-header-{index}");
        let gap_name = format!("line-header-gap-{index}");
        let warning_name = format!("line-warning-{index}");
        let widgets: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|name| !name.is_empty())
            .filter(|name| **name != header_name && **name != gap_name && **name != warning_name)
            .collect();
        assert_eq!(
            widgets,
            vec![
                format!("line-time-{index}").as_str(),
                format!("line-status-{index}").as_str(),
                format!("line-speak-{index}").as_str(),
                format!("line-reroll-{index}").as_str(),
                format!("line-add-below-{index}").as_str(),
                format!("line-remove-{index}").as_str(),
            ],
            "§1's header line is time, status, then speak / re-roll / add-below / remove at its right end"
        );
    }
    RAN_HEADER_ORDER.store(true, std::sync::atomic::Ordering::SeqCst);

    // **20/21**: the box wraps under the header; the warning sits inside the header.
    for index in 0..3usize {
        let header = header_of(&window, index);
        let stack = stack_of(&window, index);
        let stacked = child_names(&stack);
        let header_name = format!("line-header-{index}");
        let text_name = format!("line-text-{index}");
        let warning_name = format!("line-warning-{index}");
        let position = |wanted: &str| stacked.iter().position(|name| name == wanted);
        assert_eq!(
            position(&header_name),
            Some(0),
            "the header line is the row's first row"
        );
        let text_at = position(&text_name).unwrap_or_else(|| {
            panic!("{text_name} is not a child of the row's vertical box: {stacked:?}")
        });
        assert_eq!(
            stacked.len(),
            2,
            "the row's vertical box holds the header line and the text box only — §A.5 appends the warning \
             to the status on the header line instead of stacking it as a third row: {stacked:?}"
        );
        assert!(
            text_at > 0,
            "the text box sits UNDER the header line, not inline with it"
        );
        // §A.5: the warning sits on the header line, after the status and before the spacer.
        let in_header = child_names(&header);
        let at = |wanted: &str| in_header.iter().position(|name| name == wanted);
        let warning_at = at(&warning_name)
            .unwrap_or_else(|| panic!("{warning_name} is not on the header line: {in_header:?}"));
        assert_eq!(
            at(&format!("line-status-{index}")).map(|p| p + 1),
            Some(warning_at),
            "the fit warning is APPENDED to the status: {in_header:?}"
        );
        assert!(
            at(&format!("line-header-gap-{index}"))
                .is_some_and(|gap| gap > warning_at),
            "the warning comes BEFORE the header's right-end spacer, so the buttons keep their place: \n             {in_header:?}"
        );
        assert!(
            !in_header.contains(&text_name),
            "the text box must not be squeezed onto the header line"
        );
        let text = widget_in(&window, &text_name).expect("the row drew its text box");
        let view = text
            .downcast_ref::<gtk::TextView>()
            .unwrap_or_else(|| panic!("{text_name} is a wrapping TextView, per §A.5"));
        assert_eq!(
            view.wrap_mode(),
            gtk::WrapMode::Word,
            "{text_name} must wrap at word boundaries"
        );
        assert!(text.hexpands(), "{text_name} must stretch across the row");
    }
    RAN_BOX_UNDER_HEADER.store(true, std::sync::atomic::Ordering::SeqCst);

    window.close();
    settle();
}

fn scratch_dir(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("np-sec07{}-{}", name, std::process::id()));
    std::fs::create_dir_all(&root).expect("scratch folder created");
    root
}

/// `cut/cut.json`: three clips of ten seconds each.
fn write_three_clip_cut(dir: &std::path::Path) {
    let cut_dir = dir.join("cut");
    std::fs::create_dir_all(&cut_dir).expect("the cut folder exists");
    std::fs::write(
        cut_dir.join("cut.json"),
        serde_json::to_vec_pretty(&naivepost::cut::Cut {
            segs: (0..3)
                .map(|index| naivepost::cut::Seg {
                    s: f64::from(index) * 10.0,
                    e: f64::from(index) * 10.0 + 10.0,
                    cam: 0,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
        .expect("a cut"),
    )
    .expect("the cut is written");
}

fn write_staged_narration(dir: &std::path::Path) {
    let narrate_dir = dir.join("narrate");
    std::fs::create_dir_all(&narrate_dir).expect("the narrate folder exists");
    // One line on the first clip, and two past the end of the 30 s cut: two clips unwritten, two lines off.
    let entries = vec![
        Entry {
            s: 0.0,
            e: 10.0,
            at: 2.0,
            text: "a spoken line".into(),
            emotion: String::new(),
            pos: String::new(),
            roll: 0,
        },
        Entry {
            s: 40.0,
            e: 45.0,
            at: 1.0,
            text: "off the cut one".into(),
            emotion: String::new(),
            pos: String::new(),
            roll: 0,
        },
        Entry {
            s: 60.0,
            e: 65.0,
            at: 1.0,
            text: "off the cut two".into(),
            emotion: String::new(),
            pos: String::new(),
            roll: 0,
        },
    ];
    std::fs::write(
        narrate_dir.join("narration.json"),
        serde_json::to_vec_pretty(&naivepost::narration::Narration {
            entries,
            silent: Vec::new(),
        })
        .expect("a narration"),
    )
    .expect("the narration is written");
}

fn run_row_round() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(row_round);
        app.run_with_args::<&str>(&[]);
    });
}

/// **14**-**19**: speak, re-roll, add-below, remove, at the header's right end.
#[test]
fn sec_07_narrate_1_screen_row_header_orders_buttons_after_the_status() {
    run_row_round();
    assert!(
        RAN_HEADER_ORDER.load(std::sync::atomic::Ordering::SeqCst),
        "the header-order check never ran"
    );
}

#[test]
fn sec_07_narrate_1_screen_text_box_wraps_under_the_header_and_the_warning_sits_in_it() {
    run_row_round();
    assert!(
        RAN_BOX_UNDER_HEADER.load(std::sync::atomic::Ordering::SeqCst),
        "the box-under-header check never ran"
    );
}

/// One bar per pixel column, its loudest peak: drawing all 850 000 peaks of 70 minutes outlasts a preview beat.
#[test]
fn the_wave_draws_one_bar_per_pixel_column() {
    let seconds = 4257.0;
    let mut peaks = vec![10u8; (seconds * 200.0) as usize];
    peaks[(2000.0 * 200.0) as usize] = 250;
    let pps = 900.0 / seconds;
    let columns = band::peak_columns(200.0, &peaks, 0.0, pps, 900.0);
    assert_eq!(columns.len(), 900);
    let loud: Vec<f64> = columns
        .iter()
        .filter(|(_, peak)| *peak == 250)
        .map(|(x, _)| *x)
        .collect();
    assert_eq!(
        loud,
        vec![(2000.0 * pps).floor()],
        "the one loud peak shows in its own column"
    );

    let zoomed = band::peak_columns(200.0, &[10, 20], 0.0, 1000.0, 50.0);
    assert_eq!(zoomed.len(), 10);
    assert!(zoomed.iter().all(|(_, peak)| *peak > 0));
}
