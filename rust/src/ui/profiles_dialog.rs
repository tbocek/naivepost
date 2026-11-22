//! §03-shell §5b / F0.14 S1, S2, S5: the Profiles window. Edit mode (the header's Profiles button): the profile
//! dropdown (New first, always there), Load…, Save, Save as…, 🗑 and ⓘ (the template syntax), the template in a
//! monospace box, and one line saying what the template declares or its first error. View mode (Prepare's View): the User Context as sent,
//! read-only, with Edit template. The template's rules are [`crate::profile`]'s; this is only its window.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::profile;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

thread_local! {
    static OPEN: RefCell<Option<gtk::Window>> = const { RefCell::new(None) };
}

/// The window, while it is open.
pub fn open_window() -> Option<gtk::Window> {
    OPEN.with(|open| open.borrow().clone())
}

fn named<W: IsA<gtk::Widget>>(widget: &W, name: &str) -> W {
    widget.set_widget_name(name);
    widget.clone()
}

fn window(parent: Option<&gtk::Window>, title: &str) -> gtk::Window {
    if let Some(old) = open_window() {
        old.close();
    }
    let window = gtk::Window::builder()
        .title(title)
        .default_width(760)
        .default_height(760)
        .build();
    window.set_widget_name("profiles-window");
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    window.connect_close_request(|window| {
        let pending = EDITOR
            .with(|slot| slot.borrow().clone())
            .filter(|state| unsaved(state));
        if let Some(state) = pending {
            let closing = window.clone();
            ask_discard(&state, move || {
                // Discarded: what is shown is what is kept, so the close goes through.
                if let Some(state) = EDITOR.with(|slot| slot.borrow().clone()) {
                    *state.shown.borrow_mut() = composed(&state);
                }
                closing.close();
            });
            return glib::Propagation::Stop;
        }
        OPEN.with(|open| open.borrow_mut().take());
        glib::Propagation::Proceed
    });
    let esc = gtk::EventControllerKey::new();
    let closing = window.clone();
    esc.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            closing.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(esc);
    OPEN.with(|open| *open.borrow_mut() = Some(window.clone()));
    window
}

/// The dropdown's first row: a starter template, always there, never saved over or deleted, only kept with
/// Save as….
pub const NEW: &str = "New";

/// The template box's floor, in px: on a small window the Produce form below it took the whole height and the
/// template (its fields, User Context and `## step` sections) was squeezed out of sight.
pub const TEMPLATE_MIN_PX: i32 = 240;

struct Editor {
    current: RefCell<Option<String>>,
    picker: gtk::DropDown,
    editor: gtk::TextView,
    summary: gtk::Label,
    save: gtk::Button,
    trash: gtk::Button,
    produce: gtk::Box,
    narrate: gtk::Box,
    /// `## options`' one switch: the cut takes out the sound of the stutters the transcript fix wrote out.
    stutters: gtk::CheckButton,
    painting: std::cell::Cell<bool>,
    /// What the window showed when the profile was opened or last saved: anything else in it is unsaved.
    shown: RefCell<String>,
}

thread_local! {
    static EDITOR: RefCell<Option<Rc<Editor>>> = const { RefCell::new(None) };
}

fn composed(state: &Editor) -> String {
    let mut rows = crate::ui::produce_page_layout::rows_from(state.narrate.upcast_ref());
    rows.extend(crate::ui::produce_page_layout::rows_from(
        state.produce.upcast_ref(),
    ));
    let options = vec![(
        profile::OPTION_CUT_STUTTERS.to_string(),
        if state.stutters.is_active() {
            "yes"
        } else {
            "no"
        }
        .to_string(),
    )];
    profile::join_options(
        &profile::join_produce(&text_of(&state.editor), &rows),
        &options,
    )
}

fn show_template(state: &Editor, source: &str) {
    let (without_options, options) = profile::split_options(source);
    state.stutters.set_active(
        options
            .iter()
            .any(|(name, value)| name == profile::OPTION_CUT_STUTTERS && value == "yes"),
    );
    let (text, rows) = profile::split_produce(&without_options);
    state.editor.buffer().set_text(&text);
    for form in [&state.produce, &state.narrate] {
        while let Some(child) = form.first_child() {
            form.remove(&child);
        }
    }
    let produce = crate::ui::produce_page::apply_rows(&crate::project::Produce::default(), &rows);
    let seeded = crate::ui::produce_page::encoder_state(&produce);
    crate::ui::produce_page_layout::build_settings_flow(
        &state.produce,
        &seeded,
        &crate::produce_screen::settings_rows_shown(),
    );
    crate::ui::produce_page_layout::build_settings_flow(
        &state.narrate,
        &seeded,
        &["Original audio"],
    );
}

fn text_of(editor: &gtk::TextView) -> String {
    let buffer = editor.buffer();
    let (start, end) = buffer.bounds();
    buffer.text(&start, &end, false).to_string()
}

fn say_summary(summary: &gtk::Label, text: &str) {
    match profile::parse(text) {
        Ok(template) => {
            summary.remove_css_class("error");
            summary.set_text(&profile::summary(&template));
        }
        Err(errors) => {
            summary.add_css_class("error");
            summary.set_text(&errors[0]);
        }
    }
}

fn select(state: &Editor, name: Option<&str>) {
    *state.current.borrow_mut() = name.map(str::to_string);
    let names = crate::settings::from_environment()
        .as_ref()
        .map(profile::list)
        .unwrap_or_default();
    let mut rows = vec![NEW.to_string()];
    rows.extend(names.iter().cloned());
    state.painting.set(true);
    let strings = gtk::StringList::new(&rows.iter().map(String::as_str).collect::<Vec<_>>());
    state.picker.set_model(Some(&strings));
    let at = name
        .and_then(|name| names.iter().position(|n| n == name))
        .map_or(0, |at| at + 1);
    state.picker.set_selected(at as u32);
    state.painting.set(false);
    let text = match name {
        Some(name) => crate::settings::from_environment()
            .and_then(|paths| profile::load(&paths, name).ok())
            .unwrap_or_default(),
        None => profile::starter(),
    };
    show_template(state, &text);
    paint_buttons(state);
    *state.shown.borrow_mut() = composed(state);
}

/// Whether the window holds edits not yet saved: its template and rows differ from what was opened or last saved.
fn unsaved(state: &Editor) -> bool {
    composed(state) != *state.shown.borrow()
}

thread_local! {
    /// The newest "discard the changes?" question, so a test answers the very dialog a person would.
    static LAST_ASK: RefCell<Option<adw::MessageDialog>> = const { RefCell::new(None) };
}

pub fn discard_question_for_test() -> Option<adw::MessageDialog> {
    LAST_ASK.with(|slot| slot.borrow().clone())
}

/// Ask before unsaved edits are dropped (another profile picked, the window closed); `then` runs on Discard only.
/// Keep editing is the default and Esc's answer. First rewrite: the edits were dropped without a word.
fn ask_discard(state: &Editor, then: impl Fn() + 'static) {
    let name = state
        .current
        .borrow()
        .clone()
        .unwrap_or_else(|| NEW.to_string());
    let parent = state
        .editor
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    let question = adw::MessageDialog::new(
        parent.as_ref(),
        Some(&format!("Discard your changes to {name}?")),
        Some("They are not saved; Save keeps them in the profile."),
    );
    question.add_responses(&[("keep", "Keep editing"), ("discard", "Discard")]);
    question.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    question.set_default_response(Some("keep"));
    question.set_close_response("keep");
    question.connect_response(None, move |question, response| {
        question.close();
        if response == "discard" {
            then();
        }
    });
    LAST_ASK.with(|slot| *slot.borrow_mut() = Some(question.clone()));
    question.present();
}

/// Point the picker at `name` without loading it, so the text being edited stays in the box.
fn select_keeping_text(state: &Editor, name: Option<&str>) {
    let names = crate::settings::from_environment()
        .as_ref()
        .map(profile::list)
        .unwrap_or_default();
    let at = name
        .and_then(|name| names.iter().position(|n| n == name))
        .map_or(0, |at| at + 1);
    state.painting.set(true);
    state.picker.set_selected(at as u32);
    state.painting.set(false);
}

fn paint_buttons(state: &Editor) {
    let saved = state.current.borrow().is_some();
    state.save.set_sensitive(saved);
    state.trash.set_sensitive(saved);
}

fn save_named(name: &str, text: &str) -> String {
    let Some(paths) = crate::settings::from_environment() else {
        return "nowhere to keep profiles on this machine".to_string();
    };
    match profile::save(&paths, name, text) {
        Ok(file) => {
            crate::ui::profile_form::refresh_all();
            crate::ui::profile_form::follow_profile_produce();
            format!("profile {name} saved to {}", file.display())
        }
        Err(why) => why,
    }
}

fn profile_named(path: &std::path::Path) -> Option<String> {
    let folder = profile::dir(&crate::settings::from_environment()?);
    let in_folder = path.parent().is_some_and(|parent| {
        parent == folder
            || parent.canonicalize().ok() == folder.canonicalize().ok() && folder.exists()
    });
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    (in_folder && path.extension().is_some_and(|ext| ext == "txt")).then_some(stem)
}

/// S2's Save as…, for the path the chooser answered: in the profiles folder it is a profile, named by the file
/// (refused with the template's error); anywhere else the box is written there as it stands, to share it.
pub fn save_as_to(path: &std::path::Path) -> String {
    let Some(state) = EDITOR.with(|editor| editor.borrow().clone()) else {
        return String::new();
    };
    let text = composed(&state);
    let said = match profile_named(path) {
        Some(name) => {
            let said = save_named(&name, &text);
            if said.starts_with("profile ") {
                select(&state, Some(&name));
            }
            said
        }
        None => match std::fs::write(path, &text) {
            Ok(()) => format!("written to {}", path.display()),
            Err(why) => format!("{}: {why}", path.display()),
        },
    };
    state.summary.set_text(&said);
    said
}

/// S2's Load…, for the path the chooser answered: a profile in the profiles folder is selected; any other file
/// is read into the box as New, kept only once Save as… names it.
pub fn load_from(path: &std::path::Path) -> String {
    let Some(state) = EDITOR.with(|editor| editor.borrow().clone()) else {
        return String::new();
    };
    if let Some(name) = profile_named(path) {
        select(&state, Some(&name));
        return format!("profile {name}");
    }
    let said = match std::fs::read_to_string(path) {
        Ok(text) => {
            select(&state, None);
            show_template(&state, &text);
            format!(
                "loaded from {} \u{2014} Save as\u{2026} keeps it as a profile",
                path.display()
            )
        }
        Err(why) => format!("{}: {why}", path.display()),
    };
    state.summary.set_text(&said);
    said
}

#[allow(deprecated)]
fn choose_file(
    parent: &gtk::Window,
    title: &str,
    saving: Option<&str>,
    then: impl Fn(&std::path::Path) + 'static,
) {
    let chooser = gtk::FileChooserNative::builder()
        .title(title)
        .action(if saving.is_some() {
            gtk::FileChooserAction::Save
        } else {
            gtk::FileChooserAction::Open
        })
        .transient_for(parent)
        .modal(true)
        .build();
    if let Some(folder) = crate::settings::from_environment().map(|paths| profile::dir(&paths)) {
        let _ = std::fs::create_dir_all(&folder);
        let _ = chooser.set_current_folder(Some(&gtk::gio::File::for_path(&folder)));
    }
    if let Some(name) = saving {
        chooser.set_current_name(name);
    }
    // The answer is one door, shared by the chooser's response and a test answering it (a desktop chooser
    // cannot be clicked in a headless run): what a test drives is what a person's pick runs.
    let then: Rc<dyn Fn(&std::path::Path)> = Rc::new(then);
    LAST_CHOOSER.with(|last| *last.borrow_mut() = Some((title.to_string(), Rc::clone(&then))));
    CHOOSERS_RAISED.with(|raised| raised.set(raised.get() + 1));
    chooser.connect_response(move |chooser, response| {
        let picked = (response == gtk::ResponseType::Accept)
            .then(|| chooser.file().and_then(|file| file.path()))
            .flatten();
        answer(&then, picked.as_deref());
        chooser.destroy();
    });
    crate::ui::chooser_hold::show(&chooser);
}

fn answer(then: &Rc<dyn Fn(&std::path::Path)>, picked: Option<&std::path::Path>) {
    if let Some(path) = picked {
        then(path);
    }
}

/// A raised chooser's title and what its answer does.
type Chooser = (String, Rc<dyn Fn(&std::path::Path)>);

thread_local! {
    static LAST_CHOOSER: RefCell<Option<Chooser>> = const { RefCell::new(None) };
    static CHOOSERS_RAISED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Answer the last chooser raised as a person would (a pick, or `None` for Cancel), through the same door its
/// response runs; returns the chooser's title.
pub fn answer_chooser_for_test(picked: Option<&std::path::Path>) -> Option<String> {
    let (title, then) = LAST_CHOOSER.with(|last| last.borrow().clone())?;
    answer(&then, picked);
    Some(title)
}

/// How many choosers the Profiles window has raised.
pub fn choosers_raised_for_test() -> usize {
    CHOOSERS_RAISED.with(std::cell::Cell::get)
}

/// S1: edit mode, on `name` when given, else on the open project's profile, else New.
pub fn open_edit(parent: Option<&gtk::Window>, name: Option<&str>) -> gtk::Window {
    let window = window(parent, "Profiles");
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    column.set_margin_start(12);
    column.set_margin_end(12);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let picker = named(&gtk::DropDown::from_strings(&[NEW]), "profiles-list");
    picker.set_hexpand(true);
    let load = named(&gtk::Button::with_label("Load\u{2026}"), "profile-load");
    load.set_tooltip_text(Some(
        "Open a profile, or any text file (it comes in as New until Save as\u{2026} names it)",
    ));
    let save = named(&gtk::Button::with_label("Save"), "profile-save");
    save.set_tooltip_text(Some(
        "Save this profile (New is kept only with Save as\u{2026})",
    ));
    let save_as = named(
        &gtk::Button::with_label("Save as\u{2026}"),
        "profile-save-as",
    );
    save_as.set_tooltip_text(Some(
        "Save under a name in the profiles folder, or anywhere else to share the template",
    ));
    let trash = named(
        &gtk::Button::from_icon_name("user-trash-symbolic"),
        "profile-delete",
    );
    trash.set_tooltip_text(Some("Delete this profile"));
    let help = gtk::MenuButton::new();
    help.set_widget_name("profile-syntax");
    help.set_icon_name("help-about-symbolic");
    help.set_tooltip_text(Some("How a template is written"));
    let syntax = gtk::Label::new(Some(profile::SYNTAX));
    syntax.set_widget_name("profile-syntax-text");
    syntax.set_xalign(0.0);
    syntax.set_selectable(true);
    syntax.add_css_class("monospace");
    syntax.set_margin_top(8);
    syntax.set_margin_bottom(8);
    syntax.set_margin_start(8);
    syntax.set_margin_end(8);
    let popover = gtk::Popover::new();
    popover.set_child(Some(&syntax));
    help.set_popover(Some(&popover));
    for widget in [
        picker.upcast_ref::<gtk::Widget>(),
        load.upcast_ref(),
        save.upcast_ref(),
        save_as.upcast_ref(),
        trash.upcast_ref(),
        help.upcast_ref(),
    ] {
        row.append(widget);
    }
    let editor = named(&gtk::TextView::new(), "profile-template");
    editor.set_monospace(true);
    editor.set_wrap_mode(gtk::WrapMode::WordChar);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&editor));
    scroller.set_vexpand(true);
    scroller.set_min_content_height(TEMPLATE_MIN_PX);
    let summary = named(&gtk::Label::new(None), "profile-summary");
    summary.set_xalign(0.0);
    summary.set_wrap(true);
    let produce_heading = gtk::Label::new(Some("Produce settings for projects using this profile"));
    produce_heading.add_css_class("heading");
    produce_heading.set_xalign(0.0);
    let produce = gtk::Box::new(gtk::Orientation::Vertical, 6);
    produce.set_widget_name("profile-produce");
    column.append(&row);
    column.append(&scroller);
    column.append(&summary);
    let cut_heading = gtk::Label::new(Some("Cut settings for projects using this profile"));
    cut_heading.add_css_class("heading");
    cut_heading.set_xalign(0.0);
    let stutters = named(
        &gtk::CheckButton::with_label("Cut stutters"),
        "profile-cut-stutters",
    );
    stutters.set_tooltip_text(Some(
        "Take a stutter out of the sound as well as the text: a word said twice in a row (\"der der\") or a filler \
         (\"ähm\") the transcript fix wrote out. Each is a cut of a fraction of a second, so the picture jumps there.",
    ));
    column.append(&cut_heading);
    column.append(&stutters);
    let narrate_heading = gtk::Label::new(Some("Narrate settings for projects using this profile"));
    narrate_heading.add_css_class("heading");
    narrate_heading.set_xalign(0.0);
    let narrate = gtk::Box::new(gtk::Orientation::Vertical, 6);
    narrate.set_widget_name("profile-narrate");
    column.append(&narrate_heading);
    column.append(&narrate);
    column.append(&produce_heading);
    column.append(&produce);
    let page = gtk::ScrolledWindow::new();
    page.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    page.set_child(Some(&column));
    window.set_child(Some(&page));

    let state = Rc::new(Editor {
        current: RefCell::new(None),
        picker: picker.clone(),
        editor: editor.clone(),
        summary: summary.clone(),
        save: save.clone(),
        trash: trash.clone(),
        produce,
        narrate,
        stutters,
        painting: std::cell::Cell::new(false),
        shown: RefCell::new(String::new()),
    });
    EDITOR.with(|slot| *slot.borrow_mut() = Some(state.clone()));
    {
        let summary = summary.clone();
        editor.buffer().connect_changed(move |buffer| {
            let (start, end) = buffer.bounds();
            say_summary(&summary, &buffer.text(&start, &end, false));
        });
    }
    let used = WINDOW_PAGE
        .with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
        .and_then(|session| {
            session
                .borrow()
                .profile
                .as_ref()
                .map(|used| used.name.clone())
        });
    let wanted = name.map(str::to_string).or(used);
    let known = wanted.filter(|name| {
        crate::settings::from_environment()
            .as_ref()
            .map(profile::list)
            .unwrap_or_default()
            .iter()
            .any(|n| n == name)
    });
    select(&state, known.as_deref());
    say_summary(&summary, &text_of(&editor));

    {
        let state = Rc::downgrade(&state);
        picker.connect_selected_notify(move |picker| {
            let Some(state) = state.upgrade() else {
                return;
            };
            if state.painting.get() {
                return;
            }
            let name = (picker.selected() > 0)
                .then(|| picker.selected_item())
                .flatten()
                .and_then(|item| item.downcast::<gtk::StringObject>().ok())
                .map(|item| item.string().to_string());
            if unsaved(&state) {
                // Put the picker back on the profile being edited until the question is answered.
                let held = state.current.borrow().clone();
                glib::idle_add_local_once({
                    let state = Rc::clone(&state);
                    move || {
                        select_keeping_text(&state, held.as_deref());
                        let picked = Rc::clone(&state);
                        ask_discard(&state, move || select(&picked, name.as_deref()));
                    }
                });
                return;
            }
            glib::idle_add_local_once(move || select(&state, name.as_deref()));
        });
    }
    {
        let state = Rc::downgrade(&state);
        save.connect_clicked(move |_| {
            let Some(state) = state.upgrade() else {
                return;
            };
            let Some(name) = state.current.borrow().clone() else {
                return;
            };
            let said = save_named(&name, &composed(&state));
            *state.shown.borrow_mut() = composed(&state);
            state.summary.set_text(&said);
        });
    }
    {
        let (window_, current) = (window.clone(), Rc::downgrade(&state));
        save_as.connect_clicked(move |_| {
            let suggested = current
                .upgrade()
                .and_then(|state| state.current.borrow().clone())
                .unwrap_or_else(|| "untitled".to_string());
            choose_file(
                &window_,
                "Save the profile as",
                Some(&format!("{suggested}.txt")),
                |path| {
                    save_as_to(path);
                },
            );
        });
    }
    {
        let window_ = window.clone();
        load.connect_clicked(move |_| {
            choose_file(&window_, "Load a profile", None, |path| {
                load_from(path);
            });
        });
    }
    {
        let (window_, state) = (window.clone(), Rc::downgrade(&state));
        trash.connect_clicked(move |_| {
            let Some(state) = state.upgrade() else {
                return;
            };
            let Some(name) = state.current.borrow().clone() else {
                return;
            };
            let dialog = adw::MessageDialog::new(
                Some(&window_),
                Some(&format!("Delete the profile {name}?")),
                Some("Projects using it keep their User Context as it is."),
            );
            dialog.add_responses(&[("cancel", "Cancel"), ("delete", "Delete")]);
            dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
            dialog.connect_response(None, move |dialog, response| {
                dialog.close();
                if response == "delete" {
                    delete_current(&state);
                }
            });
            dialog.present();
        });
    }
    window.present();
    window
}

fn delete_current(state: &Editor) {
    let Some(name) = state.current.borrow().clone() else {
        return;
    };
    let said = match crate::settings::from_environment().map(|paths| profile::delete(&paths, &name))
    {
        Some(Ok(())) => format!("profile {name} deleted"),
        Some(Err(why)) => why,
        None => "nowhere to keep profiles on this machine".to_string(),
    };
    select(state, None);
    state.summary.set_text(&said);
    // The profile was deleted on purpose: the open project lets go of its copy too, or the next paint
    // would write it straight back (§5b "Carried in the project").
    crate::ui::profile_form::forget_template(&name);
    crate::ui::profile_form::refresh_all();
}

/// The open edit window's profile (`None` = New) and whether Save and 🗑 are live, for a test.
pub fn edit_state_for_test() -> Option<(Option<String>, bool, bool)> {
    EDITOR.with(|editor| {
        editor.borrow().as_ref().map(|state| {
            (
                state.current.borrow().clone(),
                state.save.is_sensitive(),
                state.trash.is_sensitive(),
            )
        })
    })
}

/// 🗑's confirmed answer, for a test (the confirmation dialog is the hand's).
pub fn delete_for_test() {
    if let Some(state) = EDITOR.with(|editor| editor.borrow().clone()) {
        delete_current(&state);
    }
}

/// S5: view mode, the User Context as sent for `name`, with Edit template.
pub fn open_view(parent: Option<&gtk::Window>, name: &str, context: &str) -> gtk::Window {
    let window = window(parent, &format!("{name} \u{2014} the User Context as sent"));
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    column.set_margin_start(12);
    column.set_margin_end(12);
    let view = named(&gtk::TextView::new(), "profile-view-text");
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.buffer().set_text(context);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&view));
    scroller.set_vexpand(true);
    let edit = named(
        &gtk::Button::with_label("Edit template"),
        "profile-edit-template",
    );
    edit.set_halign(gtk::Align::End);
    column.append(&scroller);
    column.append(&edit);
    window.set_child(Some(&column));
    let (name, parent) = (name.to_string(), parent.cloned());
    edit.connect_clicked(move |_| {
        open_edit(parent.as_ref(), Some(&name));
    });
    window.present();
    window
}
