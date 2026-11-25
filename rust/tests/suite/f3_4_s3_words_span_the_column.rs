// F3.4 S3: the words box takes the form column's full width and stands above the other fields, measured from
// `compute_bounds` on a presented window (a widget told to `hexpand()` can still be laid out narrow).
// One application, one `#[test]`: process-shared arm state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;

use naivepost::cut::Cut;
use naivepost::cut_line;
use naivepost::fx_text;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
pub use common::find_in;
use common::{cut_page_settled_first as cut_page, settle, widget};

static RAN_WIDTH: AtomicBool = AtomicBool::new(false);
static RAN_ORDER: AtomicBool = AtomicBool::new(false);

/// The holder's spacing and the scroller's border: the allowance between pinning the rule and pinning GTK's chrome.
const EDGE_TOLERANCE_PX: f32 = 12.0;

/// Arm ❝ Text and land a lower-third box by a zero-travel press at `t`, then widen the window: headless, the form
/// column otherwise gets no width.
fn land_form(app: &adw::Application, t: f64) -> adw::ApplicationWindow {
    let window = cut_page(app, &Cut::default());
    // GTK gives an invisible box no allocation, so the size ask goes after the landing below.
    ui::note_place(true);
    ui::set_line_position(&window, cut_line::LinePos { t });
    common::click(&window, "effect-item-text");
    assert!(ui::text_armed(), "❝ Text arms on the first press");
    let said = ui::text_drag_ended(&window, (40.0, 40.0), (40.0, 40.0));
    assert!(said.starts_with(&fx_text::form_title(t)), "{said}");
    window.set_default_size(1280, 800);
    // GTK lays the page out on an idle: wait for the form holder to have a width.
    let probe = form_holder(&window);
    common::wait_until(
        "the Cut page laid its form column out (holder still 0 px wide)",
        || probe.width() > 0,
    );
    window
}

fn disarm(window: &adw::ApplicationWindow) {
    if ui::text_armed() {
        let said = ui::press_text_esc(window).expect("Esc takes the arm and the form down");
        assert!(!said.is_empty());
    }
    assert!(!ui::text_armed());
}

fn form_holder(window: &adw::ApplicationWindow) -> gtk::Box {
    widget(window, &format!("text-form-{}", Page::Cut.label()))
        .downcast::<gtk::Box>()
        .expect("the caption form holder is a Box")
}

/// `compute_bounds` answers None until the widget shares a realized root, so an unmeasured window is reported.
fn bounds(window: &adw::ApplicationWindow, name: &str) -> gtk::graphene::Rect {
    let target = widget(window, name);
    target
        .compute_bounds(window.upcast_ref::<gtk::Widget>())
        .unwrap_or_else(|| panic!("`{name}` answers no bounds on a presented window"))
}

fn check_the_words_box_spans_the_form_column(app: &adw::Application) {
    let window = land_form(app, 30.0);
    let holder = form_holder(&window);
    let holder_box = holder
        .compute_bounds(window.upcast_ref::<gtk::Widget>())
        .expect("the form holder measures on a presented window");
    let words = bounds(&window, "text-field-words");
    println!(
        "column x={:.1} w={:.1} | words x={:.1} w={:.1}",
        holder_box.x(),
        holder_box.width(),
        words.x(),
        words.width()
    );
    // A zero-width column would pass every assertion below by accident (0 >= 0 - 12).
    assert!(
        holder_box.width() > 100.0,
        "the form column has a width to fill: {:.1} px",
        holder_box.width()
    );
    assert!(
        words.width() >= holder_box.width() - EDGE_TOLERANCE_PX,
        "the words box is the column's full width (§S3): {:.1} px in a {:.1} px column",
        words.width(),
        holder_box.width()
    );
    assert!(
        (words.x() - holder_box.x()).abs() <= EDGE_TOLERANCE_PX,
        "and starts at the column's left edge, not after a label column: x {:.1} vs {:.1}",
        words.x(),
        holder_box.x()
    );
    // Three rows: the row count is the rule, not the pixel height.
    assert!(
        words.height() >= 18.0 * fx_text::WORDS_ROWS as f32 - 4.0,
        "still {} rows tall: {:.1} px",
        fx_text::WORDS_ROWS,
        words.height()
    );
    disarm(&window);
    RAN_WIDTH.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn check_the_words_box_sits_above_the_other_fields(app: &adw::Application) {
    let window = land_form(app, 30.0);
    let words = bounds(&window, "text-field-words");
    let length = bounds(&window, "text-field-length");
    println!(
        "words top y={:.1}, length top y={:.1}",
        words.y(),
        length.y()
    );
    assert!(
        words.y() < length.y(),
        "the words come above Length (§S3): y {:.1} vs {:.1}",
        words.y(),
        length.y()
    );
    let holder = form_holder(&window);
    let mut seen: Vec<String> = Vec::new();
    for row in holder.observe_children().iter::<glib::Object>().flatten() {
        let Ok(row) = row.downcast::<gtk::Widget>() else {
            continue;
        };
        for field in ["text-field-words", "text-field-length"] {
            if find_in(&row, field).is_some() {
                seen.push(field.to_string());
            }
        }
    }
    println!("holder order: {seen:?}");
    assert_eq!(
        seen.first().map(String::as_str),
        Some("text-field-words"),
        "Words is the holder's first field row: {seen:?}"
    );
    disarm(&window);
    RAN_ORDER.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

#[test]
fn f3_4_s3_the_words_box_fills_the_column_above_the_other_fields() {
    let root = std::env::temp_dir().join(format!("np-f34-col-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            check_the_words_box_spans_the_form_column(app);
            check_the_words_box_sits_above_the_other_fields(app);
        });
        app.run_with_args::<&str>(&[]);
    });

    assert!(
        RAN_WIDTH.load(Ordering::SeqCst),
        "the full-width check never ran"
    );
    assert!(
        RAN_ORDER.load(Ordering::SeqCst),
        "the above-the-fields check never ran"
    );
}
