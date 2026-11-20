//! F3.5 ▨ Image (an SVG drawing or a raster picture) by hand — the page half of the flow.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::fx_record;
use crate::fx_svg;
use crate::fx_text;
use crate::fx_zoom;
use crate::shell::Page;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{
    find_status, find_widget_by_name, line_step_button, log_line, trim_seconds, zoom_field_row,
};
use crate::ui::{cut_form_buttons, cut_form_frame, cut_form_live};

pub fn press_svg_item(window: &adw::ApplicationWindow) -> String {
    let line = cut_form_buttons::known_line();
    match fx_svg::press(line) {
        fx_svg::Press::Refused(reason) => {
            close_svg_form(window);
            log_line(reason);
            reason.to_string()
        }
        fx_svg::Press::OpenChooser => {
            let root = std::env::current_dir().unwrap_or_default();
            let dir = crate::layout::assets_dir(&root);
            open_svg_chooser(window, fx_svg::CHOOSE_TITLE, &dir, fx_svg::CHOOSE_FILTER);
            let said = format!("{} \u{2014} choose the drawing", fx_svg::CHOOSE_TITLE);
            log_line(&said);
            said
        }
    }
}

/// How many drawing choosers have been raised. A test's look; the program never asks.
pub fn svg_chooser_asks_for_test() -> usize {
    CUT_PAGE.with(|page| page.svg_chooser_asks.get())
}

#[expect(
    deprecated,
    reason = "the 4.10 replacement cannot offer a filtered native chooser"
)]
fn open_svg_chooser(
    window: &adw::ApplicationWindow,
    title: &str,
    dir: &std::path::Path,
    filter_name: &str,
) {
    CUT_PAGE.with(
        |CutPage {
             svg_chooser_asks: asks,
             ..
         }| asks.set(asks.get() + 1),
    );
    let chooser = gtk::FileChooserNative::builder()
        .title(title)
        .modal(true)
        .action(gtk::FileChooserAction::Open)
        .build();
    let _ = chooser.set_current_folder(Some(&gio::File::for_path(dir)));
    let filter = gtk::FileFilter::new();
    // §A.5: a drawing or a raster picture (2026-11-19: ▨ Image; the prototype's filter took `.svg` alone).
    filter.set_name(Some(filter_name));
    // By suffix, so `LOGO.PNG` is offered as `logo.png` is.
    for ext in fx_svg::CHOOSE_PATTERNS {
        filter.add_suffix(ext);
    }
    chooser.add_filter(&filter);
    let win = window.clone();
    chooser.connect_response(move |chooser, response| {
        let picked: Option<String> = if response == gtk::ResponseType::Accept {
            chooser
                .file()
                .as_ref()
                .and_then(|f| f.path())
                .map(|p| p.to_string_lossy().to_string())
        } else {
            None
        };
        let said = svg_chosen(&win, picked.as_deref());
        if let Some(status_line) = find_status(win.upcast_ref()) {
            status_line.set_text(&said);
        }
    });
    crate::ui::chooser_hold::show(&chooser);
}

pub fn svg_chosen(window: &adw::ApplicationWindow, file: Option<&str>) -> String {
    match fx_svg::chose(file) {
        fx_svg::Chose::Refused(reason) => {
            log_line(reason);
            reason.to_string()
        }
        fx_svg::Chose::Armed(name) => {
            set_svg_armed(true);
            set_svg_file(Some(name.clone()));
            // THE CAMERA STAYS UP. `fx_svg::camera_layer_stays_up()` is true (§A.5: a drawing is a text with ink,
            // measured against the OUTPUT frame), so NO svg path calls `set_camera_layer_down` — stepping the
            // camera aside would move the ground the box is being drawn on. That call belongs to ⊕ Zoom alone.
            request_svg_raster(&name);
            // A raster that came back from disk (the file was seen before) is ready the instant the ask returns, so
            // a form already open gets its picture now rather than on the next redraw.
            paint_svg_raster(window, &name);
            if svg_form_open().is_some() && svg_form_owner(window) {
                // Choose… from an open form: the new drawing goes into the box already drawn, at once.
                show_svg_file(window, &name);
                let said = land_svg_form(window);
                // A chosen file arms, as it always has: the next box drawn on the picture is a new drawing.
                set_svg_armed(true);
                return said;
            }
            let marked = cut_form_buttons::marked_band();
            let said = fx_svg::arm_words(&name, marked);
            log_line(&said);
            said
        }
    }
}

pub fn request_svg_raster(path: &str) {
    let slot = CUT_PAGE.with(
        |CutPage {
             svg_rasters: cell, ..
         }| cell.borrow_mut().request(path),
    );
    if slot != fx_svg::Slot::NeedsRaster {
        return;
    }
    let paths = crate::settings::from_environment();
    let program = match &paths {
        Some(paths) => crate::audio_task::ffmpeg_program(paths),
        None => crate::run_stages::FFMPEG.to_string(),
    };
    let dir = raster_dir();
    // A raster already on disk (the file was seen before) is a stat away, so it is ready at once, no worker.
    if let Some(on_disk) = dir
        .as_ref()
        .map(|dir| dir.join(fx_svg::raster_file_name(path)))
        .filter(|out| out.exists())
    {
        settle_raster(path, Ok(on_disk));
        return;
    }
    let file = path.to_string();
    crate::ui::background::run(
        "svg-raster",
        move || {
            let dir = dir.ok_or_else(|| "no project folder to keep the raster in".to_string())?;
            crate::ui::cut_svg_raster::make(&program, &file, &dir, &|line| log_line(line))
        },
        {
            let path = path.to_string();
            move |made| {
                settle_raster(&path, made);
                if let Some(window) = crate::ui::window::built_window() {
                    // Into the form only when the form shows THIS file: a copy landing for another record (an
                    // Insert's picture, a loaded project's) painted itself over the open form's own picture.
                    if svg_form_open().is_some()
                        && svg_chosen_file().as_deref() == Some(path.as_str())
                    {
                        paint_svg_raster(&window, &path);
                    }
                    // The preview paints the copy too: an overlay on the picture gets its ink as it lands.
                    crate::ui::cut_preview_frame::repaint(&window);
                }
            }
        },
    );
}

/// The raster's answer into the per-file cache, said once.
fn settle_raster(path: &str, made: Result<std::path::PathBuf, String>) {
    match made {
        Ok(file) => {
            CUT_PAGE.with(
                |CutPage {
                     svg_rasters: cell, ..
                 }| cell.borrow_mut().done_with(path, &file),
            );
            log_line(&format!(
                "preview raster ready: {} ({} px)",
                fx_svg::base(path),
                fx_svg::PREVIEW_RASTER_PX as i32
            ));
        }
        Err(reason) => {
            // §A.5: said ONCE per file, in the spec's own words, because a broken drawing is asked about on every
            // frame the preview draws. A repeat gets `None` and stays quiet.
            let line = CUT_PAGE.with(
                |CutPage {
                     svg_rasters: cell, ..
                 }| cell.borrow_mut().failure_line(path, &reason),
            );
            if let Some(line) = line {
                log_line(&line);
            }
        }
    }
}

pub fn raster_dir() -> Option<std::path::PathBuf> {
    crate::ui::window::narrate_session_tree().map(|tree| tree.svg_raster_dir())
}

/// F3.5 S5: where this drawing's preview copy is, `None` when there is none yet (or its making failed). Read-only,
/// so the form's picture and the preview's painter can ask without taking on a raster job themselves.
pub fn raster_of(path: &str) -> Option<std::path::PathBuf> {
    CUT_PAGE.with(
        |CutPage {
             svg_rasters: cell, ..
         }| cell.borrow().raster_of(path),
    )
}

/// Where this file's raster stands, asked without taking on the job (a note that asked `request` marked the file
/// busy and started nothing, so its raster was never made).
pub fn svg_raster_state(path: &str) -> fx_svg::Slot {
    CUT_PAGE.with(
        |CutPage {
             svg_rasters: cell, ..
         }| cell.borrow().state(path),
    )
}

pub fn svg_drag_ended_with_source(
    window: &adw::ApplicationWindow,
    from: (f64, f64),
    to: (f64, f64),
    source: (f64, f64),
) -> String {
    let choice = fx_text::drag_choice(from, to);
    // The file must already be chosen — the arm carries it, and the record's `src` is that same string.
    let Some(file) = svg_chosen_file().filter(|f| !f.trim().is_empty()) else {
        log_line(fx_svg::NO_FILE);
        return fx_svg::NO_FILE.to_string();
    };
    let line = cut_form_buttons::known_line();
    let sel = cut_form_buttons::marked_band();
    match fx_svg::place(choice, &file, line, sel, source) {
        Some(fx) => {
            show_svg_form(window, &fx);
            // The box drawn with a file in hand IS the first answer: the drawing lands on the picture now, and the
            // form's later answers rewrite it in place.
            let _ = land_svg_form(window);
            format!(
                "{} \u{2014} the drawing is on the picture; the form changes it as you type",
                fx_svg::form_title(fx.t)
            )
        }
        None => {
            log_line(fx_svg::NO_LINE);
            fx_svg::NO_LINE.to_string()
        }
    }
}

/// The gesture's door: `from`/`to` are pointer positions on the preview panel, mapped onto the picture
/// ([`crate::ui::cut_preview_frame::drag_on_picture`]) exactly as a zoom's or a caption's box is.
pub fn svg_drag_ended(window: &adw::ApplicationWindow, from: (f64, f64), to: (f64, f64)) -> String {
    let (from, to, picture) = crate::ui::cut_preview_frame::drag_on_picture(window, from, to);
    svg_drag_ended_with_source(window, from, to, picture)
}

/// F3.5 / F3.8 S3: a drawing's box moved or sized on the preview. With the drawing form open on that record the new
/// box is the form's answer and lands through its door ([`land_svg_form`], the visit's one ↶, the form holding the
/// box); with none, the gesture is a step of its own. A box that moved nowhere writes nothing.
pub(crate) fn write_svg_record(window: &adw::ApplicationWindow, index: usize, record: &cut::Fx) {
    let mut edited = crate::ui::window_preview::newest_review_cut();
    let Some(was) = edited.fx.get(index).cloned() else {
        return;
    };
    if was == *record {
        return;
    }
    let aimed = cut_form_live::target()
        .filter(|target| target.kind == "svg")
        .and_then(|target| target.record)
        .is_some_and(|aimed| aimed == was);
    if let Some(mut form) = svg_form_open().filter(|_| aimed && svg_form_owner(window)) {
        let (cx, cy) = record.centre();
        form.on = fx_text::Box_ {
            cx,
            cy,
            wf: record.wf.unwrap_or(form.on.wf),
            hf: record.hf.unwrap_or(form.on.hf),
        };
        set_svg_form(Some(form));
        let _ = land_svg_form(window);
        return;
    }
    edited.fx[index] = record.clone();
    crate::ui::window::record_edit(window, &edited);
    crate::ui::refresh_effects_lane(window);
}

fn cut_svg_form_name() -> String {
    format!("svg-form-{}", Page::Cut.label())
}

/// Resolve THIS window's svg-form holder through its own content, so a closed window's surviving tree cannot
/// answer for a live one.
fn svg_form_box_raw(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    find_widget_by_name(&content, &cut_svg_form_name())?
        .downcast::<gtk::Box>()
        .ok()
}

/// Hide and empty the drawing form. Used by the disarm path too, so a form left open from an earlier press
/// cannot sit on screen after the entry that opened it has been released.
pub(crate) fn close_svg_form(window: &adw::ApplicationWindow) {
    cut_form_live::end("svg");
    set_svg_form(None);
    if let Some(holder) = svg_form_box_raw(window) {
        holder.set_visible(false);
    }
    // The form is gone, so the pinned heading goes with it and the readings come back (as the zoom's does).
    crate::ui::cut_form_frame::set_pinned(
        window,
        crate::ui::cut_form_frame::open_form_title().as_deref(),
    );
}

/// F3.5 S4: draw the form "Image at m:ss" — the five fields in [`fx_svg::FORM_FIELDS`]'s order, with Choose… and the
/// note at the foot. Built into locals and appended LAST in one pass, as `show_text_form` does.
pub(crate) fn show_svg_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    // Hidden FIRST, before anything is touched: while invisible its children cannot read as "already parented
    // here" to a later pass, and the clear below then removes exactly what this holder owns.
    let Some(holder) = svg_form_box_raw(window) else {
        return;
    };
    holder.set_visible(false);
    cut_form_frame::clear_children(&holder);
    CUT_PAGE.with(
        |CutPage {
             last_svg_window: cell,
             ..
         }| *cell.borrow_mut() = Some(window.clone()),
    );

    let heading = gtk::Label::new(Some(&fx_svg::form_title(fx.t)));
    heading.set_xalign(0.0);
    heading.add_css_class("title-4");
    heading.set_widget_name("svg-heading");

    // File row: a PICKER, not a plain value. A drawing is the only effect whose form can change what it is made
    // of, so its first row shows the base name and offers Choose… beside it (§F3.4's "file + Choose…").
    let file_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let file_key = gtk::Label::new(Some(fx_svg::FORM_FIELDS[0]));
    file_key.set_xalign(0.0);
    let file_value = gtk::Label::new(Some(&fx_svg::base(&fx.src)));
    file_value.set_xalign(0.0);
    file_value.set_tooltip_text(Some(&fx.src));
    file_value.set_widget_name("svg-field-file");
    let choose = gtk::Button::with_label(fx_svg::CHOOSE_BUTTON);
    choose.set_widget_name("svg-choose-button");
    file_row.append(&file_key);
    file_row.append(&file_value);
    file_row.append(&choose);

    let length = zoom_field_row(
        fx_svg::FORM_FIELDS[1],
        "how long the drawing stays on screen",
        "svg-field-length",
        &trim_seconds(fx.dur),
    );
    let fade_in = zoom_field_row(
        fx_svg::FORM_FIELDS[2],
        fx_text::FADES_HELP,
        "svg-field-fade-in",
        &trim_seconds(fx.trans),
    );
    let fade_out = zoom_field_row(
        fx_svg::FORM_FIELDS[3],
        fx_text::FADES_HELP,
        "svg-field-fade-out",
        &trim_seconds(fx.tout),
    );

    let curve_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let curve_key = gtk::Label::new(Some(fx_svg::FORM_FIELDS[4]));
    curve_key.set_xalign(0.0);
    let curve_value = gtk::Label::new(Some(fx_zoom::CURVE_CHOICES[0]));
    curve_value.set_xalign(0.0);
    curve_value.set_tooltip_text(Some(fx_zoom::CURVE_HELP));
    curve_value.set_widget_name("svg-field-curve");
    curve_row.append(&curve_key);
    curve_row.append(&curve_value);

    // The preview raster row: the drawing's own 512 px copy, shown as a PICTURE (§F3.5's form line says "preview
    // raster 512 px", and a picture is what that asks for), with the cache's sentence beside it underneath.
    // // effects.previewRasterPx (512, transparent, cached per file).
    let raster = gtk::Picture::new();
    raster.set_widget_name("svg-preview-raster");
    raster.set_content_fit(gtk::ContentFit::Contain);
    // 200 x 150: the form column is about 240 px wide and this row sits between the Curve row and the buttons, so
    // a square-ish box at two thirds of the column shows a card or a badge without pushing the note off the
    // shot. `Contain` keeps the raster's own shape inside it, which is the same bargain §S5 makes on the video.
    raster.set_size_request(200, 150);
    raster.set_margin_top(4);
    raster.set_margin_bottom(4);
    // A form opened on a placed record (a loaded project, a click on its bar) asks for the copy as a chosen file does.
    if !fx.src.trim().is_empty() {
        request_svg_raster(&fx.src);
    }
    paint_svg_raster_in(&raster, &fx.src);

    let raster_note = gtk::Label::new(Some(&svg_raster_note(&fx.src)));
    raster_note.set_xalign(0.0);
    raster_note.add_css_class("dim-label");
    raster_note.set_wrap(true);
    raster_note.set_widget_name("svg-preview-raster-note");

    // No Apply and no Cancel (F3.8 S5): every answer lands as it is given, and ↶ Undo is the way back.
    let footer = super::cut_form_buttons::form_note("svg");

    holder.append(&heading);
    holder.append(&file_row);
    holder.append(&length);
    holder.append(&fade_in);
    holder.append(&fade_out);
    holder.append(&curve_row);
    holder.append(&raster);
    holder.append(&raster_note);
    holder.append(&footer);
    holder.set_visible(true);
    // Stored only now that the widgets exist and belong to THIS window: `svg_form_open()` then always means
    // "there is a form on screen behind it", never "a value was parked somewhere".
    set_svg_form(Some(svg_form_of(fx)));
    // The file the form shows is the one its answers write: a drawing chosen for an earlier box must not replace
    // the file of the record this form was opened on.
    if !fx.src.trim().is_empty() {
        set_svg_file(Some(fx.src.clone()));
    }
    cut_form_live::begin(window, "svg");
    // Wired after the widgets are in the tree, so the lookup by name finds them.
    wire_svg_buttons(window);
}

/// Put this drawing's raster on the form's picture row, if there is one.
pub fn paint_svg_raster(window: &adw::ApplicationWindow, path: &str) {
    let Some(picture) = find_widget_by_name(window.upcast_ref(), "svg-preview-raster")
        .and_then(|w| w.downcast::<gtk::Picture>().ok())
    else {
        return;
    };
    paint_svg_raster_in(&picture, path);
}

/// The same, against the widget itself — so the freshly built row gets its picture during `show_svg_form`, before
/// anyone could look it up by name.
fn paint_svg_raster_in(picture: &gtk::Picture, path: &str) {
    let texture = raster_of(path)
        .and_then(|file| gtk::gdk_pixbuf::Pixbuf::from_file(&file).ok())
        .map(|pixbuf| gtk::gdk::Texture::for_pixbuf(&pixbuf));
    match texture {
        Some(texture) => picture.set_paintable(Some(&texture)),
        None => picture.set_paintable(None::<&gtk::gdk::Paintable>),
    }
}

/// The raster row's sentence: the size, and what the per-file cache says about this file right now.
fn svg_raster_note(path: &str) -> String {
    let state = match svg_raster_state(path) {
        fx_svg::Slot::Ready => "ready",
        fx_svg::Slot::Busy => "being made",
        fx_svg::Slot::Failed => "failed once, left alone",
        fx_svg::Slot::NeedsRaster => "not made yet",
    };
    format!(
        "preview raster {} px, {} \u{2014} one per file",
        fx_svg::PREVIEW_RASTER_PX as i32,
        state
    )
}

/// Snapshot the landed Fx into the form's shape, so an answer reads the same values the widgets show.
fn svg_form_of(fx: &cut::Fx) -> fx_svg::Form {
    fx_svg::Form {
        t: fx.t,
        dur: fx.dur,
        trans: fx.trans,
        tout: fx.tout,
        curve: fx_zoom::CURVE_CHOICES[0].to_string(),
        file: fx.src.clone(),
        on: fx_text::Box_ {
            cx: fx.cx.unwrap_or(fx_svg::MIDDLE.cx),
            cy: fx.cy.unwrap_or(fx_svg::MIDDLE.cy),
            wf: fx.wf.unwrap_or(fx_svg::MIDDLE.wf),
            hf: fx.hf.unwrap_or(fx_svg::MIDDLE.hf),
        },
        fill: fx.fill,
    }
}

/// F3.5: whether ▨ Image is armed right now — waiting for a click or a drag on the preview.
pub fn svg_armed() -> bool {
    CUT_PAGE.with(
        |CutPage {
             svg_armed: cell, ..
         }| cell.get(),
    )
}

fn set_svg_armed(armed: bool) {
    CUT_PAGE.with(
        |CutPage {
             svg_armed: cell, ..
         }| cell.set(armed),
    );
}

/// Replace the carried drawing without touching the arm or the open form -- what Choose… ends up doing once the
/// chooser answers and the box has already been drawn.
pub fn swap_svg_file(window: &adw::ApplicationWindow, file: &str) {
    set_svg_file(Some(file.to_string()));
    // A form already open must show the drawing its file row now names, so the raster is asked for here too and the
    // picture pushed in if it arrived (S5's `cached per file` means a re-chosen logo is instant).
    request_svg_raster(file);
    paint_svg_raster(window, file);
    if svg_form_open().is_some() && svg_form_owner(window) {
        show_svg_file(window, file);
        let _ = land_svg_form(window);
    }
}

/// The form's file row names the drawing its answers now write.
fn show_svg_file(window: &adw::ApplicationWindow, file: &str) {
    if let Some(label) = find_widget_by_name(window.upcast_ref(), "svg-field-file")
        .and_then(|w| w.downcast::<gtk::Label>().ok())
    {
        label.set_text(&fx_svg::base(file));
        label.set_tooltip_text(Some(file));
    }
}

pub fn release_svg_arm_only() {
    set_svg_armed(false);
    set_svg_file(None);
}

/// The drawing the chooser handed over, which the arm sentence and the record's `src` both use.
pub fn svg_chosen_file() -> Option<String> {
    CUT_PAGE.with(|CutPage { svg_file: cell, .. }| cell.borrow().clone())
}

fn set_svg_file(file: Option<String>) {
    CUT_PAGE.with(|CutPage { svg_file: cell, .. }| *cell.borrow_mut() = file);
}

/// F3.5 S4: the drawing form open on the page, as its latest answer left it. `None` is no form open, which is also what hides
/// the holder — one slot answers both questions so they cannot disagree.
pub fn svg_form_open() -> Option<fx_svg::Form> {
    CUT_PAGE.with(|CutPage { svg_form: cell, .. }| cell.borrow().clone())
}

fn set_svg_form(form: Option<fx_svg::Form>) {
    CUT_PAGE.with(|CutPage { svg_form: cell, .. }| *cell.borrow_mut() = form);
}

/// Does THIS window own the live drawing form? Two windows both holding one would put an answer's write
/// into whichever tree the reader reached first.
fn svg_form_owner(window: &adw::ApplicationWindow) -> bool {
    CUT_PAGE.with(
        |CutPage {
             last_svg_window: cell,
             ..
         }| cut_form_buttons::owns_form(&cell.borrow(), window),
    )
}

/// Read a named Entry out of THIS window's tree, through the window that owns the form.
fn svg_entry(name: &str) -> Option<gtk::Entry> {
    CUT_PAGE.with(
        |CutPage {
             last_svg_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
        },
    )
}

/// F3.5 S4: one answer. Reads the fields back into an [`fx_svg::Form`] and hands them to [`fx_svg::apply`], which
/// decides whether there is a file at all and shares the fades, then lands the drawing through
/// [`cut_form_live::land`] — in place, or as the new record. A refusal keeps the form OPEN and says why in it.
pub fn land_svg_form(window: &adw::ApplicationWindow) -> String {
    if !svg_form_owner(window) {
        return "no drawing form on this page \u{2014} pick a drawing first".to_string();
    }
    let Some(stored) = svg_form_open() else {
        return "no image form open \u{2014} press \u{25a8} Image first".to_string();
    };
    let read = |name: &str, keep: f64| -> f64 {
        svg_entry(name)
            .map(|entry| entry.text().trim().to_string())
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(keep)
    };
    // The file row is a Label + Choose…, not an Entry: it changes by choosing, never by typing. So the stored
    // file stands unless a Choose… since the box landed replaced it.
    let form = fx_svg::Form {
        t: stored.t,
        dur: read("svg-field-length", stored.dur),
        trans: read("svg-field-fade-in", stored.trans),
        tout: read("svg-field-fade-out", stored.tout),
        curve: stored.curve.clone(),
        file: svg_chosen_file().unwrap_or(stored.file.clone()),
        on: stored.on,
        fill: stored.fill,
    };
    set_svg_form(Some(form.clone()));
    match fx_svg::apply(&form) {
        Ok(fx) => {
            let said = fx_record::recorded_status(cut::EffectKind::Svg);
            cut_form_live::land(window, "svg", fx, &said);
            // The box is on the picture now; the arm has done its work (as Apply took it down).
            set_svg_armed(false);
            said
        }
        Err(reason) => {
            cut_form_live::refuse(window, "svg", &reason);
            reason
        }
    }
}

/// F3.5 S4 (`+ Choose…`): swap the drawing WITHOUT losing the box or the seconds. Same door the chooser answers
/// through, so "a file was picked" is one code path whether it came from the row or from the form.
pub fn press_svg_choose(window: &adw::ApplicationWindow) -> String {
    let root = std::env::current_dir().unwrap_or_default();
    let dir = crate::layout::assets_dir(&root);
    open_svg_chooser(window, fx_svg::CHOOSE_TITLE, &dir, fx_svg::CHOOSE_FILTER);
    let said = format!(
        "{} \u{2014} the new drawing lands in the box already drawn",
        fx_svg::CHOOSE_TITLE
    );
    log_line(&said);
    said
}

/// F3.5: Esc releases the arm or closes an open drawing form (the drawing stays as last written), and claims no
/// other key. Returns `None` when this window holds neither, so the key travels on to whatever else is listening.
pub fn press_svg_esc(window: &adw::ApplicationWindow) -> Option<String> {
    if svg_form_open().is_some() && svg_form_owner(window) {
        let said = cut_form_live::closed_words("svg");
        close_svg_form(window);
        set_svg_armed(false);
        return Some(said);
    }
    if svg_armed() && svg_form_owner(window) {
        set_svg_armed(false);
        return Some("drawing released \u{2014} no box was drawn".to_string());
    }
    None
}

/// Wire the drawing form: Choose… by name, and the three numbers landing after their pause (F3.8 S5).
fn wire_svg_buttons(window: &adw::ApplicationWindow) {
    if let Some(button) = line_step_button(window, "svg-choose-button") {
        let win = window.clone();
        button.connect_clicked(move |_| {
            let said = press_svg_choose(&win);
            if let Some(status_line) = find_status(win.upcast_ref()) {
                status_line.set_text(&said);
            }
        });
    }
    cut_form_buttons::wire_live_fields(window, "svg", |win| {
        let _ = land_svg_form(win);
    });
}

/// Esc releases the drawing arm / form, wired after `set_content` like every other control. Claims Escape only
/// when this window owns something to release; otherwise the key travels on.
pub(crate) fn wire_svg_esc(window: &adw::ApplicationWindow) {
    cut_form_buttons::wire_esc(window, press_svg_esc);
}
