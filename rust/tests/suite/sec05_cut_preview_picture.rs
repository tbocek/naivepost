//! §05-cut#1-screen badge 1 — the preview's picture (inventory/cut.md §A: "GtkPicture contain-fit, min height
//! 160, click toggles play"): a decoded frame at its own size, and a click that reaches the transport.

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Seg};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle};

static RAN_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_CLICK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The PNG's own size, so a squashed or missing frame cannot pass by being merely present.
const FRAME_W: i32 = 96;
const FRAME_H: i32 = 54;

fn startup_session_dir(root: &std::path::Path) -> std::path::PathBuf {
    naivepost::startup::session_dir(root)
}

/// One real PNG, named the way `clock::frame_name` names a frame. The `.jpg` extension is what `frame_paths`
/// lists; gdk-pixbuf decodes by content, so PNG bytes are fine.
fn write_frame(tree: &naivepost::layout::Tree, base: &str, second: f64) -> std::path::PathBuf {
    let dir = tree.frames_dir(base);
    std::fs::create_dir_all(&dir).expect("frames folder");
    let name = format!("{}.jpg", naivepost::clock::frame_name(second));
    let path = dir.join(&name);
    let surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, FRAME_W, FRAME_H).expect("a surface");
    {
        let cr = cairo::Context::new(&surface).expect("a context");
        cr.set_source_rgb(0.1, 0.4, 0.8);
        let _ = cr.paint();
    }
    let mut file = std::fs::File::create(&path).expect("the frame file");
    surface.write_to_png(&mut file).expect("a real PNG written");
    path
}

fn cut_page(app: &adw::Application) -> (adw::ApplicationWindow, naivepost::layout::Tree) {
    release_last_window();
    let root = std::env::temp_dir().join(format!("cut-picture-w-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned away from rust/");

    // The window opens over `startup::session_dir(cwd)`, and `cut_picture::refresh` asks for that folder.
    let session = startup_session_dir(&root);
    // `build_window` fills the folder slot from the tree, which only exists once its project file does.
    let mut seed = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    seed.sources
        .iter_mut()
        .for_each(|source| source.footage = true);
    std::fs::create_dir_all(&session).expect("session folder");
    naivepost::project::save(&seed, &session).expect("the session is a real project on disk");
    let tree = naivepost::layout::Tree::new(&session)
        .expect("a .naivepost folder with its file is a project");

    let mut model = naivepost::project::load(&session).expect("the session reloads");
    model
        .sources
        .iter_mut()
        .for_each(|source| source.footage = true);
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);
    settle();
    (window, tree)
}

fn check_the_preview_shows_a_frame(app: &adw::Application) {
    let (window, tree) = cut_page(app);
    let tape = [naivepost::timeline::Recording {
        base: "lecture".into(),
        start: 0.0,
        end: 120.0,
    }];
    ui::set_session_recordings(&tape);
    let seeded = cut::Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 60.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    ui::seed_review_cut(&seeded);
    let picture =
        common::find_named(&window, "preview-picture").expect("§A's GtkPicture is on the panel");
    let picture = picture.downcast::<gtk::Picture>().expect("it is a Picture");
    assert!(
        picture.paintable().is_none(),
        "no frames on disk means no picture, not a broken one"
    );

    let written = write_frame(&tree, "lecture", 10.0);
    assert!(
        written.exists(),
        "the frame file the program will list exists"
    );
    // The page's own door repaints the frame.
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 10.0 });
    naivepost::ui::cut_picture::refresh(&window);
    settle();
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the workers answered"
    );

    let shown = picture
        .paintable()
        .expect("the frame the line stands on is showing");
    assert_eq!(
        shown.intrinsic_width(),
        FRAME_W,
        "the picture carries the PNG's own width"
    );
    assert_eq!(shown.intrinsic_height(), FRAME_H, "and its own height");
    let (min_w, min_h) = picture.size_request();
    assert!(
        min_h >= naivepost::ui::cut_picture::PICTURE_MIN_HEIGHT,
        "{min_h} px tall"
    );
    let _ = min_w;
    RAN_FRAME.store(true, std::sync::atomic::Ordering::SeqCst);
}

fn check_a_click_on_the_picture_toggles_play(app: &adw::Application) {
    let (window, tree) = cut_page(app);
    ui::set_session_recordings(&[naivepost::timeline::Recording {
        base: "lecture".into(),
        start: 0.0,
        end: 120.0,
    }]);
    let seeded = cut::Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 60.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    ui::seed_review_cut(&seeded);
    write_frame(&tree, "lecture", 0.0);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 0.0 });
    naivepost::ui::cut_picture::refresh(&window);
    settle();
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the workers answered"
    );
    assert!(
        !ui::preview_player().transport.playing,
        "a fresh preview is not playing"
    );

    let button =
        common::find_named(&window, "preview-picture-button").expect("the picture is clickable");
    button.emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(
        ui::preview_player().transport.playing,
        "the click started the preview"
    );
    button.emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(
        !ui::preview_player().transport.playing,
        "the same click again paused it \u{2014} toggle, not restart"
    );
    RAN_CLICK.store(true, std::sync::atomic::Ordering::SeqCst);
}

fn round() {
    common::one_app_round(|app| {
        println!("CHECK 1 the preview shows a frame of the line");
        check_the_preview_shows_a_frame(app);
        println!("CHECK 2 a click on the picture toggles play");
        check_a_click_on_the_picture_toggles_play(app);
    });
}

#[test]
fn sec_05_cut_1_screen_s1_the_preview_shows_a_frame_of_the_line_and_a_click_toggles_play() {
    round();
    for (flag, what) in [
        (&RAN_FRAME, "the frame-of-the-line check"),
        (&RAN_CLICK, "the click-toggles-play check"),
    ] {
        assert!(
            flag.load(std::sync::atomic::Ordering::SeqCst),
            "{what} never ran"
        );
    }
}
