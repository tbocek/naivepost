//! The `06-text` screen (§F3.4): the caption on the preview and the `Text at 1:21` form beside it, staged
//! as a person does it: arm ❝ Text, land the box, type, Esc; then click the caption's bar.

use std::path::Path;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_line;
use crate::fx_text;
use crate::ui;

use crate::snapshot_face::seed_snapshot_frame;

const LINE_SECOND: f64 = 81.0;

/// The caption must sit inside the scene its frame comes from, or words paint over an empty plate.
const TAPE: &str = "session-tape";

pub(crate) fn stage(window: &adw::ApplicationWindow, dir: &Path) -> Vec<String> {
    seed_snapshot_frame(dir, TAPE, LINE_SECOND);
    ui::cut_picture::set_preview_camera_base(TAPE);
    ui::cut_picture::set_snapshot_dir(dir);
    let shot = cut::Cut {
        segs: vec![cut::Seg {
            s: 0.0,
            e: 300.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    };
    ui::seed_review_cut(&shot);
    ui::set_session_recordings(&[crate::timeline::Recording {
        base: TAPE.to_string(),
        start: 0.0,
        end: 300.0,
    }]);
    ui::note_place(true);
    ui::set_line_position(window, cut_line::LinePos { t: LINE_SECOND });
    ui::set_playhead(window, LINE_SECOND);

    let mut said = Vec::new();
    let armed = ui::press_effect_item(window, cut::EffectKind::Text);
    assert!(
        ui::text_armed(),
        "snapshot: 06-text could not arm -- {armed}"
    );
    said.push(format!("armed: {armed}"));
    // A zero-travel press takes the lower third (§S2).
    let landed = ui::text_drag_ended(window, (40.0, 40.0), (40.0, 40.0));
    let form = ui::text_form_open().expect("snapshot: 06-text landed no caption form");
    assert_eq!(
        form.on,
        fx_text::LOWER_THIRD,
        "a click must take the lower third"
    );
    assert_eq!(
        form.t, LINE_SECOND,
        "the caption belongs at the line's second -- {landed}"
    );
    ui::text_type_words(window, fx_text::SNAPSHOT_CAPTION);
    let applied = ui::land_text_form(window);
    let placed = ui::window_preview::newest_review_cut()
        .fx
        .iter()
        .filter(|fx| fx.kind == "text")
        .count();
    assert_eq!(
        placed, 1,
        "the typed words put the caption on the cut -- {applied}"
    );
    let _ = ui::press_text_esc(window);
    assert!(
        ui::text_form_open().is_none(),
        "Esc closes the caption form"
    );
    said.push(format!("applied: {applied} caption -- {applied}"));

    let placed = ui::window_preview::newest_review_cut()
        .fx
        .into_iter()
        .find(|fx| fx.kind == "text")
        .expect("snapshot: 06-text placed no caption");
    let reopened = ui::open_effect_form(window, &placed);
    crate::ui::cut_form_frame::set_pinned(window, Some("edit Text"));
    let open = ui::text_form_open().expect("snapshot: 06-text drew no caption form");
    assert_eq!(
        open.t, LINE_SECOND,
        "the form on screen is not for the line's second"
    );
    assert_eq!(
        open.on,
        fx_text::LOWER_THIRD,
        "the reopened box is not the lower third"
    );
    said.push(format!("reopened: {reopened:?}"));
    // Read back off the form, not the constant, so broken typing prints empty.
    let field = words_in(window);
    assert_eq!(
        field,
        fx_text::SNAPSHOT_CAPTION,
        "snapshot: 06-text's words are not in the reopened form's own words box"
    );
    said.push(format!(
        "form: {} | {} s | fades {}/{} | words: {field}",
        fx_text::form_title(open.t),
        open.dur,
        open.trans,
        open.tout
    ));
    said.push(format!("box: {:?}", open.on.stored()));

    // One second inside: the fade-in ramps from the record's first second, so a line at it paints alpha 0.
    ui::set_line_position(
        window,
        cut_line::LinePos {
            t: LINE_SECOND + 1.0,
        },
    );
    ui::set_playhead(window, LINE_SECOND + 1.0);

    ui::cut_view::repaint_page(window);
    let shown = ui::cut_picture::refresh(window);
    said.push(format!("frame painted: {shown}"));
    said
}

fn words_in(window: &adw::ApplicationWindow) -> String {
    ui::find_source_widget(window, "text-field-words")
        .and_then(|w| w.downcast::<gtk::TextView>().ok())
        .map(|view| {
            let (start, end) = view.buffer().bounds();
            view.buffer().text(&start, &end, true).to_string()
        })
        .unwrap_or_default()
}
