// F2.12 S4/S5 (2026-11-19): the Insert form is LIVE, through the one door every effect form writes through. The
// user picked a PNG, saw no "Insert it" button (it sat in a box under the band) and nothing was placed. Proved here
// on the real page, with real PNGs made by ffmpeg (one opaque, one see-through):
//
// - answering the real chooser that the real Insert button raised PLACES the file before any other press, says so
//   on the status line, and opens the form on it under "edit Insert" — with no "Insert it" and no Cancel;
// - a mode radio re-places THAT insert in place (one insert, in the shape the mode asks: the full frame, spliced, the
//   corner box) — an opaque still fills the frame as an ▨ Image effect and cuts no scene (2026-11-19, second rewrite);
// - Seconds lands after the forms' pause, not on the keystroke; a play press lands a pending answer at once;
// - ONE ↶ takes the whole visit back, placement included — a pending answer joins it, nothing lands after;
// - a refused answer (OVER where the cut keeps no footage, a length under the floor) writes nothing and says why
//   inside the form in the error colour;
// - ✕ and Esc (a real key) close the form and keep the insert; a right-click on its band item takes it out, the form
//   standing on it closing first.
//
// One application, one `connect_activate`, exactly one `#[test]`: these checks mutate process-shared GTK state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use gtk4::glib::translate::IntoGlib;
use naivepost::cut::{Cut, Seg};
use naivepost::cut_insert as ins;
use naivepost::fx_band;
use naivepost::ui;
use naivepost::ui::cut_band_marks::{self as marks, Mark};

use crate::common;
use common::real_input::real_key;
use common::{click, cut_page_unpainted as cut_page, settle, status_text, wait_until, widget};

static RAN_CHOSEN: AtomicBool = AtomicBool::new(false);
static RAN_SEE_THROUGH: AtomicBool = AtomicBool::new(false);
static RAN_REFUSAL: AtomicBool = AtomicBool::new(false);
static RAN_CLOSE: AtomicBool = AtomicBool::new(false);

fn footage(from: f64, to: f64) -> Cut {
    Cut {
        segs: vec![Seg {
            s: from,
            e: to,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn cut_now() -> Cut {
    ui::window_preview::newest_review_cut()
}

/// The ▨ Image record an insert laid on the picture, if one is.
fn image(cut: &Cut) -> Option<naivepost::cut::Fx> {
    cut.fx.iter().find(|fx| fx.kind == "svg").cloned()
}

/// A 64 x 32 PNG made by ffmpeg: opaque red, or red at 40 % so every pixel is see-through.
fn png(dir: &std::path::Path, name: &str, see_through: bool) -> std::path::PathBuf {
    let path = dir.join(name);
    // RGBA either way: the opaque one has an alpha channel that says nothing, like a screenshot.
    let colour = if see_through {
        "color=c=red@0.4:s=64x32,format=rgba"
    } else {
        "color=c=red:s=64x32,format=rgba"
    };
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", colour])
        .args(["-frames:v", "1"])
        .arg(&path)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "ffmpeg wrote {}", path.display());
    path
}

/// The segments that are inserts, and the overlays: everything an insert can have become.
fn inserts(cut: &Cut) -> (Vec<Seg>, usize, usize) {
    (
        cut.segs
            .iter()
            .filter(|seg| !seg.ins.is_empty())
            .cloned()
            .collect(),
        cut.fx.iter().filter(|fx| fx.kind == "svg").count(),
        cut.lanes.len(),
    )
}

fn radio(window: &adw::ApplicationWindow, name: &str) -> gtk::CheckButton {
    widget(window, name)
        .downcast::<gtk::CheckButton>()
        .unwrap_or_else(|_| panic!("{name} is a radio"))
}

/// A radio pressed the way GTK presses one: its activation.
fn press_radio(window: &adw::ApplicationWindow, name: &str) {
    radio(window, name).emit_by_name::<()>("activate", &[]);
    settle();
}

fn seconds_entry(window: &adw::ApplicationWindow) -> gtk::Entry {
    widget(window, "insert-seconds")
        .downcast::<gtk::Entry>()
        .expect("Seconds is an entry")
}

fn pinned_title(window: &adw::ApplicationWindow) -> String {
    widget(window, "cut-form-title")
        .downcast::<gtk::Label>()
        .expect("the pinned title is a label")
        .text()
        .to_string()
}

/// Every button drawn inside the open insert form: a live form has none (a logo field's Logo… aside).
fn form_buttons(window: &adw::ApplicationWindow) -> Vec<String> {
    fn walk(node: &gtk::Widget, out: &mut Vec<String>) {
        if node.downcast_ref::<gtk::Button>().is_some() {
            let label = node
                .downcast_ref::<gtk::Button>()
                .and_then(|b| b.label())
                .map(|l| l.to_string())
                .unwrap_or_default();
            out.push(format!("{} {label:?}", node.widget_name()));
        }
        let mut child = node.first_child();
        while let Some(widget) = child {
            walk(&widget, out);
            child = widget.next_sibling();
        }
    }
    let mut out = Vec::new();
    walk(&widget(window, "insert-form"), &mut out);
    out
}

/// Let the forms' typing pause run out, three times over, with the loop turning.
fn outwait_the_pause() {
    let until = std::time::Instant::now()
        + std::time::Duration::from_millis(fx_band::DEBOUNCE_MS as u64 * 3);
    wait_until("the pause ran out", || std::time::Instant::now() >= until);
}

/// Answer the chooser the real Insert button raised, as the person does: the file, then Open.
#[allow(deprecated)] // the GtkFileChooser API the app's chooser keeps
fn answer_chooser(file: &std::path::Path) {
    let chooser = ui::chooser_hold::newest_for_test().expect("Insert raised a chooser");
    // The pick lands once the chooser has read the folder; one still reading its opening folder drops a pick made
    // before that, so the pick is made again until the chooser shows it, as a person would click it again.
    let mut picked_at = std::time::Instant::now() - std::time::Duration::from_secs(1);
    wait_until("the chooser holds the file", || {
        if chooser.file().and_then(|f| f.path()).as_deref() == Some(file) {
            return true;
        }
        if picked_at.elapsed() >= std::time::Duration::from_millis(250) {
            chooser
                .set_file(&gio::File::for_path(file))
                .expect("the chooser takes the file");
            picked_at = std::time::Instant::now();
        }
        false
    });
    chooser.emit_by_name::<()>("response", &[&gtk::ResponseType::Accept.into_glib()]);
    chooser.hide();
    // The file's probes run on a worker; the form and the placement land with them.
    common::settle_workers();
    settle();
}

fn round(app: &adw::Application) {
    let dir = std::env::temp_dir().join(format!("np-insert-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let opaque = png(&dir, "slide.png", false);
    let opaque_s = opaque.display().to_string();
    let clear = png(&dir, "logo.png", true);
    let clear_s = clear.display().to_string();

    // --- an opaque PNG through the real Insert button and the real chooser ----------------------------------------
    {
        let window = cut_page(app, &footage(0.0, 60.0));
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
        ui::refresh_insert_button(&window);
        let before = cut_now();
        let asks = ui::insert_asks_for_test();
        click(&window, "insert-button");
        assert_eq!(ui::insert_asks_for_test(), asks + 1, "one chooser raised");
        assert_eq!(cut_now(), before, "the press alone places nothing");
        answer_chooser(&opaque);

        // Placed before any other press: the whole frame (an opaque still), 4 s from the line — an ▨ Image effect,
        // black around the still; no scene is written.
        let (segs, overlays, lanes) = inserts(&cut_now());
        assert!(segs.is_empty(), "no scene laid over: {:?}", cut_now().segs);
        assert_eq!((overlays, lanes), (1, 0), "{:?}", cut_now().fx);
        let full = image(&cut_now()).expect("placed");
        assert_eq!(
            (
                full.src.as_str(),
                full.t,
                full.dur,
                full.fill,
                full.wf,
                full.hf
            ),
            (opaque_s.as_str(), 20.0, 4.0, true, Some(1.0), Some(1.0)),
            "choosing the file placed it, filling the frame"
        );
        assert_eq!(
            cut_now().segs,
            before.segs,
            "the scenes stay exactly as they were"
        );
        assert_eq!(
            status_text(&window),
            naivepost::cut_still_frame::full_frame_status(&opaque_s, 20.0, 24.0),
            "the status line says so"
        );
        assert!(
            ui::visible_insert_form(&window).is_some(),
            "and the form stands open on it"
        );
        assert_eq!(pinned_title(&window), "edit Insert");
        assert!(radio(&window, "insert-mode-full").is_active());
        assert!(
            common::find_named(&window, "insert-mode-over").is_none(),
            "a still has no OVER: it fills the frame or sits in its box"
        );
        assert!(
            form_buttons(&window).is_empty(),
            "no \"Insert it\", no Cancel, no button at all: {:?}",
            form_buttons(&window)
        );
        assert!(
            common::find_named(&window, "insert-apply-button").is_none()
                && common::find_named(&window, "insert-cancel-button").is_none(),
            "the old buttons are gone from the page"
        );
        assert_eq!(
            widget(&window, "insert-form-footer")
                .downcast::<gtk::Label>()
                .expect("the form ends with its note")
                .text()
                .as_str(),
            fx_band::KEPT_AS_YOU_TYPE
        );

        // A still offers two choices only (2026-11-20): over the footage (filling the frame) and the overlay box.
        assert!(
            common::find_named(&window, "insert-mode-between").is_none(),
            "no BETWEEN for a still"
        );
        assert!(common::find_named(&window, "insert-mode-lane").is_none());
        // A mode re-places THAT insert...
        // ...in its corner box: no scene cut, one effect, see-through to the camera around it.
        press_radio(&window, "insert-mode-overlay");
        let now = cut_now();
        let (segs, overlays, _) = inserts(&now);
        assert!(segs.is_empty(), "no insert segment left: {:?}", now.segs);
        assert_eq!(overlays, 1, "one overlay: {:?}", now.fx);
        assert_eq!(now.segs, before.segs, "the footage untouched under it");
        let boxed = image(&now).unwrap();
        assert_eq!(
            (boxed.t, boxed.dur, boxed.fill, boxed.wf),
            (20.0, 4.0, false, Some(0.2))
        );
        // ...and back to the whole frame.
        press_radio(&window, "insert-mode-full");
        let (segs, overlays, _) = inserts(&cut_now());
        assert_eq!((segs.len(), overlays), (0, 1));
        let back = image(&cut_now()).unwrap();
        assert_eq!(
            (back.t, back.dur, back.fill, back.wf),
            (20.0, 4.0, true, Some(1.0))
        );

        // Seconds lands after the pause, not on the keystroke, and rewrites the same insert.
        let end = || image(&cut_now()).map(|fx| fx.t + fx.dur);
        seconds_entry(&window).set_text("6");
        settle();
        assert_eq!(end(), Some(24.0), "inside the pause nothing has landed yet");
        wait_until("the typed length lands after the pause", || {
            end() == Some(26.0)
        });
        assert_eq!(inserts(&cut_now()).1, 1, "one insert still");

        // A play press lands what is still inside its pause.
        seconds_entry(&window).set_text("7");
        settle();
        assert_eq!(end(), Some(26.0));
        ui::play_cut_button(&window)
            .expect("the page has ▶✂")
            .emit_clicked();
        assert_eq!(
            end(),
            Some(27.0),
            "▶✂ landed the typed 7 s before it played"
        );
        if ui::preview_player().transport.playing {
            ui::space_toggles(&window, false);
        }
        ui::publish_preview_transport(Default::default());
        settle();

        // ONE ↶ takes the whole visit back — the placement with it — even with an answer still in its pause.
        seconds_entry(&window).set_text("5");
        settle();
        click(&window, "undo-button");
        assert_eq!(cut_now(), before, "one ↶ took the whole insert back");
        outwait_the_pause();
        assert_eq!(cut_now(), before, "and nothing landed after it");
        RAN_CHOSEN.store(true, Ordering::SeqCst);
        ui::close_insert_form(&window);
        window.close();
    }

    // --- a see-through PNG: an overlay placed at once, rewritten in place -----------------------------------------
    {
        let window = cut_page(app, &footage(0.0, 60.0));
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 10.0 });
        let said = ui::insert_chosen_with_length(&window, &clear, 10.0, None);
        settle();
        assert_eq!(said, ins::overlay_status(&clear_s, 10.0, 14.0));
        assert_eq!(status_text(&window), said);
        let placed = cut_now().fx;
        assert_eq!(placed.len(), 1, "an ▨ Image overlay, placed at once");
        assert_eq!(
            (placed[0].src.as_str(), placed[0].t, placed[0].dur),
            (clear_s.as_str(), 10.0, ins::DEFAULT_SECONDS)
        );
        assert!(radio(&window, "insert-mode-overlay").is_active());
        assert!(
            form_buttons(&window).is_empty(),
            "{:?}",
            form_buttons(&window)
        );
        seconds_entry(&window).set_text("6");
        wait_until("the overlay's new length lands", || {
            cut_now().fx.first().map(|fx| fx.dur) == Some(6.0)
        });
        let now = cut_now().fx;
        assert_eq!(now.len(), 1, "rewritten in place, not added: {now:?}");
        assert_eq!(
            (now[0].cx, now[0].cy, now[0].wf, now[0].hf),
            (placed[0].cx, placed[0].cy, placed[0].wf, placed[0].hf),
            "its box kept"
        );
        // A right-click on its bar on the band takes it out — the Insert form standing on it closes first, or its
        // next answer would put it back.
        for _ in 0..8 {
            if ui::cut_view::band_scene_for().pps * 4.0 >= 60.0 {
                break;
            }
            ui::press_zoom(&window, true);
            settle();
        }
        ui::cut_view::repaint_page(&window);
        settle();
        let bar = marks::placed_on()
            .into_iter()
            .find(|placed| matches!(placed.mark, Mark::Bar(0)))
            .unwrap_or_else(|| {
                panic!("the overlay's bar is on the band: {:?}", marks::placed_on())
            });
        ui::band_right_gesture_for_test()
            .expect("the band takes right-clicks")
            .emit_by_name::<()>("pressed", &[&1i32, &bar.x, &bar.y]);
        settle();
        assert!(
            cut_now().fx.is_empty(),
            "the right-click took the overlay out"
        );
        assert!(
            ui::insert_open().is_none() && ui::visible_insert_form(&window).is_none(),
            "and closed the form standing on it"
        );
        click(&window, "undo-button");
        assert_eq!(cut_now().fx, now, "↶ brings it back as the form left it");
        click(&window, "undo-button");
        assert!(
            cut_now().fx.is_empty(),
            "one more ↶: the whole visit, placement included"
        );
        RAN_SEE_THROUGH.store(true, Ordering::SeqCst);
        window.close();
    }

    // --- refusals: inside the form, in red, nothing written ---------------------------------------------------------
    {
        // Footage 0–10 only; the line at 30 has nothing under it, so an opaque still's full frame is refused: the frame
        // it would fill is never shown.
        let window = cut_page(app, &footage(0.0, 10.0));
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 30.0 });
        let before = cut_now();
        let said = ui::insert_chosen_with_length(&window, &opaque, 30.0, None);
        settle();
        let refusal = ins::nothing_under(&opaque_s, 30.0);
        assert_eq!(said, refusal);
        assert_eq!(cut_now(), before, "a refused answer writes nothing");
        assert_eq!(
            ui::cut_form_live::refusal_shown(&window, "insert").as_deref(),
            Some(refusal.as_str()),
            "the reason stands inside the form, in the error colour"
        );
        assert_eq!(status_text(&window), refusal);
        assert_eq!(pinned_title(&window), "new Insert", "nothing placed yet");
        // The overlay box needs no footage under it: it lands, and the note comes back.
        press_radio(&window, "insert-mode-overlay");
        let (_, overlays, _) = inserts(&cut_now());
        assert_eq!(overlays, 1, "laid on at 30");
        assert_eq!(ui::cut_form_live::refusal_shown(&window, "insert"), None);
        assert_eq!(pinned_title(&window), "edit Insert");
        let spliced = cut_now();
        // The full frame again: refused, the overlay stays as it was.
        press_radio(&window, "insert-mode-full");
        assert_eq!(cut_now(), spliced, "the refused mode wrote nothing");
        assert_eq!(
            ui::cut_form_live::refusal_shown(&window, "insert").as_deref(),
            Some(refusal.as_str())
        );
        press_radio(&window, "insert-mode-overlay");
        // A length under the floor: refused after the pause, named.
        seconds_entry(&window).set_text("0.5");
        let floor = ins::too_short(0.5);
        wait_until("the short length is refused in the form", || {
            ui::cut_form_live::refusal_shown(&window, "insert").as_deref() == Some(floor.as_str())
        });
        assert_eq!(cut_now(), spliced, "a refused length writes nothing");
        RAN_REFUSAL.store(true, Ordering::SeqCst);
        ui::close_insert_form(&window);
        window.close();
    }

    // --- ✕ and Esc close the form and keep the insert --------------------------------------------------------------
    {
        let window = cut_page(app, &footage(0.0, 60.0));
        ui::note_place(true);
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
        ui::insert_chosen_with_length(&window, &opaque, 20.0, None);
        settle();
        let placed = cut_now();
        assert_eq!(inserts(&placed).1, 1, "the full frame placed");
        widget(&window, "cut-form-close").emit_by_name::<()>("clicked", &[]);
        settle();
        assert!(ui::insert_open().is_none(), "✕ closed the form");
        assert!(ui::visible_insert_form(&window).is_none());
        assert_eq!(cut_now(), placed, "and kept the insert as it was");
        assert_eq!(
            status_text(&window),
            "insert kept \u{2014} \u{21b6} Undo takes the whole edit back"
        );
        // Esc, a real key on the window: the same close.
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 40.0 });
        ui::insert_chosen_with_length(&window, &clear, 40.0, None);
        settle();
        let laid = cut_now();
        assert_eq!(
            inserts(&laid).1,
            2,
            "the overlay placed beside the full frame"
        );
        assert!(ui::visible_insert_form(&window).is_some());
        real_key(&window, "Escape");
        settle();
        assert!(ui::insert_open().is_none(), "Esc closed the form");
        assert_eq!(cut_now(), laid, "and kept the overlay");
        assert_eq!(
            status_text(&window),
            "insert kept \u{2014} \u{21b6} Undo takes the whole edit back"
        );
        // One form at a time: an effect's form opening (✚ Effect → 🔊 Volume) closes a standing insert form, which
        // would otherwise stay on screen with nothing behind its answers; the insert stays as it was.
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 50.0 });
        ui::insert_chosen_with_length(&window, &opaque, 50.0, None);
        settle();
        let standing = cut_now();
        assert!(ui::visible_insert_form(&window).is_some());
        click(&window, "effect-item-volume");
        assert!(
            widget(&window, "volume-form-Cut").is_visible(),
            "the volume form opened"
        );
        assert!(
            ui::insert_open().is_none() && ui::visible_insert_form(&window).is_none(),
            "and the insert form went"
        );
        assert_eq!(cut_now(), standing, "the insert kept as it was");
        RAN_CLOSE.store(true, Ordering::SeqCst);
        window.close();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_12_the_insert_form_is_live_placing_at_once_and_rewriting_in_place() {
    let root = std::env::temp_dir().join(format!("np-insert-live-root-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    common::one_app_round(round);
    assert!(
        RAN_CHOSEN.load(Ordering::SeqCst),
        "the chooser check never ran"
    );
    assert!(
        RAN_SEE_THROUGH.load(Ordering::SeqCst),
        "the overlay check never ran"
    );
    assert!(
        RAN_REFUSAL.load(Ordering::SeqCst),
        "the refusal check never ran"
    );
    assert!(
        RAN_CLOSE.load(Ordering::SeqCst),
        "the close check never ran"
    );
}
