// F3.8 S5 (2026-11-19): every effect form is LIVE. Apply and Cancel are gone — a form opened on an effect appended
// a copy at Apply (two badges for one shift), and nothing was heard or seen until then. Proved here on the real
// page, for all seven forms (zoom, speed, text, svg, volume, label, audio shift):
//
// - no Apply or Cancel button is drawn, the note "Kept as you type — ↶ Undo takes the whole edit back." ends it;
// - a typed field lands IN THE CUT after the pause, and a form opened on a placed effect changes THAT record in
//   place (the effect count never moves);
// - a refused answer writes nothing and says why inside the form (and on the status line); the form stays open;
// - ✕ closes the form and the record stays as last written; ONE ↶ restores the record as it was before the form
//   opened, however many answers landed;
// - a form for a NEW effect creates the record on its first valid answer and rewrites that same record after.
//
// One application, one `connect_activate`, one `run`: the checks run in sequence inside that single activate.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{
    cut_page_settled_first as cut_page, find_in, settle, status_text, wait_until, widget,
};

static RAN_IN_PLACE: AtomicBool = AtomicBool::new(false);
static RAN_NEW: AtomicBool = AtomicBool::new(false);
static RAN_SPEED_REFUSAL: AtomicBool = AtomicBool::new(false);

const KINDS: [&str; 7] = [
    "zoom",
    "speed",
    "text",
    "svg",
    "volume",
    "label",
    "audioshift",
];

fn holder_name(kind: &str) -> String {
    format!("{kind}-form-{}", Page::Cut.label())
}

/// One record of each kind, each on its own seconds so no two can be confused, over one long scene of camera 0.
fn seven_bands() -> Cut {
    let mut cut_ = Cut::default();
    cut_.segs.push(Seg {
        s: 0.0,
        e: 600.0,
        ..Default::default()
    });
    for (index, kind) in KINDS.iter().enumerate() {
        let t = 20.0 + 20.0 * index as f64;
        let mut fx = Fx {
            kind: kind.to_string(),
            t,
            dur: 4.0,
            ..Default::default()
        };
        match *kind {
            "zoom" => {
                fx.cx = Some(0.5);
                fx.cy = Some(0.5);
                fx.hf = Some(0.5);
            }
            "speed" => fx.rate = 0.5,
            "text" => fx.text = "hello".into(),
            "svg" => fx.src = "logo.svg".into(),
            "volume" => fx.gain = 0.5,
            "label" => fx.text = "intro".into(),
            "audioshift" => {
                fx.dur = 1.0;
                fx.delay = 0.12;
                fx.reach = "all".into();
            }
            _ => {}
        }
        cut_.fx.push(fx);
    }
    cut_
}

fn page(app: &adw::Application, cut_: &Cut) -> adw::ApplicationWindow {
    let window = cut_page(app, cut_);
    ui::refresh_effects_lane(&window);
    window.set_default_size(1280, 800);
    wait_until("the Cut page laid itself out", || window.height() > 0);
    window
}

/// Open the form of the record at `index` the way a person does: a click on its bar or its badge on the band's effects
/// lane (F3.8 S1; the strip of bars under the preview is gone, 2026-11-20).
fn open_form(window: &adw::ApplicationWindow, index: usize, kind: &str) {
    ui::cut_view::repaint_page(window);
    settle();
    let mark = naivepost::ui::cut_band_marks::placed_on()
        .into_iter()
        .find(|placed| {
            matches!(
                placed.mark,
                naivepost::ui::cut_band_marks::Mark::Bar(i)
                    | naivepost::ui::cut_band_marks::Mark::Effect(i) if i == index
            )
        })
        .unwrap_or_else(|| panic!("the {kind} at #{index} is on the band"));
    let (x, y) = match mark.rect {
        Some((left, top, _, h)) => (left + 3.0, top + h / 2.0),
        None => (mark.x, mark.y),
    };
    let click = ui::window::band_line_gesture_for_test().expect("the band takes clicks");
    click.emit_by_name::<()>("released", &[&1i32, &x, &y]);
    settle();
    let holder = widget(window, &holder_name(kind));
    wait_until(&format!("the {kind} form is on screen"), || {
        holder.is_visible()
    });
}

fn entry(window: &adw::ApplicationWindow, name: &str) -> gtk::Entry {
    widget(window, name)
        .downcast::<gtk::Entry>()
        .unwrap_or_else(|_| panic!("`{name}` is an entry"))
}

/// The field one check types into, and how its answer reads off the record.
fn field(kind: &str) -> &'static str {
    match kind {
        "zoom" => "zoom-field-length",
        "speed" => "speed-field-length",
        "text" => "text-field-length",
        "svg" => "svg-field-length",
        "volume" => "volume-field-length",
        "label" => "label-field-length",
        _ => "audioshift-shift-entry",
    }
}

/// The answer typed, as the field takes it, and the value the record must then hold.
fn answer(kind: &str, n: f64) -> (String, f64) {
    if kind == "audioshift" {
        (format!("{}ms", (n * 100.0) as i64), n / 10.0)
    } else {
        (format!("{n}"), n)
    }
}

fn reads(kind: &str, fx: &Fx) -> f64 {
    if kind == "audioshift" {
        fx.delay
    } else {
        fx.dur
    }
}

/// The typed answer each form refuses, where one exists (the speed form's lone refusal is a stop at a dropped
/// second, checked on its own below; the audio shift's field takes every value it reads, 0 included since
/// 2026-11-20, and its one refusal — a start with no scene of its camera after it — is `audio_shift_form_widgets`').
fn refused(kind: &str) -> Option<&'static str> {
    match kind {
        "speed" | "audioshift" => None,
        _ => Some("0.01"),
    }
}

fn record(index: usize) -> Fx {
    ui::window_preview::newest_review_cut().fx[index].clone()
}

fn count() -> usize {
    ui::window_preview::newest_review_cut().fx.len()
}

/// Every form opened on a placed record: live, in place, refusals inside the form, ✕ keeps, one ↶ restores.
fn every_form_edits_its_record_in_place(app: &adw::Application) {
    let window = page(app, &seven_bands());
    for (index, kind) in KINDS.iter().enumerate() {
        let before = record(index);
        let had = count();
        open_form(&window, index, kind);
        let holder = widget(&window, &holder_name(kind));

        // No Apply, no Cancel, no row for them; the note ends the form.
        for gone in [
            format!("{kind}-apply-button"),
            format!("{kind}-cancel-button"),
            format!("form-buttons-{kind}"),
        ] {
            assert!(
                find_in(&holder, &gone).is_none(),
                "{kind}: the form still draws `{gone}`"
            );
        }
        let note = widget(&window, &format!("{kind}-form-footer"))
            .downcast::<gtk::Label>()
            .expect("the note is a label");
        assert_eq!(
            note.text().as_str(),
            naivepost::fx_band::KEPT_AS_YOU_TYPE,
            "{kind}: the note says S5's sentence"
        );
        assert_eq!(
            holder
                .last_child()
                .map(|last| last.widget_name().to_string()),
            Some(format!("{kind}-form-footer")),
            "{kind}: the note is the form's ending"
        );
        assert_eq!(
            record(index),
            before,
            "{kind}: opening the form wrote nothing"
        );

        // A typed answer lands in the cut after the pause, on THIS record.
        let (typed, wanted) = answer(kind, 6.0);
        entry(&window, field(kind)).set_text(&typed);
        wait_until(
            &format!("{kind}: the typed {typed} reached the cut"),
            || (reads(kind, &record(index)) - wanted).abs() < 1e-9,
        );
        assert_eq!(
            count(),
            had,
            "{kind}: the answer changed the record in place, no copy"
        );
        assert_eq!(
            record(index).kind,
            before.kind,
            "{kind}: the same record changed"
        );
        assert!(
            !status_text(&window).is_empty(),
            "{kind}: the landed answer says so on the status line"
        );

        // A second answer rewrites the same record.
        let (typed, wanted) = answer(kind, 7.0);
        entry(&window, field(kind)).set_text(&typed);
        wait_until(
            &format!("{kind}: the second answer {typed} reached the cut"),
            || (reads(kind, &record(index)) - wanted).abs() < 1e-9,
        );
        assert_eq!(count(), had, "{kind}: still one record after two answers");
        let kept = record(index);

        // A refusal writes nothing and says why INSIDE the form; the form stays open.
        if let Some(bad) = refused(kind) {
            entry(&window, field(kind)).set_text(bad);
            wait_until(
                &format!("{kind}: the refusal of {bad} shows in the form"),
                || ui::cut_form_live::refusal_shown(&window, kind).is_some(),
            );
            let reason = ui::cut_form_live::refusal_shown(&window, kind).unwrap();
            assert_eq!(
                record(index),
                kept,
                "{kind}: the refused {bad} wrote nothing"
            );
            assert_eq!(
                status_text(&window),
                reason,
                "{kind}: the status line says the refusal"
            );
            assert!(holder.is_visible(), "{kind}: a refusal keeps the form open");
            println!("{kind}: refused {bad}: {reason}");
            // And the next good answer clears it.
            let (typed, _) = answer(kind, 7.0);
            entry(&window, field(kind)).set_text(&typed);
            wait_until(
                &format!("{kind}: a good answer took the refusal away"),
                || ui::cut_form_live::refusal_shown(&window, kind).is_none(),
            );
        }

        // ✕ closes the form; the record stays as last written.
        let said = ui::cut_form_frame::press_close(&window);
        settle();
        assert!(!holder.is_visible(), "{kind}: ✕ closed the form");
        assert_eq!(
            record(index),
            kept,
            "{kind}: closing kept the record as written ({said})"
        );

        // ONE ↶ takes the whole edit back: the record as it was before the form opened.
        ui::press_undo(&window);
        settle();
        assert_eq!(
            count(),
            had,
            "{kind}: Undo neither added nor dropped a record"
        );
        assert_eq!(
            record(index),
            before,
            "{kind}: one Undo restored the record as it was before the form opened"
        );
    }
    RAN_IN_PLACE.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// A new effect from ✚ Effect: nothing on opening, the record on the first valid answer, the same record after;
/// and a drawn zoom box is itself the first answer. Esc closes; one ↶ takes the new record away.
fn a_new_form_creates_once_then_updates(app: &adw::Application) {
    let mut cut_ = seven_bands();
    cut_.fx.clear();
    let window = page(app, &cut_);
    ui::note_place(true);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 30.0 });
    settle();

    let said = ui::press_volume_item(&window);
    settle();
    assert!(
        ui::volume_form_open().is_some(),
        "🔊 Volume opened its form: {said}"
    );
    assert_eq!(count(), 0, "opening the form placed nothing");
    entry(&window, "volume-field-percent").set_text("80");
    wait_until("the first answer created the volume", || count() == 1);
    entry(&window, "volume-field-percent").set_text("60");
    wait_until("the second answer rewrote it", || {
        (record(0).gain - naivepost::fx_volume::gain_of_percent(60.0)).abs() < 1e-9
    });
    assert_eq!(count(), 1, "two answers, one volume");
    let said = ui::press_volume_esc(&window).expect("Esc closes the volume form");
    settle();
    assert!(
        ui::volume_form_open().is_none(),
        "Esc closed the form: {said}"
    );
    assert_eq!(count(), 1, "the volume stays after Esc");
    ui::press_undo(&window);
    settle();
    assert_eq!(count(), 0, "one Undo took the whole new volume back");

    // ⊕ Zoom: the drawn box is the first answer, the form's fields rewrite that zoom.
    let armed = ui::press_zoom_item(&window);
    assert!(ui::zoom_armed(), "⊕ Zoom armed: {armed}");
    let landed = ui::cut_zoom_hand::zoom_drag_ended(&window, (20.0, 20.0), (140.0, 100.0));
    settle();
    assert_eq!(count(), 1, "the drawn box placed the zoom: {landed}");
    entry(&window, "zoom-field-length").set_text("3");
    wait_until("the zoom form's length reached the drawn zoom", || {
        (record(0).dur - 3.0).abs() < 1e-9
    });
    assert_eq!(count(), 1, "the form rewrote the drawn zoom, no second one");
    ui::cut_form_frame::press_close(&window);
    settle();
    ui::press_undo(&window);
    settle();
    assert_eq!(
        count(),
        0,
        "one Undo took the drawn zoom and its edits back"
    );
    RAN_NEW.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// The speed form's one refusal: a stop at a second the cut drops holds no frame (§9).
fn a_stop_at_a_dropped_second_is_refused_in_the_form(app: &adw::Application) {
    let cut_ = Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 30.0,
                ..Default::default()
            },
            Seg {
                s: 50.0,
                e: 600.0,
                ..Default::default()
            },
        ],
        fx: vec![Fx {
            kind: "speed".into(),
            t: 40.0,
            dur: 2.0,
            rate: 0.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let window = page(app, &cut_);
    let before = record(0);
    ui::open_effect_form(&window, &before).expect("speed has a form");
    settle();
    entry(&window, "speed-field-length").set_text("3");
    wait_until("the stop's refusal shows in the speed form", || {
        ui::cut_form_live::refusal_shown(&window, "speed").is_some()
    });
    assert_eq!(record(0), before, "the refused stop wrote nothing");
    assert!(ui::speed_form_open().is_some(), "the form stays open");
    RAN_SPEED_REFUSAL.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

#[test]
fn f3_8_s5_every_effect_form_is_live_and_edits_in_place() {
    let root = std::env::temp_dir().join(format!("np-f38-live-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            every_form_edits_its_record_in_place(app);
            a_new_form_creates_once_then_updates(app);
            a_stop_at_a_dropped_second_is_refused_in_the_form(app);
        });
        app.run_with_args::<&str>(&[]);
    });

    assert!(
        RAN_IN_PLACE.load(Ordering::SeqCst),
        "the in-place check never ran"
    );
    assert!(
        RAN_NEW.load(Ordering::SeqCst),
        "the new-effect check never ran"
    );
    assert!(
        RAN_SPEED_REFUSAL.load(Ordering::SeqCst),
        "the speed refusal check never ran"
    );
}
