//! F2.8's picture (`05-trim.png`: clip 2's end border dragged inward, S1's trim sentence), pinned by state: each check
//! calls the snapshot recipe's `stage` or the strip's own drag gesture.
//! One activation: a panic inside `connect_activate` aborts GTK's C loop, so checks run under `catch_unwind`.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::cut_trim::{self, Border};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle, status_text};

static RAN_SHOT: AtomicBool = AtomicBool::new(false);
static RAN_DRAG: AtomicBool = AtomicBool::new(false);

/// Two clips with a hole, matching `snapshot_trim::seeded`.
fn fixture_cut() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 10.0,
                e: 30.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 40.0,
                e: 60.0,
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// In its own temp folder, so the drag has a real `cut/cut.json` to write.
fn shot_window(app: &adw::Application, slug: &str) -> adw::ApplicationWindow {
    let root =
        std::env::temp_dir().join(format!("naivepost-f28-shots-{}-{slug}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(session.join("cut")).expect("a session cut folder");
    std::fs::create_dir_all(session.join("prepare")).expect("a session prepare folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    ui::reopen_history_on(&fixture_cut());
    ui::seed_review_cut(&fixture_cut());
    // Seeded before any pixel maths: the recorded length sets the strip's zoom floor.
    ui::set_session_recordings(&tape());
    ui::refresh_camera_rows(&window);
    settle();
    window
}

fn seg_at(index: usize) -> Seg {
    ui::review_cut_segs()
        .into_iter()
        .nth(index)
        .unwrap_or_else(|| panic!("the cut lost clip #{index}"))
}

/// Kept footage seconds: a trim of an end shortens it by exactly what was dropped.
fn total(segs: &[Seg]) -> f64 {
    segs.iter()
        .filter(|seg| seg.ins.is_empty() && seg.e > seg.s)
        .map(|seg| seg.e - seg.s)
        .sum()
}

/// Fire the strip's own trim drag as GTK does, at the pixels `clip_boxes` drew, walking the border in [`STEP`]-second
/// ticks as a hand does.
fn drag_border(window: &adw::ApplicationWindow, index: usize, border: Border, to_seconds: f64) {
    let trimmer = ui::trim_gesture().expect("the Cut page wired a trim drag");
    let pps = deepened_pps(window);
    let boxes = cut_trim::clip_boxes(&ui::review_cut_segs(), pps);
    let grab_px = if matches!(border, Border::End) {
        boxes[index].x + boxes[index].w
    } else {
        boxes[index].x
    };
    assert!(
        cut_trim::border_at(&boxes, grab_px) == Some((index, border)),
        "the press must land on clip {}'s {border:?} border, or this proves nothing",
        index + 1
    );
    let from_seconds = if matches!(border, Border::End) {
        boxes[index].x + boxes[index].w
    } else {
        boxes[index].x
    } / pps;
    // The grab pixel must fall inside §S1's `EDGE_GRAB_PX` of this border, or the press takes another clip.
    assert!(
        (from_seconds - if matches!(border, Border::End) { 60.0 } else { 40.0 }).abs() < 0.5,
        "clip {}'s {border:?} reads at {from_seconds} s at {pps} px/s; the strip is not painted where this \"
         test thinks it is",
        index + 1
    );
    trimmer.emit_by_name::<()>("drag-begin", &[&grab_px, &0.0f64]);
    settle();
    // §S1's 90 ms scrub gate swallows ticks fired inside one millisecond, so the walk waits the gate out between ticks.
    let target = naivepost::cut_trim::clamp_edge(
        &ui::review_cut_segs(),
        index,
        border,
        to_seconds,
        0.0,
        // `window_trim_strip::TRACK_REC_END`: far past this tape, so the answer comes from the clip and neighbours.
        3600.0,
    );
    println!(
        "DRAG setup: pps {pps}, grabbed {border:?} at {from_seconds} s, aimed {to_seconds} s, clamp says {target}"
    );
    assert!(
        (target - to_seconds).abs() < 1e-9,
        "§S1's clamp moved this aim on its own ({to_seconds} -> {target}), so the test's target is wrong, \"
         not the app's behaviour"
    );
    let direction = if to_seconds >= from_seconds {
        STEP
    } else {
        -STEP
    };
    let mut here = from_seconds;
    while (here - to_seconds).abs() > STEP.abs() {
        here += direction;
        wait_past_scrub_gate();
        // The strip reads an update's number as an absolute second (`x / strip_pps()`), not the offset from the press.
        trimmer.emit_by_name::<()>("drag-update", &[&(here * pps), &0.0f64]);
        settle();
    }
    wait_past_scrub_gate();
    trimmer.emit_by_name::<()>("drag-update", &[&(to_seconds * pps), &0.0f64]);
    settle();
    trimmer.emit_by_name::<()>("drag-end", &[&(to_seconds * pps), &0.0f64]);
    settle();
    let landed = ui::review_cut_segs()
        .into_iter()
        .nth(index)
        .map(|seg| match border {
            Border::End => seg.e,
            Border::Start => seg.s,
        })
        .unwrap_or(f64::NAN);
    assert!(
        (landed - to_seconds).abs() < 0.01,
        "the strip left clip {}'s {border:?} at {landed}, not where the hand aimed ({to_seconds})",
        index + 1
    );
}

/// One tick per simulated mouse-move: a short drag stays a handful of events.
const STEP: f64 = 1.0;

/// The clip the snapshot recipe stages, so the real gesture proves the edit the picture shows.
const SHOT_CLIP: usize = 1;
const SHOT_TO: f64 = 46.0;

/// Read after the toolbar's + door: at the fit-only floor one update could ask for seconds the clamp refuses.
fn deepened_pps(window: &adw::ApplicationWindow) -> f64 {
    for _ in 0..6 {
        ui::press_zoom(window, true);
    }
    settle();
    let pps = ui::cut_view::strip_pps();
    assert!(pps > 5.0, "the + ladder left the strip at {pps} px/s");
    pps
}

/// 120 s, long enough that the strip's floor leaves room to drag.
fn tape() -> Vec<naivepost::timeline::Recording> {
    vec![naivepost::timeline::Recording {
        base: "session-tape".to_string(),
        start: 0.0,
        end: 120.0,
    }]
}

/// Wait out §S1's scrub throttle (`cut_trim::scrubs`, 90 ms of wall clock), so the next tick is written.
fn wait_past_scrub_gate() {
    let started = std::time::Instant::now();
    loop {
        if started.elapsed() >= std::time::Duration::from_millis(cut_trim::SCRUB_MS + 20) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn check_shot(app: &adw::Application) {
    let window = shot_window(app, "shot");
    let before = total(&ui::review_cut_segs());
    assert_eq!(before, 40.0, "the fixture keeps two 20 s clips");
    let said = naivepost::snapshot_trim::stage(&window, &fixture_dir());
    let line = said.last().cloned().unwrap_or_default();
    println!("TRIM shot status: {line}");
    assert!(
        line.starts_with("clip ") && line.contains(" s)"),
        "the shot's status row is §F2.8's trim_status form, got {line:?}"
    );
    assert_eq!(
        status_text(&window),
        line,
        "and the painted status row says what the stage returned"
    );
    let second = seg_at(1);
    assert!(
        (second.s - 40.0).abs() < 1e-9,
        "the START stayed where it was; only the end moved: {second:?}"
    );
    assert!(
        second.e < 60.0 - 1.0 && second.e > second.s + 1.0,
        "clip 2's end was pulled in from 60 s and stayed above the 1 s floor: {second:?}"
    );
    let first = seg_at(0);
    assert!(
        (first.s - 10.0).abs() < 1e-9 && (first.e - 30.0).abs() < 1e-9,
        "clip 1 is untouched by a drag on clip 2: {first:?}"
    );
    let now = total(&ui::review_cut_segs());
    assert!(
        (now - (before - 14.0)).abs() < 0.01,
        "the trim dropped exactly the tail it uncovered: {before} -> {now}"
    );
    // S1's other half: the picture landed on the edge, so the panel asked for the frame AT it.
    let asked = naivepost::ui::cut_picture::preview_asked_for_test();
    println!("TRIM shot preview asked: {asked:?}");
    assert!(
        asked.is_some(),
        "the panel asked for a frame after the trim"
    );
    RAN_SHOT.store(true, Ordering::SeqCst);
    window.close();
}

fn check_real_drag(app: &adw::Application) {
    let window = shot_window(app, "drag");
    drag_border(&window, SHOT_CLIP, Border::End, SHOT_TO);
    let second = seg_at(SHOT_CLIP);
    println!(
        "DRAG left clip {} at {:?}",
        SHOT_CLIP + 1,
        (second.s, second.e)
    );
    assert!(
        (second.e - SHOT_TO).abs() < 0.01,
        "the drag landed on the aimed second: {second:?}"
    );
    let said = status_text(&window);
    println!("DRAG status: {said}");
    assert!(
        said.starts_with("clip 2:") && said.contains(" s)"),
        "the drag printed the trim sentence on the status row, got {said:?}"
    );
    let asked = naivepost::ui::cut_picture::preview_asked_for_test()
        .expect("the page asks for a frame of the session it watches");
    // Paused, the panel asks for the edge's still, converted to the file's seconds by `timeline::local_at`.
    assert_eq!(
        asked.0, "session-tape",
        "the panel is watching the session the trim trimmed"
    );
    RAN_DRAG.store(true, Ordering::SeqCst);
    window.close();
}

fn round() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let failures = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = failures.clone();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        let log = log.clone();
        app.connect_activate(move |app| {
            for (name, check) in [
                ("shot", check_shot as fn(&adw::Application)),
                ("drag", check_real_drag),
            ] {
                if let Err(panic) =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(app)))
                {
                    let why = panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_else(|| "a non-string panic".to_string());
                    log.lock().unwrap().push(format!("{name}: {why}"));
                } else {
                    match name {
                        "shot" => RAN_SHOT.store(true, Ordering::SeqCst),
                        _ => RAN_DRAG.store(true, Ordering::SeqCst),
                    }
                }
            }
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    let failed = failures.lock().unwrap().clone();
    assert!(
        failed.is_empty(),
        "trim-shot checks failed -> {}",
        failed.join(" // ")
    );
}

#[test]
fn f2_8_s1_the_trim_shot_drags_a_border_and_prints_the_trim_sentence() {
    round();
    assert!(
        RAN_SHOT.load(Ordering::SeqCst),
        "the staged-shot check never ran"
    );
}

#[test]
fn f2_8_s1_a_real_border_drag_trims_and_lands_the_picture_on_the_edge() {
    round();
    assert!(
        RAN_DRAG.load(Ordering::SeqCst),
        "the real-drag check never ran"
    );
}
