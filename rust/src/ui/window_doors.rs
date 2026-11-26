//! §1's widget doors: the named lookups, readouts and tooltip readers, re-exported from `window`.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::project::MarkingPass;
use crate::project::Project;
use crate::runqueue;
use crate::shell::Page;
use crate::ui::window::{depth, has_label, tab_buttons, UiState};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// The Cut page's keys sit on the window, so they ask this first (BackSpace on Prepare must not remove a scene).
pub fn cut_page_shown(window: &adw::ApplicationWindow) -> bool {
    find_switcher(window.upcast_ref())
        .and_then(|switcher| switcher.stack())
        .and_then(|stack| stack.visible_child_name())
        .is_some_and(|name| name == Page::Cut.label())
}

pub fn state(window: &adw::ApplicationWindow) -> UiState {
    let (Some(switcher), Some(status)) = (
        find_switcher(window.upcast_ref()),
        find_status(window.upcast_ref()),
    ) else {
        panic!("the window has no tab row");
    };
    let page = switcher
        .stack()
        .and_then(|stack| stack.visible_child_name().map(|name| name.to_string()))
        .unwrap_or_default();
    UiState {
        page: Page::all()
            .into_iter()
            .find(|candidate| candidate.label() == page)
            .unwrap_or(Page::Prepare),
        status: status.text().to_string(),
        log_expanded: log_expander(window).is_some_and(|expander| expander.is_expanded()),
        progress: progress_bar(window)
            .map(|bar| bar.fraction())
            .unwrap_or(0.0),
    }
}
pub fn tab_tooltip(window: &adw::ApplicationWindow, page: Page) -> Option<String> {
    tab_button(window, page)?
        .tooltip_text()
        .map(|text| text.to_string())
}
/// Whether the tab for `page` is greyed (§1: the class, never `set_sensitive`).
pub fn tab_dimmed(window: &adw::ApplicationWindow, page: Page) -> bool {
    tab_button(window, page).is_some_and(|button| button.has_css_class("dim-label"))
}
pub fn tab_button(window: &adw::ApplicationWindow, page: Page) -> Option<gtk::Button> {
    let switcher = find_switcher(window.upcast_ref())?;
    tab_buttons(switcher.upcast_ref())
        .into_iter()
        .filter(|button| has_label(button, page.label()))
        .max_by_key(depth)?
        .downcast()
        .ok()
}
/// §1 badge 14.
pub fn inputs_readout(window: &adw::ApplicationWindow) -> Option<gtk::Label> {
    find_widget_by_name(window.upcast_ref(), "inputs-readout")?
        .downcast()
        .ok()
}
/// §1 badge 15: the `Outputs:` count beside its folder button.
pub fn outputs_readout(window: &adw::ApplicationWindow) -> Option<gtk::Label> {
    find_widget_by_name(window.upcast_ref(), "outputs-readout")?
        .downcast()
        .ok()
}
pub fn outputs_label(window: &adw::ApplicationWindow) -> Option<gtk::Label> {
    find_widget_by_name(window.upcast_ref(), "outputs-label")?
        .downcast()
        .ok()
}
pub fn outputs_folder_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "outputs-folder-button")?
        .downcast()
        .ok()
}
/// §1 badge 15 read back as one sentence, as drawn (`Outputs: Prepare: 5 files, 1.4 MB`).
pub fn outputs_sentence(window: &adw::ApplicationWindow) -> Option<String> {
    let word = outputs_label(window)?.text();
    Some(format!("{word} {}", outputs_readout(window)?.text()))
}
pub fn mark_narration_owed() {
    if let Some(shell) = WINDOW_PAGE.with(
        |WindowPage {
             window_shells: shells,
             ..
         }| shells.borrow().last().cloned(),
    ) {
        shell
            .borrow_mut()
            .narration_pending
            // On the window's clock, so each keystroke pushes the deadline back.
            .touched(crate::ui::shell_beats::elapsed());
    }
}

/// Build §1 badge 4 (the header's project label, after Save) and draw it once so a new window never opens blank.
pub fn install_project_title(header: &adw::HeaderBar) {
    let label = super::header_title::install(header);
    push_project_title(&label);
    paint_project_title();
}

pub fn paint_project_title() {
    let Some(title) = project_title_of() else {
        return;
    };
    let dir = crate::startup::open_dir_if_set().unwrap_or_else(crate::startup::open_dir);
    let tab = WINDOW_PAGE
        .with(
            |WindowPage {
                 window_shells: shells,
                 ..
             }| shells.borrow().last().cloned(),
        )
        .map(|shell| shell.borrow().page.label().to_string())
        .unwrap_or_default();
    super::header_title::paint(&title, &dir, &tab);
}

pub fn project_title_of() -> Option<gtk::Label> {
    WINDOW_PAGE.with(
        |WindowPage {
             header_titles: titles,
             ..
         }| titles.borrow().last().cloned(),
    )
}

fn push_project_title(label: &gtk::Label) {
    WINDOW_PAGE.with(
        |WindowPage {
             header_titles: titles,
             ..
         }| titles.borrow_mut().push(label.clone()),
    );
}

/// §1 badge 6, the header ⓘ (not the per-page copies); the newest slot wins.
pub fn tab_info_button() -> Option<gtk::Button> {
    WINDOW_PAGE.with(
        |WindowPage {
             info_button: slots, ..
         }| slots.borrow().last().cloned(),
    )
}
pub fn tab_info_parts() -> Option<(String, String)> {
    let tip = tab_info_button()?.tooltip_text()?.to_string();
    let join = tip.find(" \u{2014} ")?;
    Some((
        tip[..join].to_string(),
        tip[join + " \u{2014} ".len()..].to_string(),
    ))
}
/// The switcher: the one thing in here with a stack of its own.
pub(crate) fn find_switcher(root: &gtk::Widget) -> Option<adw::ViewSwitcher> {
    if let Some(switcher) = root.downcast_ref::<adw::ViewSwitcher>() {
        return Some(switcher.clone());
    }
    for child in root.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Ok(widget) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        if let Some(found) = find_switcher(&widget) {
            return Some(found);
        }
    }
    None
}
pub fn save_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "save-button")?
        .downcast()
        .ok()
}
pub fn save_tooltip(window: &adw::ApplicationWindow) -> Option<String> {
    save_button(window)?
        .tooltip_text()
        .map(|text| text.to_string())
}
pub fn rescan_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "rescan-button")?
        .downcast()
        .ok()
}
/// One widget from Prepare's sources list by its §4 name (`source-row-<i>`, `footage-<i>`, …).
pub fn find_source_widget(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    find_widget_by_name(window.upcast_ref(), name)
}
pub fn open_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "open-button")?
        .downcast()
        .ok()
}
pub fn session_handle() -> Rc<RefCell<Project>> {
    WINDOW_PAGE
        .with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
        .expect("the window has a session")
}
pub fn session_sources() -> Vec<String> {
    WINDOW_PAGE.with(|WindowPage { session: slots, .. }| {
        slots
            .borrow()
            .last()
            .map(|project| {
                project
                    .borrow()
                    .sources
                    .iter()
                    .map(|source| source.path.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    })
}
pub fn run_queue(_window: &adw::ApplicationWindow) -> Option<Rc<RefCell<runqueue::Queue>>> {
    WINDOW_PAGE.with(
        |WindowPage {
             window_queue: slots,
             ..
         }| slots.borrow().last().cloned(),
    )
}
pub fn progress_bar(window: &adw::ApplicationWindow) -> Option<gtk::ProgressBar> {
    find_widget_by_name(window.upcast_ref(), "run-progress")?
        .downcast()
        .ok()
}
pub fn log_expander(window: &adw::ApplicationWindow) -> Option<gtk::Expander> {
    find_widget_by_name(window.upcast_ref(), "log-expander")?
        .downcast()
        .ok()
}
pub fn progress_tooltip(window: &adw::ApplicationWindow) -> Option<String> {
    progress_bar(window)?
        .tooltip_text()
        .map(|text| text.to_string())
}
pub fn rescan_tooltip(window: &adw::ApplicationWindow) -> Option<String> {
    rescan_button(window)?
        .tooltip_text()
        .map(|text| text.to_string())
}
pub fn add_sources_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "add-sources-button")?
        .downcast()
        .ok()
}
pub fn running_step() -> Option<crate::run::Step> {
    WINDOW_PAGE.with(|WindowPage { run_bars: bars, .. }| {
        bars.borrow()
            .last()
            .and_then(|bar| bar.borrow().running.as_ref().map(|run| run.step))
    })
}
/// Move the live session's marking pass, as saving a project that names Joins would.
pub fn set_marking_pass(pass: MarkingPass) {
    if let Some(session) = WINDOW_PAGE.with(
        |WindowPage {
             play_session: slots,
             ..
         }| slots.borrow().last().cloned(),
    ) {
        session.borrow_mut().policy.marking_pass.value = pass;
    }
}
pub fn new_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "new-button")?
        .downcast()
        .ok()
}
pub fn new_tooltip(window: &adw::ApplicationWindow) -> Option<String> {
    new_button(window)?
        .tooltip_text()
        .map(|text| text.to_string())
}
/// Named, not found by icon: the icon turns to ⏸ while a run works.
pub fn play_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "play-button")?
        .downcast()
        .ok()
}
pub fn stop_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "stop-button")?
        .downcast()
        .ok()
}
pub fn play_tooltip(window: &adw::ApplicationWindow) -> Option<String> {
    play_button(window)?
        .tooltip_text()
        .map(|text| text.to_string())
}
pub(crate) fn find_widget_by_name(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    for child in root.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Ok(widget) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        if let Some(found) = find_widget_by_name(&widget, name) {
            return Some(found);
        }
    }
    None
}
pub fn view_stack(window: &adw::ApplicationWindow) -> Option<adw::ViewStack> {
    fn find(node: &gtk::Widget) -> Option<adw::ViewStack> {
        if let Some(stack) = node.downcast_ref::<adw::ViewStack>() {
            return Some(stack.clone());
        }
        for child in node
            .observe_children()
            .iter::<glib::Object>()
            .filter_map(Result::ok)
        {
            let Ok(child) = child.downcast::<gtk::Widget>() else {
                continue;
            };
            if let Some(stack) = find(&child) {
                return Some(stack);
            }
        }
        None
    }
    find(window.upcast_ref())
}

/// The newest window's `wire_switching` latch, so a flow moving the stack holds off the notify handler.
pub fn switch_latch() -> Option<Rc<std::cell::Cell<bool>>> {
    WINDOW_PAGE.with(
        |WindowPage {
             window_switch_latch: latch,
             ..
         }| latch.borrow().clone(),
    )
}

/// Named, not found by text: an empty label is the ordinary state and would match any label.
pub fn find_status(root: &gtk::Widget) -> Option<gtk::Label> {
    if root.widget_name() == "status-line" {
        return root.downcast_ref::<gtk::Label>().cloned();
    }
    for child in root.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Ok(widget) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        if let Some(found) = find_status(&widget) {
            return Some(found);
        }
    }
    None
}
