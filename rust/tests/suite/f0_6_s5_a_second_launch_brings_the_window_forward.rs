//! §03 F0.6 S5: a second launch reaches the running app: its window comes forward, no second window is built, and
//! the open folder does not move, a run least of all; a folder handed in is named for Open. First rewrite: a second
//! window was built and the open folder moved under the first one's run.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;

use crate::common;

static RAN: AtomicBool = AtomicBool::new(false);

#[test]
fn f0_6_s5_a_second_launch_brings_the_window_forward() {
    common::pin_private_cwd();
    let root = common::temp_dir_tagged("second-launch");
    let first = root.join("first.naivepost");
    let second = root.join("second.naivepost");
    for dir in [&first, &second] {
        std::fs::create_dir_all(dir).unwrap();
        naivepost::project::save(&naivepost::project::Project::default(), dir).expect("a project");
    }
    common::one_app_round(move |app| {
        naivepost::ui::launch::open_at_start(app, std::slice::from_ref(&first));
        common::settle();
        let open = naivepost::startup::open_dir();
        naivepost::ui::window::clear_logs_for_test();
        naivepost::ui::launch::open_at_start(app, std::slice::from_ref(&second));
        common::settle();
        assert_eq!(app.windows().len(), 1, "no second window");
        assert_eq!(
            naivepost::startup::open_dir(),
            open,
            "the open folder did not move"
        );
        assert!(
            naivepost::ui::window_logs()
                .iter()
                .any(|line| line.contains("already open")),
            "the handed folder is named: {:?}",
            naivepost::ui::window_logs()
        );
        for window in app.windows() {
            window.close();
        }
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst));
}
