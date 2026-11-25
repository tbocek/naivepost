//! F0.7's policy doors and F0.13's gear: the User Context tracker, the ▶ derivation, the session policy doors.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::layout;
use crate::policy;
use crate::project::Origin;
use crate::ui::settings;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub(crate) fn wire_settings(button: &gtk::Button, window: &adw::ApplicationWindow) {
    let window = window.clone();
    button.connect_clicked(move |_| {
        settings::open_with(&window, crate::settings_probe::live_provider());
    });
}

pub fn live_session_policy() -> crate::project::Policy {
    // A run's worker holds no window session: it reads the policy the run saved before its first stage (F1.1 S2).
    WINDOW_PAGE
        .with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
        .map(|project| project.borrow().policy.clone())
        .or_else(|| {
            crate::project::load(&crate::startup::open_dir())
                .ok()
                .map(|project| project.policy)
        })
        .unwrap_or_default()
}

pub fn write_policy_field(
    field: &str,
    value: &str,
    because: &str,
    origin: Origin,
) -> policy::Applied {
    let Some(project) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    else {
        return policy::Applied::Refused("this window holds no session".to_string());
    };
    let proposal = policy::Proposal {
        field: field.to_string(),
        value: value.to_string(),
        because: because.to_string(),
    };
    let outcome = policy::apply(&mut project.borrow_mut().policy, &proposal);
    // Stamp only after a Set: stamping `User` onto a refused, untouched field would report what never happened.
    if outcome == policy::Applied::Set {
        stamp_origin(&mut project.borrow_mut().policy, field, origin);
    }
    outcome
}

fn stamp_origin(policy: &mut crate::project::Policy, field: &str, origin: Origin) {
    match field {
        "markingPass" => policy.marking_pass.origin = origin,
        "cutMode" => policy.cut_mode.origin = origin,
        "captionsPass" => policy.captions_pass.origin = origin,
        "speedPass" => policy.speed_pass.origin = origin,
        "decorationsPass" => policy.decorations_pass.origin = origin,
        "targetLengthSeconds" => policy.target_length_seconds.origin = origin,
        _ => {}
    }
}

pub fn main_window() -> adw::ApplicationWindow {
    built_window().expect("a policy request happens inside a built window")
}

pub fn built_window() -> Option<adw::ApplicationWindow> {
    WINDOW_PAGE.with(
        |WindowPage {
             policy_watch_window: watch,
             ..
         }| watch.borrow().clone(),
    )
}

pub(crate) fn user_context() -> String {
    live_user_context().unwrap_or_default()
}

/// Newer than `naivepost.json` until the next autosave, so a context typed just before a press is the one used.
pub(crate) fn live_user_context() -> Option<String> {
    WINDOW_PAGE
        .with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
        .map(|session| session.borrow().context.clone())
}

pub fn set_session_context(text: &str) {
    if let Some(session) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    {
        session.borrow_mut().context = text.to_string();
    }
}

/// A ▶ owes a derivation when this window tracks one and `context` is not the text it was last derived from.
pub fn derive_owed(context: &str) -> bool {
    WINDOW_PAGE
        .with(
            |WindowPage {
                 policy_trackers: trackers,
                 ..
             }| trackers.borrow().last().cloned(),
        )
        .is_some_and(|tracker| tracker.borrow().needs_derive(context))
}

fn live_policy_answer(
    req: &policy::DerivationRequest,
    refusals: &[String],
) -> Vec<policy::Proposal> {
    crate::policy_call::set_live_policy(&live_session_policy());
    crate::policy_call::answer(req, refusals)
}

pub fn derive_policy() -> policy::Derived {
    let context = user_context();
    let Some(session) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    else {
        return policy::Derived {
            used_defaults: true,
            ..policy::Derived::default()
        };
    };
    let mut policy = session.borrow().policy.clone();
    let derived = policy::derive(&mut policy, &context, &mut live_policy_answer);
    finish_derivation(&session, policy, derived, &context)
}

pub(crate) fn apply_derivation(
    policy: crate::project::Policy,
    derived: policy::Derived,
    context: &str,
) {
    let Some(session) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    else {
        return;
    };
    let derived = finish_derivation(&session, policy, derived, context);
    if !derived.used_defaults {
        crate::ui::window::log_line(&format!("policy: {}", derived.status()));
    }
}

fn finish_derivation(
    session: &Rc<RefCell<crate::project::Project>>,
    policy: crate::project::Policy,
    derived: policy::Derived,
    context: &str,
) -> policy::Derived {
    let before = session.borrow().policy.clone();
    session.borrow_mut().policy = policy;
    // §12 entry 21: a target length mentioned but not readable is said, so it does not pass for "no target".
    if let Some(line) = policy::target_length_log(&derived) {
        crate::ui::window::log_line(&line);
    }
    // S4: every stored value is said with its field, value and `because`.
    for line in policy::derived_log(&derived, &session.borrow().policy) {
        crate::ui::window::log_line(&line);
    }
    for line in policy::refused_log(&derived) {
        crate::ui::window::log_line(&line);
    }
    // Record even a defaults-only derivation, or every ▶ re-asks about a context nobody intends to fill.
    if let Some(tracker) = WINDOW_PAGE
        .with(
            |WindowPage {
                 policy_trackers: trackers,
                 ..
             }| trackers.borrow().last().cloned(),
        )
        .filter(|_| !derived.model_fault)
    {
        tracker.borrow_mut().mark_derived(context);
    }
    // §03: a changed markingPass invalidates the marks, so Prepare re-marks instead of resuming.
    let dropped = policy::invalidated_marks(&before, &session.borrow().policy);
    if !dropped.is_empty() {
        let dir = crate::startup::open_dir();
        if let Ok(tree) = layout::Tree::new(&dir) {
            for name in dropped {
                let path = if name == "final.txt" {
                    tree.final_txt()
                } else {
                    tree.retakes_tsv()
                };
                let _ = std::fs::remove_file(path);
            }
        }
    }
    // §4's Setup row: the derivation is a model call (`policy ×1`), billed here once it was made.
    crate::ui::window::log_line(&crate::ui::run_bill::setup_line());
    derived
}
