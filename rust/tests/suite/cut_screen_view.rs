//! §05-cut#1-screen — the Cut page's view rules: which button is greyed, its tooltip, where a wheel motion goes and
//! how far the two ladders run, all answered in [`naivepost::cut_screen`].

use crate::common;
use common::settle;
use naivepost::cut::{Cut, Seg};
use naivepost::cut_screen::{self as cut_screen, Preview, Wheel, WheelOver};

/// What §A counts as a clip.
fn footage(start: f64, end: f64) -> Seg {
    Seg {
        s: start,
        e: end,
        ..Default::default()
    }
}

#[test]
fn sec_05_cut_1_screen_s3_the_lit_state_follows_what_the_preview_is_doing() {
    // ▶✂ is "lit while cutOnly and no review"; ▶✂✂ is lit while the review runs.
    let cut_running = Preview {
        cut_only: true,
        reviewing: false,
    };
    assert!(cut_screen::play_cut_lit(&cut_running));
    assert!(!cut_screen::review_lit(&cut_running));

    let reviewing = Preview {
        cut_only: false,
        reviewing: true,
    };
    assert!(cut_screen::review_lit(&reviewing));
    assert!(
        !cut_screen::play_cut_lit(&reviewing),
        "nothing is running but the review"
    );

    let both = Preview {
        cut_only: true,
        reviewing: true,
    };
    assert!(cut_screen::review_lit(&both));
    assert!(
        !cut_screen::play_cut_lit(&both),
        "two lit play buttons read as two previews"
    );

    assert!(!cut_screen::play_cut_lit(&Preview::default()));
    assert!(!cut_screen::review_lit(&Preview::default()));
}

#[test]
fn sec_05_cut_1_screen_s4_the_wheel_steps_frames_over_the_transport_and_the_picture() {
    assert_eq!(cut_screen::frame_step(false), 1);
    assert_eq!(cut_screen::frame_step(true), 5);

    for over in [WheelOver::Transport, WheelOver::Preview] {
        assert_eq!(
            cut_screen::wheel(over, false, 1.0, 0.0, 1000.0),
            Wheel::StepFrames { frames: 1 }
        );
        assert_eq!(
            cut_screen::wheel(over, false, -1.0, 0.0, 1000.0),
            Wheel::StepFrames { frames: -1 }
        );
        assert_eq!(
            cut_screen::wheel(over, true, 1.0, 0.0, 1000.0),
            Wheel::StepFrames { frames: 5 }
        );
        assert_eq!(
            cut_screen::wheel(over, true, -2.0, 0.0, 1000.0),
            Wheel::StepFrames { frames: -5 }
        );
    }

    assert_eq!(
        cut_screen::wheel(WheelOver::Transport, false, 0.0, 0.0, 1000.0),
        Wheel::StepFrames { frames: 0 }
    );
}

#[test]
fn sec_05_cut_1_screen_s5_the_wheel_zooms_around_the_cursor_and_pans_an_eighth() {
    let view = 1000.0;
    assert_eq!(
        cut_screen::wheel(WheelOver::Tracks, false, 1.0, 0.0, view),
        Wheel::Zoom {
            factor: 1.0 / cut_screen::ZOOM_STEP,
            at_x: 0.0
        }
    );
    assert_eq!(
        cut_screen::wheel(WheelOver::Tracks, false, -1.0, 0.0, view),
        Wheel::Zoom {
            factor: cut_screen::ZOOM_STEP,
            at_x: 0.0
        }
    );

    let expected = cut_screen::pan_px(view);
    assert_eq!(expected, 125.0, "an eighth of the view");
    for swipe in [
        cut_screen::wheel(WheelOver::Tracks, true, 1.0, 0.0, view),
        cut_screen::wheel(WheelOver::Tracks, false, 0.0, 3.0, view),
    ] {
        match swipe {
            Wheel::Pan { px } => assert_eq!(px.abs(), expected),
            other => panic!("a sideways gesture pans, not {other:?}"),
        }
    }

    // The second under the cursor, (anchor + scroll) / pps, stays there.
    let (pps, origin) = cut_screen::zoom_around(4.0, cut_screen::ZOOM_STEP, 400.0, 100.0, 1.0);
    let before = (400.0 + 100.0) / 4.0;
    let after = (400.0 + origin) / pps;
    assert!((before - after).abs() < 1e-9, "{before} moved to {after}");
    assert!(pps > 4.0, "zooming in is more px per second");

    // The floor is what fits, the ceiling is 240 px/s (§A).
    let floor = cut_screen::fit_pps(600.0, 1200.0);
    let mut pps = cut_screen::ZOOM_AT_OPEN;
    for _ in 0..40 {
        pps = cut_screen::zoom_down(pps, floor);
    }
    assert_eq!(
        pps, floor,
        "zooming out stops where the whole session is on screen"
    );
    let mut pps = cut_screen::ZOOM_AT_OPEN;
    for _ in 0..80 {
        pps = cut_screen::zoom_up(pps, floor);
    }
    assert_eq!(
        pps,
        cut_screen::ZOOM_MAX,
        "240 px a second is the deepest zoom"
    );

    // An empty session still has a timeline: the floor is a number that draws.
    assert_eq!(cut_screen::fit_pps(0.0, 1200.0), cut_screen::ZOOM_AT_OPEN);
}

// The page assembles its controls from these tables, so the order lives here (§1 items 4, 10-22).

/// §1 items 10 → 15.
fn verb_names() -> Vec<&'static str> {
    cut_screen::VERB_BUTTONS
        .iter()
        .map(|tool| tool.name)
        .collect()
}

#[test]
fn sec_05_cut_1_screen_s11_the_six_verbs_are_in_spec_order_with_insert_last() {
    // §1: "10 Add · 11 Split · 12 Remove · 13 Copy · 14 Paste · 15 Insert".
    assert_eq!(
        verb_names(),
        [
            "add-button",
            "split-button",
            "remove-button",
            "copy-button",
            "paste-button",
            "insert-button",
        ],
        "six verbs, Insert last: no \u{21f2} Lane"
    );

    // The F2.7 verbs' names come from cut_verbs and the F2.9 ones from cut_copy.
    let verbs: Vec<&str> = cut_screen::VERB_BUTTONS[..3]
        .iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(
        verbs,
        naivepost::cut_verbs::BUTTONS
            .iter()
            .map(|(n, _, _)| *n)
            .collect::<Vec<_>>(),
        "Add/Split/Remove keep cut_verbs' names"
    );
    let copies: Vec<&str> = [cut_screen::VERB_BUTTONS[3], cut_screen::VERB_BUTTONS[4]]
        .iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(
        copies,
        ["copy-button", "paste-button"],
        "Copy and Paste are the verbs' fourth and fifth"
    );

    assert_eq!(cut_screen::INSERT_TOOL.name, "insert-button");
    assert_eq!(cut_screen::INSERT_TOOL.label, "Insert");
    assert!(
        !cut_screen::INSERT_TOOL.tip.is_empty(),
        "a bare word on a button says nothing about what it opens"
    );
}

#[test]
fn sec_05_cut_1_screen_s12_the_effects_dropdown_holds_the_six_kinds_the_page_can_add() {
    // §1 item 17.
    assert_eq!(cut_screen::EFFECT_ITEMS.len(), 7);
    for item in &cut_screen::EFFECT_ITEMS {
        // `Fx::effect_kind` answers None for anything EffectKind::parse does not know.
        let fx = naivepost::cut::Fx {
            kind: item.tip.to_string(),
            ..Default::default()
        };
        assert!(
            fx.effect_kind().is_some(),
            "{} offers kind {:?}, which the cut cannot store",
            item.name,
            item.tip
        );
        assert!(
            item.name.starts_with("effect-item-"),
            "dropdown entries share one name prefix: {}",
            item.name
        );
    }
    // A stop is folded into Speed by EffectKind, so listing one would be a second door to the same record.
    let kinds: Vec<&str> = cut_screen::EFFECT_ITEMS.iter().map(|i| i.tip).collect();
    let unique: std::collections::HashSet<&str> = kinds.iter().copied().collect();
    assert_eq!(unique.len(), 7, "seven distinct kinds: {kinds:?}");
    assert_eq!(
        kinds,
        [
            "zoom",
            "text",
            "svg",
            "speed",
            "volume",
            "label",
            "audioshift"
        ],
        "in the order §1 writes them"
    );
}

#[test]
fn sec_05_cut_1_screen_s13_undo_and_redo_grey_with_nothing_to_do_and_revert_with_no_edit() {
    // HISTORY_BUTTONS order: Undo, Redo, Revert, Clear. P.layout.undoDepth 50.
    let [undo, redo, revert, clear] = cut_screen::history_buttons_enabled(0, 0, false);
    assert!(!undo, "nothing below the pointer to take back");
    assert!(!redo, "nothing above it to put back");
    assert!(
        !revert,
        "the screen IS the base, so there is nothing to revert to"
    );
    assert!(!clear, "and nothing of the person's own to clear away");

    let [undo, redo, revert, clear] = cut_screen::history_buttons_enabled(2, 0, true);
    assert!(undo, "two states behind: Undo is live");
    assert!(
        !redo,
        "the branch ahead was thrown away by the last new edit"
    );
    assert!(
        revert && clear,
        "there is hand work on the timeline to drop"
    );

    let [undo, redo, revert, _clear] = cut_screen::history_buttons_enabled(0, 1, true);
    assert!(!undo, "at the bottom of the stack");
    assert!(redo, "one state ahead: Redo is live again");
    assert!(
        revert,
        "Revert does not care where the pointer is, only that there is something to lose"
    );

    // After N recorded edits undo_left is everything but the current state, and redo_left is nought.
    let mut history = naivepost::cut::History::open(&Cut::default());
    let mut edited = Cut::default();
    edited.segs.push(footage(0.0, 5.0));
    history.push(&edited);
    history.push(&edited);
    let depth = history.depth();
    let [undo, redo, _, _] = cut_screen::history_buttons_enabled(depth - 1, 0, true);
    assert!(
        undo && !redo,
        "freshly-edited page: Undo live, Redo dead (depth {depth})"
    );
    assert_eq!(
        history.can_undo(),
        undo,
        "the count agrees with the stack's own answer"
    );
    assert_eq!(history.can_redo(), redo, "and so does the one ahead");
    history.undo();
    let [undo, redo, _, _] = cut_screen::history_buttons_enabled(1, 1, true);
    assert!(undo && redo, "one step back from the top, both doors open");
    assert_eq!(
        history.can_undo(),
        undo,
        "the stack agrees there is something behind"
    );
    assert_eq!(history.can_redo(), redo, "and something ahead");
    assert!(
        depth <= naivepost::cut::UNDO_DEPTH + 1,
        "// P.layout.undoDepth {}",
        naivepost::cut::UNDO_DEPTH
    );
}

#[test]
fn sec_05_cut_1_screen_s14_the_idle_form_reads_seven_things_in_the_order_the_spec_lists() {
    // §1 item 4 plus §A's leading aspect row: seven in all.
    assert_eq!(
        cut_screen::IDLE_FORM_ROWS,
        [
            "Aspect ratio",
            "Playhead",
            "Selection",
            "Cut",
            "Cut at 1\u{00d7}",
            "Source",
            "Segments",
        ]
    );
    assert_eq!(cut_screen::IDLE_FORM_ROWS.len(), 7);

    let cut = Cut {
        segs: vec![footage(0.0, 10.0)],
        ..Default::default()
    };
    let rows = cut_screen::idle_readouts("", 3.0, None, &cut, 12.0);
    let emitted: Vec<&str> = rows.iter().map(|row| row.label).collect();
    assert_eq!(
        emitted,
        cut_screen::IDLE_FORM_ROWS.to_vec(),
        "seven rows, this order"
    );

    let names: Vec<String> = cut_screen::IDLE_FORM_ROWS
        .iter()
        .map(|l| cut_screen::readout_widget(l))
        .collect();
    let unique: std::collections::HashSet<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(
        unique.len(),
        7,
        "no two readings collide on a widget name: {names:?}"
    );
    assert_eq!(names[1], "cut-readout-playhead");
    assert_eq!(names[6], "cut-readout-segments");
    // A truncated-looking name reads as a bug.
    assert_eq!(names[4], "cut-readout-cut-at-1-times");

    // The rate rides the segment (`Seg::rate`): an `Fx` of kind speed does not retime the cut.
    let sped = Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 10.0,
                rate: 2.0,
                ..Default::default()
            },
            Seg {
                ins: "card.svg".into(),
                dur: 3.0,
                ..Default::default()
            },
        ],
        fx: vec![naivepost::cut::Fx {
            kind: "speed".into(),
            t: 0.0,
            dur: 10.0,
            rate: 2.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let rows = cut_screen::idle_readouts("", 0.0, None, &sped, 13.0);
    let value = |label: &str| {
        rows.iter()
            .find(|r| r.label == label)
            .unwrap_or_else(|| panic!("no {label} row"))
            .value
            .clone()
    };
    assert_ne!(
        value("Cut"),
        value("Cut at 1\u{00d7}"),
        "the running length and the plain length differ while a speed effect is on"
    );
    assert_eq!(
        value("Cut"),
        "00:08",
        "five seconds at 2\u{00d7}, plus the card's three"
    );
    assert_eq!(value("Cut at 1\u{00d7}"), "00:13");
    assert_eq!(value("Segments"), "2");
}

/// §A's zoom ladder: ×1.25 a step, a ceiling of 240 px/s, and a floor the caller hands in.
#[test]
fn sec_05_cut_1_screen_s6_the_zoom_ladder_steps_by_the_ratio_and_clamps_both_ends() {
    // P.layout.zoomStep
    assert_eq!(cut_screen::ZOOM_STEP, 1.25);
    let start = cut_screen::ZOOM_AT_OPEN; // P.layout.zoomAtOpen 4.0
    let one_in = cut_screen::zoom_up(start, 0.0);
    assert!(
        (one_in - start * cut_screen::ZOOM_STEP).abs() < 1e-9,
        "+ steps by the ratio: {start} -> {one_in}"
    );
    assert!(
        (cut_screen::zoom_down(one_in, 0.0) - start).abs() < 1e-9,
        "− undoes + exactly"
    );

    // P.layout.zoomMaxPps
    let mut pps = start;
    for _ in 0..80 {
        pps = cut_screen::zoom_up(pps, 0.0);
    }
    assert_eq!(
        pps,
        cut_screen::ZOOM_MAX,
        "// P.layout.zoomMaxPps stops the ladder"
    );

    // The floor is the caller's number: a 100 s session across 400 px floors at 4 px/s.
    let wide_floor = 1.0;
    let mut pps = cut_screen::ZOOM_MAX;
    for _ in 0..200 {
        pps = cut_screen::zoom_down(pps, wide_floor);
    }
    assert_eq!(
        pps, wide_floor,
        "zoom_out stops at the floor it was handed, not below it"
    );
    let mut pps = cut_screen::ZOOM_MAX;
    for _ in 0..200 {
        pps = cut_screen::zoom_down(pps, wide_floor * 10.0);
    }
    assert_eq!(
        pps,
        wide_floor * 10.0,
        "a higher floor stops the same ladder earlier"
    );
}

/// §1 items 18-19: Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z drive the buttons' history, and a plain `z` is left to a text field.
#[test]
fn sec_05_cut_1_screen_s8_ctrl_z_ctrl_shift_z_and_ctrl_y_all_reach_one_history() {
    use adw::prelude::*;
    use gtk4 as gtk;
    use naivepost::shell::Page;
    use naivepost::ui;

    static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static DONE: std::sync::Once = std::sync::Once::new();

    DONE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            let root = std::env::temp_dir().join(format!("cut-chords-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("temp root");
            std::env::set_current_dir(&root).expect("cwd pinned away from rust/");

            let model = naivepost::project::load(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo.naivepost"),
            )
            .expect("fixture loads");
            let window = ui::build_window(app, &model, "Prepare");
            window.present();
            ui::tab_button(&window, Page::Cut)
                .expect("the shell has a Cut tab")
                .emit_clicked();
            settle();
            let controller = ui::history_key_controller().expect("history has a key controller");

            // Each chord gets its own edit underneath, so each redo chord has a step to take.
            for second in [500.0, 520.0] {
                let mut edited = ui::window_preview::newest_review_cut();
                edited.segs.push(naivepost::cut::Seg {
                    s: second,
                    e: second + 10.0,
                    ..Default::default()
                });
                ui::record_edit(&window, &edited);
            }
            settle();

            // The handler answers with `glib::Propagation`, which has no FromValue: the status line is read.
            let _ = controller.emit_by_name::<bool>(
                "key-pressed",
                &[
                    &gtk::gdk::Key::z,
                    &0u32,
                    &gtk::gdk::ModifierType::CONTROL_MASK,
                ],
            );
            settle();
            let z = status_line(&window);
            assert!(
                z.contains("undone \u{2014}") && z.ends_with("segment(s) left"),
                "F2.13 S1: Ctrl+Z reached the history: {z}"
            );

            let _ = controller.emit_by_name::<bool>(
                "key-pressed",
                &[
                    &gtk::gdk::Key::y,
                    &0u32,
                    &gtk::gdk::ModifierType::CONTROL_MASK,
                ],
            );
            settle();
            let y = status_line(&window);
            assert!(
                y.contains("undone \u{2014}") && y.ends_with("segment(s) left"),
                "F2.13 S1: Ctrl+Y shares the one walk sentence: {y}"
            );

            // Rewound first so it has a step of its own to take.
            let _ = controller.emit_by_name::<bool>(
                "key-pressed",
                &[
                    &gtk::gdk::Key::z,
                    &0u32,
                    &gtk::gdk::ModifierType::CONTROL_MASK,
                ],
            );
            settle();
            let _ = controller.emit_by_name::<bool>(
                "key-pressed",
                &[
                    &gtk::gdk::Key::z,
                    &0u32,
                    &(gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::SHIFT_MASK),
                ],
            );
            settle();
            let zs = status_line(&window);
            assert!(
                zs.contains("undone \u{2014}") && zs.ends_with("segment(s) left"),
                "F2.13 S1: Ctrl+Shift+Z also redoes with the same line: {zs}"
            );

            // Plain `z` leaves the status line as it was, so a focused Entry keeps its keystrokes.
            let before = status_line(&window);
            let _ = controller.emit_by_name::<bool>(
                "key-pressed",
                &[&gtk::gdk::Key::z, &0u32, &gtk::gdk::ModifierType::empty()],
            );
            settle();
            assert_eq!(
                status_line(&window),
                before,
                "plain z without Ctrl is not ours"
            );

            RAN.store(true, std::sync::atomic::Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });

    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the chord checks never ran"
    );
}

fn status_line(window: &adw::ApplicationWindow) -> String {
    use gtk4::prelude::Cast;
    naivepost::ui::find_status(window.upcast_ref::<gtk4::Widget>())
        .expect("the shell has a status line")
        .text()
        .to_string()
}
