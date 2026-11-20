// F5.6 / 05 F2.10 — the thumbnail's frames are the frames the cut SHOWS (`produce_upload_media::shown_frames`). Two
// cameras film the same minute, listed host first as in the interview, pinned guest to row 0 and host to row 1.
// Inside the guest's scene a `frame:` second is the guest's picture, inside the host's the host's; outside every kept
// scene both cameras' frames stand, as before. 2026-11-20: every camera's frames stood at every second, so the run's
// nearest frame — and the page's plate — showed the host in the guest's scenes.

use std::path::PathBuf;

use naivepost::cut::{Cut, Seg};
use naivepost::produce_upload_media::{entry_file, shown_frames};

/// A camera's frames every quarter second over the first minute, as files on disk (`entry_file` answers files).
fn camera(dir: &std::path::Path, stem: &str) -> (String, Vec<(f64, PathBuf)>) {
    let folder = dir.join("frames").join(stem);
    std::fs::create_dir_all(&folder).unwrap();
    let frames = (0..=240)
        .map(|quarter| {
            let at = quarter as f64 / 4.0;
            let path = folder.join(format!("{at:07.2}.jpg"));
            std::fs::write(&path, b"jpg").unwrap();
            (at, path)
        })
        .collect();
    (stem.to_string(), frames)
}

fn scene(s: f64, e: f64, cam: i32) -> Seg {
    Seg {
        s,
        e,
        cam,
        ..Default::default()
    }
}

#[test]
fn f5_6_a_frame_second_shows_the_camera_its_scene_is_shown_from() {
    let mut cut = Cut {
        segs: vec![scene(10.0, 20.0, 0), scene(20.0, 30.0, 1)],
        ..Default::default()
    };
    cut.rows.insert("cam1.deblurred".to_string(), 0);
    cut.rows.insert("cam2".to_string(), 1);
    let (_root, tree) = crate::common::tree_in("f5-6-shown");
    let cameras = vec![
        camera(tree.dir(), "cam2"),
        camera(tree.dir(), "cam1.deblurred"),
    ];
    let shown = shown_frames(&cut, &cameras);
    let whose = |at: f64| -> Vec<String> {
        shown
            .iter()
            .filter(|(second, _)| (second - at).abs() < 1e-9)
            .map(|(_, path)| {
                path.parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    };
    assert_eq!(
        whose(12.5),
        vec!["cam1.deblurred"],
        "the guest's scene shows the guest"
    );
    assert_eq!(whose(25.0), vec!["cam2"], "the host's scene shows the host");
    let mut outside = whose(40.0);
    outside.sort();
    assert_eq!(
        outside,
        vec!["cam1.deblurred", "cam2"],
        "outside the kept scenes both cameras stand"
    );
    assert!(
        shown.windows(2).all(|pair| pair[0].0 <= pair[1].0),
        "oldest first, as entry_file reads them"
    );
    // The run's door: a `frame:` entry is the nearest of these, so it is the guest's picture.
    let file = entry_file(&tree, "frame:12.6", &shown).expect("a frame near 12.6 s");
    assert!(
        file.to_string_lossy().contains("/cam1.deblurred/"),
        "frame:12.6 inside the guest's scene is the guest's frame: {file:?}"
    );
}
