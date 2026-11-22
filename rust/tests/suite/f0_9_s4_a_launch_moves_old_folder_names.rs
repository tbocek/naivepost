//! §03 F0.9 S4 at launch: a project opened when the app starts has its old folder names moved, as Open moves them,
//! before anything is read. First rewrite: only Open migrated, so a project handed in at launch kept `step1/` and
//! read its inputs from where they no longer were looked for.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;

use crate::common;

static RAN: AtomicBool = AtomicBool::new(false);

#[test]
fn f0_9_s4_a_launch_moves_old_folder_names() {
    common::pin_private_cwd();
    let root = common::temp_dir_tagged("launch-migrate");
    let dir = root.join("old.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    naivepost::project::save(&naivepost::project::Project::default(), &dir)
        .expect("a project file");
    std::fs::create_dir_all(dir.join("step1")).unwrap();
    std::fs::write(dir.join("step1/keep.txt"), b"inputs").unwrap();
    let handed = dir.clone();
    common::one_app_round(move |app| {
        naivepost::ui::launch::open_at_start(app, std::slice::from_ref(&handed));
        common::settle();
        assert!(!handed.join("step1").exists(), "the old folder moved");
        assert!(
            handed.join("prepare/inputs/keep.txt").is_file(),
            "to where it is read now"
        );
        for window in app.windows() {
            window.close();
        }
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst));
}
