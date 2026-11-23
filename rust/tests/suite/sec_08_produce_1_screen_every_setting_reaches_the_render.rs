//! §08-produce#1-screen, the encoder settings, through their REAL widgets: every dropdown (Codec, Preset,
//! Resolution, Frame rate, Audio, Subtitles) set with `set_selected` and every tick (Channels, Frame edges)
//! toggled with `set_active` on the widget the page drew. Each change must land in the project file
//! (`naivepost.json`'s `produce`, what the next opening and the render read) and move the render's up-to-date
//! stamp (§F5.3), and where the render's own argv builder reads it, show up in what ffmpeg is told. Before this,
//! only Container and the CRF slider were driven through a widget; the rest were tested on `set_setting` alone.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use naivepost::project::Produce;
use naivepost::ui;

/// The stamp the render would compute for these settings and nothing else, so a change shows.
fn stamp_of(tree: &naivepost::layout::Tree, settings: &Produce) -> String {
    naivepost::produce_stamp::Input {
        settings,
        segs: &[],
        lines: &[],
        sources: &[],
        aspect: "",
        voice: "",
        fx: &[],
        shape: (1920, 1080),
        rows: &crate::common::NO_ROWS,
        shift: &crate::common::NO_SHIFT,
        placed: &crate::common::NO_SHIFT,
    }
    .stamp_rolled(tree, None)
}

/// The produce settings as the project file holds them right now.
fn kept(session: &std::path::Path) -> Produce {
    naivepost::project::load(session)
        .expect("the project file reads")
        .produce
}

#[test]
fn sec_08_produce_1_screen_every_setting_reaches_the_project_and_the_render() {
    static RAN: AtomicBool = AtomicBool::new(false);
    common::one_app_round(|app| {
        let root = common::temp_dir_created("produce-settings");
        let session = root.join("settings.naivepost");
        std::fs::create_dir_all(&session).expect("a project folder");
        let project = naivepost::project::Project::default();
        naivepost::project::save(&project, &session).expect("the project file");
        naivepost::startup::set_open_dir(&session);
        let tree = naivepost::layout::Tree::new(&session).expect("a project tree");
        let window = ui::window::build_window_at(app, &project, "Produce", &session);
        window.present();
        common::settle_workers();

        // §A: the Quality slider marks its default (GTK puts a mark below the trough as `marks-after`).
        let quality = common::widget_in(&window, &ui::produce_page::row_widget("Quality (CRF)"))
            .expect("the page drew the Quality slider");
        assert!(
            quality.has_css_class("marks-after"),
            "the Quality slider carries its mark at {}",
            naivepost::produce_screen::CRF_MARK
        );

        for row in [
            "Codec",
            "Preset",
            "Resolution",
            "Frame rate",
            "Audio",
            "Subtitles",
        ] {
            let name = ui::produce_page::row_widget(row);
            let picker = common::widget_in(&window, &name)
                .and_then(|widget| widget.downcast::<gtk4::DropDown>().ok())
                .unwrap_or_else(|| panic!("the page drew the {row} dropdown ({name})"));
            let options = naivepost::produce_screen::options(row).expect("the row has options");
            let before = kept(&session);
            let stamp_before = stamp_of(&tree, &before);
            let next = (picker.selected() as usize + 1) % options.len();
            picker.set_selected(next as u32);
            common::settle();
            let after = kept(&session);
            assert_ne!(
                after, before,
                "{row} set to {:?} through its widget landed in naivepost.json",
                options[next]
            );
            assert_eq!(
                after,
                ui::produce_page::row_settings(),
                "{row}: the file holds what the page shows"
            );
            assert_ne!(
                stamp_of(&tree, &after),
                stamp_before,
                "{row}: the render's up-to-date stamp moved, so the next ▶ encodes again"
            );
            match row {
                "Codec" | "Preset" => {
                    let argv = naivepost::produce_render::codec_args(&after).join(" ");
                    assert_ne!(
                        argv,
                        naivepost::produce_render::codec_args(&before).join(" "),
                        "{row}: what ffmpeg is told changed: {argv}"
                    );
                }
                "Frame rate" => {
                    // The whole encode: a rate reaches ffmpeg as the `fps` filter in the graph plus
                    // `-fps_mode cfr`, never `-fpsmax` (the VFR tick is gone, 08 §1).
                    let rate = |p: &Produce| {
                        naivepost::produce_render::encode_command_with(
                            &naivepost::produce_render::Clip::default(),
                            p,
                            &[],
                            None,
                            std::path::Path::new("out.mp4"),
                            false,
                            (naivepost::produce_render::Clip::default()).seg_s,
                        )
                    };
                    assert_ne!(rate(&after), rate(&before), "{row}: ffmpeg's rate changed");
                    assert!(
                        !rate(&after).iter().any(|arg| arg == "-fpsmax"),
                        "{row}: no peak-rate path is left: {:?}",
                        rate(&after)
                    );
                }
                _ => {}
            }
        }

        for (tick, read) in [
            ("tick-mono", (|p: &Produce| p.mono) as fn(&Produce) -> bool),
            ("tick-blurred", |p: &Produce| p.blurred_edges),
        ] {
            let check = common::widget_in(&window, tick)
                .and_then(|widget| widget.downcast::<gtk4::CheckButton>().ok())
                .unwrap_or_else(|| panic!("the page drew {tick}"));
            let before = kept(&session);
            let stamp_before = stamp_of(&tree, &before);
            check.set_active(!check.is_active());
            common::settle();
            let after = kept(&session);
            assert_eq!(
                read(&after),
                check.is_active(),
                "{tick} toggled through its widget landed in naivepost.json"
            );
            assert_ne!(
                stamp_of(&tree, &after),
                stamp_before,
                "{tick}: the render's up-to-date stamp moved"
            );
        }
        // The Translate row's tick, and the record SURVIVING the project's own autosave: the window's
        // session is saved whole whenever anything in it changes, so a setting kept only on disk was written
        // back over with what the session held at opening (the first rewrite's German tick, lost before the
        // run and never translated).
        let german = common::widget_in(&window, "translate-tick-German")
            .and_then(|widget| widget.downcast::<gtk4::CheckButton>().ok())
            .expect("the page drew the German tick");
        german.set_active(true);
        common::settle();
        assert_eq!(
            kept(&session).translate,
            vec!["German".to_string()],
            "the German tick landed in naivepost.json"
        );
        let shown = ui::produce_page::row_settings();
        ui::set_marking_pass(naivepost::project::MarkingPass::Joins);
        let wrote = naivepost::project_autosave::tick(&naivepost::project_autosave::newest_slot());
        assert_eq!(
            wrote,
            naivepost::project_autosave::Tick::Wrote,
            "the changed session was autosaved"
        );
        assert_eq!(
            kept(&session),
            shown,
            "and the autosave kept every encoder setting the page shows, the German tick with them"
        );
        RAN.store(true, Ordering::SeqCst);
        app.quit();
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
