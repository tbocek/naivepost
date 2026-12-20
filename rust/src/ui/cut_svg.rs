//! F3.5 ▨ Image (an SVG drawing or a raster picture) by hand — the page half of the flow.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::fx_record;
use crate::fx_svg;
use crate::fx_text;
use crate::fx_zoom;
use crate::ui::cut_form_drawer::Drawer;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{log_line, trim_seconds, zoom_field_row};
use crate::ui::{cut_form_buttons, cut_form_live, widgets};

const DRAWER: Drawer<fx_svg::Form> = Drawer::new("svg", |page| &page.svg_form);

pub fn press_svg_item(window: &adw::ApplicationWindow) -> String {
    let line = cut_form_buttons::known_line();
    match fx_svg::press(line) {
        fx_svg::Press::Refused(reason) => {
            close_svg_form(window);
            log_line(reason);
            reason.to_string()
        }
        fx_svg::Press::OpenChooser => {
            let dir = crate::layout::open_assets_dir();
            open_svg_chooser(window, fx_svg::CHOOSE_TITLE, &dir, fx_svg::CHOOSE_FILTER);
            let said = format!("{} \u{2014} choose the drawing", fx_svg::CHOOSE_TITLE);
            log_line(&said);
            said
        }
    }
}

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
    // §A.5: a drawing or a raster picture.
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
        widgets::say(&win, &said);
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
            // The camera stays up (§A.5: a drawing is measured against the OUTPUT frame); only ⊕ Zoom steps it aside.
            request_svg_raster(&name);
            // A raster already on disk is ready as the ask returns, so an open form gets its picture now.
            paint_svg_raster(window, &name);
            if svg_form_open().is_some() && DRAWER.owned_by(window) {
                show_svg_file(window, &name);
                let said = land_svg_form(window);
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
                    // Only when the form shows THIS file: a copy landing for another record must not paint over it.
                    if svg_form_open().is_some()
                        && svg_chosen_file().as_deref() == Some(path.as_str())
                    {
                        paint_svg_raster(&window, &path);
                    }
                    crate::ui::cut_preview_frame::repaint(&window);
                }
            }
        },
    );
}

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
            // §A.5: said ONCE per file, since a broken drawing is asked about on every preview frame.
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

/// F3.5 S5: this drawing's preview copy; `None` when there is none yet or its making failed. Starts no job.
pub fn raster_of(path: &str) -> Option<std::path::PathBuf> {
    CUT_PAGE.with(
        |CutPage {
             svg_rasters: cell, ..
         }| cell.borrow().raster_of(path),
    )
}

/// Asked without taking on the job.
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
    // The arm carries the file; the record's `src` is that same string.
    let Some(file) = svg_chosen_file().filter(|f| !f.trim().is_empty()) else {
        log_line(fx_svg::NO_FILE);
        return fx_svg::NO_FILE.to_string();
    };
    let line = cut_form_buttons::known_line();
    let sel = cut_form_buttons::marked_band();
    match fx_svg::place(choice, &file, line, sel, source) {
        Some(fx) => {
            show_svg_form(window, &fx);
            // The box drawn with a file in hand IS the first answer; later answers rewrite it in place.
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

/// `from`/`to` are preview-panel positions, mapped onto the picture as a zoom's or caption's box is.
pub fn svg_drag_ended(window: &adw::ApplicationWindow, from: (f64, f64), to: (f64, f64)) -> String {
    let (from, to, picture) = crate::ui::cut_preview_frame::drag_on_picture(window, from, to);
    svg_drag_ended_with_source(window, from, to, picture)
}

/// F3.5 / F3.8 S3: a drawing's box moved or sized. With its form open it lands as the form's answer; a box that
/// moved nowhere writes nothing.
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
    if let Some(mut form) = svg_form_open().filter(|_| aimed && DRAWER.owned_by(window)) {
        let (cx, cy) = record.centre();
        form.on = fx_text::Box_ {
            cx,
            cy,
            wf: record.wf.unwrap_or(form.on.wf),
            hf: record.hf.unwrap_or(form.on.hf),
        };
        DRAWER.set(Some(form));
        let _ = land_svg_form(window);
        return;
    }
    edited.fx[index] = record.clone();
    crate::ui::window::record_edit(window, &edited);
    crate::ui::refresh_effects_lane(window);
}

/// Also used by the disarm path, so a form cannot outlive the entry that opened it.
pub(crate) fn close_svg_form(window: &adw::ApplicationWindow) {
    DRAWER.close(window);
}

/// F3.5 S4: "Image at m:ss" — the fields in [`fx_svg::FORM_FIELDS`]'s order, appended LAST in one pass.
pub(crate) fn show_svg_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    let Some(holder) = DRAWER.emptied(window) else {
        return;
    };

    // File row is a picker: the base name plus Choose… (§F3.4 "file + Choose…").
    let file_value = gtk::Label::new(Some(&fx_svg::base(&fx.src)));
    file_value.set_xalign(0.0);
    file_value.set_tooltip_text(Some(&fx.src));
    file_value.set_widget_name("svg-field-file");
    let choose = gtk::Button::with_label(fx_svg::CHOOSE_BUTTON);
    choose.set_widget_name("svg-choose-button");
    let file_row = widgets::keyed(fx_svg::FORM_FIELDS[0], &file_value);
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

    // The drawing's 512 px preview raster shown as a picture (§F3.5), with the cache's sentence underneath.
    let raster = gtk::Picture::new();
    raster.set_widget_name("svg-preview-raster");
    raster.set_content_fit(gtk::ContentFit::Contain);
    // 200 x 150 fits the ~240 px form column without pushing the note off; `Contain` keeps the raster's shape.
    raster.set_size_request(200, 150);
    raster.set_margin_top(4);
    raster.set_margin_bottom(4);
    if !fx.src.trim().is_empty() {
        request_svg_raster(&fx.src);
    }
    paint_svg_raster_in(&raster, &fx.src);

    let raster_note = gtk::Label::new(Some(&svg_raster_note(&fx.src)));
    raster_note.set_xalign(0.0);
    raster_note.add_css_class("dim-label");
    raster_note.set_wrap(true);
    raster_note.set_widget_name("svg-preview-raster-note");

    holder.append(&DRAWER.heading(&fx_svg::form_title(fx.t)));
    holder.append(&file_row);
    holder.append(&length);
    holder.append(&fade_in);
    holder.append(&fade_out);
    holder.append(&DRAWER.fixed_curve(fx_svg::FORM_FIELDS[4]));
    holder.append(&raster);
    holder.append(&raster_note);
    holder.append(&DRAWER.note());
    // A drawing chosen for an earlier box must not replace the file of the record this form was opened on.
    if !fx.src.trim().is_empty() {
        set_svg_file(Some(fx.src.clone()));
    }
    choose.connect_clicked({
        let win = window.clone();
        move |_| {
            let said = press_svg_choose(&win);
            widgets::say(&win, &said);
        }
    });
    DRAWER.shown(window, &holder, svg_form_of(fx), land_svg_form);
}

pub fn paint_svg_raster(window: &adw::ApplicationWindow, path: &str) {
    let Some(picture) = widgets::find::<gtk::Picture>(window, "svg-preview-raster") else {
        return;
    };
    paint_svg_raster_in(&picture, path);
}

/// Against the widget itself, so the row being built gets its picture before it can be looked up by name.
fn paint_svg_raster_in(picture: &gtk::Picture, path: &str) {
    let texture = raster_of(path)
        .and_then(|file| gtk::gdk_pixbuf::Pixbuf::from_file(&file).ok())
        .map(|pixbuf| gtk::gdk::Texture::for_pixbuf(&pixbuf));
    match texture {
        Some(texture) => picture.set_paintable(Some(&texture)),
        None => picture.set_paintable(None::<&gtk::gdk::Paintable>),
    }
}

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

/// F3.5: waiting for a click or a drag on the preview.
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

fn show_svg_file(window: &adw::ApplicationWindow, file: &str) {
    if let Some(label) = widgets::find::<gtk::Label>(window, "svg-field-file") {
        label.set_text(&fx_svg::base(file));
        label.set_tooltip_text(Some(file));
    }
}

pub fn release_svg_arm_only() {
    set_svg_armed(false);
    set_svg_file(None);
}

pub fn svg_chosen_file() -> Option<String> {
    CUT_PAGE.with(|CutPage { svg_file: cell, .. }| cell.borrow().clone())
}

fn set_svg_file(file: Option<String>) {
    CUT_PAGE.with(|CutPage { svg_file: cell, .. }| *cell.borrow_mut() = file);
}

/// F3.5 S4: `None` is no form open, which also hides the holder.
pub fn svg_form_open() -> Option<fx_svg::Form> {
    DRAWER.open()
}

/// F3.5 S4: one answer, through [`fx_svg::apply`] and [`cut_form_live::land`]. A refusal keeps the form OPEN.
pub fn land_svg_form(window: &adw::ApplicationWindow) -> String {
    let stored = match DRAWER.answering(
        window,
        "no drawing form on this page \u{2014} pick a drawing first",
        "no image form open \u{2014} press \u{25a8} Image first",
    ) {
        Ok(stored) => stored,
        Err(said) => return said,
    };
    // The file row changes only by Choose…, never by typing, so the stored file stands.
    let form = fx_svg::Form {
        t: stored.t,
        dur: DRAWER.number("svg-field-length", stored.dur),
        trans: DRAWER.number("svg-field-fade-in", stored.trans),
        tout: DRAWER.number("svg-field-fade-out", stored.tout),
        curve: stored.curve.clone(),
        file: svg_chosen_file().unwrap_or(stored.file.clone()),
        on: stored.on,
        fill: stored.fill,
    };
    DRAWER.set(Some(form.clone()));
    let applied = fx_svg::apply(&form);
    let placed = applied.is_ok();
    let said = DRAWER.answer(window, applied, |_| {
        fx_record::recorded_status(cut::EffectKind::Svg)
    });
    if placed {
        set_svg_armed(false);
    }
    said
}

/// F3.5 S4: swap the drawing WITHOUT losing the box or the seconds; same door as the chooser.
pub fn press_svg_choose(window: &adw::ApplicationWindow) -> String {
    let dir = crate::layout::open_assets_dir();
    open_svg_chooser(window, fx_svg::CHOOSE_TITLE, &dir, fx_svg::CHOOSE_FILTER);
    let said = format!(
        "{} \u{2014} the new drawing lands in the box already drawn",
        fx_svg::CHOOSE_TITLE
    );
    log_line(&said);
    said
}

/// F3.5: Esc releases the arm or closes the form; `None` when this window holds neither, so the key travels on.
pub fn press_svg_esc(window: &adw::ApplicationWindow) -> Option<String> {
    if let Some(said) = DRAWER.esc(window) {
        set_svg_armed(false);
        return Some(said);
    }
    if svg_armed() && DRAWER.owned_by(window) {
        set_svg_armed(false);
        return Some("drawing released \u{2014} no box was drawn".to_string());
    }
    None
}

pub(crate) fn wire_svg_esc(window: &adw::ApplicationWindow) {
    cut_form_buttons::wire_esc(window, press_svg_esc);
}
