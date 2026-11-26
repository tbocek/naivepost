// F3.8 S3 (`Esc drops the hold and disarms`): one call, `ui::press_band_esc`, drops the hold and every armed hand-drag,
// and the real Escape key reaches it through the page's band controller, wired first among the Esc handlers.
// One application, one `Application::run`: the arm slots and the held effect are process-wide.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{Cut, EffectKind, Fx};
use naivepost::cut_line::LinePos;
use naivepost::fx_band::{self, Press};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle, status_text, widget_in};

static RAN_DISARM: AtomicBool = AtomicBool::new(false);
static RAN_REAL_KEY: AtomicBool = AtomicBool::new(false);
static RAN_BARE_HOLD: AtomicBool = AtomicBool::new(false);

/// The line's second and the wide record's start: arming at the line and holding the band are one moment.
const LINE_SECOND: f64 = 20.0;

/// One zoom record at `LINE_SECOND`, wide enough that a middle press is a hold rather than a click.
fn cut_page_with_a_bar(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    let mut seeded = Cut::default();
    seeded.fx.push(Fx {
        kind: "zoom".to_string(),
        t: LINE_SECOND,
        dur: 10.0,
        ..Default::default()
    });
    ui::reopen_history_on(&seeded);
    ui::seed_review_cut(&seeded);
    // `seed_review_cut` fills the slot only; the bar exists after the refresh every real press path does.
    ui::refresh_effects_lane(&window);
    settle();
    window
}

/// Through the seam the bar's own gesture hands to: a middle press with travel is a hold.
fn pick_up_bar_zero(window: &adw::ApplicationWindow) {
    let width = ui::cut_bar_width_px(10.0);
    let answer = ui::press_effect_bar(window, 0, width / 2.0, width, 8.0, false);
    assert_eq!(
        answer,
        Press::Hold {
            t: LINE_SECOND,
            from_end: None
        }
    );
    assert!(
        ui::cut_hand::held_effect().is_some(),
        "the pick-up put the record in hand"
    );
    settle();
}

fn arm_zoom(window: &adw::ApplicationWindow) {
    ui::note_place(true);
    ui::note_zoom_place(true);
    ui::set_line_position(window, LinePos { t: LINE_SECOND });
    let said = ui::press_zoom_item(window);
    assert!(
        ui::zoom_armed(),
        "the dropdown's ⊕ Zoom did not arm -- {said}"
    );
    settle();
}

/// Emit the controller's own `key-pressed` signal, which is what GTK's event delivery runs.
fn fire_key(controller: &gtk::EventControllerKey, key: gtk::gdk::Key) {
    let _ = controller.emit_by_name::<bool>(
        "key-pressed",
        &[&key, &0u32, &gtk::gdk::ModifierType::empty()],
    );
    settle();
}

fn esc_drops_hold_and_disarms(app: &adw::Application) {
    let window = cut_page_with_a_bar(app);

    // With nothing in hand the door does not claim the key, leaving the per-kind controllers their job.
    assert_eq!(
        ui::press_band_esc(&window),
        None,
        "with no hold Esc travels on to the form/arm controllers"
    );

    pick_up_bar_zero(&window);
    arm_zoom(&window);
    assert_eq!(
        ui::press_band_esc(&window).as_deref(),
        Some(fx_band::CANCELLED),
        "S3's bare-disarm word covers both halves"
    );
    assert!(
        ui::cut_hand::held_effect().is_none(),
        "S3: the hold dropped"
    );
    assert!(
        !ui::zoom_armed(),
        "S3: and the armed drag disarmed -- this is what used to stay up"
    );

    // Repeatable: no slot left sticky from the first press.
    pick_up_bar_zero(&window);
    arm_zoom(&window);
    assert_eq!(
        ui::press_band_esc(&window).as_deref(),
        Some(fx_band::CANCELLED)
    );
    assert!(
        ui::cut_hand::held_effect().is_none(),
        "the second Esc dropped its own hold"
    );
    assert!(!ui::zoom_armed(), "and its own arm");
    assert_eq!(
        ui::press_band_esc(&window),
        None,
        "and then has nothing left to claim"
    );

    RAN_DISARM.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// The page's own band-Esc controller answers a fired Escape and drops the hold and every arm that was up.
fn real_escape_key_drops_hold_and_disarms(app: &adw::Application) {
    let window = cut_page_with_a_bar(app);
    let controller = ui::band_esc_controller().expect("the page wired a band Esc controller");

    pick_up_bar_zero(&window);
    arm_zoom(&window);
    // ❝ Text armed too: one Esc clears every hand waiting on the picture.
    ui::note_place(true);
    let said = ui::press_effect_item(&window, EffectKind::Text);
    assert!(
        ui::text_armed(),
        "the dropdown's ❝ Text did not arm -- {said}"
    );
    settle();

    fire_key(&controller, gtk::gdk::Key::Escape);
    // The controller's handler writes the row on the main context: wait for the word.
    common::wait_until("the status row to read cancelled", || {
        status_text(&window) == fx_band::CANCELLED
    });
    assert_eq!(
        status_text(&window),
        fx_band::CANCELLED,
        "the key reached the seam and printed"
    );
    assert!(
        ui::cut_hand::held_effect().is_none(),
        "and dropped the hold"
    );
    assert!(!ui::zoom_armed(), "and disarmed ⊕ Zoom");
    assert!(!ui::text_armed(), "and disarmed ❝ Text");

    RAN_REAL_KEY.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// A hold with nothing armed still answers `cancelled`, and so does the heading's ✕, which forwards to the same door.
fn bare_hold_still_answers_cancelled(app: &adw::Application) {
    let window = cut_page_with_a_bar(app);
    assert!(
        !ui::zoom_armed() && !ui::text_armed() && !ui::svg_armed(),
        "nothing armed to start with"
    );

    pick_up_bar_zero(&window);
    assert_eq!(
        ui::press_band_esc(&window).as_deref(),
        Some(fx_band::CANCELLED)
    );
    assert!(
        ui::cut_hand::held_effect().is_none(),
        "a bare hold still drops, with no arm to take down"
    );

    // `cut_form_frame::press_close` forwards a held band to this same door.
    pick_up_bar_zero(&window);
    let close = widget_in(&window, "cut-form-close").expect("the form column drew its cross");
    close.emit_by_name::<()>("clicked", &[]);
    settle();
    common::wait_until("the cross's press to drop the hold", || {
        ui::cut_hand::held_effect().is_none()
    });
    assert!(
        ui::cut_hand::held_effect().is_none(),
        "the heading's cross went through the same door"
    );

    RAN_BARE_HOLD.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn round(app: &adw::Application) {
    esc_drops_hold_and_disarms(app);
    real_escape_key_drops_hold_and_disarms(app);
    bare_hold_still_answers_cancelled(app);
}

/// One application, one scenario: `app.run()` may be claimed once per process, so a single `#[test]` asserts all three
/// flags.
fn run_round() {
    let root = std::env::temp_dir().join(format!("np-f38esc-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    common::one_app_round(round);
}

#[test]
fn f3_8_s3_esc_drops_the_hold_and_disarms() {
    run_round();
    assert!(
        RAN_DISARM.load(Ordering::SeqCst),
        "the hold-and-disarm check never ran"
    );
    assert!(
        RAN_REAL_KEY.load(Ordering::SeqCst),
        "the real-Escape wire check never ran"
    );
    assert!(
        RAN_BARE_HOLD.load(Ordering::SeqCst),
        "the bare-hold / cross check never ran"
    );
}
