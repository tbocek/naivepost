//! §07-narrate#1-screen: the Narrate page's surface, its 22 numbered widgets laid out per inventory §A.1. No
//! rule lives here; the page renders a state the flows publish through [`set_state`].

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut::Seg;
use crate::narrate_details;
use crate::narrate_edit;
use crate::narrate_preview_leg::{self, PreviewPage};
use crate::narrate_screen::{self, Audition, Fit};
use crate::narration::Entry;
use crate::ui::narrate_page_speak;
use crate::ui::narrate_picker;
use crate::ui::narrate_volume;
use crate::voice_ref;

#[derive(Debug, Clone, Default)]
pub struct NarrateState {
    pub entries: Vec<Entry>,
    pub segs: Vec<Seg>,
    pub takes: Vec<(f64, f64)>,
    pub voice: String,
    pub pitch: f64,
    /// Empty: none stated, `narrate_tts::language` answers its fallback (a model told English reads Polish as English).
    pub language: String,
    pub session: f64,
    pub cut_at: f64,
    pub length: f64,
    pub clips: usize,
    pub unwritten: usize,
    pub off_cut: usize,
    pub has_cut: bool,
    pub has_timeline: bool,
    pub narrators: usize,
    pub voice_files: Vec<String>,
    pub recording_covers_clip: bool,
    pub playing: bool,
    /// §5: cued and not ⏹-ed since; `started`, not `playing`, makes the run bar serve the preview.
    pub started: bool,
    pub busy: bool,
    /// ▶ Sample's own busy flag, so ⏹ on the sample cannot give up a line's take, nor a line's answer for it.
    pub sample_busy: bool,
    pub covered_spans: Vec<(f64, f64)>,
}

pub fn set_state(next: NarrateState) {
    NARRATE_PAGE.with(
        |NarratePage {
             narrate_state: held,
             ..
         }| *held.borrow_mut() = next,
    );
}

pub fn read_state() -> NarrateState {
    NARRATE_PAGE.with(
        |NarratePage {
             narrate_state: held,
             ..
         }| held.borrow().clone(),
    )
}

pub(crate) fn mutate<T>(f: impl FnOnce(&mut NarrateState) -> T) -> T {
    NARRATE_PAGE.with(
        |NarratePage {
             narrate_state: held,
             ..
         }| f(&mut held.borrow_mut()),
    )
}

pub fn publish_lines(entries: Vec<Entry>) {
    mutate(|s| s.entries = entries);
}

fn install_page_css_once() {
    if NARRATE_PAGE.with(
        |NarratePage {
             page_css_loaded: cell,
             ..
         }| cell.get(),
    ) {
        return;
    }
    // A line's text box is framed (§1 badge 20): unframed, a white box on the white column cannot be seen.
    let css = ".narrate-plate { background-color: #1c1c1d; }\n\
               #narrate-lines textview.line-text { border: 1px solid alpha(currentColor, 0.25); \
               border-radius: 6px; padding: 4px; }\n";
    let provider = gtk::CssProvider::new();
    provider.load_from_string(css);
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().expect("a display to style"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    NARRATE_PAGE.with(
        |NarratePage {
             page_css_loaded: cell,
             ..
         }| cell.set(true),
    );
}

pub(crate) const PREVIEW_FRAME_W_PX: i32 = 560;
pub(crate) const PREVIEW_FRAME_H_PX: i32 = 315;

const COLUMN_MIN_W_PX: i32 = crate::ui::cut_zoom_hand::PREVIEW_PANEL_W as i32;
const COLUMN_MIN_H_PX: i32 = crate::ui::cut_zoom_hand::PREVIEW_PANEL_H as i32;

pub(crate) const TRANSPORT_ROW_PX: i32 = 34;

pub(crate) const TICK_ROW_PX: i32 = 27;

pub(crate) const COLUMN_GAP_PX: i32 = 8;

pub fn build() -> gtk::Widget {
    install_page_css_once();
    let split = gtk::Paned::new(gtk::Orientation::Horizontal);
    split.set_position(PREVIEW_FRAME_W_PX);
    split.set_resize_start_child(false);
    split.set_shrink_start_child(false);
    split.set_wide_handle(false);

    // 560 px is also a request: the take band sizes its lane off its scroller's width.
    let upper = gtk::Box::new(gtk::Orientation::Vertical, 8);
    upper.set_widget_name("narrate-upper");
    let lower = gtk::Box::new(gtk::Orientation::Vertical, 8);
    lower.set_widget_name("narrate-lower");
    for half in [&upper, &lower] {
        half.set_hexpand(true);
        half.set_size_request(COLUMN_MIN_W_PX, -1);
        half.set_halign(gtk::Align::Fill);
    }
    let vsplit = gtk::Paned::new(gtk::Orientation::Vertical);
    vsplit.set_widget_name("narrate-left-split");
    vsplit.set_position(
        PREVIEW_FRAME_H_PX
            + TRANSPORT_ROW_PX
            + TICK_ROW_PX
            + 2 * COLUMN_GAP_PX
            + crate::ui::margins::DIVIDER_GAP_PX,
    );
    vsplit.set_wide_handle(false);
    // Neither half goes under its own minimum: shrinkable, the upper half was cut off from the top.
    vsplit.set_shrink_start_child(false);
    vsplit.set_shrink_end_child(false);
    vsplit.set_resize_start_child(false);
    vsplit.set_start_child(Some(&upper));
    vsplit.set_end_child(Some(&lower));

    let top_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    top_row.append(&spacer);
    let game_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    game_row.set_widget_name("narrate-game-row");
    let game_label = gtk::Label::new(Some("Original audio:"));
    game_label.add_css_class("dim-label");
    let game = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.02);
    game.set_widget_name("narrate-game-audio");
    game.set_size_request(140, -1);
    game.set_tooltip_text(Some(crate::produce_screen::tooltip("Original audio")));
    game_row.append(&game_label);
    game_row.append(&game);
    top_row.append(&game_row);
    upper.append(&top_row);

    let preview = gtk::Box::new(gtk::Orientation::Vertical, 0);
    preview.set_widget_name("narrate-preview");
    // Not `vexpand`: an expanding frame pushed the transport under the fold; `COLUMN_MIN_*` is only its floor.
    preview.set_size_request(COLUMN_MIN_W_PX, COLUMN_MIN_H_PX);
    preview.set_vexpand(true);
    preview.set_halign(gtk::Align::Fill);
    preview.set_tooltip_text(Some(
        "The finished frame with the narration mixed over the cut's sound",
    ));
    let picture = gtk::DrawingArea::new();
    picture.set_widget_name("narrate-picture");
    // Not `vexpand`, but with a request: expanding it rendered ~1170 px tall, without one GTK gave 2 px.
    picture.set_vexpand(false);
    picture.set_size_request(COLUMN_MIN_W_PX, COLUMN_MIN_H_PX);
    picture.add_css_class("narrate-plate");
    // F4.5 S1: the picture is its own toggle; it carries no drag, so no second gesture races.
    let picture_click = gtk::GestureClick::new();
    picture_click.connect_released(move |_click, _n, _x, _y| {
        press_preview_picture(&crate::ui::window::main_window());
    });
    picture.add_controller(picture_click);
    let video = gtk::Picture::new();
    video.set_widget_name("narrate-video");
    video.set_content_fit(gtk::ContentFit::Contain);
    video.set_can_shrink(true);
    video.set_size_request(COLUMN_MIN_W_PX, COLUMN_MIN_H_PX);
    video.add_css_class("video-plate");
    let stack = gtk::Overlay::new();
    stack.set_vexpand(true);
    stack.set_child(Some(&video));
    stack.add_overlay(&picture);
    picture.remove_css_class("narrate-plate");
    preview.append(&stack);
    upper.append(&preview);

    let transport = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    transport.set_widget_name("narrate-transport");
    transport.set_halign(gtk::Align::Fill);
    for (name, label, tip) in [
        (
            "narrate-back-3s",
            "\u{219a} 3 s",
            "back three seconds \u{2014} the reach the row's \u{25b6} auditions from",
        ),
        ("narrate-play", "\u{25b6}", "play or pause the preview"),
        (
            "narrate-forward-3s",
            "3 s \u{21a3}",
            "forward three seconds",
        ),
    ] {
        let button = gtk::Button::with_label(label);
        button.set_widget_name(name);
        button.set_tooltip_text(Some(tip));
        transport.append(&button);
    }
    let add_line = gtk::Button::from_icon_name(narrate_screen::ADD_LINE_ICON);
    add_line.set_widget_name("narrate-add-line");
    add_line.set_tooltip_text(Some("Add a line at this second"));
    transport.append(&add_line);

    let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.1);
    slider.set_draw_value(false);
    slider.set_widget_name("narrate-slider");
    slider.set_hexpand(true);
    slider.set_tooltip_text(Some(
        "The cut's own clock \u{2014} what the edit removed is not on this bar",
    ));
    transport.append(&slider);
    let clock = gtk::Label::new(Some(&narrate_screen::clock_line(0.0, 0.0, 0.0)));
    clock.set_widget_name("narrate-clock");
    clock.set_xalign(0.0);
    transport.append(&clock);

    let volume = narrate_volume::build();
    transport.append(&volume);
    upper.append(&transport);

    let voice_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    voice_row.set_widget_name("voice-row");
    let picker = narrate_picker::build();
    picker.set_hexpand(true);
    voice_row.append(&picker);
    let take_add = gtk::Button::from_icon_name(narrate_screen::ADD_LINE_ICON);
    take_add.set_widget_name("take-add");
    take_add.set_tooltip_text(Some(narrate_details::take_add_hint()));
    let take_remove = gtk::Button::from_icon_name(narrate_screen::TAKE_REMOVE_ICON);
    take_remove.set_widget_name("take-remove");
    take_remove.set_tooltip_text(Some(narrate_details::take_remove_hint()));
    let take_play = gtk::Button::with_label("\u{25b6}");
    take_play.set_widget_name("take-play");
    take_play.set_tooltip_text(Some("Play the takes from the red bar"));
    voice_row.append(&take_add);
    voice_row.append(&take_remove);
    voice_row.append(&take_play);
    let add_file = gtk::Button::with_label("Add file\u{2026}");
    add_file.set_widget_name("voice-add-file");
    add_file.set_tooltip_text(Some(&narrate_screen::add_file_tip()));
    voice_row.append(&add_file);
    lower.append(&voice_row);

    let (band_scroller, band) = crate::ui::narrate_band::build_band();
    band.set_tooltip_text(Some(narrate_screen::band_status(&[])));
    lower.append(&band_scroller);

    let sample_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    sample_row.set_widget_name("sample-row");
    let sample = gtk::Entry::new();
    sample.set_widget_name("sample-sentence");
    sample.set_text(narrate_screen::DEFAULT_SAMPLE);
    sample.set_tooltip_text(Some("Spoken in the selected voice"));
    sample.set_hexpand(true);
    sample_row.append(&sample);
    for (name, label, tip) in [
        ("sample-play", "\u{25b6}", "speak the sample in this voice"),
        ("sample-stop", "\u{23f9}", "stop the sample"),
        ("sample-reroll", "\u{27f3}", "a new take of the sample"),
    ] {
        let button = gtk::Button::with_label(label);
        button.set_widget_name(name);
        button.set_tooltip_text(Some(tip));
        sample_row.append(&button);
    }
    sample_row.append(&crate::ui::narrate_pitch::build_row(read_state().pitch));
    lower.append(&sample_row);

    let scroller = gtk::ScrolledWindow::new();
    // Vertical `Automatic`: nothing owns the adjustment, only the first row appeared with `External`. Horizontal
    // `Never`: a wrapped `TextView`'s huge natural width pushed the row's buttons past the window's edge.
    scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_min_content_height(240);
    scroller.set_max_content_height(560);
    scroller.set_propagate_natural_height(false);
    scroller.set_vexpand(true);
    scroller.set_vexpand_set(true);
    // A floor here is charged to the page half of `main-divider`; §1's pages ask for nothing they can scroll.
    scroller.set_size_request(-1, 560);
    let lines = gtk::ListBox::new();
    lines.set_widget_name("narrate-lines");
    scroller.set_child(Some(&lines));

    let right = gtk::Box::new(gtk::Orientation::Vertical, 6);
    right.set_hexpand(true);
    right.append(&scroller);

    let left = gtk::ScrolledWindow::new();
    left.set_widget_name("narrate-left-scroller");
    left.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    left.set_min_content_width(COLUMN_MIN_W_PX);
    left.set_child(Some(&vsplit));
    split.set_start_child(Some(&left));
    split.set_end_child(Some(&right));
    upcast_widget(split)
}

fn upcast_widget(w: gtk::Paned) -> gtk::Widget {
    w.upcast()
}

fn sync_scrub(window: &adw::ApplicationWindow, s: &NarrateState) {
    let Some(slider) =
        widget_in(window, "narrate-slider").and_then(|w| w.downcast::<gtk::Scale>().ok())
    else {
        return;
    };
    NARRATE_PAGE.with(
        |NarratePage {
             syncing_scrub: held,
             ..
         }| held.set(true),
    );
    slider.set_range(0.0, s.length.max(1.0));
    let at = cut_second(s);
    if (slider.value() - at).abs() > 0.01 {
        slider.set_value(at);
    }
    NARRATE_PAGE.with(
        |NarratePage {
             syncing_scrub: held,
             ..
         }| held.set(false),
    );
}

fn scrub_is_being_painted() -> bool {
    NARRATE_PAGE.with(|page| page.syncing_scrub.get())
}

pub(crate) fn paint_play_face(window: &adw::ApplicationWindow, playing: bool) {
    if let Some(play) = crate::ui::line_step_button(window, "narrate-play") {
        crate::ui::cut_record_play::set_steady_label(
            &play,
            if playing { "\u{23f8}" } else { "\u{25b6}" },
            &["\u{25b6}", "\u{23f8}"],
        );
    }
}

fn paint_head(window: &adw::ApplicationWindow) {
    let s = read_state();
    if let Some(clock) = label(window, "narrate-clock") {
        clock.set_text(&clock_text(&s));
    }
    sync_scrub(window, &s);
    crate::ui::narrate_band::follow_head(s.session);
    crate::ui::narrate_picture::repaint(window);
    crate::ui::narrate_band::repaint(window);
}

pub(crate) fn clock_text(s: &NarrateState) -> String {
    narrate_screen::clock_line(s.session, cut_second(s), s.length)
}

fn cut_second(s: &NarrateState) -> f64 {
    if s.segs.is_empty() {
        s.cut_at
    } else {
        crate::cut_play::cut_time(&s.segs, s.session).unwrap_or_else(|| {
            s.segs
                .iter()
                .filter(|seg| seg.e > seg.s && seg.e <= s.session)
                .map(|seg| seg.e - seg.s)
                .sum()
        })
    }
}

pub fn recordings_landed() {
    if let Some(window) = crate::ui::window::built_window() {
        if crate::ui::state(&window).page == crate::shell::Page::Narrate
            && widget_in(&window, "take-band").is_some()
        {
            refresh(&window);
        }
    }
}

pub fn refresh(window: &adw::ApplicationWindow) {
    install_page_css_once();
    let s = read_state();
    if let Some(clock) = label(window, "narrate-clock") {
        clock.set_text(&clock_text(&s));
    }
    paint_play_face(window, s.playing);
    paint_game_audio(window);
    if let Some(band) = widget_in(window, "take-band") {
        band.set_tooltip_text(Some(narrate_screen::band_status(&s.takes)));
    }
    crate::ui::narrate_band::repaint(window);
    crate::ui::narrate_band::show_only_with_recording(window);
    crate::ui::narrate_picture::repaint(window);
    sync_scrub(window, &s);
    crate::ui::narrate_band::follow_head(s.session);
    narrate_volume::mirror(window);
    narrate_picker::follow(window, s.narrators, &s.voice_files, &s.voice);
    draw_rows(window, &s);
    // Always re-wired: rows are rebuilt whole, so a same-length refresh would have dead buttons.
    wire_row_buttons(window);
}

fn draw_rows(window: &adw::ApplicationWindow, s: &NarrateState) {
    let list = widget_in(window, "narrate-lines").and_then(|w| w.downcast::<gtk::ListBox>().ok());
    let chosen = list
        .as_ref()
        .and_then(|list| list.selected_row())
        .map(|row| row.widget_name());
    let focused = list
        .as_ref()
        .is_some_and(|list| list.focus_child().is_some() || list.has_focus());
    NARRATE_PAGE.with(
        |NarratePage {
             rebuilding_rows: cell,
             ..
         }| cell.set(true),
    );
    draw_rows_now(window, s);
    if let (Some(list), Some(name)) = (list.as_ref(), chosen) {
        let mut index = 0;
        while let Some(row) = list.row_at_index(index) {
            if row.widget_name() == name {
                list.select_row(Some(&row));
                if focused {
                    row.grab_focus();
                }
                break;
            }
            index += 1;
        }
    }
    glib::idle_add_local_once(|| {
        NARRATE_PAGE.with(
            |NarratePage {
                 rebuilding_rows: cell,
                 ..
             }| cell.set(false),
        )
    });
}

fn draw_rows_now(window: &adw::ApplicationWindow, s: &NarrateState) {
    let Some(list) =
        widget_in(window, "narrate-lines").and_then(|w| w.downcast::<gtk::ListBox>().ok())
    else {
        return;
    };
    // Rebuilt whole: a moved line changes the sort order, and each button's index must match its entry.
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
    if s.entries.is_empty() {
        let placeholder = gtk::ListBoxRow::new();
        placeholder.set_widget_name("narrate-lines-empty");
        let note = gtk::Label::new(Some(narrate_screen::no_lines_note()));
        note.set_xalign(0.0);
        note.add_css_class("dim-label");
        placeholder.set_child(Some(&note));
        list.append(&placeholder);
        return;
    }
    let mut ordered: Vec<(usize, &Entry)> = s.entries.iter().enumerate().collect();
    ordered.sort_by(|(_, a), (_, b)| {
        a.s.partial_cmp(&b.s)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal))
    });
    let tree = crate::ui::window::narrate_session_tree();
    for (index, entry) in ordered.clone() {
        let (speech, measured) = line_speech(tree.as_ref(), entry, &s.voice);
        let row = crate::ui::narrate_row::build(
            index,
            entry,
            entry.s + entry.at,
            fit_for(entry, &ordered, &s.voice),
            narrate_screen::status(entry, measured, speech),
        );
        list.append(&row);
    }
}

/// F4.3: the clip's lines go through `narrate_screen::mirror_fit` together, so a warning is what the render does.
fn fit_for(entry: &Entry, all: &[(usize, &Entry)], voice: &str) -> Fit {
    if entry.text.is_empty() || !entry.pos.is_empty() {
        return Fit::Fits;
    }
    let tree = crate::ui::window::narrate_session_tree();
    let lines: Vec<(usize, f64, f64)> = all
        .iter()
        .filter(|(_, other)| other.s == entry.s && other.e == entry.e)
        .map(|(index, other)| {
            let spoken = if other.text.is_empty() || !other.pos.is_empty() {
                0.0
            } else {
                speech_for(tree.as_ref(), other, voice)
            };
            (*index, other.at, spoken)
        })
        .collect();
    let cut_ = crate::ui::window::newest_review_cut();
    let seg = cut_
        .segs
        .iter()
        .find(|seg| (seg.s - entry.s).abs() < 1e-6 && (seg.e - entry.e).abs() < 1e-6)
        .cloned()
        .unwrap_or(crate::cut::Seg {
            s: entry.s,
            e: entry.e,
            ..Default::default()
        });
    narrate_screen::fit_through_speeds(&seg, &cut_.fx, &lines)
}

fn speech_for(tree: Option<&crate::layout::Tree>, entry: &Entry, voice: &str) -> f64 {
    line_speech(tree, entry, voice).0
}

fn line_speech(tree: Option<&crate::layout::Tree>, entry: &Entry, voice: &str) -> (f64, bool) {
    let chars = entry.text.chars().count();
    let measured = tree.and_then(|tree| {
        crate::narrate_tts::take_seconds(tree, &crate::narration::key_for(entry, Some(voice)))
    });
    match narrate_screen::measured_char_rate(chars, measured.unwrap_or(0.0)) {
        Some(rate) if measured.is_some() => ((chars as f64 / rate).max(f64::EPSILON), true),
        _ => (
            narrate_screen::page_speech_seconds(chars, narrate_screen::SPEECH_CHARS_PER_SECOND),
            false,
        ),
    }
}

pub(crate) fn widget_in(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    let content = window.content()?;
    crate::ui::window::find_widget_by_name(&content, name)
}

fn label(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Label> {
    widget_in(window, name)?.downcast().ok()
}

pub struct PageDriver(adw::ApplicationWindow);

impl PageDriver {
    pub(crate) fn for_window(window: &adw::ApplicationWindow) -> Self {
        PageDriver(window.clone())
    }
}

impl narrate_preview_leg::PreviewPage for PageDriver {
    fn alive(&self) -> bool {
        crate::ui::window::window_alive(&self.0)
    }
    fn running(&self) -> bool {
        read_state().playing
    }

    fn head(&self) -> f64 {
        read_state().session
    }

    fn set_head(&self, at: f64) {
        mutate(|s| {
            s.session = at;
            if let Some(cut_at) = crate::cut_play::cut_time(&s.segs, at) {
                s.cut_at = cut_at;
            }
        });
        paint_head(&self.0);
    }

    fn tree(&self) -> Option<crate::layout::Tree> {
        crate::ui::window::narrate_session_tree()
    }

    fn cut(&self) -> crate::cut::Cut {
        self.tree()
            .map(|tree| crate::cut::load(&tree).unwrap_or_default())
            .unwrap_or_else(|| narrate_preview_leg::cut_of(read_state().segs, Vec::new()))
    }

    fn entries(&self) -> Vec<Entry> {
        read_state().entries
    }

    fn game_volume(&self) -> f64 {
        self.tree()
            .map(|tree| narrate_preview_leg::game_volume_for(&tree))
            .unwrap_or_else(|| crate::project::Produce::default().game_volume)
    }

    fn volume(&self) -> f64 {
        crate::ui::preview_volume()
    }

    fn say(&self, said: &str) {
        say(&self.0, said);
    }

    fn stopped(&self) {
        mutate(|state| {
            state.playing = false;
            state.started = false;
        });
        super::narrate_page_transport::publish_transport();
    }
}

pub fn offer_voice(name: &str) {
    mutate(|state| {
        if !state.voice_files.iter().any(|held| held == name) {
            state.voice_files.push(name.to_string());
            state.voice_files.sort();
        }
    });
}

thread_local! {
    static PITCH_PENDING: std::cell::RefCell<Option<glib::SourceId>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn show(window: &adw::ApplicationWindow, said: &str) -> String {
    if let Some(status) = crate::ui::window::find_status(window.upcast_ref()) {
        status.set_text(said);
    }
    said.to_string()
}

pub(crate) fn say(window: &adw::ApplicationWindow, said: &str) -> String {
    if let Some(status) = crate::ui::window::find_status(window.upcast_ref()) {
        status.set_text(said);
    }
    crate::ui::window::log_line(said);
    said.to_string()
}

pub use crate::ui::narrate_page_seek::{note_scrub_drag, press_back, press_forward, seek_preview};

pub use crate::ui::narrate_page_transport::{
    narrate_preview_playing, press_preview_picture, press_preview_stop,
};

use crate::ui::narrate_page_state::{NarratePage, PAGE as NARRATE_PAGE};
pub use crate::ui::narrate_page_take::{
    press_sample_play, press_sample_reroll, press_sample_stop, press_take_add, press_take_play,
    press_take_remove,
};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub fn press_narrate_add_line(window: &adw::ApplicationWindow) -> String {
    if read_state().playing {
        press_preview_stop(window);
    }
    let s = read_state();
    match narrate_screen::add_at_playhead(s.session, &s.segs, &s.entries) {
        Ok(at) => {
            let clip = s
                .segs
                .iter()
                .find(|seg| seg.s <= at && at < seg.e)
                .cloned()
                .unwrap_or_default();
            let offset = (at - clip.s).max(0.0);
            let said = if let Some(index) = narrate_edit::silent_marker_on(clip.s, &s.entries) {
                mutate(|state| state.entries[index].at = offset);
                format!(
                    "the silent marker became this line at {}",
                    narrate_screen::time_field(at)
                )
            } else {
                mutate(|state| {
                    state.entries.push(Entry {
                        s: clip.s,
                        e: clip.e,
                        at: offset,
                        ..Default::default()
                    });
                    crate::narration::sort_entries(&mut state.entries);
                });
                format!("a line starts at {}", narrate_screen::time_field(at))
            };
            refresh(window);
            crate::ui::narrate_text::note_structure_change(window);
            say(window, &said)
        }
        Err(refused) => {
            if let Some(start) = narrate_screen::near_line_start(s.session, &s.entries) {
                mutate(|state| {
                    state.session = start;
                    state.cut_at = start;
                });
                refresh(window);
            }
            say(window, &refused)
        }
    }
}

pub(crate) fn line_covered(s: &NarrateState, at: f64) -> bool {
    s.recording_covers_clip
        && (s.covered_spans.is_empty()
            || s.covered_spans
                .iter()
                .any(|(from, to)| *from <= at && at < *to))
}

pub fn press_line_speak(window: &adw::ApplicationWindow, index: usize) -> String {
    let s = read_state();
    let Some(entry) = s.entries.get(index) else {
        return say(window, narrate_details::nothing_picked());
    };
    let blank = entry.text.is_empty() && entry.pos.is_empty();
    let caption = !entry.pos.is_empty();
    let prev_speaks_at = narrate_screen::audition_floor(&s.entries, entry);
    let (case, said) = narrate_screen::audition(
        false,
        blank,
        caption,
        s.busy,
        index + 1,
        prev_speaks_at,
        entry.s + entry.at,
    );
    let (case, said) = if line_covered(&s, entry.s + entry.at) {
        (case, said)
    } else {
        narrate_screen::audition_without_recording(case, index + 1)
    };
    let line = match said {
        Some(said) => said,
        None => match case {
            Audition::Speak { from } => return speak_this_line(window, &s, entry, from),
            _ => narrate_screen::spoken_alone(index + 1),
        },
    };
    say(window, &line)
}

fn speak_this_line(
    window: &adw::ApplicationWindow,
    s: &NarrateState,
    entry: &Entry,
    from: f64,
) -> String {
    let driver = PageDriver(window.clone());
    let (game_volume, preview_volume) = (driver.game_volume(), driver.volume());
    narrate_page_speak::speak_and_audition(window, s, entry, from, game_volume, preview_volume)
}

pub fn press_line_reroll(window: &adw::ApplicationWindow, index: usize) -> String {
    let s = read_state();
    if crate::narrate_run::voice_is_captions_only(&s.voice) {
        return say(window, narrate_details::re_roll_captions_refusal());
    }
    let has_line = s
        .entries
        .get(index)
        .map(|entry| !entry.text.is_empty())
        .unwrap_or(false);
    let Some(refused) = narrate_screen::re_roll_refusal(index + 1, has_line) else {
        // §F4.7: roll + 1 first, so the next take is keyed on the new roll and the old wav stays for undo.
        mutate(|state| {
            if let Some(entry) = state.entries.get_mut(index) {
                entry.roll = narrate_edit::reroll(entry.roll);
            }
        });
        crate::ui::narrate_text::note_structure_change(window);
        let after = read_state();
        let Some(entry) = after.entries.get(index) else {
            return say(window, narrate_details::nothing_picked());
        };
        refresh(window);
        say(window, &narrate_details::new_take_status(index));
        return speak_this_line(window, &after, entry, entry.s + entry.at);
    };
    say(window, &refused)
}

pub fn apply_pitch(window: &adw::ApplicationWindow, semitones: f64) -> String {
    let pitch = mutate(|s| {
        s.pitch = narrate_screen::clamp_pitch(semitones);
        s.pitch
    });
    if let Some(why) = crate::ui::narrate_seed::note_pitch_for_session(pitch) {
        crate::ui::window::log_line(&format!("!!! could not save the pitch -- {why}"));
    }
    let voice = read_state().voice;
    crate::ui::narrate_pitch::show_value(window, pitch);
    show(window, &narrate_details::voice_line(&voice, pitch))
}

pub fn press_voice(window: &adw::ApplicationWindow, id: &str) -> String {
    let s = read_state();
    let dir = voices_dir_label();
    match voice_ref::pick_voice(id, s.narrators, &s.voice_files, &dir) {
        voice_ref::VoiceChoice::Refused(why) => say(window, &why),
        voice_ref::VoiceChoice::Silent(said) => {
            let _ = crate::ui::narrate_seed::note_voice_for_session(id);
            mutate(|state| state.voice = id.to_string());
            crate::ui::produce_page::set_voice(id);
            crate::ui::narrate_band::clear_hand();
            refresh(window);
            say(window, &said)
        }
        voice_ref::VoiceChoice::Chosen { id, said } => {
            if let Err(why) = crate::ui::narrate_seed::note_voice_for_session(&id) {
                crate::ui::window::log_line(&why);
                return say(window, voice_ref::INSTALL_FAILED);
            }
            mutate(|state| state.voice = id.clone());
            crate::ui::produce_page::set_voice(&id);
            crate::ui::narrate_band::clear_hand();
            refresh(window);
            say(window, &said)
        }
    }
}

pub(crate) fn voices_dir_label() -> String {
    crate::ui::narrate_voices::voices_folder()
        .display()
        .to_string()
}

pub fn wire(window: &adw::ApplicationWindow) {
    let win = window.clone();
    if let Some(tree) = crate::ui::window::narrate_session_tree() {
        set_state(crate::ui::narrate_seed::load_page(
            &tree,
            crate::ui::window::line_position().t,
        ));
    }
    if let Some(pitch) =
        widget_in(&win, "pitch-slider").and_then(|w| w.downcast::<gtk::Scale>().ok())
    {
        pitch.set_value(read_state().pitch);
        crate::ui::narrate_pitch::show_value(&win, read_state().pitch);
    }
    if let Some(button) = crate::ui::line_step_button(&win, "narrate-back-3s") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            press_back(&w);
        });
    }
    if let Some(button) = crate::ui::line_step_button(&win, "narrate-forward-3s") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            press_forward(&w);
        });
    }
    if let Some(button) = crate::ui::line_step_button(&win, "narrate-play") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            press_preview_picture(&w);
        });
    }
    if let Some(button) = crate::ui::line_step_button(&win, "narrate-add-line") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            press_narrate_add_line(&w);
        });
    }
    narrate_picker::wire(&win);
    wire_game_audio(&win);
    narrate_volume::wire(&win);
    if let Some(button) = crate::ui::line_step_button(&win, "take-add") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            let selection = crate::ui::narrate_band::live_selection().unwrap_or((0.0, 0.0));
            press_take_add(&w, selection);
        });
    }
    if let Some(button) = crate::ui::line_step_button(&win, "take-remove") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            let selection = crate::ui::narrate_band::live_selection().unwrap_or((0.0, 0.0));
            press_take_remove(&w, selection);
        });
    }
    if let Some(button) = crate::ui::line_step_button(&win, "voice-add-file") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            crate::ui::narrate_voices::press_add_file(&w);
        });
    }
    if let Some(button) = crate::ui::line_step_button(&win, "take-play") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            press_take_play(&w);
        });
    }
    if let Some(button) = crate::ui::line_step_button(&win, "sample-play") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            press_sample_play(&w);
        });
    }
    if let Some(button) = crate::ui::line_step_button(&win, "sample-stop") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            press_sample_stop(&w);
        });
    }
    if let Some(button) = crate::ui::line_step_button(&win, "sample-reroll") {
        let w = win.clone();
        button.connect_clicked(move |_| {
            press_sample_reroll(&w);
        });
    }
    if let Some(pitch) =
        widget_in(&win, "pitch-slider").and_then(|w| w.downcast::<gtk::Scale>().ok())
    {
        let w = win.clone();
        pitch.connect_value_changed(move |scale| {
            let value = scale.value();
            if let Some(earlier) = PITCH_PENDING.with(|slot| slot.borrow_mut().take()) {
                earlier.remove();
            }
            let id = glib::timeout_add_local(
                std::time::Duration::from_millis(narrate_screen::PITCH_APPLY_MS),
                {
                    let w = w.clone();
                    move || {
                        PITCH_PENDING.with(|slot| slot.borrow_mut().take());
                        apply_pitch(&w, value);
                        glib::ControlFlow::Break
                    }
                },
            );
            PITCH_PENDING.with(|slot| *slot.borrow_mut() = Some(id));
        });
    }
    crate::ui::narrate_band::attach(&win);
    crate::ui::narrate_picture::install_draw(&win);
    crate::ui::narrate_frame_wheel::install(&win);
    refresh(&win);
    wire_row_buttons(&win);

    if let Some(slider) =
        widget_in(&win, "narrate-slider").and_then(|w| w.downcast::<gtk::Scale>().ok())
    {
        let w = win.clone();
        slider.connect_value_changed(move |scale| {
            if scrub_is_being_painted() {
                return;
            }
            let segs = read_state().segs;
            let target = if segs.is_empty() {
                scale.value()
            } else {
                crate::cut_play::session_time(&segs, scale.value())
            };
            let forward = target >= read_state().session;
            note_scrub_drag(&w, target, Some(&segs), forward);
        });
    }

    if let Some(list) =
        widget_in(&win, "narrate-lines").and_then(|w| w.downcast::<gtk::ListBox>().ok())
    {
        let w = win.clone();
        list.connect_row_selected(move |list, row| {
            let Some(row) = row else { return };
            if NARRATE_PAGE.with(
                |NarratePage {
                     rebuilding_rows: cell,
                     ..
                 }| cell.get(),
            ) {
                return;
            }
            if row.widget_name() == "narrate-lines-empty" {
                return;
            }
            let mut index = 0usize;
            loop {
                match list.row_at_index(index as i32) {
                    Some(candidate) if candidate == *row => break,
                    Some(_) => index += 1,
                    None => return,
                }
            }
            let entries = read_state().entries;
            if let Some(at) = narrate_preview_leg::lead_in_of(&entries, index) {
                mutate(|s| s.session = at);
                paint_head(&w);
            }
        });
    }

    narrate_preview_leg::start_tick(std::rc::Rc::new(PageDriver(win.clone())));
    crate::ui::window::register_preview_player_slot();
    // The slots default to `started: true`, which would hand the bar to a preview this window never cued (§5).
    crate::ui::narrate_page_transport::publish_transport();
    refresh(&win);
}

fn wire_row_buttons(window: &adw::ApplicationWindow) {
    let count = read_state().entries.len();
    for index in 0..count {
        if let Some(button) = crate::ui::line_step_button(window, &format!("line-speak-{index}")) {
            let w = window.clone();
            button.connect_clicked(move |_| {
                press_line_speak(&w, index);
            });
        }
        if let Some(button) = crate::ui::line_step_button(window, &format!("line-reroll-{index}")) {
            let w = window.clone();
            button.connect_clicked(move |_| {
                press_line_reroll(&w, index);
            });
        }
        if let Some(button) =
            crate::ui::line_step_button(window, &format!("line-add-below-{index}"))
        {
            let w = window.clone();
            button.connect_clicked(move |_| {
                crate::ui::narrate_lines::press_line_add_below(&w, index);
            });
        }
        if let Some(button) = crate::ui::line_step_button(window, &format!("line-remove-{index}")) {
            let w = window.clone();
            button.connect_clicked(move |_| {
                crate::ui::narrate_lines::press_line_remove(&w, index);
            });
        }
        if let Some(field) =
            crate::ui::narrate_page::widget_in(window, &format!("line-time-{index}"))
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
        {
            let w = window.clone();
            field.connect_activate(move |field| {
                crate::ui::narrate_lines::press_line_move(&w, index, &field.text());
            });
        }
        if let Some(field) =
            crate::ui::narrate_page::widget_in(window, &format!("line-text-{index}"))
                .and_then(|w| w.downcast::<gtk::TextView>().ok())
        {
            let w = window.clone();
            field.buffer().connect_changed(move |_| {
                let text = crate::ui::narrate_row::box_text(&field);
                crate::ui::narrate_text::note_typing(&w, index, &text);
            });
        }
    }
}

pub(crate) fn paint_game_audio(window: &adw::ApplicationWindow) {
    let Some(row) = widget_in(window, "narrate-game-row") else {
        return;
    };
    let Some(scale) =
        widget_in(window, "narrate-game-audio").and_then(|w| w.downcast::<gtk::Scale>().ok())
    else {
        return;
    };
    let level = crate::ui::window::narrate_session_tree()
        .map(|tree| crate::narrate_preview_leg::game_volume_for(&tree))
        .unwrap_or_else(|| crate::project::Produce::default().game_volume);
    NARRATE_PAGE.with(
        |NarratePage {
             game_guard: guard, ..
         }| guard.set(true),
    );
    if (scale.value() - level).abs() > 1e-9 {
        scale.set_value(level);
    }
    NARRATE_PAGE.with(
        |NarratePage {
             game_guard: guard, ..
         }| guard.set(false),
    );
    let set_by = crate::ui::profile_form::sets_row("Original audio");
    row.set_sensitive(set_by.is_none());
    row.set_tooltip_text(
        set_by
            .map(|name| format!("Set by the profile {name} \u{2014} change it in Profiles"))
            .as_deref(),
    );
}

fn wire_game_audio(window: &adw::ApplicationWindow) {
    let Some(scale) =
        widget_in(window, "narrate-game-audio").and_then(|w| w.downcast::<gtk::Scale>().ok())
    else {
        return;
    };
    scale.connect_value_changed(|scale| {
        if NARRATE_PAGE.with(
            |NarratePage {
                 game_guard: guard, ..
             }| guard.get(),
        ) {
            return;
        }
        let value = scale.value();
        crate::ui::produce_page::set_game_volume(value);
        if let Some(session) =
            WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
        {
            session.borrow_mut().produce.game_volume = value;
        }
    });
}
