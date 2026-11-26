//! §03-shell §7's link line in the shell's own log: written through `ui::note_exchange_line`, the only clickable
//! line (§1), opened through `ui::log_link::activate_line` with the launcher swapped at `install_with`.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::exchanges;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window};

static GTK: std::sync::Once = std::sync::Once::new();

/// A fresh window on the fixture session; the previous one is retired so a lookup cannot land in a closed tree.
fn window(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    hold_last_window(window.clone());
    window
}

/// The expander's body; the recursive name finder cannot reach it (an expander hides its child).
fn log_view(window: &adw::ApplicationWindow) -> gtk::TextView {
    ui::log_view(window).expect("the shell's log has a text view")
}

fn lines(view: &gtk::TextView) -> Vec<String> {
    let buffer = view.buffer();
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    text.lines().map(str::to_string).collect()
}

fn tagged(view: &gtk::TextView) -> Vec<i32> {
    let buffer = view.buffer();
    let tag = buffer
        .tag_table()
        .lookup("exchange-link")
        .expect("painting the link line draws its tag");
    (0..buffer.line_count())
        .filter_map(|line| {
            let iter = buffer.iter_at_line(line)?;
            iter.has_tag(&tag).then_some(line)
        })
        .collect()
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s7_the_run_page_line_is_the_log_s_only_clickable_one()
{
    common::pin_private_cwd();
    static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    GTK.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            let window = window(app);
            let view = log_view(&window);
            // Two lines per call, then the once-per-run link, through §7's own door rather than the buffer.
            let page = "llm/0307-142201-Describe.html";
            // §F0.5 S1 opens the log for a run; the door leaves an idle shell's log alone.
            let bar = ui::run_bar(&window).expect("the window carries a run bar");
            naivepost::runqueue::start_run(
                &mut bar.borrow_mut(),
                &mut ui::run_queue(&window)
                    .expect("the window carries a queue")
                    .borrow_mut(),
                &mut exchanges::RunLog::new(),
                naivepost::run::Step::Prepare,
                naivepost::run::snapshot_sources(
                    &naivepost::project::load(&fixture_dir()).expect("fixture loads"),
                ),
            );
            ui::note_exchange_line(">>> Describe: 451.4 kB of text and 0 image(s) went to the LLM");
            ui::note_exchange_line(">>> Describe: 28.6 kB came back in 2m39s");
            ui::note_exchange_line(&exchanges::link_line(page));
            let said = lines(&view);
            // The shell may have logged before (the fixture's red line is restored), so these are the last three.
            let base = said.len() - 3;
            assert!(
                said[base].ends_with("of text and 0 image(s) went to the LLM"),
                "the send line comes first: {said:?}"
            );
            assert!(
                ui::log_level::body_of(&said[base + 1]).starts_with("Describe: ")
                    && said[base + 1].contains("came back in"),
                "then the verdict line: {said:?}"
            );
            // §1 draws the message alone, §7 spells it with its marker; they agree once the marker is off.
            assert_eq!(
                said[base + 2],
                ui::log_level::body_of(&exchanges::link_line(page)),
                "the link line keeps §7's wording, drawn without its marker"
            );
            assert_eq!(
                tagged(&view),
                vec![base as i32 + 2],
                "exactly the link line carries §7's link tag: {said:?}"
            );
            let opened = Rc::new(RefCell::new(Vec::new()));
            let watched = opened.clone();
            let door = move |uri: &str| {
                watched.borrow_mut().push(uri.to_string());
                Ok(())
            };
            assert_eq!(
                ui::log_link::activate_line(&view, base as i32, &door),
                None,
                "the send line is plain text"
            );
            assert_eq!(
                ui::log_link::activate_line(&view, base as i32 + 1, &door),
                None,
                "the verdict line is plain text"
            );
            let opened_uri = ui::log_link::activate_line(&view, base as i32 + 2, &door)
                .expect("the run's page line opens");
            assert!(
                opened_uri.starts_with("file://") && opened_uri.ends_with(page),
                "the link points at the run's page under the session: {opened_uri}"
            );
            assert_eq!(
                *opened.borrow(),
                vec![opened_uri.clone()],
                "and one activation opened exactly one thing"
            );
            let expander = ui::log_expander(&window).expect("the shell carries a log expander");
            assert!(
                expander.is_expanded(),
                "S1: the log is open while its own lines are being written"
            );
            window.close();
            RAN.store(true, std::sync::atomic::Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the widget round never ran"
    );
}
