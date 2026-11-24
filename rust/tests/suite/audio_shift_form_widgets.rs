// F3.13 Audio shift by hand — the wire: ⇆ Audio shift in the ✚ Effect menu takes its camera from the chosen scene,
// the stepper's − and + and a typed value land at once, on ONE effect carrying that scene's camera (no Apply: the
// first step creates it, every later answer rewrites it, 2026-11-19). With no
// scene to take a camera from the press is refused and no form opens.
//
// One application, one `connect_activate`, exactly one `#[test]`: these checks mutate process-shared GTK state.
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;

use naivepost::cut::{Cut, Seg};
use naivepost::cut_select::Surface;
use naivepost::fx_audio_shift as shift;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{click, cut_page_unpainted as cut_page, entry, settle, status_text, widget};

static RAN_LINE: AtomicBool = AtomicBool::new(false);
static RAN_BAND: AtomicBool = AtomicBool::new(false);
static RAN_REFUSAL: AtomicBool = AtomicBool::new(false);

fn two_cameras() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 10.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 10.0,
                e: 20.0,
                cam: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn form_visible(window: &adw::ApplicationWindow) -> bool {
    widget(window, &format!("audioshift-form-{}", Page::Cut.label())).get_visible()
}

fn shifts() -> Vec<naivepost::cut::Fx> {
    ui::window_preview::newest_review_cut()
        .fx
        .into_iter()
        .filter(shift::is_shift)
        .collect()
}

fn round(app: &adw::Application) {
    // --- the scene under the line gives the camera; every step of the stepper lands ----------------------------
    {
        let window = cut_page(app, &two_cameras());
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 15.0 });
        click(&window, "effect-item-audioshift");
        assert!(
            form_visible(&window),
            "a scene under the line opens the form"
        );
        assert_eq!(
            widget(&window, "audioshift-camera")
                .tooltip_text()
                .as_deref(),
            Some(shift::form_title(1).as_str())
        );
        assert!(shifts().is_empty(), "a press records nothing");
        // §A: the form INSTEAD of the readings, under the pinned heading, as every effect form opens.
        assert!(
            !widget(&window, "cut-form").is_visible(),
            "the readings make room for the form"
        );
        assert!(
            widget(&window, "cut-form-heading").is_visible(),
            "the heading is pinned"
        );
        // One choice of three in ONE linked row, From here on by default, the start on the scene under the line.
        let row = widget(&window, "audioshift-reach")
            .downcast::<gtk::Box>()
            .expect("the reach is one row");
        assert_eq!(row.orientation(), gtk::Orientation::Horizontal);
        assert!(row.has_css_class("linked"), "the three toggles are linked");
        let mut faces = Vec::new();
        let mut child = row.first_child();
        while let Some(button) = child {
            let toggle = button
                .clone()
                .downcast::<gtk::ToggleButton>()
                .expect("a toggle");
            faces.push((
                toggle.widget_name().to_string(),
                toggle.label().map(|l| l.to_string()).unwrap_or_default(),
                toggle.is_active(),
            ));
            child = button.next_sibling();
        }
        assert_eq!(
            faces,
            vec![
                (
                    "audioshift-reach-on".to_string(),
                    "From here on".to_string(),
                    true
                ),
                (
                    "audioshift-reach-scene".to_string(),
                    "This scene".to_string(),
                    false
                ),
                (
                    "audioshift-reach-rest".to_string(),
                    "Rest of this scene".to_string(),
                    false
                ),
            ]
        );
        assert_eq!(entry(&window, "audioshift-field-start").text(), "00:15.0");
        // In the top-right form column, where every other effect's form opens, not under the tracks.
        let holder = widget(
            &window,
            &format!("audioshift-form-{}", naivepost::shell::Page::Cut.label()),
        );
        assert!(
            std::iter::successors(holder.parent(), |w| w.parent())
                .any(|w| w.widget_name() == "cut-form-scroller"),
            "the form sits in the form column"
        );

        assert_eq!(entry(&window, "audioshift-shift-entry").text(), "0ms");
        click(&window, "audioshift-shift-minus");
        assert_eq!(
            entry(&window, "audioshift-shift-entry").text(),
            "-1ms",
            "− at nought is −1 ms"
        );
        assert_eq!(shifts().len(), 1, "the first step created the shift");
        assert_eq!(shifts()[0].delay, -0.001, "and it is in the cut at once");
        click(&window, "audioshift-shift-plus");
        click(&window, "audioshift-shift-plus");
        click(&window, "audioshift-shift-plus");
        assert_eq!(entry(&window, "audioshift-shift-entry").text(), "2ms");
        let typed = entry(&window, "audioshift-shift-entry");
        typed.set_text("90ms");
        typed.emit_by_name::<()>("activate", &[]);
        settle();
        click(&window, "audioshift-shift-plus");
        assert_eq!(
            entry(&window, "audioshift-shift-entry").text(),
            "0.1s",
            "90 ms up is 100 ms"
        );
        // That scene only.
        widget(&window, "audioshift-reach-scene")
            .downcast::<gtk::ToggleButton>()
            .expect("a toggle")
            .set_active(true);
        settle();
        let placed = shifts();
        assert_eq!(placed.len(), 1, "every answer landed on ONE effect");
        assert_eq!(placed[0].cam, 1, "the camera of the scene under the line");
        assert_eq!(placed[0].delay, 0.1);
        assert_eq!(placed[0].reach, shift::REACH_SCENE);
        assert_eq!(placed[0].t, 15.0, "the marker at the line");
        assert_eq!(status_text(&window), shift::placed_status(&placed[0]));
        // The form's one refusal: This scene with a start that no scene of camera 2 lies at or after. Refused inside the
        // form, nothing written, the form open; a good start takes it away.
        let start = entry(&window, "audioshift-field-start");
        start.set_text("00:25.0");
        common::wait_until("the refused start shows in the form", || {
            ui::cut_form_live::refusal_shown(&window, "audioshift").is_some()
        });
        assert_eq!(shifts(), placed, "the refused start wrote nothing");
        assert!(form_visible(&window), "a refusal keeps the form open");
        start.set_text("00:15.0");
        common::wait_until("a good start took the refusal away", || {
            ui::cut_form_live::refusal_shown(&window, "audioshift").is_none()
        });
        assert_eq!(shifts(), placed, "and lands the same shift");
        // What moves (2026-11-20): the picture, lit from the start; the sound is the other choice, and back again.
        let toggle = |name: &str| {
            widget(&window, name)
                .downcast::<gtk::ToggleButton>()
                .expect("a toggle")
        };
        assert!(
            toggle("audioshift-moves-picture").is_active()
                && !toggle("audioshift-moves-sound").is_active(),
            "the picture moves by default"
        );
        assert_eq!(
            placed[0].moves, "",
            "and the record says so by saying nothing"
        );
        toggle("audioshift-moves-sound").set_active(true);
        settle();
        assert_eq!(shifts()[0].moves, shift::MOVES_SOUND, "the sound moves now");
        assert!(
            status_text(&window).starts_with("the sound of camera 2 plays"),
            "{}",
            status_text(&window)
        );
        toggle("audioshift-moves-picture").set_active(true);
        settle();
        assert_eq!(shifts(), placed, "the picture again: the record as it was");
        assert!(
            status_text(&window).starts_with("the picture of camera 2 shows"),
            "{}",
            status_text(&window)
        );
        assert!(
            form_visible(&window),
            "the form stays open while it is answered"
        );
        click(&window, "cut-form-close");
        assert!(!form_visible(&window), "✕ closes the form");
        assert_eq!(shifts(), placed, "and the shift stays as last written");
        assert!(
            widget(&window, "cut-form").is_visible(),
            "and the readings come back"
        );
        // On the band's effects lane the shift is a round badge at its point, like the lens and speaker badges: the
        // pointer turns to the hand over it, and a real click on the band there opens its form.
        naivepost::ui::cut_view::repaint_page(&window);
        settle();
        let badge = naivepost::ui::cut_band_marks::placed_on()
            .into_iter()
            .find(|p| matches!(p.mark, naivepost::ui::cut_band_marks::Mark::Effect(0)))
            .expect("the shift's badge is on the band");
        assert_eq!(
            ui::band_cursor_at(badge.x, badge.y),
            Some("pointer"),
            "hover shows the hand"
        );
        let gesture = ui::window::band_line_gesture_for_test().expect("the band takes clicks");
        gesture.emit_by_name::<()>("released", &[&1i32, &badge.x, &badge.y]);
        settle();
        assert!(
            form_visible(&window),
            "a click on the icon opens the shift's form"
        );
        assert!(
            widget(&window, "cut-form-heading").is_visible(),
            "under its pinned heading"
        );

        // §2 Badges: real motion over the badge rings it and names it in a tooltip; motion off it and leaving clear both.
        use naivepost::ui::cut_band_marks::{self as marks, Mark};
        let motion = ui::band_motion_for_test().expect("the band follows the pointer");
        let band = widget(&window, "track-band");
        let painted_ring = || -> [u8; 3] {
            let scene = ui::cut_view::band_scene_for();
            let (w, h) = (badge.x as i32 + 40, badge.y as i32 + 40);
            let mut surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, w, h)
                .expect("surface");
            {
                let cr = gtk::cairo::Context::new(&surface).expect("context");
                ui::cut_tracks::paint_at(
                    &cr,
                    &scene,
                    w as f64,
                    h as f64,
                    naivepost::ui::cut_tracks::THUMB_DEFAULT_PX,
                );
            }
            surface.flush();
            let stride = surface.stride() as usize;
            let data = surface.data().expect("pixels");
            // The ring's top, HOVER_RING_GAP_PX outside the plate, on the badge's centre line.
            let (x, y) = (
                badge.x.round() as usize,
                (badge.y - marks::HEAR_PLATE_R - marks::HOVER_RING_GAP_PX).round() as usize,
            );
            let at = y * stride + x * 4;
            [data[at + 2], data[at + 1], data[at]]
        };
        let unringed = painted_ring();
        motion.emit_by_name::<()>("motion", &[&badge.x, &badge.y]);
        settle();
        assert_eq!(
            marks::hovered(),
            Some(Mark::Effect(0)),
            "the pointer's badge is the hovered one"
        );
        let ringed = painted_ring();
        assert!(
            ringed.iter().all(|c| *c > 225) && !unringed.iter().all(|c| *c > 225),
            "a white ring is painted around the hovered badge: {unringed:?} -> {ringed:?}"
        );
        assert_eq!(
            band.tooltip_text().as_deref(),
            Some("Audio shift +0.1s this scene at 00:15 \u{2014} click to edit \u{00b7} right-click to remove"),
            "the badge's tooltip"
        );
        assert_eq!(
            ui::band_cursor_at(badge.x, badge.y),
            Some("pointer"),
            "and the hand"
        );
        motion.emit_by_name::<()>("motion", &[&(badge.x + 200.0), &(badge.y + 200.0)]);
        settle();
        assert_eq!(marks::hovered(), None, "off the badge: no ring");
        assert_eq!(band.tooltip_text(), None, "and no tooltip");
        motion.emit_by_name::<()>("motion", &[&badge.x, &badge.y]);
        motion.emit_by_name::<()>("leave", &[]);
        settle();
        assert_eq!(marks::hovered(), None, "leaving the band clears the ring");

        // A right-click on the badge removes the shift (its open form closes first); ↶ brings it back.
        assert!(form_visible(&window), "the shift's form is open");
        let right = ui::band_right_gesture_for_test().expect("the band takes right-clicks");
        right.emit_by_name::<()>("pressed", &[&1i32, &badge.x, &badge.y]);
        settle();
        assert!(shifts().is_empty(), "the right-click removed the shift");
        assert!(!form_visible(&window), "its form closed first");
        assert_eq!(
            status_text(&window),
            "removed Audio shift \u{2014} \u{21b6} Undo takes it back"
        );
        ui::press_undo(&window);
        settle();
        assert_eq!(shifts(), placed, "↶ restores it");
        // A right-click off any badge removes nothing.
        right.emit_by_name::<()>("pressed", &[&1i32, &(badge.x + 200.0), &badge.y]);
        settle();
        assert_eq!(shifts(), placed, "a right-click elsewhere takes nothing");
        RAN_LINE.store(true, Ordering::SeqCst);
        window.close();
    }

    // --- a marked stretch beats the line ---------------------------------------------------------------------------
    {
        let window = cut_page(app, &two_cameras());
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 15.0 });
        assert!(ui::draw_selection(&window, Surface::SelectionBand, None, 2.0, 6.0).is_some());
        settle();
        click(&window, "effect-item-audioshift");
        assert_eq!(
            widget(&window, "audioshift-camera")
                .tooltip_text()
                .as_deref(),
            Some(shift::form_title(0).as_str())
        );
        click(&window, "audioshift-shift-plus");
        let placed = shifts();
        assert_eq!(placed.len(), 1);
        assert_eq!(
            (placed[0].cam, placed[0].reach.as_str(), placed[0].delay),
            (0, shift::REACH_ON, 0.001)
        );
        RAN_BAND.store(true, Ordering::SeqCst);
        window.close();
    }

    // --- 0 ends the shift before it (2026-11-20) -------------------------------------------------------------------
    // The person: "I want to set a new time, and cancel the other one, so 0 is valid here." A +1 s shift on camera 2
    // from 10 s; a new one at 15 s, its 0 answered with Enter: placed, and camera 2 plays as filmed from 15 s on.
    {
        let mut cut = two_cameras();
        cut.fx.push(naivepost::cut::Fx {
            kind: shift::KIND.into(),
            t: 10.0,
            dur: 1.0,
            cam: 1,
            delay: 1.0,
            reach: shift::REACH_ON.into(),
            ..Default::default()
        });
        let window = cut_page(app, &cut);
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 15.0 });
        click(&window, "effect-item-audioshift");
        assert!(form_visible(&window), "the form opens on camera 2");
        assert_eq!(shifts().len(), 1, "the press places nothing");
        let typed = entry(&window, "audioshift-shift-entry");
        assert_eq!(typed.text(), "0ms");
        typed.emit_by_name::<()>("activate", &[]);
        settle();
        let placed = shifts();
        assert_eq!(placed.len(), 2, "Enter on 0 places the shift: {placed:?}");
        assert_eq!(
            (placed[1].t, placed[1].cam, placed[1].delay),
            (15.0, 1, 0.0)
        );
        assert!(
            status_text(&window).starts_with("camera 2 plays as filmed from 00:15 on"),
            "{}",
            status_text(&window)
        );
        let cut_now = ui::window_preview::newest_review_cut();
        assert_eq!(
            shift::delay_at(&cut_now.segs, &cut_now.fx, 1, 12.0),
            1.0,
            "before it: +1 s"
        );
        assert_eq!(
            shift::delay_at(&cut_now.segs, &cut_now.fx, 1, 17.0),
            0.0,
            "from it: as filmed"
        );
        window.close();
    }

    // --- one camera each, shown on its own row (2026-11-20) -------------------------------------------------------
    // The person: "I want also to be able to apply the audio shift to the lower lane, it only goes to the first lane.
    // Or is it applied to both?" Every shift was drawn on the effects lane over both cameras, so one on the lower
    // camera looked like the upper one's, and the camera was only ever the shown scene's.
    {
        let mut cut = two_cameras();
        for (t, cam) in [(2.0, 0), (12.0, 1)] {
            cut.fx.push(naivepost::cut::Fx {
                kind: shift::KIND.into(),
                t,
                dur: 1.0,
                cam,
                delay: 0.5,
                reach: shift::REACH_ON.into(),
                ..Default::default()
            });
        }
        let window = cut_page(app, &cut);
        // Two cameras filming the same seconds: two rows on the band.
        ui::set_session_recordings(&[
            naivepost::timeline::Recording {
                base: "cam-a".into(),
                start: 0.0,
                end: 20.0,
            },
            naivepost::timeline::Recording {
                base: "cam-b".into(),
                start: 0.0,
                end: 20.0,
            },
        ]);
        ui::refresh_camera_rows(&window);
        naivepost::ui::cut_view::repaint_page(&window);
        settle();
        let scene = naivepost::ui::cut_view::band_scene_for();
        assert_eq!(scene.row_count, 2, "two camera rows on the band");
        let rows = naivepost::ui::cut_tracks::rows_for_press(&scene);
        let row_of = |y: f64| ((y - rows.pictures) / rows.row_h).floor() as i64;
        let badge = |index: usize| {
            naivepost::ui::cut_band_marks::placed_on()
                .into_iter()
                .find(|p| p.mark == naivepost::ui::cut_band_marks::Mark::Effect(index))
                .unwrap_or_else(|| panic!("shift #{index} has a badge on the band"))
        };
        assert!(
            badge(0).y > rows.pictures,
            "not on the effects lane over every camera"
        );
        assert_eq!(row_of(badge(0).y), 0, "camera 1's shift on camera 1's row");
        assert_eq!(row_of(badge(1).y), 1, "camera 2's shift on camera 2's row");
        assert_eq!(
            naivepost::fx_lane::row_count(&cut.fx),
            1,
            "shifts take no row of the effects lane"
        );

        // The form's Camera is a choice of the two; switching it moves the shift to the other camera.
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 15.0 });
        click(&window, "effect-item-audioshift");
        let toggle = |row: i32| {
            widget(&window, &format!("audioshift-camera-{row}"))
                .downcast::<gtk::ToggleButton>()
                .expect("a camera toggle")
        };
        assert!(
            toggle(1).is_active() && !toggle(0).is_active(),
            "the camera of the scene under the line, lit"
        );
        click(&window, "audioshift-shift-plus");
        assert_eq!(shifts().last().map(|fx| fx.cam), Some(1));
        toggle(0).set_active(true);
        settle();
        let moved = shifts();
        assert_eq!(moved.len(), 3, "one new shift, edited in place");
        assert_eq!(
            (moved[2].cam, moved[2].t),
            (0, 15.0),
            "the same shift, now on camera 1"
        );
        assert_eq!(
            widget(&window, "audioshift-camera")
                .tooltip_text()
                .as_deref(),
            Some(shift::form_title(0).as_str())
        );
        click(&window, "cut-form-close");

        // A stretch marked on camera 2's own row names camera 2, where the cut shows camera 1 (0–10 s).
        assert!(ui::draw_selection(&window, Surface::PictureRow(1), None, 2.0, 6.0).is_some());
        settle();
        click(&window, "effect-item-audioshift");
        assert!(toggle(1).is_active(), "the marked row's camera");
        assert_eq!(
            widget(&window, "audioshift-camera")
                .tooltip_text()
                .as_deref(),
            Some(shift::form_title(1).as_str())
        );
        window.close();
    }

    // --- no scene to take a camera from: refused, no form ---------------------------------------------------------
    {
        let window = cut_page(app, &two_cameras());
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 25.0 });
        click(&window, "effect-item-audioshift");
        assert_eq!(status_text(&window), shift::NO_SCENE);
        assert!(!form_visible(&window));
        assert!(ui::cut_audio_shift_hand::audio_shift_form_open().is_none());
        RAN_REFUSAL.store(true, Ordering::SeqCst);
        window.close();
    }
}

#[test]
fn f3_13_the_audio_shift_is_added_from_the_effect_menu() {
    let root = std::env::temp_dir().join(format!("np-audioshift-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(round);
        app.run_with_args::<&str>(&[]);
    });

    assert!(RAN_LINE.load(Ordering::SeqCst), "the line check never ran");
    assert!(RAN_BAND.load(Ordering::SeqCst), "the band check never ran");
    assert!(
        RAN_REFUSAL.load(Ordering::SeqCst),
        "the refusal check never ran"
    );
}
