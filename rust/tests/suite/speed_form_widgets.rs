// F3.3 Speed and stop by hand — the wire: ⏩ Speed reaches `cut_speed`'s S1–S4 through real widgets, the form
// draws its six fields in the spec's order, and its answers put one record on the cut that one ↶ takes back.
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;

use naivepost::cut::Cut;
use naivepost::cut_select::Surface;
use naivepost::cut_speed::{self as speed, MIN_MARKED_SECONDS};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
pub use common::find_in;
use common::{
    click, cut_page_unpainted as cut_page, entry, label_text, settle, status_text, widget,
};

static RAN_BAND: AtomicBool = AtomicBool::new(false);
static RAN_LINE_STOP: AtomicBool = AtomicBool::new(false);
static RAN_REFUSAL: AtomicBool = AtomicBool::new(false);
static RAN_FIELDS: AtomicBool = AtomicBool::new(false);
static RAN_STOP_APPLY: AtomicBool = AtomicBool::new(false);
static RAN_RATE_GIVES_WAY: AtomicBool = AtomicBool::new(false);
static RAN_STATUS_UNDO: AtomicBool = AtomicBool::new(false);
static RAN_CANCEL: AtomicBool = AtomicBool::new(false);

fn dropdown(window: &adw::ApplicationWindow, name: &str) -> gtk::DropDown {
    widget(window, name)
        .downcast::<gtk::DropDown>()
        .unwrap_or_else(|_| panic!("`{name}` is a DropDown"))
}

/// `DropDown::model()` is an `Option<ListModel>`, unwrapped here once.
fn strings_of(drop: &gtk::DropDown) -> Vec<String> {
    let model = drop.model().expect("the dropdown has a model");
    let list = model
        .downcast::<gtk::StringList>()
        .expect("a list of strings");
    strings(list.as_ref())
}

fn strings(model: &glib::Object) -> Vec<String> {
    let list = model
        .downcast_ref::<gtk::StringList>()
        .expect("a list of strings");
    (0..list.n_items())
        .map(|index| {
            list.item(index)
                .and_downcast::<gtk::StringObject>()
                .expect("a string item")
                .string()
                .to_string()
        })
        .collect()
}

fn form_holder(window: &adw::ApplicationWindow) -> gtk::Box {
    widget(window, &format!("speed-form-{}", Page::Cut.label()))
        .downcast::<gtk::Box>()
        .expect("the speed form holder is a Box")
}

fn form_visible(window: &adw::ApplicationWindow) -> bool {
    form_holder(window).get_visible()
}

/// The seam a drag on the ruler leaves behind, so S1 has a band.
fn mark_band(window: &adw::ApplicationWindow, from: f64, to: f64) {
    let band = ui::draw_selection(window, Surface::SelectionBand, None, from, to);
    assert!(band.is_some(), "the band was drawn");
    settle();
}

/// `set_selected` emits `notify::selected`, the signal a pick inside the popover raises.
fn choose(window: &adw::ApplicationWindow, name: &str, index: usize) {
    dropdown(window, name).set_selected(index as u32);
    settle();
}

fn round(app: &adw::Application) {
    // S1: a marked band opens the form at its own seconds.
    {
        let window = cut_page(app, &Cut::default());
        mark_band(&window, 10.0, 25.0);
        click(&window, "effect-item-speed");
        assert!(form_visible(&window), "a marked stretch opens the form");
        // (t, dur): the module prints the end as t + dur, so 10 s to 25 s reads 00:10 - 00:25.
        assert_eq!(
            label_text(&window, "speed-heading"),
            speed::form_title(10.0, 15.0),
            "the heading is the module's own \"Speed a - b\", not a paraphrase"
        );
        assert_eq!(
            entry(&window, "speed-field-length").text().trim(),
            "15",
            "Length reads the BAND's seconds -- t and dur come from the stretch, not a default width"
        );
        let rate = dropdown(&window, "speed-field-rate");
        assert_eq!(
            rate.selected() as usize,
            speed::rate_index(speed::DEFAULT_RATE),
            "the rate opens on ×0.5 (`DEFAULT_RATE`), the one case worth a default"
        );
        assert_eq!(
            strings_of(&rate)[rate.selected() as usize],
            speed::rate_label(speed::DEFAULT_RATE),
            "and that row reads ×0.5, matching the number it stands for"
        );
        assert!(
            ui::window_preview::newest_review_cut().fx.is_empty(),
            "a PRESS records nothing: until the rate is answered there is no effect to place"
        );
        RAN_BAND.store(true, Ordering::SeqCst);
        window.close();
    }

    // S1: only a line gives a stop at the line, 2 s, 0.5 s fades.
    {
        let window = cut_page(app, &Cut::default());
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 42.0 });
        click(&window, "effect-item-speed");
        assert!(
            form_visible(&window),
            "a bare line opens the form too -- as a stop"
        );
        let rate = dropdown(&window, "speed-field-rate");
        assert_eq!(
            rate.selected() as usize,
            speed::rate_index(0.0),
            "the rate sits on ×0, which §F3.3 spells `stop`"
        );
        assert_eq!(
            strings_of(&rate)[0],
            "×0 — stop",
            "and that row says so in words"
        );
        assert_eq!(
            entry(&window, "speed-field-length").text().trim(),
            trim(speed::STOP_SECONDS),
            "// P.policy.effectDefaultSeconds -- a stop is 2 s"
        );
        assert_eq!(
            entry(&window, "speed-field-fade-in").text().trim(),
            trim(speed::STOP_FADE_SECONDS),
            "// P.policy.effectDefaultFades -- faded ON, not cut in"
        );
        assert_eq!(
            entry(&window, "speed-field-fade-out").text().trim(),
            trim(speed::STOP_FADE_SECONDS),
            "...and faded OFF"
        );
        // At the line, as a volume or a label at the line is.
        assert_eq!(
            ui::speed_form_open().map(|form| form.t),
            Some(42.0),
            "the stop stands at the line"
        );
        RAN_LINE_STOP.store(true, Ordering::SeqCst);
        window.close();
    }

    // S1: neither band nor line is refused, and no form drawn.
    {
        let window = cut_page(app, &Cut::default());
        // A band under the floor falls through to the line; with none, the refusal comes before any form opens.
        mark_band(&window, 10.0, 10.0 + MIN_MARKED_SECONDS / 4.0);
        ui::note_place(false);
        click(&window, "effect-item-speed");
        assert_eq!(
            status_text(&window),
            speed::NO_SECONDS,
            "the refusal is `cut_speed::NO_SECONDS` verbatim -- the fifth wording for the same missing \
             thing, spelled once in the module"
        );
        assert!(
            !form_visible(&window),
            "and nothing was drawn: a form with no seconds to work on would invite an Apply that cannot work"
        );
        assert!(ui::speed_form_open().is_none(), "no form is held either");
        RAN_REFUSAL.store(true, Ordering::SeqCst);
        window.close();
    }

    // S2: the six fields, in the order the spec reads them.
    {
        let window = cut_page(app, &Cut::default());
        mark_band(&window, 4.0, 12.0);
        click(&window, "effect-item-speed");
        let holder = form_holder(&window);
        let rows: Vec<gtk::Widget> = holder
            .observe_children()
            .iter::<glib::Object>()
            .flatten()
            .filter_map(|c| c.downcast::<gtk::Widget>().ok())
            .collect();
        let mut seen: Vec<String> = Vec::new();
        for row in &rows {
            for field in [
                "speed-field-rate",
                "speed-field-sound",
                "speed-cost-note",
                "speed-field-length",
                "speed-field-fade-in",
                "speed-field-fade-out",
                "speed-field-curve",
            ] {
                if find_in(row, field).is_some() {
                    seen.push(field.to_string());
                }
            }
        }
        assert_eq!(
            seen,
            vec![
                "speed-field-rate",
                "speed-field-sound",
                "speed-cost-note",
                "speed-field-length",
                "speed-field-fade-in",
                "speed-field-fade-out",
                "speed-field-curve"
            ],
            "the form reads Speed × · Sound · Length · Fade in · Fade out · Curve, in \
             `FORM_FIELDS`' order, with the cost note under Sound where the choice it explains is still being \
             read -- a reordered form makes someone answer the wrong question"
        );
        let rate_items = strings_of(&dropdown(&window, "speed-field-rate"));
        let expected_rates: Vec<String> = speed::RATES
            .iter()
            .map(|r| speed::rate_label(*r))
            .chain(std::iter::once(speed::CUSTOM.to_string()))
            .collect();
        assert_eq!(
            rate_items, expected_rates,
            "the rate list is `RATES` labelled, `Custom…` last -- not a local list"
        );
        assert_eq!(
            strings_of(&dropdown(&window, "speed-field-sound")),
            speed::SOUND_CHOICES
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
            "Sound offers §A.3's five answers in order"
        );
        // The cost note compared against the module for the shown values.
        let shown_snd = speed::sound_stored(speed::SOUND_CHOICES[0]);
        assert_eq!(
            label_text(&window, "speed-cost-note"),
            speed::cost_note(shown_snd, speed::DEFAULT_RATE, 8.0),
            "`speed-cost-note` equals `cost_note` for the rate and length actually on screen"
        );
        // A 1× answer produces the sentence, so the note is live rather than blank.
        choose(&window, "speed-field-sound", 2); // "1× to the effect's end"
        let live_snd = speed::sound_stored(speed::SOUND_CHOICES[2]);
        assert_eq!(live_snd, "own", "that row stores the own-clock answer");
        RAN_FIELDS.store(true, Ordering::SeqCst);
        window.close();
    }

    // S3: rate 0 applies a stop, taking the length floor directly.
    {
        let window = cut_page(app, &Cut::default());
        mark_band(&window, 30.0, 40.0);
        click(&window, "effect-item-speed");
        choose(&window, "speed-field-rate", speed::rate_index(0.0));
        entry(&window, "speed-field-length").set_text("0.2");
        let _ = ui::land_speed_form(&window);
        settle();
        let cut_ = ui::window_preview::newest_review_cut();
        assert_eq!(
            cut_.fx.len(),
            1,
            "the answers put exactly one record on the cut"
        );
        let fx = &cut_.fx[0];
        assert_eq!(fx.kind, "speed");
        assert_eq!(
            fx.rate, 0.0,
            "rate 0 stayed 0 -- no rate was invented for a still"
        );
        assert!(
            fx.dur >= 0.5,
            "// P.eng.minClipSeconds -- the LENGTH floor was taken directly (0.2 -> {:.1}) and `clamp_speed` \
             never ran, because a stop has no rate to give way",
            fx.dur
        );
        RAN_STOP_APPLY.store(true, Ordering::SeqCst);
        window.close();
    }

    // S3: a thin stretch makes the rate give way, never the marked seconds.
    {
        let window = cut_page(app, &Cut::default());
        mark_band(&window, 3.0, 4.0);
        click(&window, "effect-item-speed");
        // Custom… typed 0.01: below P.eng.minRate, over 1 s of marked footage.
        choose(&window, "speed-field-rate", speed::RATES.len());
        assert!(
            ui::speed_custom_rate_visible(),
            "the typed rate box is live only while `Custom…` shows -- two live controls for one question \
             would be two answers on screen"
        );
        entry(&window, "speed-field-custom").set_text("0.01");
        entry(&window, "speed-field-length").set_text("1");
        let _ = ui::land_speed_form(&window);
        settle();
        let cut_ = ui::window_preview::newest_review_cut();
        assert_eq!(cut_.fx.len(), 1, "one record placed");
        let fx = &cut_.fx[0];
        assert!(
            fx.rate >= speed::MIN_RATE,
            "// P.eng.minRate -- a rate under the floor came back up to it, got {}",
            fx.rate
        );
        assert_eq!(
            fx.dur, 1.0,
            "and the MARKED seconds were left alone: moving a band would edit something nobody asked for, \
             so the rate gives way instead"
        );
        RAN_RATE_GIVES_WAY.store(true, Ordering::SeqCst);
        window.close();
    }

    // S4: the status names what it did, and one ↶ takes it back.
    {
        let window = cut_page(app, &Cut::default());
        mark_band(&window, 60.0, 70.0);
        click(&window, "effect-item-speed");
        let _ = ui::land_speed_form(&window);
        settle();
        let stored = ui::window_preview::newest_review_cut()
            .fx
            .last()
            .cloned()
            .expect("a record was placed");
        assert!(stored.rate > 0.0, "this branch is a clock, not a stop");
        assert_eq!(
            status_text(&window),
            speed::placed_status(&stored),
            "the status line is `placed_status`' own line, including the '...plays at that rate there...' half"
        );
        click(&window, "undo-button");
        assert!(
            ui::window_preview::newest_review_cut().fx.is_empty(),
            "one ↶ took the speed back -- it went in through `record_edit`, not `seed_review_cut`"
        );

        let window2 = cut_page(app, &Cut::default());
        ui::note_place(true);
        ui::set_line_position(&window2, naivepost::cut_line::LinePos { t: 12.0 });
        click(&window2, "effect-item-speed");
        let _ = ui::land_speed_form(&window2);
        settle();
        let placed = ui::window_preview::newest_review_cut()
            .fx
            .last()
            .cloned()
            .expect("a stop was placed");
        assert_eq!(placed.rate, 0.0, "a line with no band places a stop");
        assert_eq!(
            status_text(&window2),
            speed::placed_status(&placed),
            "and its status is the stop's own line -- the '...stands still while the clock runs...' half"
        );
        // A clock talks about the cut changing length, a still about the picture standing; both live strings.
        let clock_line = speed::placed_status(&stored);
        let stop_line = status_text(&window2);
        assert!(
            clock_line.contains("plays at that rate there"),
            "the clock's clause: {clock_line}"
        );
        assert!(
            stop_line.contains("stands still there while the clock runs"),
            "the stop's clause: {stop_line}"
        );
        assert_ne!(
            clock_line, stop_line,
            "and they are not the same sentence wearing different numbers"
        );
        RAN_STATUS_UNDO.store(true, Ordering::SeqCst);
        window2.close();
    }

    // Esc closes a form nobody answered (F3.8 S5): nothing placed, the form gone, said.
    {
        let window = cut_page(app, &Cut::default());
        mark_band(&window, 30.0, 40.0);
        click(&window, "effect-item-speed");
        assert!(form_visible(&window), "the form is open");
        assert!(
            common::widget_in(&window, "speed-cancel-button").is_none()
                && common::widget_in(&window, "speed-apply-button").is_none(),
            "the form has no Apply and no Cancel"
        );
        let said = ui::press_speed_esc(&window).expect("Esc closes the speed form");
        assert!(
            ui::window_preview::newest_review_cut().fx.is_empty(),
            "an unanswered form places no speed"
        );
        assert!(!form_visible(&window), "and Esc closes the form");
        assert_eq!(
            said, "speed form closed \u{2014} nothing placed",
            "and says so"
        );
        RAN_CANCEL.store(true, Ordering::SeqCst);
        window.close();
    }
}

fn trim(seconds: f64) -> String {
    if (seconds - seconds.round()).abs() < 1e-9 {
        format!("{}", seconds.round() as i64)
    } else {
        format!("{seconds}")
    }
}

#[test]
fn f3_3_the_speed_form_is_wired_through_the_real_widgets() {
    // Pin cwd before anything builds, or the press writes a stray `rust/session.naivepost/` into the repo.
    let root = std::env::temp_dir().join(format!("np-speed-{}", std::process::id()));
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
        RAN_BAND.load(Ordering::SeqCst),
        "the S1 band check never ran"
    );
    assert!(
        RAN_LINE_STOP.load(Ordering::SeqCst),
        "the S1 line-stop check never ran"
    );
    assert!(
        RAN_REFUSAL.load(Ordering::SeqCst),
        "the S1 refusal check never ran"
    );
    assert!(
        RAN_FIELDS.load(Ordering::SeqCst),
        "the S2 six-field check never ran"
    );
    assert!(
        RAN_STOP_APPLY.load(Ordering::SeqCst),
        "the S3 stop-apply check never ran"
    );
    assert!(
        RAN_RATE_GIVES_WAY.load(Ordering::SeqCst),
        "the S3 rate-gives-way check never ran"
    );
    assert!(
        RAN_CANCEL.load(Ordering::SeqCst),
        "the Cancel check never ran"
    );
    assert!(
        RAN_STATUS_UNDO.load(Ordering::SeqCst),
        "the S4 status-and-undo check never ran"
    );
}
