// §06-effects#3-flows — a zoom answer that is REFUSED must not spend an undo entry (F3.8 S5, 2026-11-19: no Apply,
// no Cancel; the drawn box lands the zoom and every later answer of its form rewrites that same record).
//
// `zoom_drag_widgets.rs` drives the F3.1 path through the real widgets and pins its fields and sentences. The gap
// this file pins is §F3.8 S5's rule as it applies to THIS door: the box is the visit's ONE Undo step; an answer
// refused for a Length under `fx_zoom::MIN_SECONDS` writes nothing and takes no step; the correction rewrites the
// same zoom on the same step — so ONE ↶ takes the whole visit back and leaves nothing behind it.
//
// The depth of the history is never read: there is no seam for it and none is added. "Nothing behind ↶" is asked
// through the app's own verb, whose refusal is §F2.13's sentence (and which therefore UNDOES when there is a step).
//
// One application, one `connect_activate`, exactly one `Application::run` — `rust/justfile`'s `_files` recipe runs
// this file as a process of its own (`"$bin" "suite::<file>::"`), so nothing else competes for the main context.
// cwd is pinned per check before anything builds, because the page resolves its session through
// `startup::session_dir(current_dir())` and every answer saves through it.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::ui;
use naivepost::{fx_zoom, shell::Page};

use crate::common;
use common::{cut_page_settled_first as cut_page, settle, wait_until, widget_in};

static RAN_REFUSED: AtomicBool = AtomicBool::new(false);
static RAN_APPLIED: AtomicBool = AtomicBool::new(false);
/// Why the activation stopped, if it did: a panic inside GTK's activate is non-unwinding (an abort with nothing
/// worth reading), so the reason is carried into the entry test instead of vanishing.
static STOP_REASON: std::sync::LazyLock<std::sync::Arc<std::sync::Mutex<Option<String>>>> =
    std::sync::LazyLock::new(|| std::sync::Arc::new(std::sync::Mutex::new(None)));

/// Run one check and remember why it stopped rather than taking the whole binary down with an unhelpful "never ran".
macro_rules! step {
    ($which:expr, $body:expr) => {{
        if let Err(why) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| $body)) {
            let text = why
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| why.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a panic with no message".to_string());
            *STOP_REASON.lock().unwrap() = Some(format!("{}: {text}", $which));
            return;
        }
    }};
}

/// Its own cwd, so this check's save cannot land in another check's directory. `temp_dir()` already carries the
/// process id, so the tag alone keeps the checks apart.
fn pin_cwd(tag: &str) {
    let root = std::env::temp_dir().join(format!("np-s06e3undo-{tag}"));
    std::fs::create_dir_all(&root).expect("per-check temp root");
    std::env::set_current_dir(&root).expect("cwd pinned per check");
}

/// How many zoom records the page's cut holds right now.
fn zoom_count() -> usize {
    ui::window_preview::newest_review_cut()
        .fx
        .iter()
        .filter(|effect| effect.kind == "zoom")
        .count()
}

/// Does ↶ answer its own §F2.13 refusal? True means the stack has nothing below its pointer.
fn nothing_behind_undo(window: &adw::ApplicationWindow) -> bool {
    ui::press_undo(window).contains("nothing to undo")
}

/// Fire the preview panel's own drag the way the toolkit does (`zoom_drag_widgets.rs`'s recipe): begin at the
/// press position, then release with the OFFSET that signal carries — GTK's state machine has no event sequence
/// behind an emitted signal, so both go in one go with no `settle()` between them.
fn drag_panel(from: (f64, f64), to: (f64, f64)) {
    let gesture = ui::zoom_gesture().expect("the page wired a drag onto the preview panel");
    gesture.emit_by_name::<()>("drag-begin", &[&from.0, &from.1]);
    gesture.emit_by_name::<()>("drag-end", &[&(to.0 - from.0), &(to.1 - from.1)]);
    settle();
}

/// Is this window's zoom form on screen? The holder's name is tab-scoped (`page_box` builds one per tab), and it
/// is found from THIS window because a closed window survives with its tree intact.
fn form_visible(window: &adw::ApplicationWindow) -> bool {
    widget_in(window, &format!("zoom-form-{}", Page::Cut.label()))
        .expect("the page drew no zoom-form holder")
        .is_visible()
}

/// A timeline long enough that a zoom at 81 s has room, with footage so the Cut tab is unlocked.
fn seeded() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 600.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Arm ⊕ Zoom and draw a box, so the form that opens is the one a hand gets. The page has ONE notion of "a line
/// exists" (`press_zoom_item` consults both seams), so both are told before arming.
fn open_zoom_form(app: &adw::Application, tag: &str) -> adw::ApplicationWindow {
    pin_cwd(tag);
    let window = cut_page(app, &seeded());
    ui::note_place(true);
    ui::note_zoom_place(true);
    // Whatever an earlier check left behind: Esc releases a held arm, then a held form.
    ui::press_zoom_esc(window.upcast_ref());
    ui::press_zoom_esc(window.upcast_ref());
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 81.0 });
    let said = ui::press_zoom_item(&window);
    assert!(ui::zoom_armed(), "⊕ Zoom did not arm -- {said}");
    drag_panel((90.0, 70.0), (40.0, 30.0));
    let form = ui::zoom_form_open().expect("the drag landed a form");
    assert_eq!(
        form.at, 81.0,
        "the form belongs at the red line this check parked"
    );
    wait_until("the zoom form is on screen", || form_visible(&window));
    window
}

/// Type into one of the form's fields through the door `land_zoom_form` itself reads.
fn set_entry(name: &str, value: &str) {
    naivepost::ui::cut_zoom_hand::zoom_entry(name)
        .unwrap_or_else(|| panic!("the form drew no {name}"))
        .set_text(value);
}

/// S4 + §F3.8 S5: the refusal writes nothing and spends nothing; the box and every accepted answer share ONE step.
fn a_refused_apply_spends_no_undo_entry(app: &adw::Application) {
    let window = open_zoom_form(app, "refused");
    assert_eq!(zoom_count(), 1, "the drawn box placed the zoom");
    let drawn = ui::window_preview::newest_review_cut().fx[0].clone();
    set_entry(
        "zoom-field-length",
        &format!("{}", fx_zoom::MIN_SECONDS / 2.0),
    );
    let said = ui::land_zoom_form(&window);
    settle();
    assert!(
        said.contains(&format!("{}", fx_zoom::MIN_SECONDS)),
        "the refusal names the floor it broke: {said}"
    );
    assert_eq!(
        ui::window_preview::newest_review_cut().fx,
        vec![drawn.clone()],
        "a refused answer wrote nothing"
    );
    assert!(form_visible(&window), "and leaves the form open to correct");
    assert_eq!(
        ui::cut_form_live::refusal_shown(&window, "zoom").as_deref(),
        Some(said.as_str()),
        "and says why inside the form"
    );
    // The correction rewrites the same zoom, on the visit's one step.
    set_entry(
        "zoom-field-length",
        &format!("{}", fx_zoom::MIN_SECONDS * 4.0),
    );
    let applied = ui::land_zoom_form(&window);
    settle();
    assert_eq!(
        zoom_count(),
        1,
        "the correction rewrote the zoom ({applied})"
    );
    assert!(
        (ui::window_preview::newest_review_cut().fx[0].dur - fx_zoom::MIN_SECONDS * 4.0).abs()
            < 1e-9,
        "with the corrected length"
    );
    // ONE ↶ takes the box and its correction back, and nothing — not the refusal — is left behind it.
    assert!(
        !nothing_behind_undo(&window),
        "the visit earned its undo step: {applied}"
    );
    assert_eq!(zoom_count(), 0, "one ↶ took the whole zoom back");
    assert!(
        nothing_behind_undo(&window),
        "the refusal spent no step of its own (§F3.8 S5)"
    );
    RAN_REFUSED.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// The mirror image, which is what makes the check above mean something: the drawn zoom does put a snapshot
/// behind ↶, so "nothing behind ↶" in the refusal case is a verdict about the refusal, not a dead assertion.
fn an_accepted_apply_earns_the_undo_it_promises(app: &adw::Application) {
    let window = open_zoom_form(app, "accepted");
    assert_eq!(zoom_count(), 1, "the drawn box landed one zoom");
    let applied = ui::land_zoom_form(&window);
    settle();
    assert_eq!(
        zoom_count(),
        1,
        "an answer that changes nothing adds nothing ({applied})"
    );
    // The promise is in the sentence the answer RETURNS. The label is not asserted here: a second window on the
    // same shell leaves more than one `status-line` in this process (a closed window survives) and
    // `common::status_text` finds the first, which need not be ours.
    assert!(
        applied.contains("Undo takes it back"),
        "the status sentence promises the undo it owes: {applied}"
    );
    ui::line_step_button(&window, "undo-button")
        .expect("the toolbar drew undo-button")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(
        zoom_count(),
        0,
        "↶ pressed on the toolbar took the zoom back"
    );
    assert!(
        nothing_behind_undo(&window),
        "and the stack is empty again -- one step in, one step out"
    );
    RAN_APPLIED.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn round(app: &adw::Application) {
    step!(
        "s4 refused apply",
        a_refused_apply_spends_no_undo_entry(app)
    );
    step!(
        "s5 accepted apply",
        an_accepted_apply_earns_the_undo_it_promises(app)
    );
}

#[test]
fn sec_06_effects_3_flows_s4_a_refused_zoom_apply_spends_no_undo_entry() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(round);
        app.run_with_args::<&str>(&[]);
    });

    let stopped = STOP_REASON
        .lock()
        .unwrap()
        .clone()
        .map(|why| format!(" -- {why}"))
        .unwrap_or_default();
    assert!(
        RAN_REFUSED.load(Ordering::SeqCst),
        "the refused-apply check never ran{stopped}"
    );
    assert!(
        RAN_APPLIED.load(Ordering::SeqCst),
        "the accepted-apply check never ran{stopped}"
    );
}
