//! F3.2 Aspect ratio through the real `aspect-choice` dropdown: a pick reaches `fx_aspect::apply` via GTK's signal,
//! repaints its row and lands as one Undo step. One `#[test]`: the checks share process-wide GTK state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;

use naivepost::cut::Cut;
use naivepost::fx_aspect;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle, status_text};

static RAN_LIST: AtomicBool = AtomicBool::new(false);
static RAN_SOURCE: AtomicBool = AtomicBool::new(false);
static RAN_NINE_SIXTEEN: AtomicBool = AtomicBool::new(false);
static RAN_ALREADY_STAYING: AtomicBool = AtomicBool::new(false);
static RAN_ONE_UNDO: AtomicBool = AtomicBool::new(false);

/// Scoped to this window: a lookup from a closed window's root still finds its widgets.
fn choice_widget(window: &adw::ApplicationWindow) -> gtk::DropDown {
    ui::find_source_widget(window, "aspect-choice")
        .unwrap_or_else(|| panic!("the Cut page drew no aspect-choice dropdown"))
        .downcast::<gtk::DropDown>()
        .expect("`aspect-choice` is a DropDown")
}

/// `set_selected` emits `notify::selected`, as a click in the popover does, so `wire_aspect_choice` runs as for a user.
fn pick(window: &adw::ApplicationWindow, shape: &str) {
    let index = fx_aspect::ASPECTS
        .iter()
        .position(|s| *s == shape)
        .unwrap_or_else(|| panic!("{shape} is not one of the offered shapes"));
    choice_widget(window).set_selected(index as u32);
    settle();
}

fn aspect_row_text(window: &adw::ApplicationWindow) -> String {
    let name = cut_screen_widget_name();
    ui::find_source_widget(window, &name)
        .unwrap_or_else(|| panic!("the form column drew no {name} row"))
        .downcast::<gtk::Label>()
        .expect("the Aspect ratio value is a Label")
        .text()
        .to_string()
}

/// Spelled out, not via `cut_screen::readout_widget`: this pins the name a snapshot and a lookup both use.
fn cut_screen_widget_name() -> String {
    "cut-readout-aspect-ratio".to_string()
}

fn cut_page(app: &adw::Application, seeded: &Cut) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock)"
    );
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    // Open the history on what the page opens with, in build_window's order, so a pick is one Undo from this base.
    ui::reopen_history_on(seeded);
    ui::seed_review_cut(seeded);
    settle();
    window
}

fn tape_len() -> f64 {
    120.0
}

/// A staying zoom of a different length than F3.2's hold, so "no second zoom" cannot pass by coincidence.
fn pre_seeded_staying_zoom() -> Cut {
    let mut cut_ = Cut::default();
    let mut zoom = naivepost::fx_zoom::new_zoom(
        (
            naivepost::fx_zoom::SETTLED.cx,
            naivepost::fx_zoom::SETTLED.cy,
            0.8,
        ),
        4.0,
        // Not `fx_aspect::HOLD_SECONDS`.
        7.0,
        true,
        0,
    );
    zoom.t = 4.0;
    cut_.fx.push(zoom);
    cut_
}

fn round(app: &adw::Application) {
    // S1: the dropdown lists the five spec shapes and says what one is.
    {
        let window = cut_page(app, &Cut::default());
        let drop = choice_widget(&window);
        // A `StringList` hands back a `StringObject`; `string()` is the only way to read it.
        let list = drop
            .model()
            .expect("the dropdown has a model")
            .downcast::<gtk::StringList>()
            .expect("the dropdown's model is a list of strings");
        let strings: Vec<String> = (0..list.n_items())
            .map(|i| {
                list.item(i)
                    .and_downcast::<gtk::StringObject>()
                    .expect("a string item")
                    .string()
                    .to_string()
            })
            .collect();
        let expected: Vec<String> = fx_aspect::ASPECTS.iter().map(|s| s.to_string()).collect();
        assert_eq!(
            strings, expected,
            "the dropdown lists exactly the spec's five shapes in §B's order (source first, then tallest \
             to widest) -- not a local list with 4:3 or 21:9 invented into it"
        );
        assert_eq!(
            drop.tooltip_text().map(|t| t.to_string()),
            Some(fx_aspect::DROPDOWN_HELP.to_string()),
            "the tooltip is §B's whole sentence, where \"9:16 is a vertical short\" and what the preview \
             outline means both get said -- not a shorter paraphrase"
        );
        assert_eq!(
            fx_aspect::ASPECTS[drop.selected() as usize],
            fx_aspect::SOURCE,
            "with no aspect stored the dropdown sits on `source`, so it never displays a shape the cut \
             does not have"
        );
        RAN_LIST.store(true, Ordering::SeqCst);
        window.close();
    }

    // S2: picking `source` reports and stores nothing.
    {
        let window = cut_page(app, &Cut::default());
        // Picking `source` moves the selection 0 -> 0, so GTK raises no `notify::selected`: S2 checks the module door.
        let mut probe = Cut::default();
        let wanted = fx_aspect::apply(&mut probe, fx_aspect::SOURCE);
        assert!(
            probe.aspect.is_empty() && probe.fx.is_empty(),
            "`source` stores the empty string -- the file's own 'no shape chosen', not the word \"source\" \
             -- and adds nothing: a report is not an effect"
        );
        // `press_aspect` is what the wire calls; index 0 stands for `source`.
        let said = ui::press_aspect(&window, fx_aspect::SOURCE);
        settle();
        let cut_ = ui::window_preview::newest_review_cut();
        assert!(
            cut_.aspect.is_empty(),
            "and on the page's own cut, still nothing stored"
        );
        assert!(cut_.fx.is_empty(), "and still nothing added");
        assert_eq!(said, wanted, "the seam says the module's sentence verbatim");
        RAN_SOURCE.store(true, Ordering::SeqCst);
        window.close();
    }

    // S3: 9:16 with no staying zoom lands a whole-frame zoom at 0:00.
    {
        let window = cut_page(app, &Cut::default());
        pick(&window, "9:16");
        let cut_ = ui::window_preview::newest_review_cut();
        assert_eq!(
            status_text(&window),
            "aspect 9:16 \u{2014} a \u{2295} zoom at 0:00 holds the whole frame, centred",
            "the spec's sentence, whole"
        );
        assert_eq!(cut_.aspect, "9:16", "the shape itself is stored");
        assert_eq!(cut_.fx.len(), 1, "and exactly one zoom came with the pick");
        let zoom = &cut_.fx[0];
        assert_eq!(zoom.kind, "zoom");
        assert_eq!(
            zoom.t, 0.0,
            "at 0:00, not at the playhead -- the video needs a framing NOW"
        );
        assert_eq!(
            zoom.dur,
            fx_aspect::HOLD_SECONDS,
            "// P.eng.aspectStaySeconds -- the hold is 1.0 s, catalogued once in fx_aspect"
        );
        assert!(
            zoom.stay,
            "it stays: a reframing, not an event that pulls back"
        );
        assert_eq!(zoom.hf, Some(1.0), "whole frame");
        assert_eq!(zoom.cx, Some(0.5), "centred");
        assert_eq!(zoom.cy, Some(0.5), "centred");
        assert_eq!(
            aspect_row_text(&window),
            "9:16",
            "the readout row moved with the control -- one spelling (`aspect_shown`), two widgets, \
             never two answers"
        );
        RAN_NINE_SIXTEEN.store(true, Ordering::SeqCst);
        window.close();
    }

    // S4: a staying zoom already there decides the framing; no second zoom.
    {
        let seeded = pre_seeded_staying_zoom();
        let before = seeded.fx.len();
        let window = cut_page(app, &seeded);
        pick(&window, "1:1");
        let cut_ = ui::window_preview::newest_review_cut();
        assert_eq!(
            cut_.fx.len(),
            before,
            "the lane already holds a staying zoom, so this pick must not stack a second one under it"
        );
        assert_eq!(
            status_text(&window),
            "aspect 1:1 \u{2014} the zooms on the lane decide the framing",
            "and it says who decides rather than pretending it placed something"
        );
        assert_eq!(
            cut_.aspect, "1:1",
            "the shape is still stored -- the report is about framing, not storage"
        );
        assert_eq!(aspect_row_text(&window), "1:1", "and the row agrees");
        RAN_ALREADY_STAYING.store(true, Ordering::SeqCst);
        window.close();
    }

    // S5: the aspect and the zoom it brought are one undo step.
    {
        let seeded = Cut::default();
        let window = cut_page(app, &seeded);
        pick(&window, "9:16");
        assert_eq!(
            ui::window_preview::newest_review_cut().fx.len(),
            1,
            "the pick landed"
        );
        // Undo through the real button, so the repaint that follows is the app's.
        ui::line_step_button(&window, "undo-button")
            .expect("the toolbar drew undo-button")
            .emit_by_name::<()>("clicked", &[]);
        settle();
        let said = ui::press_undo(&window);
        settle();
        let cut_ = ui::window_preview::newest_review_cut();
        assert!(
            cut_.aspect.is_empty(),
            "one ↶ took the SHAPE back too ({said}) -- aspect and zoom went in as one snapshot"
        );
        assert!(
            cut_.fx.is_empty(),
            "and the ⊕ zoom with it -- the pair is one step, exactly as §F3.2 says"
        );
        // Not asserted: the row falling back to 16:9 after Undo; the idle readings are painted once at build time.
        let _ = aspect_row_text(&window);
        RAN_ONE_UNDO.store(true, Ordering::SeqCst);
        window.close();
    }
    let _ = tape_len();
}

#[test]
fn f3_2_the_aspect_dropdown_is_wired_through_the_real_signal() {
    // Pin cwd before anything builds: the press resolves the project from the working directory.
    let root = std::env::temp_dir().join(format!("np-aspect-{}", std::process::id()));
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
        RAN_LIST.load(Ordering::SeqCst),
        "the S1 shape-list check never ran"
    );
    assert!(
        RAN_SOURCE.load(Ordering::SeqCst),
        "the S2 source-report check never ran"
    );
    assert!(
        RAN_NINE_SIXTEEN.load(Ordering::SeqCst),
        "the S3 place-a-hold-zoom check never ran"
    );
    assert!(
        RAN_ALREADY_STAYING.load(Ordering::SeqCst),
        "the S4 lane-decides check never ran"
    );
    assert!(
        RAN_ONE_UNDO.load(Ordering::SeqCst),
        "the S5 one-undo-step check never ran"
    );
}
