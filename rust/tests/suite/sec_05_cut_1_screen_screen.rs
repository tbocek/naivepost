//! §05-cut §1 Screen on a real window: badge 1 holds a real picture, §B's tape sits under the toolbar, badge 31
//! shows only when the tape overflows, and the red line is 2 px on its own layer. One live scenario per binary.

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, hold_last_window, release_last_window, settle};
use gtk4 as gtk;
use std::sync::atomic::{AtomicBool, Ordering};

static RAN_PICTURE: AtomicBool = AtomicBool::new(false);
static RAN_TAPE: AtomicBool = AtomicBool::new(false);
static RAN_BAR: AtomicBool = AtomicBool::new(false);
static RAN_LINE: AtomicBool = AtomicBool::new(false);

/// How far below the toolbar the tape may start: a couple of rows' slack (~90 px each) still catches a gap.
const MAX_TOOLBAR_TO_TAPE_PX: i32 = 260;

/// A widget's top and bottom edge relative to its own window's top-left (windows stack in one surface).
#[allow(deprecated)] // 4.12's replacement needs a surface node this tree does not have
fn edges_in(window: &gtk::Widget, widget: &gtk::Widget) -> (i32, i32) {
    let (x, y) = widget
        .translate_coordinates(window, 0.0, 0.0)
        .expect("the widget is inside its window");
    let _ = x;
    let top = y as i32;
    (top, top + widget.height())
}

/// A Cut-page window over one recording and one scene, sized before `present()`. Each check closes its window:
/// live windows stack in one native surface, so edges compare only inside one window.
fn cut_page_with_a_cut(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let root = std::env::temp_dir().join(format!("cut-screen-w-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned away from rust/");
    let session = naivepost::startup::session_dir(&root);
    let mut seed = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    seed.sources
        .iter_mut()
        .for_each(|source| source.footage = true);
    std::fs::create_dir_all(&session).expect("session folder");
    naivepost::project::save(&seed, &session).expect("the session is a real project");

    let window = naivepost::ui::build_window(app, &seed, "Prepare");
    hold_last_window(window.clone());
    window.set_default_size(1440, 900);
    common::size_to_minimum(&window);
    naivepost::ui::tab_button(&window, naivepost::shell::Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    common::wait_for_stable_layout(&window);
    // Recordings before the cut: the seed that follows re-reads the page's slot.
    naivepost::ui::set_session_recordings(&[naivepost::timeline::Recording {
        base: "lecture".into(),
        start: 0.0,
        end: 120.0,
    }]);
    let seeded = naivepost::cut::Cut {
        segs: vec![naivepost::cut::Seg {
            s: 0.0,
            e: 60.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    naivepost::ui::seed_review_cut(&seeded);
    naivepost::ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
    settle();
    // Redraw now that the page has a cut: `repaint_page` grows the band's size request to the scene.
    naivepost::ui::cut_view::repaint_page(&window);
    settle();
    window
}

/// Badge 1: the preview holds a real picture through the `--snapshot` door, a paintable of non-zero size.
fn check_the_preview_holds_a_real_picture(app: &adw::Application) {
    let window = cut_page_with_a_cut(app);
    // The frame is named by the file's own stamp: second 20 of a take starting at 0 is `clock::frame_name(20.0)`.
    let root = std::env::current_dir().expect("cwd pinned above");
    let session = naivepost::startup::session_dir(&root);
    let tree = naivepost::layout::Tree::new(&session).expect("the session is a project tree");
    let frames = tree.frames_dir("lecture");
    std::fs::create_dir_all(&frames).expect("frames folder");
    let file = frames.join(format!("{}.png", naivepost::clock::frame_name(20.0)));
    write_a_real_frame(&file);
    // `set_snapshot_dir` names a project folder; the tree's `prepare/inputs/frames/<base>` rule does the rest.
    naivepost::ui::cut_picture::set_snapshot_dir(&session);
    naivepost::ui::cut_picture::set_preview_camera_base("lecture");
    let paths = naivepost::ui::cut_tracks::frame_paths(
        &naivepost::layout::Tree::new(&session).unwrap(),
        "lecture",
    );
    let near = naivepost::ui::cut_tracks::frame_near(&paths, 20.0);
    let ok = near
        .as_ref()
        .is_some_and(|f| gtk::gdk_pixbuf::Pixbuf::from_file(f).is_ok());
    let shown = naivepost::ui::cut_picture::refresh(&window);
    println!(
        "DEBUG file={} exists={} paths={:?} near={:?} pixbuf_ok={ok} asked={:?} shown={shown}",
        file.display(),
        file.exists(),
        paths,
        near,
        naivepost::ui::cut_picture::preview_asked_for_test()
    );
    assert!(shown, "the page's own refresh found and showed a frame");
    settle();
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the workers answered"
    );

    let picture = common::find_named(&window, "preview-picture")
        .expect("badge 1's picture widget is on the page");
    let picture = picture
        .downcast::<gtk::Picture>()
        .expect("`preview-picture` is a gtk::Picture");
    let held = picture
        .paintable()
        .expect("the preview panel holds a paintable, not an empty plate");
    let (w, h) = (held.intrinsic_width(), held.intrinsic_height());
    println!(
        "PICTURE texture {w}x{h}, widget {}x{}",
        picture.width(),
        picture.height()
    );
    assert!(w > 0 && h > 0, "the texture carries real pixels: {w}x{h}");
    assert!(picture.is_visible(), "and the panel shows it");
    RAN_PICTURE.store(true, Ordering::SeqCst);
    window.close();
}

/// §A/§B: the tape sits directly under the toolbar, and the painted band is as tall as its scene costs.
fn check_the_tape_sits_under_the_toolbar(app: &adw::Application) {
    let window = cut_page_with_a_cut(app);
    // Windows stack across checks, so every edge is relative to this window's own top-left.
    let local = |widget: &gtk::Widget| -> (i32, i32) {
        edges_in(&window.clone().upcast::<gtk::Widget>(), widget)
    };
    let scene = naivepost::ui::cut_view::band_scene_for();

    // The painted band (`track-band`), not `camera-rows`: that plate stack is seated after `track-strip` by design.
    let layers =
        common::find_named(&window, "track-layers").expect("the band's layer stack is on the page");
    let band =
        common::find_named(&window, "track-band").expect("the band's drawing area is on the page");
    let (band_top, band_bottom) = local(&layers);
    // The size request, not the allocation: the allocation catches up only on the next layout pass.
    let requested = f64::from(band.size_request().1);
    let needed = naivepost::ui::cut_tracks::band_height_px(
        &scene,
        naivepost::ui::cut_tracks::THUMB_DEFAULT_PX,
    );
    println!(
        "TAPE band y={band_top}..{band_bottom} ({} px), size request {requested} px, scene needs {needed} px",
        band_bottom - band_top,
    );
    assert!(needed > 0.0, "the band reports a height for this scene");
    assert!(
        requested + 2.0 >= needed,
        "the band's size request covers the height its scene costs, so every row is inside the tape \
         rather than clipped below it: requested {requested} px vs needed {needed} px"
    );
    let toolbar = common::find_named(&window, "cut-toolbar").expect("§A's toolbar is on the page");
    let (_, toolbar_bottom) = local(&toolbar);
    let gap = band_top - toolbar_bottom;
    println!("GAP toolbar-bottom {toolbar_bottom} -> band-top {band_top} = {gap} px");
    assert!(
        (0..=MAX_TOOLBAR_TO_TAPE_PX).contains(&gap),
        "the tape starts {gap} px below the toolbar; \u{a7}A packs it directly under it"
    );
    RAN_TAPE.store(true, Ordering::SeqCst);
    window.close();
}

/// Badge 31: hidden when everything fits, shown when the tape overflows, its thumb geared to 40 px a screenful.
fn check_the_scrollbar_shows_and_hides(app: &adw::Application) {
    let window = cut_page_with_a_cut(app);
    let bar = common::find_named(&window, "track-scrollbar")
        .expect("badge 31 is on the page")
        .downcast::<gtk::Scrollbar>()
        .expect("`track-scrollbar` is a scrollbar");
    let view = naivepost::ui::cut_view::surface_width(&window);

    // At the floor the whole session fits, so §A hides the bar.
    naivepost::ui::press_zoom(&window, false);
    naivepost::ui::press_zoom(&window, false);
    naivepost::ui::press_zoom(&window, false);
    settle();
    let (total_fits, _) = naivepost::ui::cut_view::extents(view);
    println!("BAR at floor: total {total_fits} px vs view {view} px");
    assert!(
        naivepost::ui::cut_view::fits(total_fits, view),
        "after stepping out the session fits the view: {total_fits} <= {view}"
    );
    assert!(!bar.is_visible(), "and the bar hides when everything fits");

    let mut said = String::new();
    for _ in 0..12 {
        said = naivepost::ui::press_zoom(&window, true);
        let (total, _) = naivepost::ui::cut_view::extents(view);
        if !naivepost::ui::cut_view::fits(total, view) {
            break;
        }
    }
    settle();
    let (total, view_now) = naivepost::ui::cut_view::extents(view);
    assert!(
        !naivepost::ui::cut_view::fits(total, view_now),
        "zooming in made the tape wider than the view ({said}): {total} > {view_now}"
    );
    assert!(bar.is_visible(), "so badge 31 shows");
    let adjustment = bar.adjustment();
    let upper = adjustment.upper();
    let page_length = adjustment.page_size();
    let _bar_px = f64::from(bar.width()).max(1.0);
    // A realized scrollbar's `width()` is its 1 px thickness, so the gearing is read through the program's door.
    let geared_bar = naivepost::ui::cut_view::gear_px_for_test();
    println!("BAR zoomed: upper {upper}, page-length {page_length}, bar {geared_bar} px");
    // Inventory §B: page = viewW, so the thumb is the view's share of the tape.
    assert!(
        (page_length - view_now).abs() < 1.0,
        "the thumb is the view's share: page {page_length} against view {view_now} (upper {upper})"
    );
    if let Some(per_px) = naivepost::ui::cut_view::drag_gear(total, view_now, geared_bar) {
        assert!(
            (view_now / per_px - 40.0).abs() < 0.01,
            "a geared drag crosses one screenful in 40 px, not {}",
            view_now / per_px
        );
    }
    RAN_BAR.store(true, Ordering::SeqCst);
    window.close();
}

/// §1: "Red playhead: 2 px line on its own layer across both bands."
fn check_the_red_line_is_two_pixels_on_its_own_layer(app: &adw::Application) {
    let window = cut_page_with_a_cut(app);
    naivepost::ui::set_playhead(&window, 24.0);
    naivepost::ui::cut_view::repaint_page(&window);
    settle();
    let band =
        common::find_named(&window, "track-band").expect("the band's drawing area is on the page");
    let head =
        common::find_named(&window, "track-playhead").expect("the red line's layer is on the page");
    assert_ne!(
        band.widget_name(),
        head.widget_name(),
        "the line is not painted into the band"
    );
    // Own layer: siblings of one overlay, so they draw over each other rather than into each other.
    let band_parent = band.parent().expect("the band sits in the layer stack");
    let head_parent = head.parent().expect("the playhead sits in the layer stack");
    assert_eq!(
        band_parent.widget_name(),
        head_parent.widget_name(),
        "both live in `track-layers`, the line over the band"
    );
    let (_, band_bottom) = edges_in(&window.clone().upcast::<gtk::Widget>(), &band);
    let (_, head_bottom) = edges_in(&window.clone().upcast::<gtk::Widget>(), &head);
    println!("LINE band bottom {band_bottom}, playhead layer bottom {head_bottom}");
    assert!(
        head_bottom >= band_bottom - 2,
        "the line's layer spans the band: {} vs {}",
        head_bottom,
        band_bottom
    );
    assert_eq!(
        naivepost::ui::cut_tracks::PLAYHEAD_PX,
        2.0,
        "\u{a7}1: a 2 px line"
    );
    // It paints: ink at the line's x and none 3 px away.
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 60, 10)
        .expect("a surface to paint into");
    let cr = cairo::Context::new(&surface).expect("a context");
    cr.set_source_rgb(1.0, 1.0, 1.0);
    let _ = cr.paint();
    naivepost::ui::cut_tracks::paint_playhead(&cr, 20.0, 10.0);
    // The flush result is ignored as the painter ignores it: nothing to recover from.
    cr.target().flush();
    drop(cr);
    let data = surface.take_data().expect("the surface's pixels");
    let inked = |x: i32| {
        let offset = (x as usize) * 4;
        // ARgb32, premultiplied: ink means the pixel is not white any more.
        !(data[offset + 1] == 255 && data[offset + 2] == 255 && data[offset + 3] == 255)
    };
    assert!(inked(20) && inked(21), "two columns of ink at the line");
    assert!(
        !inked(23) && !inked(19),
        "and no third column: the line is 2 px"
    );
    RAN_LINE.store(true, Ordering::SeqCst);
    window.close();
}

/// A real frame for the panel, encoded through gdk-pixbuf so `Pixbuf::from_file` reads it back.
fn write_a_real_frame(path: &std::path::Path) {
    let surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, 160, 90).expect("a surface to encode");
    {
        let cr = cairo::Context::new(&surface).expect("a context");
        cr.set_source_rgb(0.08, 0.35, 0.6);
        let _ = cr.paint();
    }
    let mut file = std::fs::File::create(path).expect("a frame file");
    surface.write_to_png(&mut file).expect("encoded pixels");
}

fn round() {
    common::one_app_round(|app| {
        println!("CHECK 1 badge 1 holds a real picture");
        check_the_preview_holds_a_real_picture(app);
        println!("CHECK 2 the tape sits under the toolbar");
        check_the_tape_sits_under_the_toolbar(app);
        println!("CHECK 3 the scrollbar shows when it must and hides when everything fits");
        check_the_scrollbar_shows_and_hides(app);
        println!("CHECK 4 the red line is 2 px on its own layer across both bands");
        check_the_red_line_is_two_pixels_on_its_own_layer(app);
    });
}

#[test]
fn sec_05_cut_1_screen_s1_the_preview_panel_holds_a_real_picture() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_PICTURE.load(Ordering::SeqCst),
        "the preview-picture check never ran"
    );
}

#[test]
fn sec_05_cut_1_screen_s2_the_tape_sits_directly_under_the_toolbar() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_TAPE.load(Ordering::SeqCst),
        "the tape-under-the-toolbar check never ran"
    );
}

#[test]
fn sec_05_cut_1_screen_s3_the_scrollbar_shows_when_the_tape_is_wider_than_the_view_and_hides_when_it_fits(
) {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_BAR.load(Ordering::SeqCst),
        "the scrollbar check never ran"
    );
}

#[test]
fn sec_05_cut_1_screen_s4_the_red_line_is_two_pixels_on_its_own_layer_across_both_bands() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_LINE.load(Ordering::SeqCst),
        "the red-line check never ran"
    );
}
