//! The Settings dialog's Test rows (spec/03-shell.md §5, spec/inventory/shell.md §D).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use gtk4 as gtk;

use super::settings_info;
use super::settings_servers;
use crate::checks;
use crate::machine_store;
use crate::model_list;
use crate::settings::Conf;
pub use crate::ui::settings_doors::*;
pub(crate) use crate::ui::settings_wire::*;

pub type Answer = Result<String, String>;

pub type Provider = Arc<dyn Fn(&str, &str) -> Answer + Send + Sync>;

/// What the model is for, and what empty and `none` mean (04 F1.11).
pub const TIMING_TIP: &str = "A speech recognizer that times its own words (Parakeet-TDT, 25 European languages). Where \
the aligner squeezed a word at a cut edge, Prepare asks it where that word starts. Empty = any Parakeet-TDT model the \
server serves; none = no check, the word stays as the aligner placed it.";

const KINDS: [(&str, &str); 14] = [
    ("llm", "LLM"),
    ("llm-vision", "LLM vision"),
    ("decision", "decision model"),
    ("ffmpeg", "ffmpeg"),
    ("firefox", "firefox"),
    ("audio", "audio.cpp"),
    ("tts", "TTS model"),
    ("asr", "ASR model"),
    ("diar", "diarization model"),
    ("sep", "separation model"),
    ("aligner", "forced aligner"),
    ("timing", "timing check"),
    ("sd", "sd.cpp"),
    ("video", "video server"),
];

thread_local! {
    /// Tests pressed and not yet answered, across every open dialog: what [`wait_for_tests`] waits out.
    static IN_FLIGHT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const ANSWER_POLL: std::time::Duration = std::time::Duration::from_millis(50);

pub fn wait_for_tests(limit: std::time::Duration) -> bool {
    let started = std::time::Instant::now();
    let context = glib::MainContext::default();
    while IN_FLIGHT.with(|n| n.get()) > 0 {
        if started.elapsed() >= limit {
            return false;
        }
        if !context.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    true
}

fn name_for(key: &str) -> &'static str {
    KINDS
        .iter()
        .find(|(kind, _)| *kind == key)
        .map(|(_, name)| *name)
        .unwrap_or("setting")
}

pub fn press_test(key: &str, typed: &str, answer: Answer) -> checks::Phase {
    let mut row = checks::TestRow::new(name_for(key));
    row.press(typed);
    row.finish(answer);
    row.phase.clone()
}

pub fn busy_spinner() -> gtk::Widget {
    let made = glib::Type::from_name("AdwSpinner")
        .filter(|kind| kind.is_a(gtk::Widget::static_type()))
        .and_then(|kind| glib::Object::with_type(kind).downcast::<gtk::Widget>().ok());
    let spinner = made.unwrap_or_else(|| gtk::Spinner::new().upcast());
    spinner.set_size_request(16, 16);
    spinner
}

pub const LOG_FILE_LABEL: &str = "Write the full log to a file";
pub const LOG_FILE_TIP: &str = "Every log line, with its time, is also written to naivepost.log in the open \
     project folder \u{2014} the command lines and the per-recording lines the log pane leaves out included. \
     For looking into a run afterwards.";

pub fn paint_badge(badge: &gtk::Label, phase: &checks::Phase) {
    let spinner = badge
        .prev_sibling()
        .filter(|w| w.widget_name().starts_with("spinner-"));
    let running = matches!(phase, checks::Phase::Running);
    if let Some(spinner) = spinner.as_ref() {
        // libadwaita's spinner turns when shown; GTK's own (the fallback) has to be told as well.
        spinner.set_visible(running);
        if let Some(own) = spinner.downcast_ref::<gtk::Spinner>() {
            own.set_spinning(running);
        }
    }
    match phase {
        checks::Phase::Idle => {
            badge.set_text("");
            badge.set_tooltip_text(None::<&str>);
        }
        checks::Phase::Running => {
            // §5: "shows a spinner then ✓/✗"; a row with no spinner keeps the ellipsis.
            badge.set_text(if spinner.is_some() { "" } else { "\u{2026}" });
            badge.set_tooltip_text(Some("testing\u{2026}"));
        }
        checks::Phase::Finished(verdict) => {
            let passed = verdict.is_ok();
            badge.set_text(if passed { "\u{2713}" } else { "\u{2717}" });
            badge.remove_css_class("test-ok");
            badge.remove_css_class("test-bad");
            badge.add_css_class(if passed { "test-ok" } else { "test-bad" });
            let detail = verdict.as_ref().unwrap_or_else(|reason| reason);
            badge.set_tooltip_text(Some(detail));
        }
    }
}

thread_local! {
    pub(crate) static OPEN: RefCell<Vec<Rc<Dialog>>> = const { RefCell::new(Vec::new()) };
}

pub(crate) struct Dialog {
    pub(crate) window: adw::Window,
    pub(crate) store: RefCell<Option<machine_store::Store>>,
    /// The 600 ms beat's origin, so `flush`/`touched` get one consistent "now".
    pub(crate) started: std::time::Instant,
    pub(crate) this: RefCell<Option<Rc<Dialog>>>,
    pub(crate) entries: RefCell<Vec<(String, gtk::Entry)>>,
    pub(crate) badges: RefCell<Vec<(String, gtk::Label)>>,
    pub(crate) buttons: RefCell<Vec<(String, gtk::Button)>>,
    pub(crate) fetched: RefCell<Vec<String>>,
    pub(crate) list: gtk::DropDown,
    /// Set while a save timer waits, so a burst of keystrokes arms one timeout, not fifty.
    pub(crate) save_armed: Rc<std::cell::Cell<bool>>,
    pub(crate) log_view: gtk::TextView,
    pub(crate) log_expander: gtk::Expander,
    pub(crate) test_log: RefCell<checks::TestLog>,
    pub(crate) provider: Provider,
}

impl Dialog {
    pub(crate) fn now(&self) -> std::time::Duration {
        self.started.elapsed()
    }

    pub(crate) fn typed_all(&self) -> Vec<(String, String)> {
        self.entries
            .borrow()
            .iter()
            .map(|(key, entry)| (key.clone(), entry.text().to_string()))
            .collect()
    }

    pub(crate) fn seed_entries(&self) {
        let base = self.store_base();
        let seeded: Vec<(String, String)> = self
            .entries
            .borrow()
            .iter()
            .filter_map(|(key, _)| {
                machine_store::text_for(&base, key).map(|value| (key.clone(), value))
            })
            .collect();
        for (key, value) in seeded {
            if let Some(entry) = self.entries.borrow().iter().find(|(row, _)| *row == key) {
                entry.1.set_text(&value);
            }
        }
    }

    pub(crate) fn typed_conf(&self) -> Conf {
        let mut conf = if self.store.borrow().is_some() {
            self.store_base()
        } else {
            crate::settings::from_environment()
                .and_then(|paths| crate::settings::read(&paths).ok())
                .unwrap_or_default()
        };
        for (key, value) in self.typed_all() {
            machine_store::set_field(&mut conf, &key, &value);
        }
        conf
    }

    pub(crate) fn store_base(&self) -> Conf {
        self.store
            .borrow()
            .as_ref()
            .map(|store| store.base_conf())
            .unwrap_or_default()
    }

    /// Seeds the boxes from `conf` with §5's no-Save beat unarmed: a snapshot must not touch `$XDG_CONFIG_HOME`.
    pub(crate) fn paint_from(&self, conf: &Conf) {
        for (key, entry) in self.entries.borrow().iter() {
            if let Some(value) = machine_store::text_for(conf, key) {
                entry.set_text(&value);
            }
        }
    }

    pub(crate) fn touched(self: &Rc<Self>) {
        let owed = {
            let mut store = self.store.borrow_mut();
            match store.as_mut() {
                Some(store) => {
                    store.touched(self.now());
                    store.due_at()
                }
                None => return,
            }
        };
        if owed.is_none() || self.save_armed.get() {
            return;
        }
        self.save_armed.set(true);
        let owned = Rc::clone(
            &self
                .this
                .borrow()
                .clone()
                .expect("the dialog holds itself while open"),
        );
        glib::timeout_add_local(checks::CONF_SAVE_WAIT, move || owned.land_save());
    }

    pub(crate) fn land_save(self: &Rc<Self>) -> glib::ControlFlow {
        self.save_armed.set(false);
        let (line, still_due) = {
            let mut store = self.store.borrow_mut();
            match store.as_mut() {
                Some(store) => (store.flush(self.now(), &self.typed_all()), store.due_at()),
                None => return glib::ControlFlow::Break,
            }
        };
        if let Ok(Some(line)) = line {
            self.note(&line);
        }
        settings_servers::persist(&|line: &str| self.note(line));
        // A keystroke inside the beat moved the write back and `touched` arms no second timer: wait out the rest.
        if let Some(due) = still_due {
            self.save_armed.set(true);
            let owned = Rc::clone(self);
            glib::timeout_add_local(due.saturating_sub(self.now()), move || owned.land_save());
        }
        glib::ControlFlow::Break
    }

    pub(crate) fn close_store(&self) {
        let taken = self.store.borrow_mut().take();
        if let Some(mut store) = taken {
            if let Ok(Some(line)) = store.on_close(&self.typed_all()) {
                self.note(&line);
            }
        }
        settings_servers::close(&|line: &str| self.note(line));
    }

    pub(crate) fn note(&self, line: &str) {
        let buffer = self.log_view.buffer();
        let mut end = buffer.end_iter();
        buffer.insert(&mut end, &format!("settings: {line}\n"));
        crate::ui::window::log_line(&format!("settings: {line}"));
    }

    pub(crate) fn typed(&self, key: &str) -> String {
        self.entries
            .borrow()
            .iter()
            .find(|(row, _)| row == key)
            .map(|(_, entry)| entry.text().to_string())
            .unwrap_or_default()
    }

    pub(crate) fn badge(&self, key: &str) -> Option<gtk::Label> {
        self.badges
            .borrow()
            .iter()
            .find(|(row, _)| row == key)
            .map(|(_, label)| label.clone())
    }

    pub(crate) fn entry(&self, key: &str) -> Option<gtk::Entry> {
        self.entries
            .borrow()
            .iter()
            .find(|(row, _)| row == key)
            .map(|(_, entry)| entry.clone())
    }

    pub(crate) fn report(&self, key: &str, phase: &checks::Phase) {
        if let Some(badge) = self.badge(key) {
            paint_badge(&badge, phase);
        }
        let checks::Phase::Finished(verdict) = phase else {
            return;
        };
        let line = checks::log_line(name_for(key), verdict);
        self.test_log
            .borrow_mut()
            .push(line.clone(), verdict.is_ok());
        self.paint_log();
        // It may open itself, never close: a log the person opened stays open through a passing verdict.
        if self.test_log.borrow().open {
            self.log_expander.set_expanded(true);
        }
        crate::ui::window::log_line(&line);
    }

    pub(crate) fn paint_log(&self) {
        let buffer = self.log_view.buffer();
        let body: String = self
            .test_log
            .borrow()
            .lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect();
        buffer.set_text(&body);
    }

    pub(crate) fn ask(self: &Rc<Self>, key: &str) {
        let typed = self.typed(key);
        self.report(key, &checks::Phase::Running);
        let row = key.to_string();
        let asked = typed.clone();
        self.off_thread(key, typed, move |dialog, answer| {
            dialog.report(&row, &press_test(&row, &asked, answer));
        });
    }

    pub(crate) fn off_thread(
        self: &Rc<Self>,
        key: &str,
        typed: String,
        then: impl FnOnce(&Rc<Self>, Answer) + 'static,
    ) {
        let provider = Arc::clone(&self.provider);
        let conf = self.typed_conf();
        let row = key.to_string();
        let worker = std::thread::spawn(move || {
            // The typed boxes are a thread-local of the probe module, so they are laid over on this thread.
            crate::settings_probe::with_typed(conf, || provider(&row, &typed))
        });
        IN_FLIGHT.with(|n| n.set(n.get() + 1));
        let dialog = Rc::clone(self);
        let mut worker = Some(worker);
        let mut then = Some(then);
        glib::timeout_add_local(ANSWER_POLL, move || {
            if !worker.as_ref().is_some_and(|w| w.is_finished()) {
                return glib::ControlFlow::Continue;
            }
            let answer = worker
                .take()
                .expect("polled until finished, taken once")
                .join()
                .unwrap_or_else(|_| {
                    Err("the test stopped unexpectedly -- see the terminal".to_string())
                });
            if let Some(then) = then.take() {
                then(&dialog, answer);
            }
            IN_FLIGHT.with(|n| n.set(n.get().saturating_sub(1)));
            glib::ControlFlow::Break
        });
    }

    pub(crate) fn fetch_models(self: &Rc<Self>) {
        let typed = self.typed("server");
        self.report(FETCH_KEY, &checks::Phase::Running);
        let asked = typed.clone();
        self.off_thread(FETCH_KEY, typed, move |dialog, listed| {
            dialog.show_listing(&asked, listed)
        });
    }

    pub(crate) fn show_listing(&self, typed: &str, listed: Answer) {
        let typed = typed.to_string();
        match listed {
            Ok(body) => {
                let ids = model_list::parse_ids(
                    &serde_json::from_str(&body).unwrap_or_else(|_| serde_json::json!({})),
                );
                let strings = gtk::StringList::new(&[]);
                for id in &ids {
                    strings.append(id);
                }
                self.list.set_model(Some(&strings));
                self.list.set_selected(gtk::INVALID_LIST_POSITION);
                *self.fetched.borrow_mut() = ids;
                let verdict = model_list::list_verdict(self.fetched.borrow().as_slice());
                self.report(FETCH_KEY, &press_test(FETCH_KEY, &typed, verdict));
            }
            Err(reason) => {
                self.report(FETCH_KEY, &press_test(FETCH_KEY, &typed, Err(reason)));
            }
        }
    }

    pub(crate) fn use_model(&self) {
        let chosen = if self.list.selected() == gtk::INVALID_LIST_POSITION {
            String::new()
        } else {
            // `string()` is the only way to read a `StringObject` (`GStr` is unsized).
            self.list
                .selected_item()
                .and_then(|item| item.downcast::<gtk::StringObject>().ok())
                .map(|obj| obj.string().to_string())
                .unwrap_or_default()
        };
        let ids = self.fetched.borrow().clone();
        // Into Model or Decision, whichever was entered last: the press itself takes the focus.
        let target = USE_TARGET.with(|target| target.borrow().clone());
        match model_list::use_choice(&ids, &chosen) {
            Ok(id) => {
                if let Some(entry) = self
                    .entries
                    .borrow()
                    .iter()
                    .find(|(k, _)| *k == target)
                    .map(|(_, e)| e)
                {
                    entry.set_text(&id);
                }
                let label = if target == "decision" {
                    "Decision"
                } else {
                    "Model"
                };
                self.report(
                    USE_KEY,
                    &press_test(USE_KEY, &chosen, Ok(format!("{label} set to {id}"))),
                );
            }
            Err(reason) => {
                self.report(USE_KEY, &press_test(USE_KEY, &chosen, Err(reason)));
            }
        }
    }

    pub(crate) fn ask_all(self: &Rc<Self>) {
        for (key, _) in KINDS {
            self.ask(key);
        }
    }
}

pub fn close_on_escape() -> gtk::ShortcutController {
    let keys = gtk::ShortcutController::new();
    keys.set_name(Some("settings-escape"));
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::CallbackAction::new(|widget, _| {
            if let Some(window) = widget.downcast_ref::<gtk::Window>() {
                window.close();
            }
            glib::Propagation::Stop
        })),
    ));
    keys
}

pub const DIALOG_WIDTH_PX: i32 = 960;

pub const LOG_LINES: i32 = 10;

pub fn log_lines_px(view: &gtk::TextView) -> i32 {
    let rows = vec!["x"; LOG_LINES as usize].join("\n");
    view.create_pango_layout(Some(&rows)).pixel_size().1 + view.top_margin() + view.bottom_margin()
}

/// One row of the grid: a caption, its entry with spinner and badge, and a Test button when the row has a check
/// of its own.
struct Row {
    label: &'static str,
    /// Names the entry, the spinner and the badge, and the Test button when there is one.
    key: &'static str,
    placeholder: String,
    secret: bool,
    /// The Test button's tooltip; `None` draws no button.
    test_tip: Option<String>,
}

impl Row {
    fn plain(label: &'static str, key: &'static str, placeholder: impl Into<String>) -> Row {
        Row {
            label,
            key,
            placeholder: placeholder.into(),
            secret: false,
            test_tip: None,
        }
    }

    /// Sent as a bearer token to the server on the row above; typed unseen and tested with that server.
    fn api_key(key: &'static str) -> Row {
        Row {
            secret: true,
            ..Row::plain("API key", key, "")
        }
    }

    fn tested(
        label: &'static str,
        key: &'static str,
        placeholder: impl Into<String>,
        tip: impl Into<String>,
    ) -> Row {
        Row {
            test_tip: Some(tip.into()),
            ..Row::plain(label, key, placeholder)
        }
    }
}

fn divider(grid: &gtk::Grid, row: i32, section: &str, cells: u32) {
    let key = settings_info::section_key(section).unwrap_or(section);
    let line = gtk::Separator::new(gtk::Orientation::Horizontal);
    line.set_widget_name(&format!("settings-separator-{key}"));
    grid.attach(&line, 0, row, cells as i32, 1);
}

pub fn build_from(parent: Option<&gtk::Window>, provider: Provider, conf: &Conf) -> adw::Window {
    let dialog = build_owned(parent, provider);
    dialog.paint_from(conf);
    dialog.window.clone()
}

fn build_owned(parent: Option<&gtk::Window>, provider: Provider) -> Rc<Dialog> {
    let window = adw::Window::new();
    window.set_title(Some("Settings"));
    window.set_modal(true);
    window.set_transient_for(parent);
    // §5: 960 wide, so the longest placeholder and a model id read whole.
    window.set_default_width(DIALOG_WIDTH_PX);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
    root.set_margin_start(18);
    root.set_margin_end(18);
    root.set_margin_top(12);
    root.set_margin_bottom(12);

    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(8);
    const COL_SECTION: i32 = 0;
    const COL_LABEL: i32 = 1;
    const COL_BOX: i32 = 2;
    const COL_BADGE: i32 = 3;
    const COL_TEST: i32 = 4;
    const CELLS: u32 = 6;
    let mut row = 0;

    let add = |section: Option<&str>, line: &Row, row: i32, grid: &gtk::Grid| {
        let entry_key = line.key;
        if let Some(section) = section {
            // §5: the heading, its ⓘ and "optional" share one box in column 0 (`Audio ⓘ optional`).
            let head = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            let key = settings_info::section_key(section);
            head.set_widget_name(&format!("settings-section-{}", key.unwrap_or(section)));
            let title =
                gtk::Label::new(Some(section.strip_suffix(" (optional)").unwrap_or(section)));
            title.add_css_class("heading");
            title.set_halign(gtk::Align::Start);
            head.append(&title);
            if let Some(key) = key {
                if let Some(info) = settings_info::info_button(key) {
                    head.append(&info);
                }
                if settings_info::is_optional(section) {
                    let optional = gtk::Label::new(Some(settings_info::OPTIONAL_WORD));
                    optional.add_css_class("dim-label");
                    head.append(&optional);
                }
            }
            match key.and_then(settings_servers::section_of) {
                Some(servers) => {
                    let column = gtk::Box::new(gtk::Orientation::Vertical, 4);
                    column.append(&head);
                    column.append(&settings_servers::row(servers));
                    column.set_valign(gtk::Align::Start);
                    // Over the section's first two rows (server and key), so the server row is not twice as tall.
                    grid.attach(&column, COL_SECTION, row, 1, 2);
                }
                None => grid.attach(&head, COL_SECTION, row, 1, 1),
            }
        }
        let caption = gtk::Label::new(Some(line.label));
        caption.set_halign(gtk::Align::End);
        grid.attach(&caption, COL_LABEL, row, 1, 1);

        let entry = gtk::Entry::new();
        entry.set_widget_name(&format!("entry-{entry_key}"));
        entry.set_placeholder_text(Some(&line.placeholder));
        entry.set_hexpand(true);
        entry.set_valign(gtk::Align::Center);
        if line.secret {
            entry.set_visibility(false);
        }
        grid.attach(&entry, COL_BOX, row, 1, 1);

        let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        cell.set_halign(gtk::Align::Center);
        // libadwaita's spinner by type name: current Adwaita ships no `process-working-symbolic` for GTK's,
        // and the binding offers it only from 1.6. An older libadwaita gets GTK's spinner.
        let spinner = busy_spinner();
        spinner.set_widget_name(&format!("spinner-{entry_key}"));
        spinner.set_visible(false);
        cell.append(&spinner);
        let badge = gtk::Label::new(None);
        badge.set_widget_name(&format!("badge-{entry_key}"));
        badge.set_width_chars(2);
        cell.append(&badge);
        grid.attach(&cell, COL_BADGE, row, 1, 1);

        if let Some(tip) = &line.test_tip {
            let test = gtk::Button::with_label("Test");
            test.set_widget_name(&format!("test-{entry_key}-button"));
            test.set_tooltip_text(Some(tip));
            grid.attach(&test, COL_TEST, row, 1, 1);
        }
    };

    let mut audio = vec![
        Row::tested(
            "Server",
            "audio",
            format!("empty = {}", crate::services::audio_default()),
            "Check the server answers and can narrate",
        ),
        Row::api_key("audio-key"),
    ];
    for (label, task) in checks::AUDIO_ROWS {
        let key = match task {
            "clon" => "tts",
            "asr" => "asr",
            "diar" => "diar",
            _ => "sep",
        };
        audio.push(Row::tested(
            label,
            key,
            "model id as the audio.cpp server lists it",
            format!("Check this id is served and declared for task {task:?}"),
        ));
    }
    audio.push(Row::tested(
        "Forced aligner",
        "aligner",
        "empty = whatever the server serves for \"align\"",
        "What aligns; none is a success \u{2014} cut points come off the waveform",
    ));
    audio.push(Row::tested(
        "Timing check",
        "timing",
        "empty = any Parakeet-TDT the server serves; none = off",
        TIMING_TIP,
    ));
    let sections = [
        (
            "Writing",
            vec![
                Row::plain(
                    "Server",
                    "server",
                    format!("empty = {}", crate::services::llm_default()),
                ),
                Row::api_key("llm-key"),
                Row::tested(
                    "Model",
                    "llm",
                    "model id exactly as the server lists it",
                    "Ask this server and model for one short completion",
                ),
                Row::tested(
                    "Vision",
                    "llm-vision",
                    "nothing to type: Test shows the Model a red square",
                    "Show this model a small sample image and check it names what it sees",
                ),
                Row::tested(
                    "Decision",
                    "decision",
                    "empty = the Model above; a fast vision model, e.g. Clef",
                    "Prepare asks this model whether a slide's text changed between two frames (the text \
gate); empty asks the Model above. Test sends the gate's own question with one picture shown twice, and \
checks the model answers through judge_text that nothing changed",
                ),
            ],
        ),
        (
            "Cutting",
            vec![
                Row::tested(
                    "ffmpeg",
                    "ffmpeg",
                    "empty = PATH (ffprobe taken from the same folder)",
                    "Check the build has the filters and encoders the steps use",
                ),
                Row::tested(
                    "firefox",
                    "firefox",
                    "path, or \"off\" for no web search",
                    "Run one headless search, or accept \"off\"",
                ),
            ],
        ),
        ("Audio (optional)", audio),
        (
            "Drawing (optional)",
            vec![
                Row::tested(
                    "Server",
                    "sd",
                    format!("empty = {}", crate::services::image_default()),
                    "Report the weights sd-server has loaded",
                ),
                Row::api_key("sd-key"),
            ],
        ),
        (
            "Video (optional)",
            vec![
                Row::tested(
                    "Server",
                    "video",
                    "empty = choppy recordings are named, not repaired",
                    "Ask the frame-interpolation service whether it is up",
                ),
                Row::api_key("video-key"),
            ],
        ),
    ];
    for (at, (section, lines)) in sections.iter().enumerate() {
        if at > 0 {
            divider(&grid, row, section, CELLS);
            row += 1;
        }
        for (nth, line) in lines.iter().enumerate() {
            add((nth == 0).then_some(*section), line, row, &grid);
            row += 1;
        }
        if at == 0 {
            // Fetch models: nothing on this row reaches past the Test column; the dropdown takes the box column alone.
            let fetch = gtk::Button::with_label("Fetch models");
            fetch.set_widget_name("fetch-models-button");
            fetch.set_tooltip_text(Some("List the models this server serves"));
            grid.attach(&fetch, COL_LABEL, row, 1, 1);
            let list = gtk::DropDown::from_strings(&[]);
            list.set_widget_name("model-list");
            grid.attach(&list, COL_BOX, row, 1, 1);
            let use_choice = gtk::Button::with_label("Use");
            use_choice.set_widget_name("use-model-button");
            use_choice.set_tooltip_text(Some(
                "Copy the chosen id into the model box you were last in: Model, or Decision",
            ));
            grid.attach(&use_choice, COL_TEST, row, 1, 1);
            let marks = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            marks.set_halign(gtk::Align::Center);
            for key in [FETCH_KEY, USE_KEY] {
                let badge = gtk::Label::new(None);
                badge.set_widget_name(&format!("badge-{key}"));
                badge.set_width_chars(2);
                badge.set_valign(gtk::Align::Center);
                marks.append(&badge);
            }
            grid.attach(&marks, COL_BADGE, row, 1, 1);
            row += 1;
        }
    }

    root.append(&grid);

    let all = gtk::Button::with_label("Test All");
    all.set_widget_name("test-all-button");
    all.set_tooltip_text(Some("Run every test above and report each one"));
    let last_line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let log_file = gtk::CheckButton::with_label(LOG_FILE_LABEL);
    log_file.set_widget_name("log-file-tick");
    log_file.set_tooltip_text(Some(LOG_FILE_TIP));
    log_file.set_hexpand(true);
    last_line.append(&log_file);
    last_line.append(&all);
    root.append(&last_line);

    let log_expander = gtk::Expander::new(Some("Log"));
    log_expander.set_widget_name("settings-log-expander");
    let log_view = gtk::TextView::new();
    crate::ui::margins::text_box(&log_view);
    log_view.set_widget_name("settings-log");
    log_view.set_editable(false);
    log_view.set_monospace(true);
    // §5: LOG_LINES tall and scrolls; a bare TextView would push the sections up with every Test All.
    let log_scroller = gtk::ScrolledWindow::new();
    log_scroller.set_widget_name("settings-log-scroller");
    let tall = log_lines_px(&log_view);
    log_scroller.set_min_content_height(tall);
    log_scroller.set_max_content_height(tall);
    log_scroller.set_child(Some(&log_view));
    super::log_paint::follow_end(&log_scroller, &log_view);
    log_expander.set_child(Some(&log_scroller));
    root.append(&log_expander);

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_widget_name("settings-header");
    view.add_top_bar(&header);
    view.set_content(Some(&root));
    window.set_content(Some(&view));
    window.add_controller(close_on_escape());

    // The Test pairing is read off the widget names, so a row added above cannot be left unwired.
    let dialog = Rc::new(Dialog {
        window: window.clone(),
        entries: RefCell::new(vec![]),
        badges: RefCell::new(vec![]),
        buttons: RefCell::new(vec![]),
        fetched: RefCell::new(vec![]),
        list: crate::ui::widgets::find::<gtk::DropDown>(&window, "model-list")
            .expect("the dialog builds model-list"),
        log_view,
        log_expander,
        test_log: RefCell::new(checks::TestLog::new()),
        provider,
        // No config folder at all leaves it `None`: the dialog still tests, with nowhere to save.
        store: RefCell::new(
            crate::settings::from_environment()
                .and_then(|paths| machine_store::Store::open(&paths).ok()),
        ),
        started: std::time::Instant::now(),
        save_armed: Rc::new(std::cell::Cell::new(false)),
        this: RefCell::new(None),
    });
    *dialog.this.borrow_mut() = Some(Rc::clone(&dialog));
    // The Test wiring fills `entries`, so the save wiring comes after it.
    wire_buttons(&dialog);
    register_value_boxes(&dialog);
    wire_use_target(&dialog);
    dialog.seed_entries();
    wire_entries_to_store(&dialog);
    wire_servers(&dialog);
    log_file.set_active(
        dialog
            .store
            .borrow()
            .as_ref()
            .is_some_and(|store| crate::log_file::is_on(&store.base_conf())),
    );
    {
        let owned = Rc::clone(&dialog);
        log_file.connect_toggled(move |tick| {
            let on = tick.is_active();
            if let Some(store) = owned.store.borrow_mut().as_mut() {
                store.adopt(|conf| conf.log_file = if on { "on".into() } else { String::new() });
            }
            owned.touched();
            crate::log_file::forget();
        });
    }
    dialog
}

pub const FETCH_KEY: &str = "fetch-models";

pub const USE_KEY: &str = "use-model";

thread_local! {
    /// The one of Model (`llm`) and Decision (`decision`) entered last.
    pub(crate) static USE_TARGET: RefCell<String> = RefCell::new("llm".to_string());
}

pub(crate) fn test_keys() -> [&'static str; 14] {
    [
        "llm",
        "llm-vision",
        "decision",
        "ffmpeg",
        "firefox",
        "audio",
        "tts",
        "asr",
        "diar",
        "sep",
        "aligner",
        "timing",
        "sd",
        "video",
    ]
}

pub fn no_probe() -> Provider {
    Arc::new(|key, _| {
        Err(format!(
            "nothing wired to probe {key} -- run this in a real session"
        ))
    })
}

pub fn open_with(parent: &adw::ApplicationWindow, provider: Provider) -> adw::Window {
    let dialog = build_owned(Some(parent.upcast_ref()), provider);
    let owned = Rc::clone(&dialog);
    dialog.window.connect_close_request(move |_| {
        owned.close_store();
        OPEN.with(|open| open.borrow_mut().retain(|held| !Rc::ptr_eq(held, &owned)));
        glib::Propagation::Proceed
    });
    OPEN.with(|open| open.borrow_mut().push(Rc::clone(&dialog)));
    dialog.window.present();
    dialog.window.clone()
}

pub fn dialog_open(_window: &adw::ApplicationWindow) -> bool {
    OPEN.with(|open| !open.borrow().is_empty())
}

pub fn flush_owed() -> usize {
    let dialogs: Vec<Rc<Dialog>> = OPEN.with(|open| open.borrow().clone());
    let mut landed = 0usize;
    for dialog in dialogs {
        if dialog.store.borrow().is_some() {
            landed += 1;
        }
        dialog.close_store();
    }
    landed
}

pub fn settings_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    crate::ui::widgets::find(window, "settings-button")
}
