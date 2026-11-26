//! F1.6 / §1 — a frame staged through the shot's door (`snapshot_lane::stage_frame`) is listed by the band's door
//! (`cut_picture::snapshot_frame_tree` + `cut_tracks::frame_paths`): both must name the same folder.

use naivepost::ui::cut_tracks;

/// Own temp dir per check: files run in parallel and both doors are process/thread state.
fn temp_root(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("np-framedoor-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp root created");
    dir
}

#[test]
fn f1_6_snapshot_staging_lists_what_it_staged() {
    let dir = temp_root("frame-door");
    let planted =
        crate::common::stage_lane_frame(&dir, "session-tape", 0.0).expect("a frame staged");
    assert!(planted.is_file(), "{} was not written", planted.display());
    naivepost::ui::cut_picture::set_snapshot_dir(&dir);
    let tree =
        naivepost::ui::cut_picture::snapshot_frame_tree().expect("the band's frame door resolves");
    let listed = cut_tracks::frame_paths(&tree, "session-tape");
    assert!(
        listed
            .iter()
            .any(|path| path.file_name() == planted.file_name()),
        "the band's door does not list the staged {}",
        planted.display()
    );
    let _ = std::fs::remove_dir_all(&dir);
}
