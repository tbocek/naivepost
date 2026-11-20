//! §06-effects F3.8 S5 (2026-11-19): a play press lands what is pending; ↶ takes it with the edit. A field typed
//! into an effect form lands after a 300 ms pause, so a play press inside that pause used to play the value from
//! before the typing, and a ↶ pressed inside it was followed by the typed answer landing anyway.
//!
//! On the real page: type into the zoom form's Length (and the audio shift's stepper) and press ▶, ▶✂, ▶✂✂ or
//! Space before the pause — the cut holds the typed value the moment the press returns. Type, press ↶ before the
//! pause — the record is the one from before the typing (not an older one: the typed answer joined the visit's step
//! and that ↶ took it back whole), and it stays so after the pause has long run out.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::ui;

use crate::common;
use common::{cut_page_settled_first as cut_page, settle, wait_until, widget};

static RAN: AtomicBool = AtomicBool::new(false);

const ZOOM: usize = 0;
const SHIFT: usize = 1;

fn cut_with_two() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 600.0,
            ..Default::default()
        }],
        fx: vec![
            Fx {
                kind: "zoom".into(),
                t: 20.0,
                dur: 4.0,
                cx: Some(0.5),
                cy: Some(0.5),
                hf: Some(0.5),
                ..Default::default()
            },
            Fx {
                kind: "audioshift".into(),
                t: 60.0,
                dur: 1.0,
                delay: 0.12,
                reach: "all".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn record(index: usize) -> Fx {
    ui::window_preview::newest_review_cut().fx[index].clone()
}

fn entry(window: &adw::ApplicationWindow, name: &str) -> gtk::Entry {
    widget(window, name)
        .downcast::<gtk::Entry>()
        .unwrap_or_else(|_| panic!("`{name}` is an entry"))
}

fn open(window: &adw::ApplicationWindow, index: usize, kind: &str) {
    ui::open_effect_form(window, &record(index)).expect("the effect has a form");
    settle();
    let holder = widget(window, &format!("{kind}-form-Cut"));
    wait_until(&format!("the {kind} form is open"), || holder.is_visible());
}

fn close(window: &adw::ApplicationWindow) {
    ui::cut_form_frame::press_close(window);
    settle();
}

/// Let well past the typing pause go by with the main loop running, so any timer still waiting fires.
fn outwait_the_pause() {
    let until = std::time::Instant::now()
        + std::time::Duration::from_millis(naivepost::fx_band::DEBOUNCE_MS as u64 * 3);
    wait_until("the pause ran out", || std::time::Instant::now() >= until);
}

fn pause_playback(window: &adw::ApplicationWindow) {
    if ui::preview_player().transport.playing {
        ui::space_toggles(window, false);
    }
    ui::publish_preview_transport(Default::default());
    settle();
}

/// One way of starting playback: its name, the length typed before it, and the press.
type Press = (&'static str, f64, Box<dyn Fn(&adw::ApplicationWindow)>);

#[test]
fn f3_8_s5_a_play_press_lands_what_is_typed_and_undo_takes_it_back() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        let window = cut_page(app, &cut_with_two());
        window.set_default_size(1280, 800);
        wait_until("the Cut page laid itself out", || window.height() > 0);

        // --- every way playback starts lands the typed Length first ------------------------------------------
        open(&window, ZOOM, "zoom");
        let presses: [Press; 4] = [
            (
                "▶",
                6.0,
                Box::new(|w| ui::play_recording_button(w).unwrap().emit_clicked()),
            ),
            (
                "▶✂",
                7.0,
                Box::new(|w| ui::play_cut_button(w).unwrap().emit_clicked()),
            ),
            (
                "▶✂✂",
                5.0,
                Box::new(|w| ui::review_cuts_button(w).unwrap().emit_clicked()),
            ),
            (
                "Space",
                4.5,
                Box::new(|w| {
                    ui::space_toggles(w, false);
                }),
            ),
        ];
        for (press, length, go) in &presses {
            entry(&window, "zoom-field-length").set_text(&length.to_string());
            // No main-loop turn between the typing and the press: the pause has not run out.
            go(&window);
            assert_eq!(
                record(ZOOM).dur,
                *length,
                "{press}: the typed length was in the cut when playback started (status \"{}\")",
                common::status_text(&window)
            );
            println!(
                "{press}: length {length} landed, playing {}",
                ui::preview_player().transport.playing
            );
            pause_playback(&window);
        }
        outwait_the_pause();
        assert_eq!(record(ZOOM).dur, 4.5, "nothing landed after the presses");
        close(&window);

        // --- the stepper's typed time lands on a play press too -----------------------------------------------
        open(&window, SHIFT, "audioshift");
        entry(&window, "audioshift-shift-entry").set_text("40ms");
        ui::play_cut_button(&window).unwrap().emit_clicked();
        assert!(
            (record(SHIFT).delay - 0.04).abs() < 1e-9,
            "▶✂: the typed shift was in the cut when playback started: {}",
            record(SHIFT).delay
        );
        pause_playback(&window);
        close(&window);

        // --- ↶ inside the pause takes the typed answer back with the edit, and nothing lands after ------------
        open(&window, ZOOM, "zoom");
        let before = record(ZOOM);
        let older = record(SHIFT);
        entry(&window, "zoom-field-length").set_text("9");
        ui::press_undo(&window);
        assert_eq!(
            record(ZOOM),
            before,
            "↶ took back the typing, and only the typing (the earlier visit's 4.5 stands)"
        );
        assert_eq!(
            record(SHIFT),
            older,
            "↶ did not reach past the typing to the older edit (the shift's 40 ms stands)"
        );
        outwait_the_pause();
        assert_eq!(
            record(ZOOM),
            before,
            "after the pause the record is still the one from before the typing"
        );
        close(&window);

        open(&window, SHIFT, "audioshift");
        let before = record(SHIFT);
        entry(&window, "audioshift-shift-entry").set_text("70ms");
        ui::press_undo(&window);
        assert_eq!(record(SHIFT), before, "↶ took back the typed shift");
        outwait_the_pause();
        assert_eq!(
            record(SHIFT),
            before,
            "after the pause the shift is still the one from before the typing"
        );
        close(&window);
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the checks ran");
}
