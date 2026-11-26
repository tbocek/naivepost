//! §08-produce#1-screen **2** and **7**: the painted plates — word-box placement as plain numbers, then the dashed
//! box's place in a real tree (on the picture, only while a mark exists). One application, cwd pinned first.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::project::TextMark;
use naivepost::project::TitleBox;
use naivepost::shell::Page;
use naivepost::ui;
use naivepost::ui::produce_paint::layout_marks;

use crate::common;

const ITEM: &str = "sec_08_produce_1_screen";
const TOLERANCE: f64 = 0.01;

static RAN_BAND: AtomicBool = AtomicBool::new(false);
static RAN_MARK: AtomicBool = AtomicBool::new(false);
static RAN_ON_PICTURE: AtomicBool = AtomicBool::new(false);
static RAN_NO_WRAPPER: AtomicBool = AtomicBool::new(false);
static RAN_ALLOCATION: AtomicBool = AtomicBool::new(false);
static RAN_READOUTS: AtomicBool = AtomicBool::new(false);

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < TOLERANCE
}

fn mark(cx: f64, cy: f64, wf: f64, hf: f64) -> TextMark {
    TextMark {
        cx,
        cy,
        wf,
        hf,
        text: "words".into(),
    }
}

/// §A: the title box defaults to {0.5, 0.25, 1, 0.4}, and is nothing when there is no title.
#[test]
fn sec_08_produce_1_screen_s7_the_title_band_is_one_inset_box_only_while_a_title_prints() {
    let (w, h) = (400.0, 200.0);
    let band = TitleBox::default();
    let boxes = layout_marks(&[], "a title", true, &band, w, h);
    assert_eq!(boxes.len(), 1, "{ITEM} s7: a title prints exactly one band");
    let (x, y, bw, bh, text) = boxes[0].clone();
    assert!(
        near(x, 0.0) && near(bw, w) && near(y, h * 0.05) && near(bh, h * 0.4),
        "{ITEM} s7: band {x},{y} {bw}x{bh} is not the default title box across the upper part"
    );
    assert_eq!(
        text, "a title",
        "{ITEM} s7: the band must carry the title itself"
    );

    assert!(
        layout_marks(&[], "a title", false, &band, w, h).is_empty(),
        "{ITEM} s7: a retitle must not repaint the picture, so no band once the title has printed"
    );
    assert!(
        layout_marks(&[], "", true, &band, w, h).is_empty(),
        "{ITEM} s7: an empty title prints no band"
    );
    RAN_BAND.store(true, Ordering::SeqCst);
}

#[test]
fn sec_08_produce_1_screen_s7_a_mark_keeps_its_centre_and_stays_inside_the_plate() {
    let (w, h) = (400.0, 200.0);
    let boxes = layout_marks(
        std::slice::from_ref(&mark(0.5, 0.25, 0.5, 0.2)),
        "",
        false,
        &TitleBox::default(),
        w,
        h,
    );
    assert_eq!(boxes.len(), 1, "{ITEM} s7: one mark, one box");
    let (x, y, bw, bh, _) = boxes[0];
    assert!(
        near(bw, 200.0) && near(bh, 40.0),
        "{ITEM} s7: box {bw}x{bh} is not wf/hf of the plate"
    );
    assert!(
        near(x + bw / 2.0, 200.0),
        "{ITEM} s7: box centre x {} != cx*w",
        x + bw / 2.0
    );
    assert!(
        near(y + bh / 2.0, 50.0),
        "{ITEM} s7: box centre y {} != cy*h",
        y + bh / 2.0
    );

    let hung = layout_marks(
        std::slice::from_ref(&mark(0.95, 0.5, 0.5, 0.2)),
        "",
        false,
        &TitleBox::default(),
        w,
        h,
    )[0]
    .clone();
    assert!(
        hung.0 >= 0.0 && hung.0 + hung.2 <= w,
        "{ITEM} s7: a mark at the edge drew off the plate: {hung:?}"
    );
    RAN_MARK.store(true, Ordering::SeqCst);
}

fn produce_window(app: &adw::Application) -> adw::ApplicationWindow {
    common::release_last_window();
    let model = naivepost::project::load(&common::fixture_dir()).expect("the fixture loads");
    let window = ui::build_window(app, &model, Page::Produce.label());
    // The page's root slot must point at this window: `refresh` repaints the window it finds there.
    ui::produce_page::hold_window_for_test(&window);
    common::hold_last_window(window.clone());
    window.present();
    common::settle();
    window
}

fn widget(window: &adw::ApplicationWindow, name: &str) -> gtk::Widget {
    ui::produce_page::widget_in(window, name).unwrap_or_else(|| panic!("{ITEM}: no widget {name}"))
}

fn publish(state: ui::produce_page::ProduceState, window: &adw::ApplicationWindow) {
    ui::produce_page::set_state(state);
    ui::produce_page::refresh(window);
    common::settle();
}

fn with_mark(texts: Vec<TextMark>, frames: Vec<String>) -> ui::produce_page::ProduceState {
    ui::produce_page::ProduceState {
        texts,
        frames,
        ..Default::default()
    }
}

/// §1's Inputs readout (**15**) and Outputs count on the bottom bar, each count read off files staged on disk.
fn check_inputs_and_outputs_readouts(_app: &adw::Application) {
    let root = std::env::temp_dir().join(format!("np-produce-readouts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("own temp root");
    std::env::set_current_dir(&root).expect("cwd moved to this check's own folder");
    let dir = naivepost::startup::session_dir(&root);
    let tree = naivepost::layout::Tree::new(&dir).expect("the session folder is a project tree");
    let line = |s: f64, e: f64, text: &str| naivepost::narration::Entry {
        s,
        e,
        text: text.to_string(),
        ..Default::default()
    };
    let lines = vec![line(1.0, 4.0, "one"), line(5.0, 8.0, "two")];
    naivepost::narration::save(
        &naivepost::narration::Narration {
            entries: lines.clone(),
            silent: Vec::new(),
        },
        &tree,
    )
    .expect("narration.json written");
    // One of the two HAS a take, so exactly one line is owed.
    let spoken = naivepost::produce_stamp::wav_of(&tree, &lines[0], None, 0)
        .expect("a path for a spoken line");
    std::fs::create_dir_all(spoken.parent().unwrap()).unwrap();
    std::fs::write(&spoken, vec![3u8; 64]).unwrap();
    let segs = (0..7)
        .map(|i| naivepost::cut::Seg {
            s: i as f64 * 40.0,
            e: i as f64 * 40.0 + if i == 6 { 38.0 } else { 36.0 },
            ..Default::default()
        })
        .collect();
    naivepost::cut::save(
        &naivepost::cut::Cut {
            segs,
            ..Default::default()
        },
        &tree,
    )
    .expect("cut.json written");
    let window = produce_window(_app);
    let model = naivepost::project::load(&common::fixture_dir()).expect("the fixture loads");
    let bar = |model: &naivepost::project::Project, name: &str| {
        ui::window::paint_readouts_for(&window, model, &dir);
        crate::common::settle_workers();
        naivepost::ui::produce_page::widget_in(&window, name)
            .and_then(|w| w.downcast::<gtk::Label>().ok())
            .unwrap_or_else(|| panic!("{ITEM}: no {name} on the bottom bar"))
            .text()
            .to_string()
    };
    assert_eq!(
        bar(&model, "inputs-readout"),
        format!(
            "Inputs: {}",
            naivepost::produce_screen::inputs_line(7, 254.0, false, 1, false)
        ),
        "{ITEM}: item 15 spells the counts §A words — clips, length, lines owed, no upload text"
    );
    assert_eq!(
        bar(&model, "outputs-readout"),
        "0 files",
        "{ITEM}: nothing written yet says so plainly"
    );
    // Three files in produce/, 2 MiB and a little.
    let produce = dir.join("produce");
    std::fs::create_dir_all(produce.join("clips")).unwrap();
    std::fs::write(produce.join("final.mp4"), vec![0u8; 2 * 1024 * 1024]).unwrap();
    std::fs::write(produce.join("final.srt"), b"1\n").unwrap();
    std::fs::write(produce.join("clips").join("c1.mp4"), vec![0u8; 10]).unwrap();
    assert_eq!(
        bar(&model, "outputs-readout"),
        naivepost::produce_screen::outputs_summary(3, 2 * 1024 * 1024 + 2 + 10),
        "{ITEM}: the Outputs part is a COUNT only, size included"
    );
    // A narration with no words swaps the clause (§07 §1); with no cut the row says so instead of counting zeros.
    naivepost::narration::save(&naivepost::narration::Narration::default(), &tree)
        .expect("an empty narration");
    assert_eq!(
        bar(&model, "inputs-readout"),
        format!(
            "Inputs: {}",
            naivepost::produce_screen::inputs_line(7, 254.0, true, 0, false)
        ),
        "{ITEM}: a narration with no words reads “no narration”, not a speak count"
    );
    std::fs::remove_file(tree.cut_json()).expect("cut.json removed");
    assert_eq!(
        bar(&model, "inputs-readout"),
        format!("Inputs: {}", naivepost::produce_screen::NO_CUT_LINE),
        "{ITEM}: no cut yet — the row says where to build one"
    );
    RAN_READOUTS.store(true, Ordering::SeqCst);
    window.close();
    common::settle();
}

fn plate_round() {
    common::pin_private_cwd();
    // `one_app_round` runs one `Application::run`, so every round lives in this one pass, each behind its flag.
    ROUNDS.with(|done| {
        if done.get() {
            return;
        }
        done.set(true);
        common::one_app_round(|app| {
            on_picture(&produce_window(app));
            no_wrapper(&produce_window(app));
            allocation(&produce_window(app));
            check_inputs_and_outputs_readouts(app);
        });
    });
}

thread_local! {
    static ROUNDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[test]
fn sec_08_produce_1_screen_s7_the_dashed_box_lives_on_the_picture() {
    plate_round();
    assert!(
        RAN_ON_PICTURE.load(Ordering::SeqCst),
        "{ITEM} s7: the on-picture check never ran"
    );
}

#[test]
fn sec_08_produce_1_screen_s7_no_dashed_box_while_no_mark_exists() {
    plate_round();
    assert!(
        RAN_NO_WRAPPER.load(Ordering::SeqCst),
        "{ITEM} s7: the no-mark check never ran"
    );
}

#[test]
fn sec_08_produce_1_screen_s2_both_plates_are_laid_out_to_be_painted() {
    plate_round();
    assert!(
        RAN_ALLOCATION.load(Ordering::SeqCst),
        "{ITEM} s2: the allocation check never ran"
    );
}

#[test]
fn sec_08_produce_1_screen_s4_inputs_and_outputs_read_their_counts() {
    plate_round();
    assert!(
        RAN_READOUTS.load(Ordering::SeqCst),
        "{ITEM} s4: the readout check never ran"
    );
}

fn on_picture(window: &adw::ApplicationWindow) {
    publish(with_mark(vec![mark(0.5, 0.25, 0.5, 0.2)], vec![]), window);
    // `place_overlay_box` finds its names through the page's root slot, which is this window.
    let root = ui::produce_page::page_root().unwrap_or_else(|| panic!("{ITEM} s7: no page root"));
    let box_on_picture = find_in(&root, "words-box-0").unwrap_or_else(|| {
        panic!("{ITEM} s7: publishing one mark drew no ✎ box under the page root")
    });
    // Over the picture: the box's parent is the float holder, whose parent is the overlay holding the plate.
    let holder = box_on_picture
        .parent()
        .expect("{ITEM} s7: the ✎ box has no parent");
    let overlay = holder
        .parent()
        .unwrap_or_else(|| panic!("{ITEM} s7: the word-box holder floats in nothing"));
    let drawn = overlay
        .downcast_ref::<gtk::Overlay>()
        .and_then(|o| o.child())
        .unwrap_or_else(|| panic!("{ITEM} s7: {} holds no picture", overlay.widget_name()));
    assert_eq!(
        drawn.widget_name(),
        "thumbnail-picture",
        "{ITEM} s7: the ✎ box is over {}, not over the picture",
        drawn.widget_name()
    );
    assert!(
        drawn.has_css_class("produce-plate"),
        "{ITEM} s7: what the box floats over is not the painted plate"
    );
    RAN_ON_PICTURE.store(true, Ordering::SeqCst);
    window.close();
    common::settle();
}

fn find_in(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if node.widget_name() == name {
        return Some(node.clone());
    }
    let mut cursor = node.first_child();
    while let Some(current) = cursor {
        if let Some(found) = find_in(&current, name) {
            return Some(found);
        }
        cursor = current.next_sibling();
    }
    None
}

fn no_wrapper(window: &adw::ApplicationWindow) {
    publish(with_mark(vec![], vec![]), window);
    // The float holder is always there (a `DrawingArea` holds no children); with no marks no dashed box may exist.
    let plate = widget(window, "thumbnail-picture");
    let overlay = plate
        .parent()
        .unwrap_or_else(|| panic!("{ITEM} s7: the plate is in no overlay"));
    let mut holder = None;
    let mut cursor = overlay.first_child();
    while let Some(child) = cursor {
        if child.widget_name() == "thumbnail-word-boxes" {
            holder = Some(child);
            break;
        }
        cursor = child.next_sibling();
    }
    let holder = holder.expect("{ITEM} s7: the plate's overlay has no word-box holder");
    assert_eq!(
        column_entry_of(window),
        "thumbnail-picture",
        "{ITEM} s7: the left column's thumbnail slot is {}",
        column_entry_of(window)
    );
    let mut boxes = 0;
    let mut cursor = holder.first_child();
    while let Some(child) = cursor {
        if child.widget_name().starts_with("words-box-") {
            boxes += 1;
        }
        cursor = child.next_sibling();
    }
    assert_eq!(
        boxes, 0,
        "{ITEM} s7: a removed mark left its dashed box on the picture"
    );
    RAN_NO_WRAPPER.store(true, Ordering::SeqCst);
    window.close();
    common::settle();
}

/// The left column's name for the thumbnail's slot: the first named control inside it (the plate).
fn column_entry_of(window: &adw::ApplicationWindow) -> String {
    let column = widget(window, "produce-left");
    let plate = widget(window, "thumbnail-picture");
    let slot = plate
        .parent()
        .unwrap_or_else(|| panic!("{ITEM} s7: the plate is in no slot"));
    if slot.parent().as_ref() == Some(&column) && !plate.widget_name().is_empty() {
        return plate.widget_name().to_string();
    }
    String::new()
}

fn allocation(window: &adw::ApplicationWindow) {
    let frames = (1..=3)
        .map(|n| format!("project:produce/publish/frame-{n}.jpg"))
        .collect();
    publish(with_mark(vec![], frames), window);
    for name in ["thumbnail-picture", "image-picture-0"] {
        let plate = widget(window, name);
        let wide = plate
            .compute_bounds(window.upcast_ref::<gtk::Widget>())
            .map(|b| b.width())
            .unwrap_or(0.0);
        assert!(
            wide > 0.0,
            "{ITEM} s2: {name} was never allocated, so nothing paints on it"
        );
    }
    RAN_ALLOCATION.store(true, Ordering::SeqCst);
    window.close();
    common::settle();
}
