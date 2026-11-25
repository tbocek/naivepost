// F3.4 S4, the preview side of PREVIEW = RENDER: `ui::cut_preview_caption`'s size and lines are `fx_text::fit`'s, its
// box the record's output-frame fractions (LOWER_THIRD when none are stored), its edge §S4's dilation. The drawing
// itself is looked at through `just snapshot 06-preview`.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;

use naivepost::cut::{Cut, EffectKind, Fx};
use naivepost::fx_text;
use naivepost::ui;

use crate::common;
use common::settle;

static RAN_TOGGLE: AtomicBool = AtomicBool::new(false);
static RAN_CLEAR: AtomicBool = AtomicBool::new(false);

/// The panel's fitted picture size: headless, `fit_size_of` answers the panel (`PREVIEW_PANEL_W`/`_H`).
const FIT: (f64, f64) = (240.0, 135.0);

fn caption(words: &str, box_: Option<(f64, f64, f64, f64)>) -> Fx {
    let mut effect = Fx {
        kind: "text".into(),
        t: 10.0,
        dur: 3.0,
        text: words.to_string(),
        ..Default::default()
    };
    if let Some((cx, cy, wf, hf)) = box_ {
        effect.cx = Some(cx);
        effect.cy = Some(cy);
        effect.wf = Some(wf);
        effect.hf = Some(hf);
    }
    effect
}

/// §F3.4 S4: longer words mean smaller type in the same box, and a hopeless box still gets the 7 pt floor.
#[test]
fn f3_4_s4_the_preview_uses_the_shared_fitter() {
    // A working directory of its own: the app keeps `session.naivepost` there, and test files run side by side.
    common::pin_private_cwd();
    let words = "Ethereum in one lecture, covering gas, wallets and Layer 2 rollups";
    let effect = caption(words, None);
    let (box_px, size, lines) = crate::common::caption_layout(&effect, FIT);
    let (want_size, want_lines) = fx_text::fit(words, box_px.2, box_px.3);
    assert_eq!(
        size, want_size,
        "the preview's size is the shared fitter's, to the last decimal"
    );
    assert_eq!(lines, want_lines, "and so are its lines");
    assert!(size >= fx_text::MIN_POINTS, "never under the floor: {size}");
    assert!(!lines.is_empty(), "a caption with words has lines");
    assert!(
        lines.len() <= fx_text::MAX_LINES,
        "{} lines is over §S4's twelve",
        lines.len()
    );

    let longer = caption(
        &format!("{words}, and then a second clause that goes on for a good while"),
        None,
    );
    let (_, long_size, _) = crate::common::caption_layout(&longer, FIT);
    assert!(
        long_size < size,
        "a longer caption shrinks to fit: {long_size} vs {size}"
    );

    // A box too small for the floor: `fit` clamps its search (`lo = MIN_POINTS.min(hi)`), so it still gets a size.
    let tiny = caption(words, Some((0.5, 0.5, 1.0, 1.0)));
    let (_, tiny_size, _) = crate::common::caption_layout(&tiny, (6.0, 4.0));
    assert!(
        tiny_size > 0.0,
        "a hopeless box still answers a size, never 0"
    );
    assert!(
        tiny_size <= fx_text::MIN_POINTS,
        "capped by the box rather than claiming the floor it cannot hold"
    );

    // No words, nowhere to draw: `fit` answers 0 and the painter draws nothing rather than a zero-sized glyph run.
    let (_, empty_size, empty_lines) = crate::common::caption_layout(&caption("   ", None), FIT);
    assert_eq!(empty_size, 0.0);
    assert!(empty_lines.is_empty());
}

/// §F3.4 S2 + S4: the words sit in the record's box in output-frame fractions (§06#1); no box is the lower third.
#[test]
fn f3_4_s4_the_preview_lays_the_words_in_the_stored_box() {
    common::pin_private_cwd();
    let stored = caption("hello", Some((0.4, 0.3, 0.5, 0.2)));
    let (x, y, w, h) = ui::cut_preview_caption::box_of(&stored, FIT);
    assert!(
        (w - 0.5 * FIT.0).abs() < 1e-9,
        "the stored width is a fraction of the output frame"
    );
    assert!((h - 0.2 * FIT.1).abs() < 1e-9, "and so is its height");
    assert!(
        (x - (0.4 * FIT.0 - w / 2.0)).abs() < 1e-9,
        "the centre is where the record says"
    );
    assert!((y - (0.3 * FIT.1 - h / 2.0)).abs() < 1e-9, "on both axes");

    // Nothing stored: the lower third, which is §S2's click default and `Fx::centre`'s answer for a text.
    let bare = caption("hello", None);
    let (bx, by, bw, bh) = ui::cut_preview_caption::box_of(&bare, FIT);
    let lower = fx_text::Box_ {
        cx: fx_text::LOWER_THIRD.cx,
        cy: fx_text::LOWER_THIRD.cy,
        wf: fx_text::LOWER_THIRD.wf,
        hf: fx_text::LOWER_THIRD.hf,
    };
    assert_eq!(
        (bx, by, bw, bh),
        lower.to_px(FIT.0, FIT.1),
        "a boxless caption takes LOWER_THIRD"
    );
    assert!(
        by > FIT.1 / 2.0,
        "which is low on the frame: y {by} of {}",
        FIT.1
    );
}

/// The Cut page with one caption covering the placed line, and a tape for the transport to play.
fn page_with_a_caption(app: &adw::Application) -> adw::ApplicationWindow {
    let mut seeded = Cut::default();
    seeded.segs.push(naivepost::cut::Seg {
        s: 0.0,
        e: 120.0,
        ..Default::default()
    });
    seeded.fx.push(caption("Ethereum in one lecture", None));
    // Declared after the window is built: `set_session_recordings` writes into the newest per-window slot.
    let window = common::cut_page_settled_first(app, &seeded);
    ui::set_session_recordings(&[naivepost::timeline::Recording {
        base: "session-tape".into(),
        start: 0.0,
        end: 300.0,
    }]);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 11.0 });
    settle();
    window
}

// GTK aborts with no display: these widget checks run under xvfb, as `just test` runs them.

/// Fire the panel's own button-1 gesture with zero travel, which is what a click is to GTK.
fn press_the_panel(at: (f64, f64)) {
    let gesture = ui::zoom_gesture().expect("the page wired a drag onto the preview panel");
    gesture.emit_by_name::<()>("drag-begin", &[&at.0, &at.1]);
    gesture.emit_by_name::<()>("drag-end", &[&0.0f64, &0.0f64]);
    settle();
}

fn caption_centre() -> (f64, f64) {
    let cut_ = ui::window_preview::newest_review_cut();
    let effect = cut_
        .fx
        .iter()
        .find(|fx| fx.effect_kind() == Some(EffectKind::Text))
        .expect("the page holds the caption this check pressed on");
    let (x, y, w, h) = ui::cut_preview_caption::box_of(effect, FIT);
    (x + w / 2.0, y + h / 2.0)
}

/// The page's gesture fired twice inside the caption's box: play, then pause.
fn toggle_check(app: &adw::Application) -> Result<(), String> {
    let window = page_with_a_caption(app);
    if ui::preview_player().transport.playing {
        return Err("a fresh preview is not playing".into());
    }
    press_the_panel(caption_centre());
    if !ui::preview_player().transport.playing {
        return Err(format!(
            "a click inside the caption's box never reached the transport \u{2014} status was {:?}, clock {}",
            common::status_text(&window),
            naivepost::preview::clock(ui::preview_player().playhead)
        ));
    }
    // No player process runs here, so the line is put back on filmed ground by hand before the second click.
    ui::set_playhead(&window, 11.0);
    press_the_panel(caption_centre());
    if ui::preview_player().transport.playing {
        return Err("the same click again did not pause it \u{2014} toggle, not restart".into());
    }
    Ok(())
}

/// The same press clear of every overlay box is the same click (§06 F3.1 after S5, §05 F2.1 S2): it plays and frames
/// nothing.
fn clear_check(app: &adw::Application) -> Result<(), String> {
    let _window = page_with_a_caption(app);
    // Top-left corner: outside the lower third, so nothing here belongs to F3.4 S5.
    press_the_panel((2.0, 2.0));
    if !ui::preview_player().transport.playing {
        return Err("a press clear of every overlay box did not start the preview".into());
    }
    if ui::zoom_form_open().is_some() || ui::cut_hand::held_effect().is_some() {
        return Err("a press clear of every overlay box framed a zoom; a click only plays".into());
    }
    Ok(())
}

fn round(app: &adw::Application) {
    for (flag, what, check) in [
        (
            &RAN_TOGGLE,
            "the press-on-the-caption check",
            toggle_check as fn(&adw::Application) -> Result<(), String>,
        ),
        (
            &RAN_CLEAR,
            "the press-clear-of-a-box check",
            clear_check as fn(&adw::Application) -> Result<(), String>,
        ),
    ] {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(app)));
        match outcome {
            Ok(Ok(())) => flag.store(true, Ordering::SeqCst),
            Ok(Err(reason)) => {
                PANIC.with(|slot| *slot.borrow_mut() = Some(format!("{what}: {reason}")))
            }
            Err(_) => PANIC.with(|slot| *slot.borrow_mut() = Some(format!("{what}: panicked"))),
        }
    }
}

thread_local! {
    static PANIC: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[test]
fn f3_4_s5_a_press_without_travel_on_a_caption_toggles_play() {
    common::pin_private_cwd();
    common::one_app_round(round);
    let trouble = PANIC.with(|slot| slot.borrow().clone());
    if let Some(reason) = trouble {
        panic!("{reason}");
    }
    assert!(
        RAN_TOGGLE.load(Ordering::SeqCst),
        "the press-on-the-caption check never ran"
    );
    assert!(
        RAN_CLEAR.load(Ordering::SeqCst),
        "the press-clear-of-a-box check never ran"
    );
}
