//! F2.12 Insert — the form's half: its holder, what is open, the drawing of the form and its live answers.
//! Split out of `window.rs`, which is past its size budget.
//!
//! 2026-11-19: the form is LIVE, through the one door every effect form writes through
//! ([`crate::ui::cut_form_live`]): the chosen file is placed at once with its defaults, and every answer — a mode, the
//! sound tick, Seconds and the card's fields after their pause — takes the insert out and puts the new answer in its
//! place. No "Insert it", no Cancel: ✕ and Esc close the form with the insert as last written, ↶ takes the visit back.
//! (The form had its own "Insert it" after every effect form had gone live; the user picked a logo, saw no button and
//! nothing was placed.)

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

// --- F2.12: insert a card, still, video or sound ---------------------------------------------------------

pub(crate) fn insert_form_box(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    ui::find_widget_by_name(window.upcast_ref(), "insert-form")?
        .downcast::<gtk::Box>()
        .ok()
}

pub fn visible_insert_form(window: &adw::ApplicationWindow) -> Option<gtk::Widget> {
    fn walk(root: &gtk::Widget) -> Option<gtk::Widget> {
        if root.widget_name() == "insert-form"
            && root.is_visible()
            && root.observe_children().n_items() > 0
        {
            return Some(root.clone());
        }
        for child in root.observe_children().iter::<glib::Object>() {
            let Ok(child) = child else { continue };
            let Ok(widget) = child.downcast::<gtk::Widget>() else {
                continue;
            };
            if let Some(found) = walk(&widget) {
                return Some(found);
            }
        }
        None
    }
    walk(window.upcast_ref())
}

/// Whether `window` drew the insert form now standing: its holder marked shown and filled. Not
/// [`visible_insert_form`]'s question, which also asks every ancestor and so says no while the page is not on screen.
fn form_drawn(window: &adw::ApplicationWindow) -> bool {
    insert_form_box(window)
        .is_some_and(|holder| holder.get_visible() && holder.observe_children().n_items() > 0)
}

/// What the open form stands for: the file the chooser returned (or the edited insert's), the second the page read
/// when Insert was pressed, and what every answer is read against. Held per window because two windows may each
/// have an insert form open.
#[derive(Debug, Clone)]
pub(crate) struct InsertOpen {
    pub(crate) path: String,
    pub(crate) at: f64,
    /// The length the form last landed (the one it opened with until then): what Seconds keeps while its text is
    /// not a number.
    pub(crate) seconds: f64,
    pub(crate) fields: Vec<cut_insert::Field>,
    /// A still's own size and whether it is see-through ([`crate::still_image::read`]), for an overlay's box.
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

/// What a press says when no insert form stands open in this window.
const NO_FORM: &str = "no insert form is open \u{2014} press Insert and choose a file first";

/// F2.12 S4: draw the form from a [`cut_insert::FormPlan`], with what the chooser's probes found about a still and
/// the sound answer it opens with (`silent`, an edited insert's own). Nothing is landed here: the caller lands the
/// opening answer ([`land_insert_form`]) or aims the form at the insert it was opened on.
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

    // The file and where it goes; the pinned heading above says "edit Insert", as an effect form's says "edit Image".
    // 2026-11-20 ("less text"): no remark on why a still opened where it did — the lit radio says it.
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

    // One entry per declared card field, in the order the card asked (S4).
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

    // The modes, short (2026-11-20: "less text"), in this order; a still offers only Over the footage (filling the
    // frame) and Overlay. The radios are one group under whichever is drawn first.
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
    let lane = radio(plan.lane_shown, cut_insert::LANE_LABEL, "insert-mode-lane");
    let overlay = radio(
        plan.overlay_shown,
        cut_insert::OVERLAY_LABEL,
        "insert-mode-overlay",
    );
    let lit = match plan.mode {
        cut_insert::Mode::Between => between.as_ref(),
        // A still's scene laid over (an older cut, read before it was turned into its frame) lights the frame.
        cut_insert::Mode::Over | cut_insert::Mode::Full => over.as_ref().or(full.as_ref()),
        cut_insert::Mode::Lane => lane.as_ref(),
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

    // Seconds, opening at the plan's length (S3).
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

    // No "Insert it" and no Cancel (F3.8 S5, F2.12 S4): every answer lands as it is given, ↶ Undo is the way back.
    holder.append(&crate::ui::cut_form_buttons::form_note(INSERT));
    // §S4: the form replaces the idle readings while it is open.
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
            // The radio that went dark says nothing; the one that lit is the answer.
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

/// Where a radio's sentence wraps: about the column's opening width.
const WRAP_CHARS: i32 = 44;

/// A radio or tick whose sentence wraps inside the column instead of running out of it: §G's labels are long, and
/// the column is a third of the page. The sentence stays the button's own label.
fn wrapped_check(label: &str) -> gtk::CheckButton {
    let check = gtk::CheckButton::with_label(label);
    let mut child = check.first_child();
    while let Some(widget) = child {
        if let Some(text) = widget.downcast_ref::<gtk::Label>() {
            text.set_wrap(true);
            text.set_xalign(0.0);
            // A bounded natural width, so the column's scroller asks the height the wrapped sentence really takes
            // (asked at an unbounded width it reserved one line and cut Seconds off under it).
            text.set_max_width_chars(WRAP_CHARS);
        }
        child = widget.next_sibling();
    }
    check
}

/// Read the mode the radios hold right now. No lane widget means no lane was offered, so the answer
/// is never `Lane` for a still, a card or a sound.
pub(crate) fn insert_mode_now(window: &adw::ApplicationWindow) -> cut_insert::Mode {
    let radio = |name: &str| {
        ui::find_widget_by_name(window.upcast_ref(), name)
            .and_then(|w| w.downcast::<gtk::CheckButton>().ok())
    };
    if radio("insert-mode-lane").is_some_and(|b| b.is_active()) {
        cut_insert::Mode::Lane
    } else if radio("insert-mode-full").is_some_and(|b| b.is_active()) {
        cut_insert::Mode::Full
    } else if radio("insert-mode-overlay").is_some_and(|b| b.is_active()) {
        cut_insert::Mode::Overlay
    } else if radio("insert-mode-over").is_some_and(|b| b.is_active()) {
        cut_insert::Mode::Over
    } else {
        cut_insert::Mode::Between
    }
}

/// Re-label and re-enable the sound tick after a mode change: the sentence comes from
/// [`cut_insert::tick_label`], the greying from the fact that a LANE has nothing under it.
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
        cut_insert::Mode::Lane | cut_insert::Mode::Overlay | cut_insert::Mode::Full
    ));
}

/// F2.12 S4 (2026-11-19): ✕ and Esc. The form goes and the insert stays as its last answer placed it; the sentence
/// is every live form's ([`cut_form_live::closed_words`]): "insert kept — ↶ Undo takes the whole edit back".
pub fn close_insert_form(window: &adw::ApplicationWindow) -> String {
    let said = cut_form_live::closed_words(INSERT);
    drop_insert_form(window);
    cut_form_frame::set_readings(window, true);
    said
}

/// The form's widgets and its target go, nothing else: what [`close_insert_form`] does, and what another form taking
/// the door does to a standing insert form ([`cut_form_live::begin`]) before it draws itself in the column.
pub(crate) fn drop_insert_form(window: &adw::ApplicationWindow) {
    cut_form_live::end(INSERT);
    set_open_state(None);
    if let Some(holder) = insert_form_box(window) {
        holder.set_visible(false);
    }
}

/// F2.12 S4: Esc closes an open insert form, as ✕ does; `None` (the key travels on) when none is open in `window`.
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

/// Esc goes to [`press_insert_esc`], wired after `set_content` like every other form's.
pub(crate) fn wire_insert_esc(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_buttons::wire_esc(window, press_insert_esc);
}

/// §8's arrival sentence for the answers typed into the form, said now rather than left to the render: `filled in`
/// only when a hole actually took a value. A stamped card is redrawn by its generator whatever was typed and
/// already says so at the render; an unreadable file or a non-SVG says nothing here — the producer owns that note.
fn card_arrival(path: &str, answers: &[(String, String)]) -> Option<String> {
    if answers.is_empty() || !path.to_lowercase().ends_with(".svg") {
        return None;
    }
    let doc =
        std::fs::read_to_string(std::path::Path::new(&cut_cards::split_path(path).file)).ok()?;
    (!cut_insert::answered_holes(&doc, answers).is_empty())
        .then_some(cut_cards::FILLED_IN.to_string())
}

/// F2.12 S4/S5 (2026-11-19): ONE answer of the live form. Reads the form's own widgets — mode, sound tick, Seconds,
/// the card's fields — takes the insert the form stands on out of the cut ([`cut_insert::take_placement`]) and puts
/// the answer in its place ([`cut_insert::place_answer`]): a splice, pieces over the footage, a lane or an ▨ Image
/// overlay, by the mode. It lands through [`cut_form_live::land_placed`], so the visit's first answer takes one ↶ and
/// every later one rides on it. A refusal (a length under the floor, OVER where the cut keeps no footage) writes
/// nothing and says why inside the form. Answers the status line.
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
    // §G: what was typed into the card's own fields goes ONTO THE PATH, because that is where the
    // render reads its arguments from.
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
    // The insert as it stands comes out first; while the page still shows this visit's last write, the answer goes
    // into the cut that write was placed into, so nothing taking it out could lose (a camera's footage given back
    // whole, its marks kept).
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
            // "new Insert" becomes "edit Insert" once something stands in the cut.
            cut_form_frame::set_pinned(window, cut_form_frame::open_form_title().as_deref());
            said
        }
        Err(reason) => {
            cut_form_live::refuse(window, INSERT, &reason);
            reason
        }
    }
}

/// §06 §2: the effect at `effect` or the lane at `lane` is being taken out (a right-click, its ✕, ⌦). An Insert form
/// standing on it — a picture laid on as an overlay, a video on its lane — closes first, as an effect's own form does:
/// left open, its next answer would put the item back.
pub(crate) fn close_insert_form_on(
    window: &adw::ApplicationWindow,
    effect: Option<usize>,
    lane: Option<usize>,
) {
    let Some(placed) = cut_form_live::target()
        .filter(|target| target.kind == INSERT)
        .and_then(|target| target.placed)
    else {
        return;
    };
    let mut probe = ui::newest_review_cut();
    let standing_on = match cut_insert::take_placement(&mut probe, &placed) {
        Some(cut_insert::Taken::Overlay(_, index)) => Some(index) == effect,
        Some(cut_insert::Taken::Lane(index)) => Some(index) == lane,
        _ => false,
    };
    if standing_on && insert_open().is_some() {
        close_insert_form(window);
        cut_form_frame::set_pinned(window, None);
    }
}

/// An over-insert's edge was taken on the band (`cut_insert_edge`, 2026-11-19): an Insert form standing on that insert
/// closes first, as for a right-click — left open, its next answer would lay the insert back where it was.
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

/// §06 §2 (2026-11-19, a right-click on an insert's plate): take the insert at `index` out of the cut through
/// [`cut_insert::take_out`] — a spliced card goes, one laid over gives its seconds back to the camera's footage — as
/// one ↶ step, closing an insert form standing open first. Answers the status line.
pub fn remove_insert_at(window: &adw::ApplicationWindow, index: usize) -> String {
    if insert_open().is_some() {
        close_insert_form(window);
        cut_form_frame::set_pinned(window, None);
    }
    let mut cut_ = ui::newest_review_cut();
    // One laid over the footage goes whole, every piece of it (2026-11-19: its plate stands for all of them).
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

/// F2.12 S6 / §06 §2 (2026-11-19): a click on an insert's plate (or ✎ Edit with its card in hand) re-opens the form
/// on that card: its mode lit by its shape (spliced or over), its seconds, its fields and its sound answer. The form
/// is live: every answer takes the card out (its footage given back) and places itself in its stead, so switching
/// modes gives back or takes footage, and the visit is one ↶. ✕ leaves it as last written.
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
    // One laid over the footage is edited whole: from its first piece's start to its last one's end (2026-11-19).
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
    // The declared holes' values are in their fields now; left on the path too, a field emptied by hand would keep
    // the old value (a blank answer writes nothing onto the path).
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

/// F2.12 S1 + S2: ⧉ Insert.
pub fn press_insert(window: &adw::ApplicationWindow) -> String {
    if let Some(held) = crate::ui::cut_hand::held_clip_or_edge() {
        let cut_ = ui::newest_review_cut();
        if held.is_insert() {
            // S6: Edit re-opens the form on the card in hand.
            return match cut_insert::find_card(&cut_, &held.ins, held.s) {
                Some(index) => press_edit_insert(window, index),
                None => cut_insert::GONE.to_string(),
            };
        }
    }
    // S1: the placement question is answered BEFORE any chooser opens.
    let band = ui::selection();
    let placed = place_known().then(|| ui::line_position().t);
    let at = match cut_insert::needs_place(placed, band.as_ref()) {
        Ok(at) => at,
        Err(refusal) => return refusal.to_string(),
    };
    let dir = startup::open_dir();
    let assets = crate::layout::assets_dir(&dir);
    cut_insert::seed_cards(&assets, &cut_cards::seeds());
    let title = cut_insert::chooser_title(band.as_ref());
    let sound_only = matches!(
        band.as_ref().map(|b| &b.scope),
        Some(cut_select::Scope::Sound { .. })
    );
    open_insert_chooser(window, title, &assets, sound_only, at);
    format!("{} \u{2014} choose the file", title)
}

/// How many Insert choosers have been raised. A test's look; the program never asks.
pub fn insert_asks_for_test() -> usize {
    WINDOW_PAGE.with(|page| page.insert_asks.get())
}

/// How many Logo… choosers have been raised. A test's look; the program never asks.
pub fn logo_asks_for_test() -> usize {
    WINDOW_PAGE.with(|page| page.logo_asks.get())
}

/// F2.12 S4: Logo… beside a logo field opens an image chooser over the insert folder, several files at once
/// (the prototype's `pickLogos`). The answer goes through [`answer_logos`].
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
    let _ = chooser.set_current_folder(Some(&gio::File::for_path(crate::layout::assets_dir(
        &startup::open_dir(),
    ))));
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

#[allow(deprecated)] // GTK 4.10 deprecates the whole GtkFileChooser API; its replacement is a rewrite
                     // of this chooser, so the deprecated calls stay and are named here rather than
                     // silently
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
        // By suffix, so `LOGO.PNG` is offered too; every raster kind a still comes as (2026-11-19: webp, gif, bmp).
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
        // The two probes (length, own sound) run on a worker (§03-shell §1: ffprobe takes up to a
        // second).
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

/// What the chooser's file is, asked on a worker: its length, whether it brings a sound, and — for a still — its size
/// and whether its pixels are see-through (F2.12 S3's default mode reads that).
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

/// The chosen file, from its probes: the form drawn and the file placed by its opening answers — everything
/// [`insert_chosen_with_length`] does after asking. Answers the status line (the placement, or why not).
fn insert_with_probes(
    window: &adw::ApplicationWindow,
    file: &std::path::Path,
    at: f64,
    file_seconds: Option<f64>,
    (probed, file_has_sound, still): Probes,
) -> String {
    let raw = file.to_string_lossy().to_string();
    let band = ui::selection();
    // §S4's tick is a question about SOUND, and an audio file IS all sound: `sound_open` reads the two flags as
    // "does anything have to be answered for", so a bare WAV must arrive with its own flag set or the door
    // answers nothing (which is what `Kind::Audio` alone cannot say on its own).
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
    // One form at a time; then the file is placed at once with the form's opening answers — its first answer, one ↶
    // — and the form stands on what it placed (2026-11-19: it waited for an "Insert it" that was never seen).
    crate::ui::window_selection::close_any_effect_form(window);
    show_insert_form(window, &plan, &raw, at, fields, still, false);
    let said = land_insert_form(window);
    cut_form_frame::set_pinned(window, cut_form_frame::open_form_title().as_deref());
    ui::refresh_copy_buttons(window);
    said
}

/// Whether the file brings a sound of its own (§S4's tick question). ffprobe through the project's
/// own leg, so the command reaches the log like every other tool call.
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
        cut_insert::Mode::Lane => "on a lane of its own",
        cut_insert::Mode::Overlay => "on the picture as an \u{25a8} Image overlay",
        cut_insert::Mode::Full => "filling the frame as an \u{25a8} Image, black around it",
    }
}

/// F2.12 S6: set Insert's sensitivity and its word.
pub fn refresh_insert_button(window: &adw::ApplicationWindow) {
    if let Some(button) = ui::line_step_button(window, "insert-button") {
        let has_target = place_known() || ui::selection().is_some();
        let live = match ui::selection() {
            Some(band) => band.length() >= cut_select::MIN_SCENE_SECONDS,
            None => has_target,
        };
        button.set_sensitive(live);
        // F3.8 S1: `Insert becomes ✎ Edit` when an EFFECT is held too, not only a card. §A.9 says it in the
        // same breath as "band → hold", so the held-effect case joins the held-card one here rather than being
        // a second rule somewhere else. The word still comes from `cut_insert::edit_verb`, never retyped.
        let editing = cut_insert::hold(crate::ui::cut_hand::held_clip_or_edge().as_ref())
            || crate::ui::cut_hand::held_effect().is_some();
        button.set_label(cut_insert::edit_verb(editing));
    }
}

/// Whether this session has been told where its red line stands. `false` is a page that has never
/// had a line placed, which is what makes S1's refusal reachable.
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
