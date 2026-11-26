//! §05-cut §1 Screen, the form column on a realized page (inventory/cut.md §A): readings label left and value
//! right, the pinned heading only with a form open, and the gutter a column inside each band.

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, hold_last_window, release_last_window, settle};
use gtk4 as gtk;
use std::sync::atomic::{AtomicBool, Ordering};

static RAN_VALUES: AtomicBool = AtomicBool::new(false);
static RAN_IDLE_PAINTED: AtomicBool = AtomicBool::new(false);
static RAN_HEADING: AtomicBool = AtomicBool::new(false);
static RAN_GUTTER: AtomicBool = AtomicBool::new(false);
static RAN_CEILING: AtomicBool = AtomicBool::new(false);
static RAN_TOP_READING: AtomicBool = AtomicBool::new(false);

/// How far a value may end short of the grid's right edge and still count as right-aligned.
const VALUE_RIGHT_SLACK_PX: i32 = 8;

/// A widget's horizontal extent in window coordinates: (left, right).
#[allow(deprecated)] // 4.12's replacement needs a surface node this tree does not hand out
fn span(widget: &gtk::Widget) -> (i32, i32) {
    let native = widget
        .native()
        .expect("the page is inside a realized window");
    let (x, _) = widget
        .translate_coordinates(&native, 0.0, 0.0)
        .expect("the widget is laid out");
    let left = x as i32;
    (left, left + widget.width())
}

/// A Cut page over a session with footage, sized before `present()`; its own temp root, since the layout file
/// re-points the process-wide cwd too.
fn cut_page(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let root = std::env::temp_dir().join(format!("cut-column-w-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned away from rust/");
    let session = naivepost::startup::session_dir(&root);
    let mut seed = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    seed.sources
        .iter_mut()
        .for_each(|source| source.footage = true);
    std::fs::create_dir_all(&session).expect("session folder");
    naivepost::project::save(&seed, &session).expect("the session is a real project on disk");

    let window = naivepost::ui::build_window(app, &seed, "Prepare");
    hold_last_window(window.clone());
    window.set_default_size(1440, 900);
    window.present();
    naivepost::ui::tab_button(&window, naivepost::shell::Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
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
    settle();
    window
}

/// §1's "label left and value right": each key ends left of its value, and the value ends where the grid ends.
fn check_the_readings_are_label_left_value_right(app: &adw::Application) {
    let window = cut_page(app);
    let grid =
        common::find_named(&window, "cut-form").expect("§A's idle readings grid is on the page");
    let (grid_left, grid_right) = span(&grid);
    println!(
        "GRID cut-form spans x={grid_left}..{grid_right} ({} px)",
        grid.width()
    );
    assert!(
        grid_right > grid_left,
        "the grid has a width to align values against: {} px",
        grid.width()
    );
    for label in naivepost::cut_screen::IDLE_FORM_ROWS {
        let name = naivepost::cut_screen::readout_widget(label);
        // The aspect row's value is a control: `cut_form_column` drops the row's plain label when it attaches one.
        let key_box = format!("{name}-key");
        let (key_name, value_name): (&str, &str) = match label {
            "Aspect ratio" => (&key_box, "aspect-choice"),
            _ => (&key_box, &name),
        };
        let key = common::find_named(&window, key_name)
            .unwrap_or_else(|| panic!("the `{label}` row has no key label"));
        let value = common::find_named(&window, value_name)
            .unwrap_or_else(|| panic!("the `{label}` row has no value ({value_name})"));
        let (grid_right, value_right) = if value_name == "aspect-choice" {
            // A control's whole cell is measured, not the first widget inside it.
            let cell = value.parent().expect("the control lives in a box");
            let (_, cell_right) = span(&cell);
            (grid_right, cell_right)
        } else {
            let (_, right) = span(&value);
            (grid_right, right)
        };
        // The grid's right edge is the column's: `cut-form` fills its pane.
        let (key_left, key_right) = span(&key);
        let (value_left, _) = span(&value);
        println!(
            "ROW {label}: key x={key_left}..{key_right}, value x={value_left}..{value_right}, grid right {grid_right}"
        );
        assert!(
            key_right <= value_left + 1,
            "`{label}`'s label sits LEFT of its value: key right {key_right} vs value left {value_left}"
        );
        assert!(
            value_right >= grid_right - VALUE_RIGHT_SLACK_PX,
            "`{label}`'s value reads at the RIGHT end of the column: value right {value_right} vs \
             grid right {grid_right} ({} px short, slack {VALUE_RIGHT_SLACK_PX})",
            grid_right - value_right
        );
    }
    RAN_VALUES.store(true, Ordering::SeqCst);
}

/// §1's idle column as painted: every reading has pixels, and the pinned heading none while nothing is open.
fn check_the_idle_column_paints_every_reading(app: &adw::Application) {
    let window = cut_page(app);
    let idle =
        common::find_named(&window, "cut-form").expect("the idle readings grid is on the page");
    assert!(idle.is_visible(), "an idle page shows its readings");
    let scroller = common::find_named(&window, "cut-form-scroller")
        .expect("§A's scroller holds the idle rows");
    assert!(
        scroller.height() > 0,
        "the scroller holding the readings was squeezed to nothing: {} px",
        scroller.height()
    );
    let mut painted = 0;
    for label in naivepost::cut_screen::IDLE_FORM_ROWS {
        let name = naivepost::cut_screen::readout_widget(label);
        let key = common::find_named(&window, &format!("{name}-key"))
            .unwrap_or_else(|| panic!("the `{label}` row has no key label"));
        assert!(
            key.is_visible() && key.width() > 0,
            "`{label}`'s label is not painted: visible={} {} px",
            key.is_visible(),
            key.width()
        );
        let value = match label {
            "Aspect ratio" => common::find_named(&window, "aspect-choice"),
            _ => common::find_named(&window, &name),
        }
        .unwrap_or_else(|| panic!("the `{label}` row has no value widget on screen"));
        assert!(
            value.is_visible() && value.width() > 0,
            "`{label}`'s value is not painted: visible={} {} px",
            value.is_visible(),
            value.width()
        );
        painted += 1;
    }
    assert_eq!(
        painted,
        naivepost::cut_screen::IDLE_FORM_ROWS.len(),
        "every reading §1 lists is on the idle column"
    );
    let heading =
        common::find_named(&window, "cut-form-heading").expect("the pinned heading exists");
    assert!(
        !heading.is_visible(),
        "the idle column shows no pinned heading (§1)"
    );
    hold_last_window(window);
    RAN_IDLE_PAINTED.store(true, Ordering::SeqCst);
}

/// §1's idle column opens on its first reading: a `ScrolledWindow` keeps its last value when it gains an
/// adjustment, so a column once scrolled would open on its tail.
fn check_the_idle_column_opens_on_its_first_reading(app: &adw::Application) {
    // Both sizes §1 allows the page at: the clipping showed only in the taller window.
    let roomy = cut_page(app);
    column_opens_at_top(roomy, "at a 1440x900 window");
    let window = cut_page_at_minimum(app);
    column_opens_at_top(window.clone(), "at \u{a7}1's minimum");
    hold_last_window(window);
    RAN_TOP_READING.store(true, Ordering::SeqCst);
}

/// Scroller at the top of its body, ladder and aspect dropdown mapped inside it, 'Thumbnails:' above 'Aspect ratio:'.
fn column_opens_at_top(window: adw::ApplicationWindow, where_: &str) {
    // Open the page's divider at §A's 380 px through the drag's own door, the state the spec's picture shows.
    if let Some(vsplit) =
        common::find_named(&window, "cut-page-split").and_then(|w| w.downcast::<gtk::Paned>().ok())
    {
        vsplit.set_position(naivepost::ui::cut_page_layout::SELF_SPLIT_TOP_PX);
        settle();
    }
    let scroller_box = common::find_named(&window, "cut-form-scroller")
        .expect("§A's scroller holds the idle rows");
    let scroller = scroller_box
        .clone()
        .downcast::<gtk::ScrolledWindow>()
        .expect("§A's scroller is a ScrolledWindow");
    let adjust = scroller.vadjustment();
    let grid =
        common::find_named(&window, "cut-form").expect("the idle readings grid is on the page");
    println!(
        "COLUMN {where_}: scroller {} px tall, body {} px tall, adjustment lower={} upper={} page={} value={}",
        scroller.height(),
        grid.height(),
        adjust.lower(),
        adjust.upper(),
        adjust.page_size(),
        adjust.value()
    );
    let top = top_y(&scroller_box);
    let bottom = top + scroller.height();
    // At the top and tall enough to hold the body whole, or the first line goes as soon as anything scrolls.
    crate::common::wait_until(
        &format!("the idle readings fit their viewport {where_}"),
        || adjust.page_size() >= grid.measure(gtk::Orientation::Vertical, -1).1 as f64,
    );
    assert!(
        adjust.value() <= adjust.lower() + 1.0,
        "the idle column is scrolled off its first reading {where_}: value={} lower={}",
        adjust.value(),
        adjust.lower()
    );
    {
        let name = "aspect-choice";
        let widget =
            common::find_named(&window, name).unwrap_or_else(|| panic!("{name} is on the column"));
        crate::common::wait_until(
            &format!("{name} is laid out (it has pixels of its own)"),
            || widget.width() > 0 && widget.height() > 0,
        );
        assert!(
            widget.is_mapped(),
            "{name} is built but never painted (mapped=false) — the column opens below it"
        );
        let y = top_y(&widget);
        assert!(
            y >= top - CLIP_SLACK_PX && y + widget.height() <= bottom + CLIP_SLACK_PX,
            "{name} is painted at y={y}..{}, outside the scroller's y={top}..{bottom}: the idle column \
             is showing the tail of the readings, not their first line",
            y + widget.height()
        );
    }
    let aspect_key = common::find_named(&window, "cut-readout-aspect-ratio-key")
        .expect("the Aspect ratio key label");
    let playhead_key =
        common::find_named(&window, "cut-readout-playhead-key").expect("the Playhead key label");
    let (aspect_top, playhead_top) = (top_y(&aspect_key), top_y(&playhead_key));
    println!("COLUMN order: 'Aspect ratio:' y={aspect_top}, 'Playhead:' y={playhead_top}");
    assert!(
        aspect_top < playhead_top,
        "'Aspect ratio:' reads above 'Playhead:' (§1's row order): {aspect_top} vs {playhead_top}"
    );
    for label in naivepost::cut_screen::IDLE_FORM_ROWS {
        let key = common::find_named(
            &window,
            &format!("{}-key", naivepost::cut_screen::readout_widget(label)),
        )
        .unwrap_or_else(|| panic!("the `{label}` row has no key label"));
        assert!(
            key.is_mapped(),
            "`{label}`'s key is built but not painted on the idle column ({where_})"
        );
    }
}

/// The preview's height ask never exceeds §A's 380 px opening: above it the paned clamps and clips 'Thumbnails:'.
fn check_the_preview_ask_cannot_open_past_the_split(app: &adw::Application) {
    let _ = app;
    // A pane bigger than §A's opening: the ceiling, not the pane, decides.
    let grown = naivepost::ui::cut_page_layout::preview_ask_ceiling(500);
    assert!(
        grown <= naivepost::ui::cut_page_layout::SELF_SPLIT_TOP_PX,
        "an over-large pane cannot ask the picture taller than \u{a7}A's 380 px opening: {grown}"
    );
    let tight = naivepost::ui::cut_page_layout::preview_ask_ceiling(240);
    assert_eq!(
        tight, 240,
        "a short pane keeps its own room, not \u{a7}A's number: {tight}"
    );
    assert!(
        naivepost::ui::cut_page_layout::preview_ask_ceiling(0) >= 1,
        "a degenerate pane still asks for at least one pixel of picture"
    );
    RAN_CEILING.store(true, Ordering::SeqCst);
}

#[allow(deprecated)] // 4.12's replacement needs a surface node this tree does not hand out
fn top_y(widget: &gtk::Widget) -> i32 {
    let native = widget
        .native()
        .expect("the page is inside a realized window");
    let (_, y) = widget
        .translate_coordinates(&native, 0.0, 0.0)
        .expect("the widget is laid out");
    y as i32
}

/// A row's own border and `translate_coordinates`' sub-pixel rounding, not a row's worth of slack.
const CLIP_SLACK_PX: i32 = 4;

/// The same Cut page at §1's minimum window, where the form column gets its shortest pane.
fn cut_page_at_minimum(app: &adw::Application) -> adw::ApplicationWindow {
    let window = cut_page(app);
    common::size_to_minimum(&window);
    settle();
    window
}

/// §A's pinned heading: absent while idle; with a form open (the chooser's seam), title left and ✕ at the right.
fn check_the_pinned_heading_shows_only_with_a_form(app: &adw::Application) {
    let window = cut_page(app);
    let heading =
        common::find_named(&window, "cut-form-heading").expect("§A's pinned heading row exists");
    assert!(
        !heading.is_visible(),
        "the idle column starts with the readings and NO heading (§1)"
    );
    // Left up: later checks read this tree, and `cut_page` closes the previous window.

    let video = {
        let dir = std::env::temp_dir().join(format!("np-column-sting-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("video dir");
        let path = dir.join("sting.mp4");
        std::fs::write(&path, b"not really a video, only a name").expect("video written");
        path
    };
    let said = naivepost::ui::insert_chosen_with_length(&window, &video, 20.0, Some(7.5));
    settle();
    assert!(said.contains("sting.mp4"), "{said}");
    assert!(
        naivepost::ui::insert_open().is_some(),
        "the insert form is open"
    );

    assert!(heading.is_visible(), "an open form pins its heading");
    let title = common::find_named(&window, "cut-form-title")
        .and_then(|w| w.downcast::<gtk::Label>().ok())
        .expect("the heading carries a title label");
    let close = common::find_named(&window, "cut-form-close").expect("the heading carries the ✕");
    let words = title.text().to_string();
    assert!(
        !words.trim().is_empty(),
        "the open form's heading names what is open"
    );
    let (title_left, title_right) = span(title.upcast_ref());
    let (close_left, close_right) = span(&close);
    println!("HEADING title \"{words}\" x={title_left}..{title_right}, close x={close_left}..{close_right}");
    // An unallocated widget reads 0 px wide: repaint, then wait until the ✕ has pixels.
    naivepost::ui::cut_preview_frame::repaint(&window);
    crate::common::wait_until(
        "the pinned heading is laid out (the ✕ gets its own width)",
        || close.width() > 0 && title.width() > 0,
    );
    let (title_left, title_right) = span(title.upcast_ref());
    let (close_left, close_right) = span(&close);
    println!("HEADING laid out: title x={title_left}..{title_right}, close x={close_left}..{close_right}");
    assert!(
        close_left >= title_right,
        "the ✕ sits at the heading's RIGHT end, after the title: close left {close_left} vs title right {title_right}"
    );
    assert!(
        close_right > close_left,
        "the ✕ has pixels of its own: {} px",
        close.width()
    );
    RAN_HEADING.store(true, Ordering::SeqCst);
}

/// §1: the gutter is "a 30 px column down the left edge of every band, NOT a band of its own".
fn check_the_gutter_is_a_column_not_a_band(app: &adw::Application) {
    let window = cut_page(app);
    let gutter = naivepost::cut_screen::GUTTER_PX;
    println!(
        "GUTTER cut_screen::GUTTER_PX = {gutter} px, cut_view::gutter_px() = {}",
        naivepost::ui::cut_view::gutter_px()
    );
    assert_eq!(gutter, 30.0, "§1's gutter is 30 px");
    assert_eq!(
        naivepost::ui::cut_view::gutter_px(),
        30.0,
        "the band asks its width of the same constant, so band and badges cannot disagree"
    );
    for name in ["gutter-band", "gutter-column", "gutter-row", "gutter-strip"] {
        assert!(
            common::find_named(&window, name).is_none(),
            "`{name}` would be a band of its own, which §1 rules out: the gutter is the first 30 px of \
             each band's timeline space"
        );
    }
    let layers = common::find_named(&window, "track-layers")
        .expect("the gutter belongs to the band's layer stack, which paints it in its first 30 px");
    // `gtk::Overlay` keeps each overlay child in a private layout child, so a direct-children scan misses the rail.
    fn inside(node: &gtk::Widget, name: &str) -> bool {
        if node.widget_name() == name {
            return true;
        }
        node.observe_children()
            .iter::<glib::Object>()
            .flatten()
            .any(|child| {
                child
                    .downcast_ref::<gtk::Widget>()
                    .is_some_and(|child| inside(child, name))
            })
    }
    for rail in ["gutter-badges", "gutter-switches"] {
        assert!(
            common::find_named(&window, rail).is_some(),
            "`{rail}` is the gutter's control rail (§B: fold-all badge, sound switches, empty-row ✕)"
        );
        assert!(
            inside(&layers, rail),
            "`{rail}` must be a descendant of `track-layers`: §1's gutter is the band's own left edge, \
             not a column the page stacks next to it"
        );
    }
    println!("GUTTER rails inside track-layers: gutter-badges + gutter-switches");
    // Badge 23 at the gutter's top and badge 29 below it, all inside the first 30 px.
    let marks = naivepost::ui::cut_band_marks::placed_on();
    use naivepost::ui::cut_band_marks::Mark;
    let badge = marks
        .iter()
        .find(|placed| matches!(placed.mark, Mark::FoldAll(_)))
        .expect("\u{a7}1 badge 23: the fold-all badge is drawn in the gutter");
    let switch = marks
        .iter()
        .find(|placed| matches!(placed.mark, Mark::RowSound(0, _)))
        .unwrap_or_else(|| panic!("\u{a7}1 badge 29: row 1 has no gutter switch"));
    for placed in [badge, switch] {
        assert!(
            placed.pinned && placed.x < naivepost::cut_screen::GUTTER_PX,
            "{placed:?} sits inside the gutter's {} px",
            naivepost::cut_screen::GUTTER_PX
        );
    }
    println!(
        "GUTTER order: fold-all y={}, row 1 switch y={}",
        badge.y, switch.y
    );
    assert!(
        badge.y <= switch.y,
        "the fold-all badge sits at the gutter's TOP, above the row switches (\u{a7}1's order): \
         badge y={} vs row 1 switch y={}",
        badge.y,
        switch.y
    );
    // A real click where the row's switch is drawn reaches the hearing rule.
    let heard_before = matches!(switch.mark, Mark::RowSound(_, true));
    let gesture =
        naivepost::ui::window::band_line_gesture_for_test().expect("the band takes clicks");
    gesture.emit_by_name::<()>("released", &[&1i32, &switch.x, &switch.y]);
    settle();
    let after = naivepost::ui::cut_band_marks::placed_on()
        .into_iter()
        .find(|placed| matches!(placed.mark, Mark::RowSound(0, _)))
        .expect("the switch is still drawn");
    assert_ne!(
        matches!(after.mark, Mark::RowSound(_, true)),
        heard_before,
        "the press turned row 1's sound over for the whole cut: {after:?}"
    );
    RAN_GUTTER.store(true, Ordering::SeqCst);
}

fn round() {
    common::one_app_round(|app| {
        println!("CHECK 1 the eight idle readings are label left, value right");
        check_the_readings_are_label_left_value_right(app);
        println!("CHECK 1b every reading is PAINTED on the idle column, with no heading");
        check_the_idle_column_paints_every_reading(app);
        println!("CHECK 1d at the minimum window the column opens on its FIRST reading");
        check_the_idle_column_opens_on_its_first_reading(app);
        println!("CHECK 2 the pinned heading shows only while a form is open");
        check_the_pinned_heading_shows_only_with_a_form(app);
        println!("CHECK 3 the gutter is a 30 px column, not a band");
        check_the_gutter_is_a_column_not_a_band(app);
        println!("CHECK 4 the preview's height ask cannot open the page past \u{a7}A's 380 px");
        check_the_preview_ask_cannot_open_past_the_split(app);
    });
}

#[test]
fn sec_05_cut_1_screen_the_idle_readings_sit_label_left_and_value_right() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_VALUES.load(Ordering::SeqCst),
        "the reading-alignment check never ran"
    );
}

#[test]
fn sec_05_cut_1_screen_the_idle_column_shows_its_readings() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_IDLE_PAINTED.load(Ordering::SeqCst),
        "the idle-column-painted check never ran"
    );
}

#[test]
fn sec_05_cut_1_screen_the_pinned_heading_shows_only_while_a_form_is_open() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_HEADING.load(Ordering::SeqCst),
        "the pinned-heading check never ran"
    );
}

#[test]
fn sec_05_cut_1_screen_the_idle_column_paints_its_top_readings_as_well() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_TOP_READING.load(Ordering::SeqCst),
        "the minimum-window first-reading check never ran"
    );
}

#[test]
fn sec_05_cut_1_screen_the_gutter_is_a_30_px_column_not_a_band_of_its_own() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_GUTTER.load(Ordering::SeqCst),
        "the gutter check never ran"
    );
}

#[test]
fn sec_05_cut_1_screen_the_preview_ask_stays_inside_the_page_split() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_CEILING.load(Ordering::SeqCst),
        "the preview ask-ceiling check never ran"
    );
}
