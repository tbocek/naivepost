//! §03-shell §1 hang watchdog on a live window: a GTK thread that keeps turning beats and gets no dump. Its own
//! process, since the watcher starts once per process and the hanging check would share it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Once;

use adw::prelude::*;
use naivepost::ui;
use naivepost::watchdog;

use crate::common;
use common::wait_until;

static GTK: Once = Once::new();
static RAN: AtomicBool = AtomicBool::new(false);

const SHORT_LIMIT: std::time::Duration = common::WATCHDOG_TEST_LIMIT;

#[test]
fn sec_03_shell_1_the_window_s10_a_live_window_keeps_the_beat_and_stays_quiet() {
    common::pin_private_cwd();
    let paths = common::watchdog_paths("live");
    GTK.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(move |app| {
            // The launch's own door with a short limit; a window turning its main context beats, so nothing dumps.
            watchdog::start_watch(Some(paths.clone()), SHORT_LIMIT);
            let model = naivepost::project::Project {
                sources: vec![common::footage("project:sources/a.mkv")],
                ..Default::default()
            };
            let window = ui::build_window(app, &model, "Prepare");
            window.present();
            common::hold_last_window(window.clone());
            // Wait for the heartbeat timer to have fired rather than guessing a number of turns.
            wait_until("the window's heartbeat timer fired", || {
                watchdog::beats() > 0
            });
            let beats_at_window = watchdog::beats();
            // Pump the main context past the silence limit: without a real beat the dump lands here.
            wait_until("the main context had turned past the silence limit", || {
                watchdog::clock() > SHORT_LIMIT * 3
            });
            assert!(
                watchdog::beats() > beats_at_window,
                "a live window keeps beating: {} -> {}",
                beats_at_window,
                watchdog::beats()
            );
            assert!(
                common::hang_dumps(&paths).is_empty(),
                "§1: a window whose GUI thread is answering gets no dump: {:?}",
                common::hang_dumps(&paths)
            );
            assert!(
                watchdog::last_beat().is_some(),
                "the thread has said it was there"
            );
            window.close();
            common::release_last_window();
            RAN.store(true, Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    assert!(
        RAN.load(Ordering::SeqCst),
        "the live watchdog round never ran"
    );
}
