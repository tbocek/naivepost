//! §03-shell F0.14 S3, S4, S7: the profile on Prepare's bench. A profile replaces the User Context box with its
//! form; every change stores the value in `profile.values` and rebuilds `context` from the template.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::profile::{self, Field, Kind, Template};
use crate::project::{ProfileUse, Project};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// A text area is at least this share of the window's height (a third).
pub const TEXTAREA_SHARE: i32 = 3;
const TEXTAREA_MIN_PX: i32 = 80;

pub const NONE: &str = "(none)";

struct Form {
    session: Rc<RefCell<Project>>,
    row: gtk::Box,
    picker: gtk::DropDown,
    scroller: gtk::ScrolledWindow,
    editor: gtk::TextView,
    form: gtk::Box,
    form_view: gtk::Viewport,
    names: RefCell<Vec<String>>,
    painting: Cell<bool>,
    on_context: Cell<bool>,
}

thread_local! {
    static FORMS: RefCell<Vec<Rc<Form>>> = const { RefCell::new(Vec::new()) };
}

fn template_of(name: &str) -> Result<Template, String> {
    let paths =
        crate::settings::from_environment().ok_or("nowhere to keep profiles on this machine")?;
    let source = profile::load(&paths, name)
        .map_err(|_| format!("the profile {name} is not on this machine"))?;
    profile::parse(&source).map_err(|errors| {
        format!(
            "the profile {name} has an error: {} \u{2014} fix it in Profiles",
            errors[0]
        )
    })
}

pub fn attach(
    heading: &gtk::Box,
    after: &impl IsA<gtk::Widget>,
    scroller: &gtk::ScrolledWindow,
    editor: &gtk::TextView,
    session: &Rc<RefCell<Project>>,
) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.set_widget_name("profile-row");
    let label = gtk::Label::new(Some("Profile"));
    label.add_css_class("dim-label");
    let picker = gtk::DropDown::from_strings(&[NONE]);
    picker.set_widget_name("profile-picker");
    picker.set_tooltip_text(Some(
        "A User Context template from Profiles: its fields are filled in here and the context is the template \
filled in. (none) is the free-text context.",
    ));
    let view = gtk::Button::with_label("View");
    view.set_widget_name("profile-view");
    view.set_tooltip_text(Some(
        "The User Context as it is sent, with the fields filled in",
    ));
    row.append(&label);
    row.append(&picker);
    row.append(&view);
    heading.insert_child_after(&row, Some(after));
    let form_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    form_box.set_widget_name("profile-form");
    form_box.set_margin_top(crate::ui::margins::TEXT_INSET_PX);
    form_box.set_margin_start(crate::ui::margins::TEXT_INSET_PX);
    form_box.set_margin_end(crate::ui::margins::TEXT_INSET_PX);

    let form_view = gtk::Viewport::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    form_view.set_child(Some(&form_box));
    let form = Rc::new(Form {
        session: session.clone(),
        row,
        picker: picker.clone(),
        scroller: scroller.clone(),
        editor: editor.clone(),
        form: form_box,
        form_view,
        names: RefCell::new(Vec::new()),
        painting: Cell::new(false),
        on_context: Cell::new(true),
    });
    FORMS.with(|forms| forms.borrow_mut().push(form.clone()));
    paint(&form);

    let chosen = Rc::downgrade(&form);
    picker.connect_selected_notify(move |picker| {
        let Some(form) = chosen.upgrade() else {
            return;
        };
        if form.painting.get() {
            return;
        }
        let index = picker.selected() as usize;
        let name = if index == 0 {
            None
        } else {
            form.names.borrow().get(index - 1).cloned()
        };
        // Compared with the project's choice, not trusted as a hand: a model swap's emission lands after `paint`
        // lowered its flag and would repaint without end.
        let current = form
            .session
            .borrow()
            .profile
            .as_ref()
            .map(|used| used.name.clone());
        if name == current {
            return;
        }
        let later = Rc::downgrade(&form);
        glib::idle_add_local_once(move || {
            if let Some(form) = later.upgrade() {
                choose(&form, name.as_deref());
            }
        });
    });
    let viewed = Rc::downgrade(&form);
    view.connect_clicked(move |button| {
        let Some(form) = viewed.upgrade() else {
            return;
        };
        let held = form.session.borrow();
        let name = held
            .profile
            .as_ref()
            .map(|used| used.name.clone())
            .unwrap_or_else(|| NONE.to_string());
        let parent = button
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok());
        crate::ui::profiles_dialog::open_view(parent.as_ref(), &name, &held.context);
    });
}

pub fn follow_row(editor: &gtk::TextView, on_context: bool) {
    FORMS.with(|forms| {
        for form in forms.borrow().iter().filter(|form| form.editor == *editor) {
            form.on_context.set(on_context);
            show(form);
        }
    });
}

pub fn forget_template(name: &str) {
    let forms: Vec<Rc<Form>> = FORMS.with(|forms| forms.borrow().clone());
    for form in forms {
        if let Some(used) = form
            .session
            .borrow_mut()
            .profile
            .as_mut()
            .filter(|used| used.name == name)
        {
            used.template.clear();
        }
    }
}

/// Plan's picker (03-shell, Plan): the profiles on this machine, and the open project's.
pub fn names() -> Vec<String> {
    crate::settings::from_environment()
        .map(|paths| profile::list(&paths))
        .unwrap_or_default()
}

/// The open window's form: File → Open builds a new window and leaves the old one's form in [`FORMS`], so the
/// newest is the open project's, as every per-window slot is read.
fn open_form() -> Option<Rc<Form>> {
    FORMS.with(|forms| forms.borrow().last().cloned())
}

pub fn chosen() -> Option<String> {
    let form = open_form()?;
    let name = form
        .session
        .borrow()
        .profile
        .as_ref()
        .map(|used| used.name.clone());
    name
}

/// The profile chosen from Plan: the same choice as Prepare's picker makes, which follows it.
pub fn choose_named(name: Option<&str>) {
    if let Some(form) = open_form() {
        choose(&form, name);
    }
}

/// A field of the open project's profile written from outside the form (Plan's script), as typing it would.
pub fn put_value(field: &str, value: String) -> Result<(), String> {
    let form = open_form().ok_or("no project is open")?;
    let name = chosen().ok_or("choose a profile first: the script goes into its Script field")?;
    let template = template_of(&name)?;
    let field = template
        .fields
        .iter()
        .find(|held| held.name == field)
        .ok_or(format!("the profile {name} has no {field} field"))?;
    set_value(&form, field, value);
    paint(&form);
    Ok(())
}

pub fn refresh_all() {
    let forms: Vec<Rc<Form>> = FORMS.with(|forms| forms.borrow().clone());
    for form in forms {
        paint(&form);
    }
}

fn choose(form: &Rc<Form>, name: Option<&str>) {
    type Kept = (crate::project::Produce, String, Vec<(String, String)>);
    let mut to_keep: Option<Kept> = None;
    {
        let mut held = form.session.borrow_mut();
        match name {
            None => held.profile = None,
            Some(name) => {
                let kept = held
                    .profile
                    .as_ref()
                    .map(|used| used.values.clone())
                    .unwrap_or_default();
                let values = match template_of(name) {
                    Ok(template) => {
                        let values = profile::values_for(&template, &kept);
                        held.context = profile::fill(&template, &values);
                        if !template.produce.is_empty() {
                            held.produce = crate::ui::produce_page::apply_rows(
                                &held.produce,
                                &template.produce,
                            );
                            to_keep =
                                Some((held.produce.clone(), name.to_string(), template.produce));
                        }
                        values
                    }
                    Err(_) => kept,
                };
                let produce_rows = template_of(name)
                    .map(|template| rows_signature(&template.produce))
                    .unwrap_or_default();
                let template = held
                    .profile
                    .as_ref()
                    .filter(|used| used.name == name)
                    .map(|used| used.template.clone())
                    .unwrap_or_default();
                held.profile = Some(ProfileUse {
                    name: name.to_string(),
                    values,
                    produce_rows,
                    template,
                });
            }
        }
    }
    if let Some((produce, name, rows)) = to_keep {
        keep_produce(&produce, &name, &rows);
    }
    carry_template(&form.session);
    paint(form);
}

/// §5b "Carried in the project": the project's copy follows this machine's profile; where the machine has none,
/// the project's copy is written here.
fn carry_template(session: &Rc<RefCell<Project>>) {
    let Some(paths) = crate::settings::from_environment() else {
        return;
    };
    let Some((name, stored)) = session
        .borrow()
        .profile
        .as_ref()
        .map(|used| (used.name.clone(), used.template.clone()))
    else {
        return;
    };
    let machine = profile::load(&paths, &name).ok();
    match profile::carry(&stored, machine.as_deref()) {
        profile::Carry::Nothing => {}
        profile::Carry::Keep { text, replaced } => {
            if let Some(used) = session.borrow_mut().profile.as_mut() {
                used.template = text;
            }
            if replaced {
                crate::ui::window::log_line(&format!(
                    ">>> profile {name}: this machine's differs from the copy in the project -- this machine's is used, and the project now carries it"
                ));
            }
        }
        profile::Carry::Restore(text) => match profile::save(&paths, &name, &text) {
            Ok(path) => crate::ui::window::log_line(&format!(
                ">>> profile {name}: not on this machine -- written to {} from the copy the project carries",
                path.display()
            )),
            Err(why) => crate::ui::window::log_line(&format!(
                "!!! profile {name}: not on this machine, and the project's copy could not be written here -- {why}"
            )),
        },
    }
}

pub fn follow_profile_produce() {
    let Some(session) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    else {
        return;
    };
    let (name, current, seen) = {
        let held = session.borrow();
        let Some(used) = held.profile.as_ref() else {
            return;
        };
        (
            used.name.clone(),
            held.produce.clone(),
            used.produce_rows.clone(),
        )
    };
    let Ok(template) = template_of(&name) else {
        return;
    };
    if template.produce.is_empty() {
        return;
    }
    let signature = rows_signature(&template.produce);
    if signature == seen {
        return;
    }
    if let Some(used) = session.borrow_mut().profile.as_mut() {
        used.produce_rows = signature;
    }
    // Only the rows the profile changed since the project last followed it: the rest keep the project's own value.
    let changed = changed_rows(&seen, &template.produce);
    if changed.is_empty() {
        return;
    }
    let produce = crate::ui::produce_page::apply_rows(&current, &changed);
    keep_produce(&produce, &name, &changed);
}

pub fn changed_rows(seen: &str, now: &[(String, String)]) -> Vec<(String, String)> {
    let before: Vec<(&str, &str)> = seen
        .lines()
        .filter_map(|line| line.split_once(": "))
        .collect();
    now.iter()
        .filter(|(row, value)| !before.iter().any(|(had, was)| had == row && was == value))
        .cloned()
        .collect()
}

fn rows_signature(rows: &[(String, String)]) -> String {
    rows.iter()
        .map(|(row, value)| format!("{row}: {value}\n"))
        .collect()
}

fn keep_produce(produce: &crate::project::Produce, name: &str, rows: &[(String, String)]) {
    if let Err(why) = crate::ui::produce_page::keep_produce(produce) {
        crate::ui::window::log_line(&format!(
            "!!! the profile's encoder settings were not kept: {why}"
        ));
    }
    crate::ui::produce_page::show_encoder(produce);
    let said: Vec<String> = rows
        .iter()
        .map(|(row, value)| format!("{row} {value}"))
        .collect();
    crate::ui::window::log_line(&format!(
        ">>> profile {name}: encoder settings {}",
        said.join(", ")
    ));
}

fn paint(form: &Rc<Form>) {
    carry_template(&form.session);
    let names = crate::settings::from_environment()
        .as_ref()
        .map(profile::list)
        .unwrap_or_default();
    let used = form.session.borrow().profile.clone();
    let mut rows: Vec<String> = vec![NONE.to_string()];
    let mut behind = names.clone();
    if let Some(used) = used.as_ref().filter(|used| !names.contains(&used.name)) {
        behind.push(used.name.clone());
    }
    rows.extend(behind.iter().map(|name| {
        if names.contains(name) {
            name.clone()
        } else {
            format!("{name} (not on this machine)")
        }
    }));
    *form.names.borrow_mut() = behind.clone();
    form.painting.set(true);
    let strings = gtk::StringList::new(&rows.iter().map(String::as_str).collect::<Vec<_>>());
    form.picker.set_model(Some(&strings));
    let at = used
        .as_ref()
        .and_then(|used| behind.iter().position(|name| *name == used.name))
        .map_or(0, |at| at + 1);
    form.picker.set_selected(at as u32);
    form.painting.set(false);
    build_fields(form);
    show(form);
}

thread_local! {
    static LOCK_TOLD: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn locked_line(why: &str) -> String {
    format!("{why} \u{2014} the User Context stays as stored, read-only; fix the profile in Profiles or pick another")
}

fn show(form: &Rc<Form>) {
    form.row.set_visible(form.on_context.get());
    let used = form.session.borrow().profile.clone();
    let template = used.as_ref().map(|used| template_of(&used.name));
    let wants_form = form.on_context.get() && matches!(template, Some(Ok(_)));
    let locked = form.on_context.get() && matches!(template, Some(Err(_)));
    form.editor.set_editable(!locked);
    form.editor.set_cursor_visible(!locked);
    // The box says why it cannot be typed in; the log says it once per profile.
    match (&template, locked) {
        (Some(Err(why)), true) => {
            let said = locked_line(why);
            form.editor.set_tooltip_text(Some(&said));
            let fresh =
                LOCK_TOLD.with(|told| told.replace(Some(said.clone())) != Some(said.clone()));
            if fresh {
                crate::ui::window::log_line(&format!("!!! {said}"));
            }
        }
        _ => {
            form.editor.set_tooltip_text(None);
            LOCK_TOLD.with(|told| told.replace(None));
        }
    }
    let child = form.scroller.child();
    if wants_form {
        if child.as_ref() != Some(form.form_view.upcast_ref()) {
            form.scroller.set_child(Some(&form.form_view));
        }
    } else if child.as_ref() != Some(form.editor.upcast_ref()) {
        form.scroller.set_child(Some(&form.editor));
    }
}

fn build_fields(form: &Rc<Form>) {
    while let Some(child) = form.form.first_child() {
        form.form.remove(&child);
    }
    let Some(used) = form.session.borrow().profile.clone() else {
        return;
    };
    let template = match template_of(&used.name) {
        Ok(template) => template,
        Err(why) => {
            let said = gtk::Label::new(Some(&why));
            said.set_widget_name("profile-form-error");
            said.add_css_class("error");
            said.set_wrap(true);
            said.set_xalign(0.0);
            form.form.append(&said);
            return;
        }
    };
    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(12);
    let values = profile::values_for(&template, &used.values);
    // A text area has its label on a line of its own and the column's full width under it.
    let mut row = 0;
    for field in &template.fields {
        let label = gtk::Label::new(Some(&if field.required {
            format!("{} *", field.label)
        } else {
            field.label.clone()
        }));
        label.set_valign(gtk::Align::Center);
        if field.required {
            label.set_tooltip_text(Some("Required: Prepare's \u{25b6} waits for it"));
        }
        let value = values.get(&field.name).cloned().unwrap_or_default();
        let control = control_for(form, field, &value);
        control.set_hexpand(true);
        if field.kind == Kind::TextArea {
            label.set_xalign(0.0);
            grid.attach(&label, 0, row, 2, 1);
            grid.attach(&control, 0, row + 1, 2, 1);
            row += 2;
        } else {
            label.set_xalign(1.0);
            grid.attach(&label, 0, row, 1, 1);
            grid.attach(&control, 1, row, 1, 1);
            row += 1;
        }
    }
    form.form.append(&grid);
}

fn control_for(form: &Rc<Form>, field: &Field, value: &str) -> gtk::Widget {
    let name = format!("profile-field-{}", field.name);
    let store = {
        let form = Rc::downgrade(form);
        let field = field.clone();
        move |value: String| {
            if let Some(form) = form.upgrade() {
                set_value(&form, &field, value);
            }
        }
    };
    match field.kind {
        Kind::Text | Kind::Number => {
            let entry = gtk::Entry::new();
            entry.set_widget_name(&name);
            entry.set_text(value);
            if field.kind == Kind::Number {
                entry.set_input_purpose(gtk::InputPurpose::Number);
            }
            let checked = field.clone();
            mark(&entry, profile::accepts(&checked, value));
            entry.connect_changed(move |entry| {
                let text = entry.text().to_string();
                mark(entry, profile::accepts(&checked, &text));
                store(text);
            });
            entry.upcast()
        }
        Kind::TextArea => {
            let view = gtk::TextView::new();
            view.set_widget_name(&name);
            view.set_wrap_mode(gtk::WrapMode::WordChar);
            crate::ui::margins::text_box(&view);
            view.buffer().set_text(value);
            view.buffer().connect_changed(move |buffer| {
                let (start, end) = buffer.bounds();
                store(buffer.text(&start, &end, false).to_string());
            });
            let scroller = gtk::ScrolledWindow::new();
            scroller.set_widget_name(&format!("{name}-box"));
            scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
            scroller.set_child(Some(&view));
            scroller.add_css_class("card");
            scroller.set_vexpand(true);
            scroller.add_tick_callback(|scroller, _| {
                let page = scroller
                    .root()
                    .map_or(0, |root| root.upcast_ref::<gtk::Widget>().height());
                let floor = (page / TEXTAREA_SHARE).max(TEXTAREA_MIN_PX);
                if scroller.min_content_height() != floor {
                    scroller.set_min_content_height(floor);
                }
                glib::ControlFlow::Continue
            });
            scroller.upcast()
        }
        Kind::Choice => {
            let mut rows: Vec<String> = Vec::new();
            if field.required {
                rows.push("\u{2014} choose \u{2014}".to_string());
            }
            rows.extend(field.values.iter().cloned());
            let offset = usize::from(field.required);
            let picker =
                gtk::DropDown::from_strings(&rows.iter().map(String::as_str).collect::<Vec<_>>());
            picker.set_widget_name(&name);
            let at = field
                .values
                .iter()
                .position(|v| v == value)
                .map_or(0, |at| at + offset);
            picker.set_selected(at as u32);
            let values = field.values.clone();
            picker.connect_selected_notify(move |picker| {
                let index = picker.selected() as usize;
                let value = index
                    .checked_sub(offset)
                    .and_then(|i| values.get(i).cloned())
                    .unwrap_or_default();
                store(value);
            });
            picker.upcast()
        }
        Kind::ChoiceCustom => {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.add_css_class("linked");
            let entry = gtk::Entry::new();
            entry.set_widget_name(&name);
            entry.set_text(value);
            entry.set_hexpand(true);
            entry.connect_changed(move |entry| store(entry.text().to_string()));
            let offered = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let popover = gtk::Popover::new();
            for (at, choice) in field.values.iter().enumerate() {
                let pick = gtk::Button::with_label(choice);
                pick.set_widget_name(&format!("{name}-value-{at}"));
                pick.add_css_class("flat");
                let (entry, popover, choice) = (entry.clone(), popover.clone(), choice.clone());
                pick.connect_clicked(move |_| {
                    entry.set_text(&choice);
                    popover.popdown();
                });
                offered.append(&pick);
            }
            popover.set_child(Some(&offered));
            let menu = gtk::MenuButton::new();
            menu.set_widget_name(&format!("{name}-values"));
            menu.set_popover(Some(&popover));
            menu.set_tooltip_text(Some(
                "The values this profile offers; any other may be typed",
            ));
            line.append(&entry);
            line.append(&menu);
            line.upcast()
        }
    }
}

fn mark(entry: &gtk::Entry, good: bool) {
    if good {
        entry.remove_css_class("error");
    } else {
        entry.add_css_class("error");
    }
}

fn set_value(form: &Rc<Form>, field: &Field, value: String) {
    let Some(name) = form
        .session
        .borrow()
        .profile
        .as_ref()
        .map(|used| used.name.clone())
    else {
        return;
    };
    let Ok(template) = template_of(&name) else {
        return;
    };
    {
        let mut held = form.session.borrow_mut();
        let Some(used) = held.profile.as_mut() else {
            return;
        };
        used.values.insert(field.name.clone(), value);
        let values = profile::values_for(&template, &used.values);
        held.context = profile::fill(&template, &values);
    }
    carry_template(&form.session);
}

pub fn refusal(project: &Project) -> Option<String> {
    let used = project.profile.as_ref()?;
    let template = template_of(&used.name).ok()?;
    let values: BTreeMap<String, String> = profile::values_for(&template, &used.values);
    let field = profile::first_missing(&template, &values)?;
    Some(format!(
        "fill in {} first \u{2014} the profile {} needs it",
        field.label, used.name
    ))
}

pub(crate) fn sets_row(row: &str) -> Option<String> {
    let used = WINDOW_PAGE
        .with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
        .and_then(|session| session.borrow().profile.clone())?;
    let template = template_of(&used.name).ok()?;
    template
        .produce
        .iter()
        .any(|(held, _)| held == row)
        .then_some(used.name)
}
