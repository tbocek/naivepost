//! The F3 effect screens (`06-svg` ... `06-lane`), each staged through the doors its widgets fire, so the
//! shot shows what a press earned.

use adw::prelude::*;

use crate::cut;
use crate::cut_line;
use crate::ui;

pub fn paint(
    window: &adw::ApplicationWindow,
    dir: &std::path::Path,
    _out: &std::path::Path,
    screen: &str,
) -> bool {
    if screen == "06-svg" {
        // A line at 81 s, so the heading reads `Image at 1:21` (`fx_svg::form_title`).
        ui::note_place(true);
        ui::set_line_position(window, cut_line::LinePos { t: 81.0 });
        // File first, as S1/S2 order it; then a drawn box (not the click default) opens the form.
        ui::svg_chosen(window, Some("assets/logo.svg"));
        ui::svg_drag_ended(window, (24.0, 24.0), (150.0, 96.0));
        // As a ✚ Effect pick opens it: under its pinned heading, the readings out of the way.
        crate::ui::cut_form_frame::set_pinned(window, Some("new Image"));
        return true;
    }

    // F2.12 S3/S5 + F3.5: a see-through logo lands as a top-right overlay; an opaque picture over a selection
    // fills the frame; a video over two scenes is a violet frame with its name plate.
    if screen == "06-image" {
        let assets = dir.join("assets");
        let _ = std::fs::create_dir_all(&assets);
        let logo = assets.join("logo-mark.png");
        let shot = assets.join("slide.png");
        write_logo(&logo);
        write_slide(&shot);
        for _ in 0..5 {
            ui::press_zoom(window, true);
        }
        ui::note_place(true);
        ui::draw_selection(
            window,
            crate::cut_select::Surface::PictureRow(0),
            None,
            26.0,
            44.0,
        );
        let over = ui::insert_chosen_with_length(window, &shot, 26.0, None);
        let kept = crate::ui::cut_form_frame::press_close(window);
        let video = assets.join("sting-card.mp4");
        if video.is_file() {
            ui::draw_selection(
                window,
                crate::cut_select::Surface::PictureRow(0),
                None,
                4.0,
                14.0,
            );
            let _ = ui::insert_chosen_with_length(window, &video, 4.0, Some(3.0));
            let _ = crate::ui::cut_form_frame::press_close(window);
        }
        ui::clear_selection(window);
        ui::set_line_position(window, cut_line::LinePos { t: 12.0 });
        let overlay = ui::insert_chosen_with_length(window, &logo, 12.0, None);
        let laid_kept = crate::ui::cut_form_frame::press_close(window);
        let placed = crate::ui::window_preview::newest_review_cut()
            .fx
            .iter()
            .find(|fx| fx.kind == "svg" && fx.src.ends_with("logo-mark.png"))
            .cloned();
        if let Some(fx) = placed {
            ui::open_effect_form(window, &fx);
            crate::ui::cut_form_frame::set_pinned(window, Some("edit Image"));
        }
        // The overlay's preview copy is made on a worker; the shot waits for it.
        let _ = crate::ui::background::settle_for_test(std::time::Duration::from_secs(20));
        ui::set_line_position(window, cut_line::LinePos { t: 13.0 });
        crate::ui::cut_view::repaint_page(window);
        crate::ui::cut_preview_frame::repaint(window);
        let bar = crate::ui::cut_band_marks::placed_on()
            .into_iter()
            .find(|p| matches!(p.mark, crate::ui::cut_band_marks::Mark::Bar(_)));
        if let (Some(bar), Some(motion)) = (&bar, ui::band_motion_for_test()) {
            motion.emit_by_name::<()>("motion", &[&bar.x, &bar.y]);
        }
        let tip = crate::ui::window::find_widget_by_name(window.upcast_ref(), "track-band")
            .and_then(|band| band.tooltip_text())
            .unwrap_or_default();
        if let Some(status) = ui::find_status(window.upcast_ref()) {
            status.set_text(&overlay);
        }
        println!(
            "snapshot: 06-image | {over} | {kept} | {overlay} | {laid_kept} | hovered {:?} | tooltip {tip}",
            crate::ui::cut_band_marks::hovered()
        );
        return true;
    }

    if screen == "06-zoom" {
        ui::note_place(true);
        ui::note_zoom_place(true);
        ui::set_line_position(window, cut_line::LinePos { t: 81.0 });
        let said = ui::press_zoom_item(window);
        assert!(
            ui::zoom_armed(),
            "snapshot: 06-zoom could not arm -- {said}"
        );
        assert!(
            ui::zoom_gesture().is_some(),
            "snapshot: the page wired a drag onto the preview panel"
        );
        // Not laid out at the shot's size yet, so the box goes in as picture px of a 640 x 360 picture.
        let picture = (640.0, 360.0);
        crate::ui::cut_zoom_hand::zoom_drag_ended_with_source(
            window,
            (0.45 * picture.0, 0.25 * picture.1),
            (0.85 * picture.0, 0.70 * picture.1),
            picture,
        );
        let Some(form) = ui::zoom_form_open() else {
            panic!("snapshot: 06-zoom drew no form");
        };
        // Into the zoom's hold, so the paused preview strokes the drawn box (at its first second the rect is whole).
        ui::set_playhead(window, form.at + form.trans + 0.5);
        // The form is the screen; its answers land as they are given (no Apply).
        return true;
    }

    // F3.3: with only a line and no band the answer is a stop at the line (§F3.2 S1).
    if screen == "06-speed" {
        ui::note_place(true);
        ui::set_line_position(window, cut_line::LinePos { t: 81.0 });
        let said = ui::press_speed_item(window);
        crate::ui::cut_form_frame::set_pinned(window, Some("new Speed"));
        assert!(
            ui::speed_form_open().is_some(),
            "snapshot: 06-speed drew no form -- {said}"
        );
        return true;
    }

    // §06-effects §3: the page after all three post-cut passes (✐ Captions, ⏩ Speeds, ✨ Decorations) placed
    // what the model answered; no buttons start them (§F2.14 S2b).
    if screen == "06-flows" {
        let two = cut::Cut {
            segs: vec![
                cut::Seg {
                    s: 0.0,
                    e: 20.0,
                    cam: 0,
                    ..Default::default()
                },
                cut::Seg {
                    s: 20.0,
                    e: 40.0,
                    cam: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        ui::seed_review_cut(&two);
        // Captions are off unless the context asks (P.policy.captionsPass); this page shows them.
        ui::window_policy::write_policy_field(
            "captionsPass",
            "on",
            "the 06-flows snapshot",
            crate::project::Origin::User,
        );
        let captions = ui::run_captions_pass_with_reply(
            window,
            &[ui::CaptionBatch {
                clips: vec![(1, 20.0), (2, 20.0)],
                calls: vec![crate::cut_captions::Call {
                    clip: 1,
                    start: 2.0,
                    end: 5.0,
                    text: "the reveal".to_string(),
                }],
            }],
        );
        let speeds = ui::run_speeds_pass_with_reply(
            window,
            &[crate::cut_speed_pass::Call { clip: 2, rate: 1.5 }],
        );
        let decorations = ui::run_effects_pass_with_reply(
            window,
            &[crate::cut_effects_pass::Call {
                clip: 1,
                kind: "zoom".to_string(),
                start: 8.0,
                end: 14.0,
                gain: None,
                ..Default::default()
            }],
        );
        let landed: Vec<String> = ui::window_preview::newest_review_cut()
            .fx
            .iter()
            .map(|fx| format!("{}@{:.0}", fx.kind, fx.t))
            .collect();
        // A pass that silently placed nothing would otherwise print a bare page and still exit 0.
        assert_eq!(
            landed.len(),
            3,
            "snapshot: 06-flows placed {landed:?}, expected a caption, a speed and a zoom ({captions} / {speeds} / {decorations})"
        );
        let shown = ui::find_status(window.upcast_ref())
            .map(|row| row.text().to_string())
            .unwrap_or_default();
        println!(
            "snapshot: 06-flows | {} bar(s): {} | status: {shown} | {captions} / {speeds} / {decorations}",
            landed.len(),
            landed.join(" ")
        );
        return true;
    }

    if screen == "06-speeds" {
        let two = cut::Cut {
            segs: vec![
                cut::Seg {
                    s: 0.0,
                    e: 20.0,
                    cam: 0,
                    ..Default::default()
                },
                cut::Seg {
                    s: 20.0,
                    e: 40.0,
                    cam: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        ui::seed_review_cut(&two);
        let said = ui::run_speeds_pass_with_reply(
            window,
            &[crate::cut_speed_pass::Call { clip: 2, rate: 1.5 }],
        );
        let landed = ui::window_preview::newest_review_cut()
            .fx
            .iter()
            .filter(|fx| fx.kind == "speed")
            .count();
        let shown = ui::find_status(window.upcast_ref())
            .map(|row| row.text().to_string())
            .unwrap_or_default();
        println!("snapshot: 06-speeds | {landed} speed bar(s) | status: {shown} | {said}");
        return true;
    }

    if screen == "06-decorations" {
        let two = cut::Cut {
            segs: vec![
                cut::Seg {
                    s: 0.0,
                    e: 20.0,
                    cam: 0,
                    ..Default::default()
                },
                cut::Seg {
                    s: 20.0,
                    e: 40.0,
                    cam: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        ui::seed_review_cut(&two);
        let said = ui::run_effects_pass_with_reply(
            window,
            &[
                crate::cut_effects_pass::Call {
                    clip: 1,
                    kind: "zoom".to_string(),
                    start: 2.0,
                    end: 6.0,
                    gain: None,
                    ..Default::default()
                },
                crate::cut_effects_pass::Call {
                    clip: 2,
                    kind: "stop".to_string(),
                    start: 1.0,
                    end: 4.0,
                    gain: None,
                    ..Default::default()
                },
                crate::cut_effects_pass::Call {
                    clip: 2,
                    kind: "volume".to_string(),
                    start: 8.0,
                    end: 14.0,
                    gain: Some(0.25),
                    ..Default::default()
                },
            ],
        );
        let landed: Vec<String> = ui::window_preview::newest_review_cut()
            .fx
            .iter()
            .map(|fx| format!("{}@{:.0}", fx.kind, fx.t))
            .collect();
        let shown = ui::find_status(window.upcast_ref())
            .map(|row| row.text().to_string())
            .unwrap_or_default();
        println!(
            "snapshot: 06-decorations | {} bar(s): {} | status: {shown} | {said}",
            landed.len(),
            landed.join(" ")
        );
        return true;
    }

    if screen == "06-volume" {
        // A marked stretch: the spec's heading reads `Volume 1:21 – 1:25`, which a bare line would not give.
        ui::draw_selection(
            window,
            crate::cut_select::Surface::SelectionBand,
            None,
            81.0,
            85.0,
        );
        let said = ui::press_volume_item(window);
        crate::ui::cut_form_frame::set_pinned(window, Some("new Volume"));
        let _ = said;
        return true;
    }

    if screen == "06-audioshift-lane" {
        ui::note_place(true);
        ui::set_line_position(window, cut_line::LinePos { t: 20.0 });
        let _ = crate::ui::cut_audio_shift_hand::press_audio_shift_item(window);
        if let Some(entry) =
            crate::ui::window::find_widget_by_name(window.upcast_ref(), "audioshift-shift-entry")
                .and_then(|w| w.downcast::<gtk4::Entry>().ok())
        {
            entry.set_text("120ms");
        }
        let _ = crate::ui::cut_audio_shift_hand::land_audio_shift_form(window);
        return true;
    }

    if screen == "06-audioshift-hover" {
        ui::note_place(true);
        ui::set_line_position(window, cut_line::LinePos { t: 20.0 });
        let _ = crate::ui::cut_audio_shift_hand::press_audio_shift_item(window);
        if let Some(entry) =
            crate::ui::window::find_widget_by_name(window.upcast_ref(), "audioshift-shift-entry")
                .and_then(|w| w.downcast::<gtk4::Entry>().ok())
        {
            entry.set_text("5s");
        }
        let _ = crate::ui::cut_audio_shift_hand::land_audio_shift_form(window);
        crate::ui::cut_audio_shift_hand::close_audio_shift_form(window);
        let badge = crate::ui::cut_band_marks::placed_on()
            .into_iter()
            .find(|p| matches!(p.mark, crate::ui::cut_band_marks::Mark::Effect(_)));
        crate::ui::cut_band_marks::set_hovered(badge.map(|p| p.mark));
        crate::ui::cut_view::repaint_page(window);
        return true;
    }

    if screen == "06-audioshift" {
        ui::note_place(true);
        ui::set_line_position(window, cut_line::LinePos { t: 20.0 });
        let _ = crate::ui::cut_audio_shift_hand::press_audio_shift_item(window);
        crate::ui::cut_form_frame::set_pinned(window, Some("new Audio shift"));
        return true;
    }

    if screen == "06-label" {
        ui::note_place(true);
        ui::set_line_position(window, cut_line::LinePos { t: 81.0 });
        let said = ui::press_label_item(window);
        crate::ui::cut_form_frame::set_pinned(window, Some("new Label"));
        let _ = said;
        return true;
    }

    if screen == "06-effect-menu" {
        // The page shows around the popup: thumbnails, waveforms and a framed preview (§06 answer 3(b)).
        let menu_cut = crate::cut::Cut {
            segs: vec![crate::cut::Seg {
                s: 0.0,
                e: 120.0,
                cam: 0,
                ..Default::default()
            }],
            ..Default::default()
        };
        ui::seed_review_cut(&menu_cut);
        ui::set_session_recordings(&[crate::timeline::Recording {
            base: "session-tape".to_string(),
            start: 0.0,
            end: 120.0,
        }]);
        ui::set_line_position(window, cut_line::LinePos { t: 5.0 });
        crate::snapshot_face::seed_snapshot_frame(dir, "session-tape", 5.0);
        ui::cut_picture::set_preview_camera_base("session-tape");
        ui::cut_picture::set_snapshot_dir(dir);
        ui::refresh_camera_rows(window);
        // The envelope cache, so the wave strip has peaks to draw; harmless when the wave build cannot run.
        if let Err(why) = crate::snapshot_lane::stage_envelope(dir, "session-tape") {
            eprintln!("snapshot: 06-effect-menu wave cache | {why}");
        }
        ui::cut_tracks::allow_frame_decoding();
        ui::cut_view::repaint_page(window);
        let _ = ui::cut_picture::refresh(window);
        let rows = crate::snapshot_effect_menu::stage(window);
        let want = crate::snapshot_effect_menu::labels_in_menu_order();
        let got: Vec<String> = rows
            .iter()
            .skip(1)
            .map(|row| row.split(": ").nth(1).unwrap_or("").to_string())
            .collect();
        assert_eq!(
            got, want,
            "snapshot: 06-effect-menu's popover is not in fx_lane::MENU_ORDER"
        );
        crate::snapshot_effect_menu::note_shot_sidecar();
        println!("snapshot: 06-effect-menu | {}", rows.join(" | "));
        return true;
    }

    // §F3.4's picture is two things: the caption on the preview's lower third, and the form with its words.
    if screen == "06-text" {
        let said = crate::snapshot_text::stage(window, dir);
        println!("snapshot: 06-text | {}", said.join(" | "));
        return true;
    }

    if screen == "06-lane" {
        // One staging for the window shot and the 1240 x 200 lane beside it, at the spec lane's 4 px/s so every
        // bar carries its mark, caption and grips (`fx_band::GRIP_MIN_PX` / `KILL_MIN_PX`).
        let lane = crate::snapshot_lane::staged_cut();
        ui::seed_review_cut(&lane);
        ui::set_line_position(window, cut_line::LinePos { t: 140.0 });
        ui::press_effect_bar(window, 0, 100.0, 200.0, 20.0, false);
        crate::snapshot_face::seed_snapshot_frame(dir, "session-tape", 5.0);
        ui::cut_picture::set_preview_camera_base("session-tape");
        ui::cut_picture::set_snapshot_dir(dir);
        ui::set_session_recordings(&[crate::timeline::Recording {
            base: "session-tape".to_string(),
            start: 0.0,
            end: 300.0,
        }]);
        ui::set_playhead(window, 5.0);
        // The gutter controls are widgets, so the lane is cropped from the page, not repainted (QUESTIONS 3(a)).
        if let Err(why) = crate::snapshot_lane::stage_envelope(dir, "session-tape") {
            eprintln!("snapshot: 06-lane wave cache | {why}");
        }
        // A one-shot snapshot may decode inside a draw: §7 forbids it only because a person would feel it.
        ui::cut_tracks::allow_frame_decoding();
        ui::cut_view::repaint_page(window);
        // The 🔊 switches are built by the row pass, which the band repaint above does not run.
        ui::refresh_camera_rows(window);
        let painted = ui::cut_picture::refresh(window);
        println!(
            "snapshot: 06-lane | held zoom: {} | frame painted: {painted}",
            ui::cut_hand::held_effect().is_some()
        );
        return true;
    }

    false
}

fn write_logo(path: &std::path::Path) {
    let Ok(surface) = cairo::ImageSurface::create(cairo::Format::ARgb32, 400, 200) else {
        return;
    };
    if let Ok(cr) = cairo::Context::new(&surface) {
        cr.set_source_rgba(0.12, 0.45, 0.85, 1.0);
        cr.arc(100.0, 100.0, 90.0, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(64.0);
        cr.move_to(60.0, 124.0);
        let _ = cr.show_text("np");
        cr.set_source_rgba(0.12, 0.45, 0.85, 1.0);
        cr.set_font_size(54.0);
        cr.move_to(200.0, 120.0);
        let _ = cr.show_text("naive");
    }
    if let Ok(mut file) = std::fs::File::create(path) {
        let _ = surface.write_to_png(&mut file);
    }
}

fn write_slide(path: &std::path::Path) {
    let Ok(surface) = cairo::ImageSurface::create(cairo::Format::ARgb32, 320, 180) else {
        return;
    };
    if let Ok(cr) = cairo::Context::new(&surface) {
        cr.set_source_rgba(0.95, 0.93, 0.85, 1.0);
        let _ = cr.paint();
        cr.set_source_rgba(0.2, 0.2, 0.25, 1.0);
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(28.0);
        cr.move_to(24.0, 60.0);
        let _ = cr.show_text("Chain rankings");
    }
    if let Ok(mut file) = std::fs::File::create(path) {
        let _ = surface.write_to_png(&mut file);
    }
}
