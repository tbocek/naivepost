//! F2.12 Insert, the form's half: its holder, the drawing of the form and its live answers. The form is live
//! through [`crate::ui::cut_form_live`]: no "Insert it", no Cancel; ✕ and Esc keep the insert as last written.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut_cards;
use crate::cut_insert;
use crate::cut_select;
use crate::startup;
pub use crate::ui::cut_folds::save_folds as save_insert_cut;
use crate::ui::cut_form_frame;
use crate::ui::cut_form_live::{self, INSERT};
use crate::ui::window as ui;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub(crate) fn insert_form_box(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    ui::find_widget_by_name(window.upcast_ref(), "insert-form")?
        .downcast::<gtk::Box>()
        .ok()
}

/// Whether `window` drew the insert form now standing: its holder shown and filled.
pub fn form_drawn(window: &adw::ApplicationWindow) -> bool {
    insert_form_box(window)
        .is_some_and(|holder| holder.get_visible() && holder.observe_children().n_items() > 0)
}

/// What the open form stands for; held per window because two windows may each have an insert form open.
#[derive(Debug, Clone)]
pub(crate) struct InsertOpen {
    pub(crate) path: String,
    pub(crate) at: f64,
    /// The length the form last landed: what Seconds keeps while its text is not a number.
    pub(crate) seconds: f64,
    pub(crate) fields: Vec<cut_insert::Field>,
    pub(crate) still: Option<crate::still_image::Still>,
}

fn open_state() -> Option<InsertOpen> {
    WINDOW_PAGE.with(
        |WindowPage {
             insert_open: cell, ..
         }| cell.borrow().clone(),
    )
}

fn set_open_state(open: Option<InsertOpen>) {
    WINDOW_PAGE.with(
        |WindowPage {
             insert_open: cell, ..
         }| *cell.borrow_mut() = open,
    );
}

pub fn insert_open() -> Option<(String, f64, f64)> {
    open_state().map(|open| (open.path, open.at, open.seconds))
}

const NO_FORM: &str = "no insert form is open \u{2014} press Insert and choose a file first";

/// F2.12 S4: draw the form from a [`cut_insert::FormPlan`]; nothing is landed here (the caller lands or aims it).
pub(crate) fn show_insert_form(
    window: &adw::ApplicationWindow,
    plan: &cut_insert::FormPlan,
    path: &str,
    at: f64,
    fields: Vec<cut_insert::Field>,
    still: Option<crate::still_image::Still>,
    silent: bool,
) {
    let Some(holder) = insert_form_box(window) else {
        return;
    };
    cut_form_frame::clear_children(&holder);

    let heading = gtk::Label::new(Some(&format!(
        "{} at {}",
        cut_insert::base_name(path),
        crate::tools::mm_ss(at)
    )));
    heading.set_widget_name("insert-heading");
    heading.set_xalign(0.0);
    heading.set_wrap(true);
    heading.set_max_width_chars(WRAP_CHARS);
    holder.append(&heading);

    for field in &fields {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let key = gtk::Label::new(Some(&field.label));
        key.set_widget_name(&format!("insert-label-{}", field.key));
        key.set_xalign(0.0);
        row.append(&key);
        let entry = gtk::Entry::new();
        entry.set_widget_name(&format!("insert-field-{}", field.key));
        entry.set_text(&field.value);
        entry.set_hexpand(true);
        if !field.hint.is_empty() {
            entry.set_tooltip_text(Some(&field.hint));
        }
        row.append(&entry);
        if field.logo {
            let picker = gtk::Button::with_label("Logo\u{2026}");
            picker.set_widget_name(&format!("insert-logo-{}", field.key));
            picker.set_tooltip_text(Some("pick a mark to sit beside the title"));
            let (win, key) = (window.clone(), field.key.clone());
            picker.connect_clicked(move |_| open_logo_chooser(&win, &key));
            row.append(&picker);
        }
        holder.append(&row);
    }

    // A still offers only Over the footage (filling the frame) and Overlay; the radios are one group.
    let mut radios: Vec<gtk::CheckButton> = Vec::new();
    let mut radio = |shown: bool, label: &str, name: &str| -> Option<gtk::CheckButton> {
        if !shown {
            return None;
        }
        let button = wrapped_check(label);
        button.set_widget_name(name);
        if let Some(first) = radios.first() {
            button.set_group(Some(first));
        }
        holder.append(&button);
        radios.push(button.clone());
        Some(button)
    };
    let between = radio(
        plan.between_shown,
        cut_insert::BETWEEN_LABEL,
        "insert-mode-between",
    );
    let over = radio(plan.over_shown, cut_insert::OVER_LABEL, "insert-mode-over");
    let full = radio(plan.full_shown, cut_insert::FULL_LABEL, "insert-mode-full");
    let overlay = radio(
        plan.overlay_shown,
        cut_insert::OVERLAY_LABEL,
        "insert-mode-overlay",
    );
    let lit = match plan.mode {
        cut_insert::Mode::Between => between.as_ref(),
        // A still's scene laid over (an older cut, read before it was turned into its frame) lights the frame.
        cut_insert::Mode::Over | cut_insert::Mode::Full => over.as_ref().or(full.as_ref()),
        cut_insert::Mode::Overlay => overlay.as_ref(),
    };
    if let Some(lit) = lit.or(radios.first()) {
        lit.set_active(true);
    }

    let tick = plan.sound_shown.then(|| {
        let tick = wrapped_check(plan.sound_label);
        tick.set_widget_name("insert-sound-tick");
        tick.set_active(silent);
        holder.append(&tick);
        tick
    });

    let sec_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let sec_key = gtk::Label::new(Some("Seconds"));
    sec_key.set_xalign(0.0);
    sec_row.append(&sec_key);
    let seconds = gtk::Entry::new();
    seconds.set_widget_name("insert-seconds");
    seconds.set_width_chars(6);
    seconds.set_text(&format!("{:.1}", plan.seconds));
    seconds.set_tooltip_text(Some(&format!(
        "how long the insert runs; at least {:.1} s \u{2014} it lands after a pause in the typing",
        cut_select::MIN_SCENE_SECONDS
    )));
    sec_row.append(&seconds);
    holder.append(&sec_row);

    holder.append(&crate::ui::cut_form_buttons::form_note(INSERT));
    cut_form_frame::set_readings(window, false);

    set_open_state(Some(InsertOpen {
        path: path.to_string(),
        at,
        seconds: plan.seconds,
        fields,
        still,
    }));
    holder.set_visible(true);
    cut_form_live::begin(window, INSERT);
    refresh_insert_tick(window);

    // Wired only now, with every widget at its opening answer: setting them above landed nothing.
    for radio in radios {
        let win = window.clone();
        radio.connect_toggled(move |button| {
            if button.is_active() {
                refresh_insert_tick(&win);
                let _ = land_insert_form(&win);
            }
        });
    }
    if let Some(tick) = tick {
        let win = window.clone();
        tick.connect_toggled(move |_| {
            let _ = land_insert_form(&win);
        });
    }
    crate::ui::cut_form_buttons::wire_live_fields(window, INSERT, |win| {
        let _ = land_insert_form(win);
    });
    crate::ui::cut_form_buttons::wire_live_entry(window, INSERT, &seconds, |win| {
        let _ = land_insert_form(win);
    });
}

const WRAP_CHARS: i32 = 44;

fn wrapped_check(label: &str) -> gtk::CheckButton {
    let check = gtk::CheckButton::with_label(label);
    let mut child = check.first_child();
    while let Some(widget) = child {
        if let Some(text) = widget.downcast_ref::<gtk::Label>() {
            text.set_wrap(true);
            text.set_xalign(0.0);
            // A bounded natural width, so the scroller asks the height the wrapped sentence really takes.
            text.set_max_width_chars(WRAP_CHARS);
        }
        child = widget.next_sibling();
    }
    check
}

pub(crate) fn insert_mode_now(window: &adw::ApplicationWindow) -> cut_insert::Mode {
    let radio = |name: &str| {
        ui::find_widget_by_name(window.upcast_ref(), name)
            .and_then(|w| w.downcast::<gtk::CheckButton>().ok())
    };
    if radio("insert-mode-full").is_some_and(|b| b.is_active()) {
        cut_insert::Mode::Full
    } else if radio("insert-mode-overlay").is_some_and(|b| b.is_active()) {
        cut_insert::Mode::Overlay
    } else if radio("insert-mode-over").is_some_and(|b| b.is_active()) {
        cut_insert::Mode::Over
    } else {
        cut_insert::Mode::Between
    }
}

/// Re-label and grey the sound tick after a mode change: an overlay or a full frame replaces no sound.
pub(crate) fn refresh_insert_tick(window: &adw::ApplicationWindow) {
    let Some(tick) = ui::find_widget_by_name(window.upcast_ref(), "insert-sound-tick")
        .and_then(|w| w.downcast::<gtk::CheckButton>().ok())
    else {
        return;
    };
    let mode = insert_mode_now(window);
    tick.set_label(Some(cut_insert::tick_label(
        mode == cut_insert::Mode::Between,
    )));
    tick.set_sensitive(!matches!(
        mode,
        cut_insert::Mode::Overlay | cut_insert::Mode::Full
    ));
}

/// F2.12 S4: ✕ and Esc; the form goes, the insert stays as its last answer placed it.
pub fn close_insert_form(window: &adw::ApplicationWindow) -> String {
    let said = cut_form_live::closed_words(INSERT);
    drop_insert_form(window);
    cut_form_frame::set_readings(window, true);
    said
}

/// The form's widgets and its target go, nothing else (also when another form takes the door).
pub(crate) fn drop_insert_form(window: &adw::ApplicationWindow) {
    cut_form_live::end(INSERT);
    set_open_state(None);
    if let Some(holder) = insert_form_box(window) {
        holder.set_visible(false);
    }
}

/// F2.12 S4: Esc closes an open insert form, as ✕ does; `None` (the key travels on) when none is open.
pub fn press_insert_esc(window: &adw::ApplicationWindow) -> Option<String> {
    insert_open()?;
    if !form_drawn(window) {
        return None;
    }
    let said = close_insert_form(window);
    cut_form_frame::set_pinned(window, None);
    cut_form_frame::scroll_to_top(window);
    Some(said)
}

pub(crate) fn wire_insert_esc(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_buttons::wire_esc(window, press_insert_esc);
}

/// §8's arrival sentence, said now: `filled in` only when a hole actually took a value.
fn card_arrival(path: &str, answers: &[(String, String)]) -> Option<String> {
    if answers.is_empty() || !path.to_lowercase().ends_with(".svg") {
        return None;
    }
    let doc =
        std::fs::read_to_string(std::path::Path::new(&cut_cards::split_path(path).file)).ok()?;
    (!cut_insert::answered_holes(&doc, answers).is_empty())
        .then_some(cut_cards::FILLED_IN.to_string())
}

/// F2.12 S4/S5: one answer of the live form: take the insert out and place the answer in its stead, one ↶ per
/// visit. A refusal (under the floor, OVER where no footage is kept) writes nothing and says why in the form.
pub fn land_insert_form(window: &adw::ApplicationWindow) -> String {
    let (Some(open), Some(target)) = (
        open_state(),
        cut_form_live::target().filter(|target| target.kind == INSERT),
    ) else {
        return NO_FORM.to_string();
    };
    if !form_drawn(window) {
        return NO_FORM.to_string();
    }
    let text = ui::find_widget_by_name(window.upcast_ref(), "insert-seconds")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
        .map(|entry| entry.text().to_string())
        .unwrap_or_default();
    let length = match cut_insert::seconds_answer(&text, open.seconds) {
        Ok(length) => length,
        Err(reason) => {
            cut_form_live::refuse(window, INSERT, &reason);
            return reason;
        }
    };
    set_open_state(Some(InsertOpen {
        seconds: length,
        ..open.clone()
    }));
    let silent = ui::find_widget_by_name(window.upcast_ref(), "insert-sound-tick")
        .and_then(|w| w.downcast::<gtk::CheckButton>().ok())
        .is_some_and(|tick| tick.is_active());
    // §G: the card's typed fields go onto the path, where the render reads its arguments from.
    let answers: Vec<(String, String)> = open
        .fields
        .iter()
        .map(|field| {
            let typed = ui::find_widget_by_name(
                window.upcast_ref(),
                &format!("insert-field-{}", field.key),
            )
            .and_then(|w| w.downcast::<gtk::Entry>().ok())
            .map(|entry| entry.text().to_string())
            .unwrap_or_default();
            (field.key.clone(), typed)
        })
        .collect();
    let current = ui::newest_review_cut();
    let (sw, sh) = crate::ui::cut_picture::plate_shape();
    let (fw, fh) = crate::render_fx::frame_box(&current.aspect, sw.max(1), sh.max(1));
    let answer = cut_insert::Answer {
        path: cut_insert::answer_path(&open.path, &answers),
        at: open.at,
        mode: insert_mode_now(window),
        length,
        silent,
        aspect: open.still.map_or(0.0, |still| still.aspect()),
        frame_aspect: if fh > 0 {
            f64::from(fw) / f64::from(fh)
        } else {
            0.0
        },
        transparent: open.still.is_some_and(|still| still.transparent),
    };
    // The insert comes out first, from the cut this visit's last write was placed into, so nothing can be lost.
    let mut next = current.clone();
    let taken = target
        .placed
        .as_ref()
        .and_then(|placed| cut_insert::take_placement(&mut next, placed));
    if target.written.as_ref() == Some(&current) {
        if let Some(base) = &target.base {
            next = base.clone();
        }
    }
    let base = next.clone();
    match cut_insert::place_answer(&mut next, &answer, taken.as_ref()) {
        Ok((placed, status)) => {
            let said = match card_arrival(&open.path, &answers) {
                Some(note) => format!("{note} \u{2014} {status}"),
                None => status,
            };
            let overlay = matches!(placed, cut_insert::Placement::Overlay(_));
            cut_form_live::land_placed(window, INSERT, &next, base, placed, &said);
            if overlay {
                crate::ui::cut_svg::request_svg_raster(&answer.path);
            }
            crate::ui::cut_folds::refresh_fold_badges(window);
            crate::ui::cut_cameras::refresh_camera_rows(window);
            refresh_insert_button(window);
            crate::ui::cut_preview_frame::repaint(window);
            cut_form_frame::set_pinned(window, cut_form_frame::open_form_title().as_deref());
            said
        }
        Err(reason) => {
            cut_form_live::refuse(window, INSERT, &reason);
            reason
        }
    }
}

/// §06 §2: the effect at `effect` is taken out; an Insert form on it closes first, or its next answer puts it back.
pub(crate) fn close_insert_form_on(window: &adw::ApplicationWindow, effect: usize) {
    let Some(placed) = cut_form_live::target()
        .filter(|target| target.kind == INSERT)
        .and_then(|target| target.placed)
    else {
        return;
    };
    let mut probe = ui::newest_review_cut();
    let standing_on = match cut_insert::take_placement(&mut probe, &placed) {
        Some(cut_insert::Taken::Overlay(_, index)) => index == effect,
        _ => false,
    };
    if standing_on && insert_open().is_some() {
        close_insert_form(window);
        cut_form_frame::set_pinned(window, None);
    }
}

/// An over-insert's edge was taken on the band: a form on that insert closes first, or it would lay it back.
pub(crate) fn close_insert_form_on_segs(
    window: &adw::ApplicationWindow,
    placement: &cut_insert::Placement,
) {
    let Some(placed) = cut_form_live::target()
        .filter(|target| target.kind == INSERT)
        .and_then(|target| target.placed)
    else {
        return;
    };
    let standing_on = match (&placed, placement) {
        (
            cut_insert::Placement::Segs { ins, from, to },
            cut_insert::Placement::Segs {
                ins: other,
                from: other_from,
                to: other_to,
            },
        ) => ins == other && from <= other_to && other_from <= to,
        _ => false,
    };
    if standing_on && insert_open().is_some() {
        close_insert_form(window);
        cut_form_frame::set_pinned(window, None);
    }
}

/// §06 §2: take the insert at `index` out as one ↶ step (a spliced card goes, one laid over gives its seconds back).
pub fn remove_insert_at(window: &adw::ApplicationWindow, index: usize) -> String {
    if insert_open().is_some() {
        close_insert_form(window);
        cut_form_frame::set_pinned(window, None);
    }
    let mut cut_ = ui::newest_review_cut();
    // One laid over the footage goes whole, every piece of it (its plate stands for all of them).
    let taken = match crate::cut_over_span::span_of(&cut_.segs, index) {
        Some(span) => {
            let whole = crate::cut::Seg {
                s: span.from,
                e: span.to,
                ..cut_.segs[span.first()].clone()
            };
            let placement = span.placement(&cut_.segs);
            cut_insert::take_placement(&mut cut_, &placement).map(|_| whole)
        }
        None => cut_insert::take_out(&mut cut_, index),
    };
    let Some(taken) = taken else {
        return cut_insert::GONE.to_string();
    };
    ui::record_edit(window, &cut_);
    save_insert_cut(&cut_);
    if crate::ui::cut_hand::held_clip_or_edge()
        .is_some_and(|held| held.ins == taken.ins && held.s >= taken.s && held.s <= taken.e)
    {
        crate::ui::cut_hand::clear_all();
    }
    crate::ui::cut_folds::refresh_fold_badges(window);
    crate::ui::cut_cameras::refresh_camera_rows(window);
    crate::ui::refresh_effects_lane(window);
    refresh_insert_button(window);
    let said = cut_insert::taken_out_status(&taken);
    ui::log_line(&said);
    said
}

/// F2.12 S6 / §06 §2: re-open the live form on the card at `index` (its mode, seconds, fields and sound).
pub fn press_edit_insert(window: &adw::ApplicationWindow, index: usize) -> String {
    let cut_ = ui::newest_review_cut();
    let Some(seg) = cut_
        .segs
        .get(index)
        .filter(|seg| !seg.ins.is_empty())
        .cloned()
    else {
        return cut_insert::GONE.to_string();
    };
    if let Some(from) = seg.copy_seconds() {
        return format!(
            "the copy of {} is footage pasted in \u{2014} it has no form; a right-click takes it out",
            crate::tools::mm_ss(from)
        );
    }
    // One laid over the footage is edited whole, from its first piece's start to its last one's end.
    let span = crate::cut_over_span::span_of(&cut_.segs, index);
    let placement = match &span {
        Some(span) => span.placement(&cut_.segs),
        None => cut_insert::Placement::of_seg(&seg),
    };
    let seg = match &span {
        Some(span) => crate::cut::Seg {
            s: span.from,
            e: span.to,
            ..seg
        },
        None => seg,
    };
    let raw = seg.ins.clone();
    let file = cut_cards::split_path(&raw).file;
    let kind = cut_insert::kind(&raw);
    let spliced = seg.s == seg.e;
    let length = if spliced { seg.dur } else { seg.e - seg.s };
    let mode = if spliced {
        cut_insert::Mode::Between
    } else {
        cut_insert::Mode::Over
    };
    let mut plan = cut_insert::form_plan_with(&raw, None, Some(length), false, false, None);
    plan.mode = mode;
    plan.seconds = length;
    // No probe on the window thread: a video may bring a sound, and the card's own answer is what it says.
    let may_sound = matches!(kind, cut_insert::Kind::Video);
    plan.sound_shown = cut_insert::sound_open(kind, mode, may_sound || seg.mute, false);
    plan.sound_label = cut_insert::tick_label(spliced);
    let mut fields = Vec::new();
    if kind == cut_insert::Kind::Svg {
        if let Ok(doc) = std::fs::read_to_string(&file) {
            fields = cut_insert::card_fields(doc.as_bytes());
            for field in fields.iter_mut() {
                if let Some(value) = plan.values.iter().find_map(|(key, value)| {
                    key.eq_ignore_ascii_case(&field.key)
                        .then_some(value.clone())
                }) {
                    field.value = value;
                }
            }
        }
    }
    let still = (kind == cut_insert::Kind::Still)
        .then(|| crate::still_image::size_of(std::path::Path::new(&file)))
        .flatten()
        .map(|(width, height)| crate::still_image::Still {
            width,
            height,
            transparent: false,
        });
    // The holes' values are in their fields now; left on the path too, a field emptied by hand would keep its value.
    let mut split = cut_cards::split_path(&raw);
    split.args.retain(|(key, _)| {
        !fields
            .iter()
            .any(|field| field.key.eq_ignore_ascii_case(key))
    });
    let path = cut_cards::join_path(&split);
    crate::ui::window_selection::close_any_effect_form(window);
    show_insert_form(window, &plan, &path, seg.s, fields, still, seg.mute);
    cut_form_live::aim_at_placed(placement);
    cut_form_frame::set_pinned(window, cut_form_frame::open_form_title().as_deref());
    format!(
        "editing {} \u{2014} {}, {:.1} s \u{2014} {}",
        cut_insert::base_name(&raw),
        mode_word(mode),
        length,
        crate::fx_band::KEPT_AS_YOU_TYPE
    )
}

pub fn press_insert(window: &adw::ApplicationWindow) -> String {
    if let Some(held) = crate::ui::cut_hand::held_clip_or_edge() {
        let cut_ = ui::newest_review_cut();
        if held.is_insert() {
            return match cut_insert::find_card(&cut_, &held.ins, held.s) {
                Some(index) => press_edit_insert(window, index),
                None => cut_insert::GONE.to_string(),
            };
        }
    }
    let band = ui::selection();
    let placed = place_known().then(|| ui::line_position().t);
    let at = match cut_insert::needs_place(placed, band.as_ref()) {
        Ok(at) => at,
        Err(refusal) => return refusal.to_string(),
    };
    let assets = crate::layout::open_assets_dir();
    cut_insert::seed_cards(&assets, &cut_cards::seeds());
    let title = cut_insert::chooser_title(band.as_ref());
    let sound_only = matches!(
        band.as_ref().map(|b| &b.scope),
        Some(cut_select::Scope::Sound { .. })
    );
    open_insert_chooser(window, title, &assets, sound_only, at);
    format!("{} \u{2014} choose the file", title)
}

pub fn insert_asks_for_test() -> usize {
    WINDOW_PAGE.with(|page| page.insert_asks.get())
}

pub fn logo_asks_for_test() -> usize {
    WINDOW_PAGE.with(|page| page.logo_asks.get())
}

/// F2.12 S4: Logo… opens an image chooser over the insert folder, several files at once ([`answer_logos`]).
#[allow(deprecated)] // the same GtkFileChooser API `open_insert_chooser` keeps, for the same reason
fn open_logo_chooser(window: &adw::ApplicationWindow, key: &str) {
    WINDOW_PAGE.with(
        |WindowPage {
             logo_asks: asks, ..
         }| asks.set(asks.get() + 1),
    );
    let chooser = gtk::FileChooserNative::builder()
        .title("Logos for this field")
        .modal(true)
        .action(gtk::FileChooserAction::Open)
        .select_multiple(true)
        .build();
    let _ =
        chooser.set_current_folder(Some(&gio::File::for_path(crate::layout::open_assets_dir())));
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Images"));
    for ext in ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"] {
        filter.add_pattern(&format!("*.{ext}"));
    }
    chooser.add_filter(&filter);
    let (win, key) = (window.clone(), key.to_string());
    chooser.connect_response(move |chooser, response| {
        if response != gtk::ResponseType::Accept {
            return;
        }
        let picked: Vec<std::path::PathBuf> = chooser
            .files()
            .iter::<gio::File>()
            .flatten()
            .filter_map(|file| file.path())
            .collect();
        answer_logos(&win, &key, &picked);
    });
    crate::ui::chooser_hold::show(&chooser);
}

pub fn answer_logos(
    window: &adw::ApplicationWindow,
    key: &str,
    picked: &[std::path::PathBuf],
) -> bool {
    let Some(entry) = ui::find_widget_by_name(window.upcast_ref(), &format!("insert-field-{key}"))
        .and_then(|widget| widget.downcast::<gtk::Entry>().ok())
    else {
        return false;
    };
    let joined = cut_insert::add_logos(&entry.text(), picked, &startup::open_dir());
    entry.set_text(&joined);
    true
}

#[allow(deprecated)] // GTK 4.10 deprecates GtkFileChooser; replacing it is a rewrite of this chooser
pub(crate) fn open_insert_chooser(
    window: &adw::ApplicationWindow,
    title: &str,
    dir: &std::path::Path,
    sound_only: bool,
    at: f64,
) {
    WINDOW_PAGE.with(
        |WindowPage {
             insert_asks: asks, ..
         }| asks.set(asks.get() + 1),
    );
    let chooser = gtk::FileChooserNative::builder()
        .title(title)
        .modal(true)
        .action(gtk::FileChooserAction::Open)
        .build();
    let _ = chooser.set_current_folder(Some(&gio::File::for_path(dir)));
    let filter = gtk::FileFilter::new();
    if sound_only {
        filter.set_name(Some("sounds"));
        for ext in ["mp3", "wav", "ogg", "oga", "flac", "m4a", "aac", "opus"] {
            filter.add_pattern(&format!("*.{}", ext));
        }
    } else {
        filter.set_name(Some("clips, images, animations and sounds"));
        for ext in [
            "mp4", "mkv", "mov", "webm", "avi", "svg", "svgz", "mp3", "wav", "ogg", "flac", "m4a",
        ]
        .into_iter()
        .chain(crate::still_image::RASTER_EXTENSIONS)
        {
            filter.add_suffix(ext);
        }
    }
    chooser.add_filter(&filter);
    let win = window.clone();
    chooser.connect_response(move |chooser, response| {
        if response != gtk::ResponseType::Accept {
            return;
        }
        let Some(file) = chooser.file().and_then(|f| f.path()) else {
            return;
        };
        // The two probes run on a worker (§03-shell §1: ffprobe takes up to a second).
        let raw = file.to_string_lossy().to_string();
        let held = win.clone();
        crate::ui::background::run(
            "insert-probe",
            move || probe_chosen(&raw),
            move |probes| {
                insert_with_probes(&held, &file, at, None, probes);
            },
        );
    });
    crate::ui::chooser_hold::show(&chooser);
}

pub fn insert_chosen_with_length(
    window: &adw::ApplicationWindow,
    file: &std::path::Path,
    at: f64,
    file_seconds: Option<f64>,
) -> String {
    let probes = probe_chosen(&file.to_string_lossy());
    insert_with_probes(window, file, at, file_seconds, probes)
}

/// The chosen file's length, whether it brings a sound, and a still's size and see-through (F2.12 S3).
type Probes = (Option<f64>, bool, Option<crate::still_image::Still>);

fn probe_chosen(raw: &str) -> Probes {
    let still = (cut_insert::kind(raw) == cut_insert::Kind::Still)
        .then(|| crate::still_image::read(std::path::Path::new(raw)))
        .flatten();
    (
        crate::ui::cut_card_preview::probe_seconds(crate::ui::cut_card_preview::FFPROBE, raw),
        file_has_sound(raw),
        still,
    )
}

fn insert_with_probes(
    window: &adw::ApplicationWindow,
    file: &std::path::Path,
    at: f64,
    file_seconds: Option<f64>,
    (probed, file_has_sound, still): Probes,
) -> String {
    let raw = file.to_string_lossy().to_string();
    let band = ui::selection();
    // An audio file is all sound: a bare WAV must arrive with its own sound flag, or `sound_open` answers nothing.
    let carries_sound = file_has_sound || cut_insert::kind(&raw) == cut_insert::Kind::Audio;
    // S3's order: a selection's seconds beat the file's, and the file's beat the default.
    let file_seconds = file_seconds
        .or(probed)
        .or_else(|| crate::produce_cards::offer_seconds(&raw));
    let plan = cut_insert::form_plan_with(
        &raw,
        band.as_ref(),
        file_seconds,
        carries_sound,
        false,
        still.map(|still| still.transparent),
    );
    let mut fields: Vec<cut_insert::Field> = Vec::new();
    if plan.kind == cut_insert::Kind::Svg {
        if let Ok(doc) = std::fs::read_to_string(file) {
            fields = cut_insert::card_fields(doc.as_bytes());
            for field in fields.iter_mut() {
                if let Some(value) = plan.values.iter().find_map(|(key, value)| {
                    key.eq_ignore_ascii_case(&field.key)
                        .then_some(value.clone())
                }) {
                    field.value = value;
                }
            }
        }
    }
    // One form at a time; the file is placed at once with the form's opening answers (its first ↶).
    crate::ui::window_selection::close_any_effect_form(window);
    show_insert_form(window, &plan, &raw, at, fields, still, false);
    let said = land_insert_form(window);
    cut_form_frame::set_pinned(window, cut_form_frame::open_form_title().as_deref());
    ui::refresh_copy_buttons(window);
    said
}

/// Whether the file brings a sound of its own (§S4's tick); ffprobe through the project's leg, so it is logged.
fn file_has_sound(path: &str) -> bool {
    let ffprobe = crate::services::ffprobe_for("", crate::ui::cut_card_preview::FFPROBE);
    let asked = [
        "-v",
        "error",
        "-select_streams",
        "a",
        "-show_entries",
        "stream=index",
        "-of",
        "csv=p=0",
        path,
    ];
    let answer = crate::source_probe::run_ffprobe(&ffprobe, &asked).unwrap_or_default();
    !answer.trim().is_empty()
}

pub(crate) fn mode_word(mode: cut_insert::Mode) -> &'static str {
    match mode {
        cut_insert::Mode::Between => "spliced between the footage",
        cut_insert::Mode::Over => "over the footage",
        cut_insert::Mode::Overlay => "on the picture as an \u{25a8} Image overlay",
        cut_insert::Mode::Full => "filling the frame as an \u{25a8} Image, black around it",
    }
}

pub fn refresh_insert_button(window: &adw::ApplicationWindow) {
    if let Some(button) = ui::line_step_button(window, "insert-button") {
        let has_target = place_known() || ui::selection().is_some();
        let live = match ui::selection() {
            Some(band) => band.length() >= cut_select::MIN_SCENE_SECONDS,
            None => has_target,
        };
        button.set_sensitive(live);
        // F3.8 S1: Insert becomes ✎ Edit when an effect is held too, not only a card.
        let editing = cut_insert::hold(crate::ui::cut_hand::held_clip_or_edge().as_ref())
            || crate::ui::cut_hand::held_effect().is_some();
        button.set_label(cut_insert::edit_verb(editing));
    }
}

/// `false` until a line is placed, which is what makes S1's refusal reachable.
pub fn place_known() -> bool {
    WINDOW_PAGE.with(
        |WindowPage {
             window_insert_place_known: cell,
             ..
         }| cell.borrow().unwrap_or(false),
    )
}

pub(crate) fn press_insert_from_button(window: &adw::ApplicationWindow) -> String {
    if crate::ui::cut_hand::held_effect().is_some() {
        return ui::press_edit_effect(window);
    }
    press_insert(window)
}
