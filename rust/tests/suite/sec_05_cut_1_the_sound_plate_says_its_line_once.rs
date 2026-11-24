//! §05 §1 name plate: a video row carrying a separate recording's sound says "sound: ‹recording›" once, after its
//! hand shift. First rewrite: a row with a shift said it twice.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::project::{Project, Source};
use naivepost::timeline::Recording;
use naivepost::ui;

use crate::common;

static RAN: AtomicBool = AtomicBool::new(false);

#[test]
fn sec_05_cut_1_the_sound_plate_says_its_line_once() {
    common::pin_private_cwd();
    let root = common::temp_dir("sound-plate");
    let dir = root.join("plate.naivepost");
    std::fs::create_dir_all(dir.join("prepare")).unwrap();
    std::fs::write(dir.join("prepare/same_sound.tsv"), "cam\tmic\nmic\tmic\n").unwrap();
    let project = Project {
        sources: vec![
            Source {
                path: "project:sources/cam.mkv".into(),
                footage: true,
                sound_off: true,
                ..Default::default()
            },
            Source {
                path: "project:sources/mic.wav".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    naivepost::project::save(&project, &dir).expect("project written");
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Cut", &dir);
        window.present();
        common::settle();
        let mut scene = ui::cut_view::band_scene_for();
        scene.shift.insert("cam".into(), 1.25);
        let plates = ui::cut_tracks::plates(
            &scene,
            &Recording {
                base: "cam".into(),
                start: 0.0,
                end: 60.0,
            },
        );
        assert_eq!(
            plates
                .iter()
                .filter(|line| line.starts_with("sound: "))
                .count(),
            1,
            "{plates:?}"
        );
        assert_eq!(
            plates.last().map(String::as_str),
            Some("sound: mic"),
            "{plates:?}"
        );
        window.close();
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst));
}
