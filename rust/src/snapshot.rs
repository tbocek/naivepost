//! `--snapshot <screen> --project <fixture dir> --out <file.png>`: renders one screen without a host
//! display (run under `xvfb-run` with `GSK_RENDERER=cairo`). Screens are named after the spec's images.

use std::path::Path;
use std::process::ExitCode;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_line;
use crate::layout;
use crate::new_project;
use crate::project;
use crate::snapshot_face::{face_of, seed_snapshot_frame, show_the_log, write_face_png, write_png};
use crate::ui;

fn screen_page(screen: &str) -> Option<&'static str> {
    match screen {
        // The Plan tab is no page of the shell: the window opens on Prepare and the tab is shown over it.
        "02-plan" | "02-plan-new" | "02-plan-topic" => Some("Prepare"),
        "03-window" | "03-settings" | "03-sources" | "03-new-confirm" | "03-profiles" => {
            Some("Prepare")
        }
        "03-log-link" => Some("Prepare"),
        "04-prepared" => Some("Prepare"),
        "03-runbar" | "03-runbar-busy" => Some("Prepare"),
        "04-prepare" | "04-prompt-picker" => Some("Prepare"),
        "05-cut" | "05-add" | "05-fold" | "05-rows" | "05-split" | "05-trim" | "05-remove"
        | "05-copy" | "05-insert" | "05-suggest" | "05-words" => Some("Cut"),
        "06-preview"
        | "06-zoom"
        | "06-speed"
        | "06-text"
        | "06-volume"
        | "06-audioshift"
        | "06-audioshift-lane"
        | "06-audioshift-hover"
        | "06-label"
        | "06-speeds"
        | "06-decorations"
        | "06-lane"
        | "06-svg"
        | "06-image"
        | "06-effect-menu"
        | "06-flows" => Some("Cut"),
        "05-insert-form" | "05-insert-still" | "05-as-is" => Some("Cut"),
        "07-narrate" | "07-take" => Some("Narrate"),
        "08-produce" | "08-words" => Some("Produce"),
        _ => None,
    }
}

pub fn run(
    screen: &str,
    dir: &Path,
    out: &Path,
    on: crate::snapshot_ready::ShotOn,
) -> Result<(), String> {
    let page = screen_page(screen).ok_or_else(|| format!("unknown screen {screen}"))?;
    if !dir.join(project::PROJECT_FILE).is_file() {
        return Err(format!("no {} in {}", project::PROJECT_FILE, dir.display()));
    }
    let model = project::load(dir)?;

    gtk::init().map_err(|err| err.to_string())?;
    // No animations: a picture taken mid-animation depends on when it was taken.
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }
    // Non-registering: a snapshot must not claim the app id or wait on a session bus.
    let app = gtk::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let out = out.to_path_buf();
    let screen = screen.to_string();
    let dir = dir.to_path_buf();
    app.connect_activate(move |app| {
        // `bench_box` reads the requested row once, so ask before the window is built.
        if screen.as_str() == "04-prepare" {
            ui::set_bench_open_row(2);
        }
        if screen.as_str() == "04-prepare" {
            crate::snapshot_bench::stage_edited_row(2);
        }
        // As Open does, before the window: `build_window` seeds session spans from it.
        crate::startup::set_open_dir(&dir);
        crate::ui::produce_paint::note_open_project(&dir);
        if screen_page(&screen) == Some("Narrate") {
            // Before the window is shown: a scroller hidden during `refresh` (§A.7) stays hidden.
            if let Some(tree) = crate::ui::window::narrate_session_tree() {
                let band = seed_voice_reference(&tree);
                println!("snapshot: take band seeded = {band}");
            }
        }
        let staged_model =
            if matches!(screen.as_str(), "03-sources" | "04-prepare" | "04-prompt-picker") {
                crate::snapshot_sources::staged()
            } else {
                model.clone()
            };
        let window = ui::build_window(app, &staged_model, page);
        if crate::snapshot_plan::is_plan(&screen) {
            crate::snapshot_plan::stage(&window, &screen);
        }
        if let Some(loaded) = layout::Tree::new(&dir).ok().and_then(|tree| cut::load(&tree).ok()) {
            ui::seed_review_cut( &loaded);
            // `build_window` drew the camera rows before the seed landed.
            ui::refresh_camera_rows(&window);
        }
        if screen == "05-cut" || screen == "05-fold" {
            if screen == "05-cut" {
                crate::snapshot_layout::stage_cut_transport(&window);
            }
            let folded_segs = vec![
                cut::Seg { s: 10.0, e: 30.0, cam: 0, ..Default::default() },
                cut::Seg { s: 40.0, e: 60.0, cam: 0, ..Default::default() },
            ];
            let folded = cut::Cut {
                segs: folded_segs,
                ..Default::default()
            };
            ui::set_session_recordings(&[crate::timeline::Recording {
                base: "session-tape".to_string(),
                start: 0.0,
                end: 120.0,
            }]);
            ui::seed_review_cut( &folded);
            ui::refresh_fold_badges(&window);
            ui::press_fold_gap(&window, 1);
            ui::refresh_camera_rows(&window);
            // The fixture ships no extracted frames; write one PNG named by `clock::frame_name`.
            seed_snapshot_frame(&dir, "session-tape", 0.0);
            ui::cut_picture::set_preview_camera_base("session-tape");
            ui::cut_picture::set_snapshot_dir(&dir);
            // Again after layout: before `present()` the panel is 0x0.
            let _painted = crate::ui::cut_picture::refresh(&window);
            for _ in 0..6 {
                ui::press_zoom(&window, true);
            }
        }
        if screen == "03-runbar-busy" {
            // Before the tab switch: `run()` seeds the cut slot only after `build_window`.
            ui::seed_review_cut(
                &cut::Cut {
                    segs: vec![
                        cut::Seg { s: 10.0, e: 30.0, cam: 0, ..Default::default() },
                        cut::Seg { s: 40.0, e: 60.0, cam: 0, ..Default::default() },
                    ],
                    ..Default::default()
                },
            );
            ui::tab_button(&window, crate::shell::Page::Cut)
                .expect("the shell has a Cut tab")
                .emit_clicked();
            // The line alone answers `NoFootage`: `preview::press_recording` plays from the player's clock.
            ui::set_line_position(&window, crate::cut_line::LinePos { t: 15.0 });
            ui::set_playhead(&window, 15.0);
            ui::play_recording_button(&window).expect("the Cut page carries play-recording-button")
                .emit_by_name::<()>("clicked", &[]);
            ui::play_button(&window).expect("the run bar has a ▶").emit_by_name::<()>("clicked", &[]);
            let parked = ui::preview_player().transport;
            let status = ui::state(&window).status;
            assert!(
                !parked.playing && parked.started,
                "S2 should have parked the preview: transport {parked:?}, status {status:?}"
            );
            let parked_face = face_of(&window);
            assert_eq!(
                parked_face.0,
                crate::run::PLAY_ICON,
                "a parked preview leaves ▶ as the step's button (§2)"
            );
            assert_eq!(parked_face.1, crate::run::PLAY_TOOLTIP, "and §2's own word for it");
            assert!(parked_face.2, "a parked preview still has something to stop");
            ui::play_button(&window).expect("the run bar has a ▶").emit_by_name::<()>("clicked", &[]);
            assert!(ui::preview_player().transport.playing, "the second press resumes");
            let busy = face_of(&window);
            assert_eq!(busy.0, crate::run::PAUSE_ICON, "a playing preview turns ▶ into ⏸ (§2)");
            assert_eq!(busy.1, crate::run::PAUSE_TOOLTIP, "and the tooltip is §2's own word for it");
            assert!(busy.2, "and there is still something to stop");
            println!("snapshot: 03-runbar-busy face = {} {:?}, stop sensitive = {}", busy.0, busy.1, busy.2);
        }
        if screen == "05-insert-still" {
            let still = dir.join("assets").join("slide.png");
            let _ = std::fs::create_dir_all(dir.join("assets"));
            let _ = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=0x3060c0:s=320x180", "-frames:v", "1"])
                .arg(&still)
                .status();
            ui::note_place(true);
            ui::set_line_position(&window, crate::cut_line::LinePos { t: 20.0 });
            let said = ui::insert_chosen_with_length(&window, &still, 20.0, None);
            println!("snapshot: 05-insert-still | {said}");
            ui::cut_view::repaint_page(&window);
        }
        if screen == "05-insert" || screen == "05-insert-form" {
            let said = crate::snapshot_insert::stage(&window, &dir);
            let words: Vec<String> = said.iter().map(|line| line.replace('|', "/")).collect();
            println!("snapshot: 05-insert | {}", words.join(" | "));
            println!("snapshot: 05-insert band | {}", crate::snapshot_insert::describe());
            ui::cut_view::repaint_page(&window);
            ui::refresh_camera_rows(&window);
        }
        if screen == "05-copy" {
            ui::set_session_recordings(&[crate::timeline::Recording {
                base: "session-tape".to_string(),
                start: 10.0,
                end: 130.0,
            }]);
            let kept = cut::Cut {
                segs: vec![
                    cut::Seg { s: 10.0, e: 40.0, cam: 0, ..Default::default() },
                    cut::Seg { s: 50.0, e: 80.0, cam: 0, ..Default::default() },
                ],
                ..Default::default()
            };
            ui::session_handle().borrow_mut().sources.push(crate::project::Source {
                path: "mic-lav.wav".to_string(),
                footage: true,
                ..Default::default()
            });
            ui::seed_review_cut( &kept);
            for _ in 0..6 {
                ui::press_zoom(&window, true);
            }
            ui::draw_selection(
                &window,
                crate::cut_select::Surface::PictureRow(0),
                None,
                20.0,
                32.0,
            );
            let recopied = ui::press_copy(&window);
            ui::set_line_position(&window, cut_line::LinePos { t: 55.0 });
            let pasted = ui::press_paste(&window);
            ui::draw_selection(
                &window,
                crate::cut_select::Surface::WaveStrip,
                Some("mic-lav.wav"),
                36.0,
                48.0,
            );
            let sound_copied = ui::press_copy(&window);
            ui::set_line_position(&window, cut_line::LinePos { t: 24.0 });
            let laid = ui::press_paste(&window);
            ui::draw_selection(
                &window,
                crate::cut_select::Surface::WaveStrip,
                Some("mic-lav.wav"),
                42.0,
                46.0,
            );
            let held_again = ui::press_copy(&window);
            ui::set_line_position(&window, cut_line::LinePos { t: 41.0 });
            let refused = ui::press_paste(&window);
            // Queue the repaint the view's own door would, or the pre-press picture is painted.
            ui::cut_view::repaint_page(&window);
            println!("snapshot: 05-copy | {recopied} | {pasted}");
            println!("snapshot: 05-copy sound | {sound_copied} | {laid} | {held_again} | {refused}");
            ui::refresh_camera_rows(&window);
        }
        if screen == "05-suggest" {
            let staged = crate::snapshot_suggest::stage();
            ui::set_session_recordings(&[crate::timeline::Recording {
                base: "session-tape".to_string(),
                start: 0.0,
                end: 62.0,
            }]);
            ui::window_policy::write_policy_field( "cutMode", "model", "this shot", project::Origin::User);
            let refused = ui::cut_suggest_land::refuse_suggest_run( true)
                .unwrap_or_else(|| crate::suggest::BUSY.to_string());
            ui::window::set_status_line(&window, &refused);
            // No transcript in a fresh session folder: §S1's word gate answers before any socket.
            let pressed = crate::snapshot_suggest::press_through_page(&window);
            println!("snapshot: 05-suggest press said: {pressed}");
            let landed = crate::snapshot_suggest::press_landed(&window);
            let segs = ui::review_cut_segs_count();
            let seconds = crate::cut_screen::cut_seconds(&cut::Cut {
                segs: ui::review_cut_segs(),
                ..Default::default()
            });
            println!("snapshot: 05-suggest | {refused} | {landed} | {segs} segs | {} s", seconds.round());
            let written = staged
                .as_ref()
                .map(|tree| tree.cut_json().is_file())
                .unwrap_or(false);
            println!("snapshot: 05-suggest cut.json written: {written}");
            ui::refresh_fold_badges(&window);
            ui::refresh_camera_rows(&window);
            ui::refresh_effects_lane(&window);
            crate::ui::window::refresh_cut_readouts(&window);
        }
        if screen == "05-words" {
            let staged = crate::snapshot_words::stage();
            let project = staged.as_ref().and_then(crate::snapshot_words::stage_session);
            // The words arm reads footage off the window's project, so swap in the staged one and rescan as Open does.
            if let Some(project) = project {
                ui::session_handle().replace(project);
                ui::cut_session::refresh_page_spans(&crate::snapshot_words::base_cut());
                ui::window_policy::write_policy_field( "cutMode", "words", "this shot", project::Origin::User);
                ui::cut_suggest_land::point_session_at(staged.clone());
                if let Some(tree) = staged.as_ref() {
                    crate::cut_save::write_cut_at(&crate::snapshot_words::base_cut(), tree)
                        .expect("snapshot: the staged cut.json is writable");
                }
                ui::seed_review_cut( &crate::snapshot_words::base_cut());
                ui::refresh_camera_rows(&window);
                ui::refresh_fold_badges(&window);
                let said = crate::snapshot_words::press_through_page(&window);
                println!(
                    "snapshot: 05-words | {said} | {} segs",
                    ui::review_cut_segs_count()
                );
                let written = staged
                    .as_ref()
                    .map(|tree| tree.cut_json().is_file())
                    .unwrap_or(false);
                println!("snapshot: 05-words cut.json written: {written}");
                ui::refresh_fold_badges(&window);
                ui::refresh_camera_rows(&window);
                ui::refresh_effects_lane(&window);
                crate::ui::window::refresh_cut_readouts(&window);
                let view = ui::cut_view::surface_width(&window);
                ui::cut_view::set_pps(ui::cut_view::floor_pps(view));
                ui::cut_view::repaint_page(&window);
            }
        }
        crate::snapshot_effects::paint(&window, &dir, &out, &screen);
        crate::snapshot_preview::paint(&window, &dir, &out, &screen);
        crate::snapshot_narrate::stage(&window, &dir, &screen);
        crate::snapshot_produce::paint(&window, &screen, &dir);
        if matches!(screen.as_str(), "05-add" | "05-split" | "05-remove") {
            let said = crate::snapshot_verbs::stage(&window, &screen, &dir);
            println!("snapshot: {screen} | {}", said.join(" | "));
        }
        if screen == "05-trim" {
            let said = crate::snapshot_trim::stage(&window, &dir);
            println!("snapshot: 05-trim | {}", said.join(" | "));
        }
        if screen == "05-rows" {
            let said = crate::snapshot_rows::stage(&window, &dir);
            println!("snapshot: 05-rows | {}", said.join(" | "));
        }
        // After the publish above: a later `build()` re-reads these files.
        crate::snapshot_narrate::seed_project_files(&screen);

        let subject: Option<gtk::Widget> = match screen.as_str() {
            "05-insert-form" => None,
            "08-words" => {
                ui::produce_words::open_reword(&window, 0, "Ethereum, one lecture at a time");
                let shown = ui::produce_words::open_dialog().expect("the chip opens its dialog");
                shown.set_default_size(420, 300);
                Some(shown.upcast())
            }
            // No parent: a transient is kept alive by the window, and the run ends when the last window closes.
            "03-new-confirm" => {
                let shown = ui::new_project_confirm(None, &new_project::confirm_detail(&dir));
                shown.set_default_size(560, 240);
                shown.present();
                Some(shown.upcast())
            }
            "03-profiles" => {
                let shown = ui::profiles_dialog::open_edit(None, None);
                shown.set_default_size(900, 1100);
                shown.present();
                Some(shown.upcast())
            }
            "03-settings" => {
                let shown = ui::settings::build_from(
                    None,
                    ui::settings::no_probe(),
                    &crate::snapshot_settings::pictured_conf(),
                );
                shown.present();
                crate::snapshot_settings::stage_ffmpeg_row(&shown);
                crate::snapshot_settings::stage_model_list(&shown);
                Some(shown.upcast())
            }
            "04-prompt-picker" => None,
            "03-window" => {
                let step = crate::run::step(crate::shell::Page::Prepare).label();
                ui::note_exchange_line(&format!(">>> {step}: 451.4 kB of text and 0 image(s) went to the LLM"));
                ui::note_exchange_line(&format!(">>> {step}: 28.6 kB came back in 2m39s"));
                ui::note_exchange_line(&crate::exchanges::link_line("llm/prepare-page.html"));
                crate::snapshot_band::rest_band(&window);
                None
            }
            "03-sources" => {
                println!("snapshot: 03-sources rows = {}", crate::snapshot_sources::stage(&window));
                None
            }
            "03-log-link" => {
                let step = crate::run::step(crate::shell::Page::Prepare).label();
                ui::note_exchange_line(&format!(">>> {step}: 451.4 kB of text and 0 image(s) went to the LLM"));
                ui::note_exchange_line(&format!(">>> {step}: 28.6 kB came back in 2m39s"));
                ui::note_exchange_line(&crate::exchanges::link_line("llm/prepare-page.html"));
                None
            }
            "04-prepared" => {
                let root = std::env::temp_dir().join(format!("naivepost-snap-04-prepared-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&root);
                let session = root.join("session.naivepost");
                for rel in [
                    "prepare/inputs/lecture/meta.env",
                    "prepare/describe/lecture/events.tsv",
                    "prepare/transcript/lecture.tsv",
                ] {
                    let path = session.join(rel);
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::write(&path, "x");
                }
                let bar = ui::run_bar(&window).expect("the window carries a run bar");
                let queue = ui::run_queue(&window).expect("the window carries a run queue");
                // The ending counts from `save_apply::save_target()`, so take the scratch project on first.
                crate::startup::set_open_dir(&session);
                let mut exchange = crate::exchanges::RunLog::new();
                crate::runqueue::start_run(
                    &mut bar.borrow_mut(),
                    &mut queue.borrow_mut(),
                    &mut exchange,
                    crate::run::Step::Prepare,
                    crate::run::snapshot_sources(&model),
                );
                crate::ui::run_close::note_started_run(&bar);
                ui::prepare_guard::say_ending(
                    &crate::run_stages::Drive::Done { ran: 4 },
                    &window,
                    &model,
                    &bar,
                    &queue,
                );
                let view = ui::log_view(&window).expect("the log expander holds its text view");
                let status = ui::find_status(window.upcast_ref()).expect("the shell has a status line");
                crate::ui::run_close::close_step_run(
                    &bar,
                    &queue,
                    &status,
                    &ui::progress_bar(&window).expect("the shell carries a progress bar"),
                    &ui::log_expander(&window).expect("the shell carries the log expander"),
                    &view,
                );
                // §S7: the ending is the run's last word, so it goes back after the close.
                if !bar.borrow().status.is_empty() {
                    let said = bar.borrow().status.clone();
                    status.set_text(&said);
                }
                show_the_log(&window).expect("the shell's log opens for its own snapshot");
                // `show_the_log`'s status write would otherwise be the last word.
                if !bar.borrow().status.is_empty() {
                    let said = bar.borrow().status.clone();
                    status.set_text(&said);
                }
                let _ = std::fs::remove_dir_all(&root);
                None
            }
            _ => None,
        };
        if subject.is_none() {
            if screen_page(&screen) == Some("Cut") || screen_page(&screen) == Some("Narrate") {
                let wide = matches!(screen.as_str(), "06-speeds" | "06-decorations" | "06-flows");
                window.set_default_size(if wide { 2400 } else { 1280 }, crate::shell::WINDOW_MIN_H);
            }
            window.present();
        }
    // Headless, nothing repaints between map and shot: drain the loop so GTK lays the page out.
        if screen_page(&screen) == Some("Prepare") || screen_page(&screen) == Some("Produce") {
            let context = glib::MainContext::default();
            for _ in 0..64 {
                while context.pending() {
                    context.iteration(false);
                }
            }
        }
        if screen == "03-sources" || screen_page(&screen) == Some("Prepare") {
            crate::snapshot_sources::stage_for_shot(&window);
        }
    if screen_page(&screen) == Some("Cut") || screen_page(&screen) == Some("Narrate") {
        let context = glib::MainContext::default();
        for _ in 0..64 {
            while context.pending() {
                context.iteration(false);
            }
        }
            if screen_page(&screen) == Some("Cut") {
            // Hand the panel the pane it actually got; not `05-rows`, whose staging shrinks this pane on purpose.
            if let (Some(panel), Some(split)) = (
                ui::find_source_widget(&window, "preview-panel"),
                ui::find_source_widget(&window, "cut-page-split")
                    .and_then(|w| w.downcast::<gtk::Paned>().ok()),
            ) {
                let top_h = split
                    .start_child()
                    .map(|child| child.height().max(1))
                    .unwrap_or(1);
                // Pass the panel's own width: `grow_to` floors it at the declared 1280 (nothing ffprobes headless).
                let panel_w = panel.width().max(1);
                // Ceiled: feeding the pane's height back unceiled loops and overflows the divider.
                let tall = crate::ui::cut_page_layout::preview_ask_ceiling(top_h);
                crate::ui::cut_preview_panel::grow_to(&panel, panel_w as f64, tall as f64);
                crate::ui::cut_preview_frame::repaint(&window);
                // No divider re-ask here: it would undo `rest_page_splits`, which runs after the final size request.
                let _ = top_h;
            }
        }

const FORM_UNDER_PX: i32 = 380;

            // `06-text`'s form falls below §1's height: grow the window (a default size is only a floor).
            if screen == "06-text" {
                // Not the `text-form-<tab>` holder: `show_text_form` fills the first holder of that name.
                let column_bottom = ui::find_source_widget(&window, "cut-page-split")
                    .and_then(|w| w.downcast::<gtk::Paned>().ok())
                    .and_then(|split| split.end_child())
                    .and_then(|end| end.compute_bounds(&window).map(|r| (r.y() + r.height()) as i32))
                    .unwrap_or(0);
                let window_bottom = window
                    .compute_bounds(&window)
                    .map(|r| (r.y() + r.height()) as i32)
                    .unwrap_or(0);
                let short = (column_bottom + FORM_UNDER_PX - window_bottom).max(0);
                if short > 0 {
                    let want_h = window.default_height() + short;
                    window.set_size_request(window.default_width().max(crate::shell::WINDOW_MIN_W), want_h);
                    window.set_default_size(window.default_width(), want_h);
                    crate::snapshot_face::pump_context(16);
                }
                println!(
                    "snapshot: 06-text | column bottom {column_bottom}, window bottom {window_bottom}, grew {short} px to {} px",
                    window.default_height()
                );
            }
            if screen == "05-cut" {
                ui::set_playhead(&window, 24.0);
                let band_view = crate::ui::cut_view::surface_width(&window);
                let (open_total, open_view) = crate::ui::cut_view::extents(band_view);
                let mut steps = 0;
                while crate::ui::cut_view::fits(
                    crate::ui::cut_view::extents(band_view).0,
                    crate::ui::cut_view::extents(band_view).1,
                ) && steps < 6
                {
                    ui::press_zoom(&window, true);
                    steps += 1;
                }
                let (over_total, over_view) = crate::ui::cut_view::extents(band_view);
                let shown = !crate::ui::cut_view::fits(over_total, over_view);
                println!(
                    "snapshot: 05-cut badge 31 | {:.1} px/s after {steps} more + step(s) over the toolbar's own door: {over_total:.0} px of film over a {over_view:.0} px view (opened at {open_total:.0} over {open_view:.0}) -- the bar shows: {shown}",
                    crate::ui::cut_view::pps()
                );
                if !shown {
                    let why = format!(
                        "05-cut shot shows no scrollbar: after {steps} + steps the tape is still {over_total:.0} px inside a {over_view:.0} px view"
                    );
                    eprintln!("snapshot: {why}");
                    OUT.with(|e| *e.borrow_mut() = Some(why));
                }
            }
            if screen == "05-rows" {
                ui::set_playhead(&window, crate::snapshot_rows::LINE_T);

                let tops = crate::snapshot_rows::row_tops(&window);
                let (first, second) = (tops[0], tops[1]);
                let covers = crate::snapshot_rows::shot_covers(&window, first, window.height());
                let ordered = crate::snapshot_rows::rows_in_order(&window) == Some(true);
                println!(
                    "snapshot: 05-rows | rows y={first}/{second}, frame {}x{}, covers both: {covers}, row 1 on top: {ordered}",
                    window.width(),
                    window.height()
                );
                if !(covers && ordered) {
                    let why = format!(
                        "05-rows shot does not cover both camera rows (y={first} / {second}, frame {}x{}, row 1 on top: {ordered})",
                        window.width(),
                        window.height()
                    );
                    eprintln!("snapshot: {why}");
                    OUT.with(|e| *e.borrow_mut() = Some(why));
                }
            }
            if screen == "05-as-is" {
                if let Some(at) = std::env::var("NP_SHOT_AT").ok().and_then(|v| v.parse::<f64>().ok()) {
                    ui::set_line_position(&window, cut_line::LinePos { t: at });
                    for _ in 0..16 {
                        if crate::ui::cut_view::pps() >= 24.0 {
                            break;
                        }
                        ui::press_zoom(&window, true);
                    }
                    let (total, view) =
                        crate::ui::cut_view::extents(crate::ui::cut_view::surface_width(&window));
                    let x = crate::ui::cut_select_press::Geometry::of().px_of(at) + crate::ui::cut_view::origin();
                    crate::ui::cut_view::set_origin(x - view / 2.0, total, view);
                    if std::env::var("NP_SHOT_OPEN").as_deref() == Ok("audioshift") {
                        ui::note_place(true);
                        let said = crate::ui::cut_audio_shift_hand::press_audio_shift_item(&window);
                        println!("snapshot: 05-as-is | {said}");
                    }
                }
            }
            crate::ui::cut_view::repaint_page(&window);
            // Badge 1 again: the first `refresh` measured a 0x0 plate before `present()`.
            if screen == "05-cut" || screen == "05-rows" {
                crate::ui::cut_picture::refresh(&window);
            }
            if screen_page(&screen) == Some("Narrate") {
                crate::ui::narrate_band::note_lane_size(&window);
                crate::ui::narrate_band::repaint(&window);
            }
        }
        let painted = subject.clone().unwrap_or_else(|| window.clone().upcast());
        let face_only = screen == "03-runbar-busy";
        let menu_over_page = crate::snapshot_effect_menu::shot_sidecar_wanted();
        // The subject takes the asked filename; `<name>-page.png` sorts before it (a viewer takes the last PNG).
        let page_out = if crate::snapshot_subjects::subject_takes_the_name(&screen) {
            out.with_extension("page.png")
        } else {
            out.clone()
        };
        let screen_for_frame = screen.clone();
        let screen_for_picker = screen.clone();
        let screen_for_heading = screen.clone();
        let face_out = out.with_extension("face.png");
        let out = out.clone();
        let app = app.clone();
        // Headless GTK ignores a smaller size after the map, so clamp once the layout settled; dialogs keep theirs.
        if subject.is_none() {
            let want_w = window.default_width().max(crate::shell::WINDOW_MIN_W);
            let want_h = window.default_height().max(crate::shell::WINDOW_MIN_H);
            window.set_size_request(want_w, want_h);
            window.set_default_size(want_w, want_h);
            crate::ui::settle::when(
                "the window at the shot's size",
                &window,
                move |window| window.surface().is_some_and(|s| (s.width(), s.height()) == (want_w, want_h)),
                |_| {},
            );
            crate::snapshot_face::pump_context(32);
            // Headless `notify::height` never fires for a widget allocated once (`snapshot_layout`).
            crate::snapshot_layout::rest_page_splits(&window);
            crate::snapshot_face::pump_context(16);
            crate::snapshot_face::set_shot_size(want_w, want_h);
        }
        crate::snapshot_band::rest_band(&window);
        // A page whose minimum eats the run-bar row still exits 0, so report where the band landed.
        if let Some(said) = crate::snapshot_band::report(&window) {
            println!("snapshot: {said}");
        }
        let quit = app;
        let screen_for_report = screen.clone();
        let shot = painted.clone();
        let staged_menu = if menu_over_page {
            match crate::snapshot_effect_menu::stage_open_over_window(&window) {
                Ok(menu) => Some(menu),
                Err(err) => {
                    eprintln!("snapshot: {err}");
                    OUT.with(|e| *e.borrow_mut() = Some(err));
                    None
                }
            }
        } else {
            None
        };
        let also: Vec<gtk::Widget> = staged_menu.iter().map(|menu| menu.holder()).collect();
        let on = match (&on, &staged_menu) {
            (crate::snapshot_ready::ShotOn::Ready, Some(_)) => crate::snapshot_ready::ShotOn::Open(crate::snapshot_effect_menu::SHOT_MENU_NAME.to_string()),
            _ => on.clone(),
        };
        crate::snapshot_ready::shoot_when_ready(&shot, also, on, move || {
            if face_only {
                if let Err(err) = write_png(&painted, &out) {
                    eprintln!("snapshot: {err}");
                    OUT.with(|e| *e.borrow_mut() = Some(err));
                }
                let play = ui::play_button(&crate::ui::window::main_window()).expect("the run bar has a ▶");
                if let Err(err) = write_face_png(&play, &face_out) {
                    eprintln!("snapshot: {err}");
                    OUT.with(|e| *e.borrow_mut() = Some(err));
                }
            } else if menu_over_page {
                // A popover lives on its own surface, so the ✚ Effect menu is painted where its button sits.
                let painted_menu = match &staged_menu {
                    Some(menu) => crate::snapshot_effect_menu::paint_staged(&window, menu, &out),
                    None => Err("the ✚ Effect menu was not staged".to_string()),
                };
                match painted_menu {
                    Ok((rows, panel, at)) => println!(
                        "snapshot: 06-effect-menu | {rows} rows over the page, panel {}x{} at x={},y={}",
                        panel.0, panel.1, at.0, at.1
                    ),
                    Err(err) => {
                        eprintln!("snapshot: {err}");
                        OUT.with(|e| *e.borrow_mut() = Some(err));
                    }
                }
                let page_out = out.with_extension("page.png");
                if let Err(err) = write_png(&painted, &page_out) {
                    eprintln!("snapshot: {err}");
                    OUT.with(|e| *e.borrow_mut() = Some(err));
                }
            } else if crate::snapshot_subjects::subject_takes_the_name(&screen_for_picker)
                && crate::snapshot_subjects::is_sources_subject(&screen_for_picker) {
                if let Err(err) = crate::snapshot_sources::write_column_png(&window, &out) {
                    eprintln!("snapshot: {err}");
                    OUT.with(|e| *e.borrow_mut() = Some(err));
                }
                let page_out = out.with_extension("page.png");
                if let Err(err) = write_png(&painted, &page_out) {
                    eprintln!("snapshot: {err}");
                    OUT.with(|e| *e.borrow_mut() = Some(err));
                }
            } else if screen_for_picker == "04-prompt-picker" {
                let painted_here = match crate::snapshot_prompt_picker::paint_open_over_window(&window, &out) {
                    Ok((rows, tick)) => {
                        println!("snapshot: {tick} ({rows} rows), over the page");
                        true
                    }
                    Err(err) => {
                        println!(
                            "snapshot: the open list could not be painted over the page ({err}; {}) -- painting the list alone",
                            crate::snapshot_prompt_picker::probe(
                                &ui::find_source_widget(&window, "bench-picker").expect("the picker")
                            )
                        );
                        false
                    }
                };
                if !painted_here {
                    match crate::snapshot_prompt_picker::paint(&window, &out) {
                        Ok((rows, tick)) => println!("snapshot: {tick} ({rows} rows)"),
                        Err(err) => {
                            eprintln!("snapshot: {err}");
                            OUT.with(|e| *e.borrow_mut() = Some(err));
                        }
                    }
                }
                let page_out = out.with_extension("page.png");
                if let Err(err) = write_png(&painted, &page_out) {
                    eprintln!("snapshot: {err}");
                    OUT.with(|e| *e.borrow_mut() = Some(err));
                }
            } else if screen_for_heading == "04-prepare" {
                let heading_out = out.with_extension("heading.png");
                match crate::snapshot_bench::paint_heading(&window, &heading_out) {
                    Ok(report) => println!("snapshot: 04-prepare heading staged -- {report}"),
                    Err(err) => {
                        eprintln!("snapshot: {err}");
                        OUT.with(|e| *e.borrow_mut() = Some(err));
                    }
                }
                if let Err(err) = write_png(&painted, &page_out) {
                    eprintln!("snapshot: {err}");
                    OUT.with(|e| *e.borrow_mut() = Some(err));
                }
            } else if let Err(err) = write_png(&painted, &page_out) {
                eprintln!("snapshot: {err}");
                OUT.with(|e| *e.borrow_mut() = Some(err));
            }
            if let Some(sidecar) = crate::snapshot_subjects::subject_sidecar(&screen_for_frame) {
                if sidecar == "lane-shot" {
                    match crate::snapshot_lane::paint_track_area(
                        &window,
                        &out.with_extension("lane-shot.png"),
                    ) {
                        Ok(said) => println!("snapshot: {said}"),
                        Err(err) => eprintln!("snapshot: {err}"),
                    }
                }
                let staged = out.with_extension(format!("{sidecar}.png"));
                if page_out == out {
                } else if let Err(err) = std::fs::rename(&staged, &out) {
                    eprintln!("snapshot: the {sidecar} image could not take {}: {err}", out.display());
                    OUT.with(|e| *e.borrow_mut() = Some(format!("{sidecar}: {err}")));
                }
            }
        }, move |result| {
            match result {
                Ok(said) => println!("snapshot: {screen_for_report} {said}"),
                Err(err) => {
                    eprintln!("snapshot: {screen_for_report}: {err}");
                    OUT.with(|e| *e.borrow_mut() = Some(err));
                }
            }
            quit.quit();
        });
    });
    // The handler closes the last window; a nested block_on would recurse on the running context.
    app.run_with_args::<String>(&[]);

    OUT.with(|e| e.borrow_mut().take()).map_or(Ok(()), Err)
}

thread_local! {
    static OUT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn exit_code(err: &str) -> ExitCode {
    eprintln!("snapshot: {err}");
    ExitCode::FAILURE
}

/// Mono 16-bit PCM written without ffmpeg; small tone bursts, since pure silence draws a flat line.
pub fn write_silence_wav(path: &Path, rate: u32, samples: u32) -> std::io::Result<()> {
    let data = (samples * 2) as usize;
    let mut bytes = Vec::with_capacity(44 + data);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data as u32).to_le_bytes());
    bytes.resize(44 + data, 0);
    let period = (rate / 200).max(1) as usize;
    let mut rng: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let rate = rate as usize;
    let mut at = 0usize;
    while at < samples as usize {
        let loud_end = at + (2 * rate / 10 + (next() % (rate as u64 / 2)) as usize);
        let amp = (i16::MAX as f64) * (0.15 + (next() % 5_600) as f64 / 10_000.0);
        while at < loud_end && at < samples as usize {
            let phase = (at % period) as f64 / period as f64 * std::f64::consts::TAU;
            let offset = 44 + at * 2;
            bytes[offset..offset + 2].copy_from_slice(&((amp * phase.sin()) as i16).to_le_bytes());
            at += 1;
        }
        at = (at + rate * 15 / 100 + (next() % (rate as u64 * 25 / 100)) as usize)
            .min(samples as usize);
    }
    std::fs::write(path, bytes)
}

const SEED_SECONDS: u32 = 45;
const SAMPLE_RATE: u32 = crate::transcribe::SAMPLE_RATE as u32;

pub fn seed_voice_reference(tree: &crate::layout::Tree) -> bool {
    let base = tree.voice_ref_base_wav();
    let Some(folder) = base.parent() else {
        return false;
    };
    if std::fs::create_dir_all(folder).is_err() {
        return false;
    }
    if !seed_narrator_recording(tree) {
        return false;
    }
    if crate::voice_ref::wav_header(&base).is_none() {
        // At the decode rate `wave_build`'s fold assumes, or the wave stops part-way across the ruler.
        if write_silence_wav(&base, SAMPLE_RATE, SEED_SECONDS * SAMPLE_RATE).is_err() {
            return false;
        }
    }
    let _ = crate::narrate_data::write_voice(tree, "narrator1");
    // §F4.6 S4 removes these on every take, and the shot takes one after this: put them back.
    if crate::voice_ref::wav_header(&base).is_none() {
        let _ = write_silence_wav(&base, SAMPLE_RATE, SEED_SECONDS * SAMPLE_RATE);
    }
    crate::snapshot_narrate::stage_seeded_envelopes(tree);
    crate::ui::narrate_band::recording_seconds().is_some()
}

fn seed_narrator_recording(tree: &crate::layout::Tree) -> bool {
    let Ok(mut project) = crate::project::load(tree.dir()) else {
        return false;
    };
    let Some(row) = project
        .sources
        .iter_mut()
        .find(|source| source.narrator == 1)
    else {
        return false;
    };
    let stored = row.path.clone();
    let target = crate::layout::resolve(tree.dir(), tree.dir(), &stored);
    // The working copy's `lecture.mkv` is a stand-in ffprobe rejects; ask the probe, not `is_file`.
    if target.is_file() && recording_seconds_of(&target).is_some() {
        return true;
    }
    let parent = match target.parent() {
        Some(parent) => parent,
        None => return false,
    };
    if std::fs::create_dir_all(parent).is_err() {
        return false;
    }
    let renamed = target.with_extension("wav");
    if write_silence_wav(&renamed, SAMPLE_RATE, SEED_SECONDS * SAMPLE_RATE).is_err() {
        return false;
    }
    if renamed != target {
        // The row has to SAY wav, or ffprobe and the wave cache ask a container that is not there.
        let _ = std::fs::remove_file(&target);
    }
    row.path = crate::layout::write_path(tree.dir(), tree.dir(), &renamed);
    crate::project::save(&project, tree.dir()).is_ok()
}

fn recording_seconds_of(path: &Path) -> Option<f64> {
    if let Some(seconds) = crate::voice_ref::wav_seconds(path) {
        return Some(seconds.max(0.1));
    }
    let configured = crate::settings::from_environment()
        .map(|paths| crate::settings::read(&paths).unwrap_or_default().ffmpeg)
        .unwrap_or_default();
    crate::run_stages::probe_duration(&configured, path, &mut |_| {})
        .ok()
        .filter(|seconds| *seconds > 0.0)
}
