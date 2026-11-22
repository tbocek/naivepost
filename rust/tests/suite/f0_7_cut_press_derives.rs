//! F0.7's second door on the Cut page (review Shell #7): Cut's ▶ is Suggest, answered before the bar's own press,
//! and the first rewrite returned there before the derivation every other step's ▶ runs. So a context rewritten
//! since the last derivation was never read: the suggestion ran on the old policy. This presses Cut's ▶ over a new
//! context and asks that the model was asked, once, before the suggestion.
//!
//! One application, one `connect_activate`, one `#[test]`, as `f0_7_derive_doors.rs`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::common;
use adw::prelude::*;
use common::{clip, fixture_dir, settle, tape, wait_until};
use naivepost::policy::{self, Proposal};
use naivepost::project::Origin;
use naivepost::shell::Page;
use naivepost::ui;

static RAN: AtomicBool = AtomicBool::new(false);

const CONTEXT: &str = "a lecture on API design, cut on the words";

fn check_cut_press_derives(app: &adw::Application) {
    let asked = std::rc::Rc::new(AtomicUsize::new(0));
    let counted = std::rc::Rc::clone(&asked);
    ui::set_policy_sender_for_tests(
        move |_req: &policy::DerivationRequest, refusals: &[String]| {
            counted.fetch_add(1, Ordering::SeqCst);
            if !refusals.is_empty() {
                return Vec::new();
            }
            vec![Proposal {
                field: "cutMode".into(),
                value: "words".into(),
                because: CONTEXT.into(),
            }]
        },
    );
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    ui::set_session_recordings(&tape());
    ui::seed_review_cut(&naivepost::cut::Cut {
        segs: vec![clip(0.0, 30.0)],
        ..Default::default()
    });
    settle();
    ui::set_session_context(CONTEXT);
    assert_eq!(asked.load(Ordering::SeqCst), 0, "typing alone asks nothing");

    let play = ui::play_button(&window).expect("the run bar has a \u{25b6}");
    play.emit_by_name::<()>("clicked", &[]);
    wait_until(
        "Cut's \u{25b6} asked the model about the new context",
        || asked.load(Ordering::SeqCst) >= 1,
    );
    assert!(
        ui::policy_is_current(CONTEXT),
        "the suggestion reads a policy derived from the context it was pressed over"
    );
    assert_eq!(
        ui::window_policy::live_session_policy().cut_mode.origin,
        Origin::Model,
        "what landed is the model's answer"
    );
    if let Some(stop) = ui::stop_button(&window) {
        stop.emit_by_name::<()>("clicked", &[]);
    }
    settle();
    let after_first = asked.load(Ordering::SeqCst);
    play.emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(
        asked.load(Ordering::SeqCst),
        after_first,
        "an unchanged context is not asked again"
    );
    if let Some(stop) = ui::stop_button(&window) {
        stop.emit_by_name::<()>("clicked", &[]);
    }
    settle();
    window.close();
    settle();
}

#[test]
fn f0_7_cut_press_derives_a_changed_context() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        check_cut_press_derives(app);
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the Cut press check never ran");
}
