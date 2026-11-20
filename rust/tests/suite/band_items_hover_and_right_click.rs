// §06 §2 (2026-11-19) — ONE rule for every item on the band: an effect's bar, an insert's plate (laid over or spliced)
// and a cut lane's file are outlined white under the pointer, as a badge is ringed, and named in a tooltip "‹what› ‹name›
// ‹when› — ‹what a click does› · right-click to remove"; a click on a bar or a plate opens its form; a right-click takes
// the item out through the door that already removes its kind (one ↶ brings it back), closing a form open on it.
// F2.12 S3/S5 (2026-11-19): a still picked in Insert is placed by its pixels — see-through, an ▨ Image overlay with a
// start and a stop; opaque, the same ▨ Image filling the frame, black around it, the camera's sound playing on (second
// rewrite: it was a scene laid OVER the footage) — and BETWEEN stays a choice. A card laid OVER the footage is a
// violet frame with a name plate. The Insert form is live: the choice places it at once, a mode radio re-places it.
// Everything is driven through the band's real controllers (motion, the line gesture's release, the right button).
//
// One application, one `connect_activate`, exactly one `#[test]`: these checks mutate process-shared GTK state.
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;

use naivepost::cut::{Cut, Lane, Seg};
use naivepost::cut_insert as ins;
use naivepost::ui;
use naivepost::ui::cut_band_marks::{self as marks, Mark, Placed};

use crate::common;
use common::{click, cut_page_unpainted as cut_page, settle, status_text, widget};

static RAN_OVERLAY: AtomicBool = AtomicBool::new(false);
static RAN_OVER: AtomicBool = AtomicBool::new(false);
static RAN_LANE: AtomicBool = AtomicBool::new(false);

fn footage() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 60.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A PNG written through cairo: `see_through` leaves its left half transparent, else every pixel is opaque (an RGBA
/// file whose alpha says nothing, like a screenshot).
fn png(dir: &std::path::Path, name: &str, see_through: bool) -> std::path::PathBuf {
    let surface =
        gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 64, 32).expect("surface");
    {
        let cr = gtk::cairo::Context::new(&surface).expect("context");
        cr.set_source_rgba(0.9, 0.3, 0.2, 1.0);
        if see_through {
            cr.rectangle(32.0, 0.0, 32.0, 32.0);
        } else {
            cr.rectangle(0.0, 0.0, 64.0, 32.0);
        }
        cr.fill().expect("fill");
    }
    let path = dir.join(name);
    let mut file = std::fs::File::create(&path).expect("png file");
    surface.write_to_png(&mut file).expect("png written");
    path
}

fn cut_now() -> Cut {
    ui::window_preview::newest_review_cut()
}

/// The item on the band, where the band draws it now.
fn item(window: &adw::ApplicationWindow, pick: impl Fn(&Mark) -> bool) -> Placed {
    ui::cut_view::repaint_page(window);
    settle();
    marks::placed_on()
        .into_iter()
        .find(|placed| pick(&placed.mark))
        .unwrap_or_else(|| panic!("no such item on the band: {:?}", marks::placed_on()))
}

/// The band's pixel at `(x, y)`, painted from the scene the page holds — the hover's outline included.
fn pixel(x: f64, y: f64) -> [u8; 3] {
    let scene = ui::cut_view::band_scene_for();
    let (w, h) = (x as i32 + 40, y as i32 + 40);
    let mut surface =
        gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, w, h).expect("surface");
    {
        let cr = gtk::cairo::Context::new(&surface).expect("context");
        ui::cut_tracks::paint(&cr, &scene, w as f64, h as f64);
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().expect("pixels");
    let at = y.round() as usize * stride + x.round() as usize * 4;
    [data[at + 2], data[at + 1], data[at]]
}

fn white(rgb: [u8; 3]) -> bool {
    rgb.iter().all(|c| *c > 225)
}

/// Real motion over the item: it is the hovered one, its outline is painted white just above its box, and the band's
/// tooltip names it. Motion off it clears both.
fn hover_names(window: &adw::ApplicationWindow, item: &Placed, tip: &str) {
    let motion = ui::band_motion_for_test().expect("the band follows the pointer");
    let band = widget(window, "track-band");
    let band_tip = || band.tooltip_text().map(|tip| tip.to_string());
    let (x, y, w, _) = item.rect.expect("an item is a box");
    let above = (x + w / 2.0, y - 1.0);
    motion.emit_by_name::<()>("motion", &[&(item.x + 300.0), &(item.y + 300.0)]);
    settle();
    let plain = pixel(above.0, above.1);
    motion.emit_by_name::<()>("motion", &[&item.x, &item.y]);
    settle();
    assert_eq!(
        marks::hovered(),
        Some(item.mark.clone()),
        "the pointer's item is the hovered one"
    );
    let lit = pixel(above.0, above.1);
    assert!(
        white(lit) && !white(plain),
        "a white outline is painted round the hovered {:?}: {plain:?} -> {lit:?}",
        item.mark
    );
    assert_eq!(band_tip().as_deref(), Some(tip), "its tooltip");
    motion.emit_by_name::<()>("motion", &[&(item.x + 300.0), &(item.y + 300.0)]);
    settle();
    assert_eq!(marks::hovered(), None, "off it: no outline");
    assert_eq!(band_tip(), None, "and no tooltip");
}

/// The preview's overlays painted for `cut` at second `t` on a 640 x 360 picture, read back as a pixel lookup.
fn preview_pixels(cut: &Cut, t: f64, playing: bool) -> impl Fn(f64, f64) -> [u8; 4] {
    use ui::cut_preview_frame as preview;
    let fit = (640.0, 360.0);
    let frame = preview::describe_at(cut, t, playing, false, fit, &preview::Held::default());
    let seen = preview::observe(&frame, None);
    let mut surface =
        gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 640, 360).expect("surface");
    {
        let cr = gtk::cairo::Context::new(&surface).expect("context");
        preview::paint(&cr, &frame, &seen);
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().expect("pixels").to_vec();
    move |x, y| {
        let at = y.round() as usize * stride + x.round() as usize * 4;
        [data[at + 2], data[at + 1], data[at], data[at + 3]]
    }
}

fn release_at(x: f64, y: f64) {
    let gesture = ui::window::band_line_gesture_for_test().expect("the band takes clicks");
    gesture.emit_by_name::<()>("released", &[&1i32, &x, &y]);
    settle();
}

fn right_click_at(x: f64, y: f64) {
    let right = ui::band_right_gesture_for_test().expect("the band takes right-clicks");
    right.emit_by_name::<()>("pressed", &[&1i32, &x, &y]);
    settle();
}

fn image_form_open(window: &adw::ApplicationWindow) -> bool {
    widget(window, "svg-form-Cut").is_visible()
}

fn insert_form_open(window: &adw::ApplicationWindow) -> bool {
    ui::window_insert::visible_insert_form(window).is_some()
}

fn radio(window: &adw::ApplicationWindow, name: &str) -> gtk::CheckButton {
    widget(window, name)
        .downcast::<gtk::CheckButton>()
        .unwrap_or_else(|_| panic!("{name} is a radio"))
}

/// Zoom in until four seconds are a real bar on the band, as a person would before handling one.
fn zoom_in(window: &adw::ApplicationWindow) {
    for _ in 0..8 {
        if ui::cut_view::band_scene_for().pps * 4.0 >= 60.0 {
            break;
        }
        ui::press_zoom(window, true);
        settle();
    }
}

fn round(app: &adw::Application) {
    let dir = std::env::temp_dir().join(format!("np-band-items-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    // --- a see-through still: an ▨ Image overlay, a bar with a start and a stop -----------------------------------------
    {
        let window = cut_page(app, &footage());
        zoom_in(&window);
        let logo = png(&dir, "logo.png", true);
        let logo_s = logo.display().to_string();
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 10.0 });
        let said = ui::insert_chosen_with_length(&window, &logo, 10.0, None);
        assert_eq!(
            said,
            ins::overlay_status(&logo_s, 10.0, 14.0),
            "placed at once"
        );
        assert!(
            !widget(&window, "insert-heading")
                .downcast::<gtk::Label>()
                .unwrap()
                .text()
                .contains("("),
            "less text: no remark on why it opened where it did"
        );
        assert!(
            radio(&window, "insert-mode-overlay").is_active(),
            "laid ON the picture by default"
        );
        assert!(
            common::find_named(&window, "insert-mode-between").is_none(),
            "a still offers no BETWEEN (2026-11-20)"
        );
        let placed = cut_now().fx;
        assert_eq!(placed.len(), 1, "one ▨ Image effect");
        assert_eq!(
            (
                placed[0].kind.as_str(),
                placed[0].src.as_str(),
                placed[0].t,
                placed[0].dur
            ),
            ("svg", logo_s.as_str(), 10.0, ins::DEFAULT_SECONDS)
        );
        assert!(
            cut_now().segs.iter().all(|seg| seg.ins.is_empty()),
            "no scene was cut"
        );
        assert_eq!(
            status_text(&window),
            ins::overlay_status(&logo_s, 10.0, 14.0)
        );
        assert!(
            insert_form_open(&window),
            "the live Insert form stands open on it"
        );
        assert!(!image_form_open(&window));
        // The preview paints it from its own copy, made on a worker from the picture.
        common::settle_workers();
        settle();
        assert!(
            ui::raster_of(&logo_s).is_some(),
            "the picture's preview copy was made"
        );

        // On the preview, paused and playing alike: its opaque right half in the top-right corner, its see-through
        // left half letting the frame show.
        for playing in [false, true] {
            let painted = preview_pixels(&cut_now(), 12.0, playing);
            assert!(
                painted(590.0, 50.0)[0] > 180 && painted(590.0, 50.0)[1] < 120,
                "the logo's red half in the corner (playing {playing}): {:?}",
                painted(590.0, 50.0)
            );
            assert!(
                painted(520.0, 50.0)[0] < 60,
                "its see-through half shows what is under it: {:?}",
                painted(520.0, 50.0)
            );
            assert!(painted(300.0, 200.0)[0] < 60, "and nothing elsewhere");
        }

        let bar = item(&window, |mark| matches!(mark, Mark::Bar(0)));
        assert_eq!(
            ui::band_cursor_at(bar.x, bar.y),
            Some("pointer"),
            "the hand over it"
        );
        hover_names(
            &window,
            &bar,
            "Image logo.png 00:10\u{2013}00:14 \u{2014} click to edit \u{00b7} right-click to remove",
        );
        click(&window, "cut-form-close");
        assert!(!insert_form_open(&window) && !image_form_open(&window));
        release_at(bar.x, bar.y);
        assert!(
            image_form_open(&window),
            "a click on the bar opens its form"
        );
        right_click_at(bar.x, bar.y);
        assert!(
            cut_now().fx.is_empty(),
            "the right-click took the overlay out"
        );
        assert!(!image_form_open(&window), "its open form closed first");
        assert_eq!(
            status_text(&window),
            "removed Image \u{2014} \u{21b6} Undo takes it back"
        );
        ui::press_undo(&window);
        settle();
        assert_eq!(cut_now().fx, placed, "one ↶ brings it back");
        // Its round ✕ at the bar's right end (2026-11-20): ringed under the pointer, named, a click takes it out.
        let cross = item(&window, |mark| matches!(mark, Mark::EffectCross(0)));
        let motion = ui::band_motion_for_test().expect("the band follows the pointer");
        motion.emit_by_name::<()>("motion", &[&cross.x, &cross.y]);
        settle();
        assert_eq!(
            marks::hovered(),
            Some(Mark::EffectCross(0)),
            "the ✕ is the hovered mark"
        );
        assert_eq!(
            widget(&window, "track-band").tooltip_text().as_deref(),
            Some("remove Image logo.png \u{2014} \u{21b6} Undo takes it back")
        );
        motion.emit_by_name::<()>("motion", &[&(cross.x + 300.0), &(cross.y + 300.0)]);
        settle();
        release_at(cross.x, cross.y);
        assert!(
            cut_now().fx.is_empty(),
            "a click on the ✕ took the overlay out"
        );
        ui::press_undo(&window);
        settle();
        assert_eq!(cut_now().fx, placed);
        assert!(
            common::widget_in(&window, "effects-lane").is_none(),
            "no strip of bars under the preview: the band is the one place an effect is shown"
        );
        RAN_OVERLAY.store(true, Ordering::SeqCst);
        window.close();
    }

    // --- an opaque still: the whole frame, black around it, the camera heard; a bar like every effect's -------------
    {
        let window = cut_page(app, &footage());
        zoom_in(&window);
        let shot = png(&dir, "shot.png", false);
        let shot_s = shot.display().to_string();
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
        let said = ui::insert_chosen_with_length(&window, &shot, 20.0, None);
        assert_eq!(
            said,
            naivepost::cut_still_frame::full_frame_status(&shot_s, 20.0, 24.0),
            "placed at once"
        );
        assert!(!widget(&window, "insert-heading")
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .contains("("));
        assert!(
            radio(&window, "insert-mode-full").is_active(),
            "the whole frame by default"
        );
        assert!(!radio(&window, "insert-mode-overlay").is_active());
        assert!(common::find_named(&window, "insert-mode-between").is_none());
        let laid = cut_now();
        assert_eq!(laid.segs, footage().segs, "no scene was cut");
        assert_eq!(laid.fx.len(), 1);
        let full = laid.fx[0].clone();
        assert!(full.fill && full.wf == Some(1.0) && full.hf == Some(1.0));
        // The preview: the still across the frame's width, black above and below it inside the frame (64 x 32 on a
        // 640 x 360 picture: 640 x 320 from y 20), nothing of the camera; the camera's sound plays on.
        common::settle_workers();
        settle();
        for playing in [false, true] {
            let painted = preview_pixels(&laid, 22.0, playing);
            assert!(
                painted(320.0, 180.0)[0] > 180 && painted(320.0, 180.0)[3] == 255,
                "the still fills the frame (playing {playing}): {:?}",
                painted(320.0, 180.0)
            );
            for (x, y) in [(320.0, 6.0), (320.0, 354.0), (5.0, 8.0)] {
                assert_eq!(
                    painted(x, y),
                    [0, 0, 0, 255],
                    "black around it at ({x}, {y}), playing {playing}"
                );
            }
        }
        assert!(
            !naivepost::cut_hear::mix_at(&laid.segs, &laid.lanes, &laid.fx, 22.0, 1.0)
                .footage_muted,
            "the camera's sound plays on"
        );
        let bar = item(&window, |mark| matches!(mark, Mark::Bar(0)));
        hover_names(
            &window,
            &bar,
            "Image shot.png 00:20\u{2013}00:24 \u{2014} click to edit \u{00b7} right-click to remove",
        );
        click(&window, "cut-form-close");
        right_click_at(bar.x, bar.y);
        assert!(cut_now().fx.is_empty(), "the right-click took it out");
        assert_eq!(cut_now().segs, footage().segs);
        ui::press_undo(&window);
        settle();
        assert_eq!(cut_now(), laid, "one ↶ brings it back");
        window.close();
    }

    // --- a card laid OVER the footage: a violet frame with a plate; the plate edits and removes ------------------------
    {
        let window = cut_page(app, &footage());
        zoom_in(&window);
        let card = dir.join("card.svg");
        std::fs::write(
            &card,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="black"/></svg>"#,
        )
        .expect("a card");
        let card_s = card.display().to_string();
        ui::note_place(true);
        ui::draw_selection(
            &window,
            naivepost::cut_select::Surface::PictureRow(0),
            None,
            20.0,
            24.0,
        );
        let said = ui::insert_chosen_with_length(&window, &card, 20.0, Some(4.0));
        ui::clear_selection(&window);
        assert!(
            said.starts_with("card.svg inserted at 00:20 for 4.0 s, over the footage"),
            "{said}"
        );
        assert!(
            radio(&window, "insert-mode-over").is_active(),
            "OVER, a selection given"
        );
        let over = cut_now();
        let card_seg = over
            .segs
            .iter()
            .find(|seg| !seg.ins.is_empty())
            .expect("placed")
            .clone();
        assert_eq!(
            (card_seg.s, card_seg.e, card_seg.ins.as_str()),
            (20.0, 24.0, card_s.as_str())
        );

        let index = over.segs.iter().position(|seg| seg == &card_seg).unwrap();
        let plate = item(&window, |mark| *mark == Mark::Insert(index));
        assert_eq!(ui::band_cursor_at(plate.x, plate.y), Some("pointer"));
        hover_names(
            &window,
            &plate,
            "Insert card.svg 00:20\u{2013}00:24 \u{2014} click to edit \u{00b7} right-click to remove",
        );
        click(&window, "cut-form-close");
        // A click on the plate re-opens the live insert form on that card.
        release_at(plate.x, plate.y);
        assert!(
            insert_form_open(&window),
            "a click on the plate opens its form"
        );
        assert!(
            radio(&window, "insert-mode-over").is_active(),
            "lit by its shape"
        );
        assert!(
            common::find_named(&window, "insert-apply-button").is_none(),
            "no Apply: the form is live"
        );
        assert_eq!(
            widget(&window, "cut-form-title")
                .downcast::<gtk::Label>()
                .unwrap()
                .text()
                .as_str(),
            "edit Insert"
        );
        // The right-click closes that form and takes the card out: the footage it replaced is back, whole.
        right_click_at(plate.x, plate.y);
        assert!(!insert_form_open(&window), "its form closed first");
        assert_eq!(
            cut_now().segs,
            footage().segs,
            "the camera's footage is back"
        );
        assert_eq!(status_text(&window), ins::taken_out_status(&card_seg));
        ui::press_undo(&window);
        settle();
        assert_eq!(cut_now().segs, over.segs, "one ↶ brings it back");
        // Its round ✕ at the frame's right end (2026-11-20), as an effect's bar has: named, a click takes it out.
        let cross = item(&window, |mark| *mark == Mark::InsertCross(index));
        let (px, _, pw, _) = plate.rect.expect("a plate is a box");
        assert!(
            cross.x > px + pw / 2.0 && cross.x < px + pw - 6.0,
            "the ✕ stands at the right end of the card's frame, clear of its edge grip: plate {:?}, ✕ at {}",
            plate.rect,
            cross.x
        );
        let motion = ui::band_motion_for_test().expect("the band follows the pointer");
        motion.emit_by_name::<()>("motion", &[&cross.x, &cross.y]);
        settle();
        assert_eq!(
            widget(&window, "track-band").tooltip_text().as_deref(),
            Some("remove Insert card.svg \u{2014} \u{21b6} Undo takes it back")
        );
        motion.emit_by_name::<()>("motion", &[&(cross.x + 300.0), &(cross.y + 300.0)]);
        settle();
        release_at(cross.x, cross.y);
        assert_eq!(
            cut_now().segs,
            footage().segs,
            "a click on its ✕ took the card out, the footage back"
        );
        ui::press_undo(&window);
        settle();
        assert_eq!(cut_now().segs, over.segs, "one ↶ brings it back");

        // Edit, switch to BETWEEN: the same card spliced at once, the footage given back — one ↶ for both.
        release_at(plate.x, plate.y);
        radio(&window, "insert-mode-between").set_active(true);
        settle();
        let spliced = cut_now();
        let index = spliced
            .segs
            .iter()
            .position(Seg::is_insert)
            .expect("spliced now");
        assert_eq!(spliced.segs[index].dur, 4.0);
        assert!(
            spliced
                .segs
                .iter()
                .all(|seg| seg.is_insert() || seg.ins.is_empty()),
            "nothing is laid over any more"
        );
        let marker = item(&window, |mark| *mark == Mark::Insert(index));
        hover_names(
            &window,
            &marker,
            "Insert card.svg spliced in at 00:20 for 4.0 s \u{2014} click to edit \u{00b7} right-click to remove",
        );
        right_click_at(marker.x, marker.y);
        assert_eq!(
            cut_now().segs,
            footage().segs,
            "a spliced card goes and the footage closes up"
        );
        ui::press_undo(&window);
        ui::press_undo(&window);
        settle();
        assert_eq!(cut_now().segs, over.segs, "and the edit was one ↶ too");
        // A right-click on a control (the scene's ✕) takes nothing.
        let cross = item(&window, |mark| matches!(mark, Mark::SceneCross(_)));
        right_click_at(cross.x, cross.y);
        assert_eq!(cut_now().segs, over.segs, "a ✕ is not an item");
        RAN_OVER.store(true, Ordering::SeqCst);
        window.close();
    }

    // --- a cut lane's file: hovered and right-clicked like every item ---------------------------------------------------
    {
        let with_lane = Cut {
            lanes: vec![Lane {
                name: "sting".into(),
                src: "sting.mp4".into(),
                at: 5.0,
                off: 0.0,
                dur: 8.0,
            }],
            ..footage()
        };
        let window = cut_page(app, &with_lane);
        zoom_in(&window);
        let lane = item(&window, |mark| *mark == Mark::LaneItem(0));
        hover_names(
            &window,
            &lane,
            "Lane sting 00:05\u{2013}00:13 \u{2014} select on its row and \u{ff0b} Add cuts to it \u{00b7} right-click to remove",
        );
        right_click_at(lane.x, lane.y);
        assert!(
            cut_now().lanes.is_empty(),
            "the right-click took the lane out"
        );
        ui::press_undo(&window);
        settle();
        assert_eq!(cut_now().lanes, with_lane.lanes, "one ↶ brings it back");
        RAN_LANE.store(true, Ordering::SeqCst);
        window.close();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sec_06_2_every_band_item_hovers_names_and_right_click_removes() {
    let root = std::env::temp_dir().join(format!("np-band-items-root-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(round);
        app.run_with_args::<&str>(&[]);
    });

    assert!(
        RAN_OVERLAY.load(Ordering::SeqCst),
        "the overlay check never ran"
    );
    assert!(RAN_OVER.load(Ordering::SeqCst), "the over check never ran");
    assert!(RAN_LANE.load(Ordering::SeqCst), "the lane check never ran");
}
