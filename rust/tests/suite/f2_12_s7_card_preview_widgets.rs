// F2.12 S7, the wire: with the line on a spliced card the Cut page's real preview panel shows the card's frame, which
// the real ffmpeg rendered, and the page prints the held sentence.
// One application, one `#[test]`: the checks share process state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{self, Seg};
use naivepost::shell::Page;
use naivepost::subprocess;
use naivepost::ui;

use crate::common;
use common::{hold_last_window, release_last_window, settle, status_text, tape};

static RAN_SPLICED: AtomicBool = AtomicBool::new(false);
static RAN_FOOTAGE: AtomicBool = AtomicBool::new(false);

fn card(at: f64, dur: f64, path: &str) -> Seg {
    Seg {
        s: at,
        e: at,
        dur,
        ins: path.to_string(),
        ..Default::default()
    }
}

fn clip(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        ..Default::default()
    }
}

/// A copy of the demo project: card frames written into `fixtures/` would change what other tests load.
fn project_dir() -> &'static std::path::Path {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = common::temp_dir_tagged("f2-12-s7").join("demo.naivepost");
        common::copy_fixture(&dir);
        dir
    })
}

/// A Cut-tab window with its folder open: a window with no `line_root` renders no card.
fn cut_page(app: &adw::Application, seeded: &cut::Cut) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(project_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);
    ui::set_session_recordings(&tape());
    ui::seed_review_cut(seeded);
    ui::cut_picture::set_snapshot_dir(project_dir());
    ui::cut_card_preview::set_card_snapshot_dir(project_dir());
    settle();
    window
}

fn make_video(dir: &std::path::Path, name: &str, seconds: f64) -> String {
    let file = dir.join(name);
    subprocess::run(
        "ffmpeg",
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=160x120:rate=25",
            "-t",
            &format!("{seconds}"),
            "-pix_fmt",
            "yuv420p",
            &file.to_string_lossy(),
            "-y",
        ],
        &mut |_line: &str| {},
    )
    .expect("ffmpeg can draw a test clip");
    file.to_string_lossy().to_string()
}

const CARD_STEM: &str = "f2-12-sting.mp4";

/// Whether the frame the panel was last given is a card's rendered frame.
fn shown_is_the_card(card_path: &str) -> bool {
    // A `frame…` file under the window's `<root>/cache/preview-cards/` can only be a card's: the session's own
    // frames are Prepare's `.jpg`s elsewhere.
    let _ = card_path;
    ui::cut_picture::frame_shown().is_some_and(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().starts_with("frame"))
            .unwrap_or(false)
            && path.to_string_lossy().contains("preview-cards")
    })
}

/// The line on a spliced card shows its frame and the held sentence; back on footage the card answers nothing.
#[test]
fn f2_12_s7_the_preview_shows_the_card_and_holds_the_footage() {
    common::pin_private_cwd();
    let dir = project_dir();
    let sting = make_video(dir, CARD_STEM, 3.0);
    let seeded = cut::Cut {
        segs: vec![clip(0.0, 100.0), card(30.0, 3.0, &sting)],
        ..Default::default()
    };
    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let inner = app.clone();
    app.connect_activate(move |app| {
        let window = cut_page(app, &seeded);

        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 31.0 });
        let shown = ui::cut_picture::refresh(&window);
        // The card renders and decodes on workers (§03-shell §1).
        assert!(ui::background::settle_for_test(
            std::time::Duration::from_secs(60)
        ));
        settle();
        let frame = ui::cut_picture::frame_shown();
        RAN_SPLICED.store(shown && shown_is_the_card(&sting), Ordering::SeqCst);
        assert!(shown, "a card under the line must put a frame on the panel");
        let frame = frame.expect("the panel was given a frame");
        assert!(
            shown_is_the_card(&sting),
            "the frame is the CARD's, not the session's: {frame:?}"
        );
        assert!(
            frame.exists(),
            "ffmpeg really wrote it: {}",
            frame.display()
        );
        assert!(
            status_text(&window).contains("the footage is held while it plays"),
            "the page says what is happening: {:?}",
            status_text(&window)
        );

        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 60.0 });
        ui::cut_picture::refresh(&window);
        assert!(ui::background::settle_for_test(
            std::time::Duration::from_secs(60)
        ));
        settle();
        let after = ui::cut_picture::frame_shown();
        RAN_FOOTAGE.store(!shown_is_the_card(&sting), Ordering::SeqCst);
        let _ = after;
        window.close();
        app.quit();
    });
    inner.run_with_args::<String>(&[]);
    assert!(
        RAN_SPLICED.load(Ordering::SeqCst),
        "the spliced card's frame reached the panel"
    );
    assert!(
        RAN_FOOTAGE.load(Ordering::SeqCst),
        "footage under the line is not answered by a card"
    );
}
