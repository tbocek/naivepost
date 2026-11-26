//! §1's bench, the tab buttons and the readouts they repaint, re-exported through `window`.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::bench;
use crate::cut::{self, Cut};
use crate::cut_screen;
use crate::cut_select;
use crate::layout;
use crate::narration::{self, Narration};
use crate::prepare;
use crate::project::Project;
use crate::run;
use crate::runqueue;
use crate::shell::{Page, Shell};
use crate::ui::window as ui;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

const INPUTS_PREFIX: &str = "Inputs: ";

/// Ask the next bench built in this thread to open on `index` (a snapshot seam).
pub fn set_bench_open_row(index: usize) {
    WINDOW_PAGE.with(
        |WindowPage {
             bench_open_row: slot,
             ..
         }| *slot.borrow_mut() = Some(index),
    );
}

fn bench_open_row(count: usize) -> usize {
    WINDOW_PAGE.with(
        |WindowPage {
             bench_open_row: slot,
             ..
         }| {
            // Read once and cleared: a second window built in the same process opens on its own default.
            let asked = slot.borrow_mut().take();
            asked.filter(|index| *index < count).unwrap_or(0)
        },
    )
}

pub(crate) fn bench_box(
    session: &Rc<RefCell<Project>>,
    paths: &Option<crate::settings::Paths>,
) -> (gtk::Box, gtk::ScrolledWindow) {
    let mut bench_state = bench::Bench::new();
    // `select` ignores an index off the end, so this is a no-op unless a caller asked for a row.
    let _ = bench_open_row(bench::ROWS.len());
    bench_state.select(0);
    let row = Rc::new(RefCell::new(bench_state));
    let paths = Rc::new(paths.clone());

    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    heading.set_widget_name("bench-heading");

    let title = gtk::Label::new(None);
    title.set_widget_name("prepare-title");
    title.add_css_class("title-4");
    title.set_halign(gtk::Align::Start);
    heading.append(&title);

    let mark = gtk::Label::new(Some(bench::EDITED_MARK));
    mark.set_widget_name("bench-mark");
    mark.set_tooltip_text(Some(bench::KEPT_TIP));
    mark.add_css_class("dim-label");
    heading.append(&mark);

    let titles: Vec<String> = bench::picker_rows()
        .iter()
        .map(|(_, title)| title.to_string())
        .collect();
    let picker =
        gtk::DropDown::from_strings(&titles.iter().map(String::as_str).collect::<Vec<&str>>());
    picker.set_widget_name("bench-picker");
    picker.set_halign(gtk::Align::Start);
    // The picker's face must match the row the bench opened on; set before `paint_bench` so no notify fires early.
    picker.set_selected(u32::try_from(row.borrow().selected).unwrap_or(0));
    picker.set_visible(false);

    let reset = gtk::Button::with_label("Reset");
    reset.set_widget_name("bench-reset");
    reset.set_tooltip_text(Some(bench::UNCHANGED_TIP));
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    heading.append(&spacer);
    heading.append(&picker);
    heading.append(&reset);

    let editor = gtk::TextView::new();
    crate::ui::margins::text_box(&editor);
    editor.set_widget_name("bench-text");
    editor.set_monospace(true);
    editor.set_wrap_mode(gtk::WrapMode::WordChar);
    editor.set_vexpand(true);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&editor));
    scroller.set_vexpand(true);
    scroller.set_min_content_height(BENCH_MIN_H);

    // Set when the row changes, never from the box's own `changed`: storing must not retype under the cursor.
    let guard = Rc::new(std::cell::Cell::new(false));
    crate::ui::profile_form::attach(&heading, &mark, &scroller, &editor, session);
    paint_bench(
        &row, &title, &mark, &picker, &reset, &editor, &guard, session, &paths,
    );

    let session_for_picker = session.clone();
    let paths_for_picker = paths.clone();
    let row_for_picker = row.clone();
    let guard_for_picker = guard.clone();
    let title_for_picker = title.clone();
    let mark_for_picker = mark.clone();
    let picker_for_picker = picker.clone();
    let reset_for_picker = reset.clone();
    let editor_for_picker = editor.clone();
    picker.connect_selected_notify(move |picker| {
        let index = usize::try_from(picker.selected()).unwrap_or(0);
        if picker.selected() == gtk::INVALID_LIST_POSITION {
            return;
        }
        row_for_picker.borrow_mut().select(index);
        paint_bench(
            &row_for_picker,
            &title_for_picker,
            &mark_for_picker,
            &picker_for_picker,
            &reset_for_picker,
            &editor_for_picker,
            &guard_for_picker,
            &session_for_picker,
            &paths_for_picker,
        );
    });

    let session_for_reset = session.clone();
    let paths_for_reset = paths.clone();
    let title_for_reset = title;
    let mark_for_reset = mark.clone();
    let picker_for_reset = picker;
    let editor_for_reset = editor.clone();
    let reset_for_reset = reset.clone();
    let row_for_reset = row.clone();
    let guard_for_reset = guard.clone();
    reset.connect_clicked(move |_| {
        let current = *row_for_reset.borrow().row();
        let Some(paths) = paths_for_reset.as_ref() else {
            return;
        };
        let reset_now = match bench::reset(paths, &current) {
            Ok(reset_now) => reset_now,
            Err(why) => {
                super::window_logs::say_failure(&format!(
                    "!!! could not reset the prompt -- {why}"
                ));
                None
            }
        };
        if reset_now.is_some() {
            paint_bench(
                &row_for_reset,
                &title_for_reset,
                &mark_for_reset,
                &picker_for_reset,
                &reset_for_reset,
                &editor_for_reset,
                &guard_for_reset,
                &session_for_reset,
                &paths_for_reset,
            );
        }
    });

    let buffer = editor.buffer();
    let session_for_text = session.clone();
    let paths_for_text = paths;
    let mark_for_text = mark;
    let reset_for_text = reset;
    let row_for_text = row;
    let failing = std::rc::Rc::new(std::cell::Cell::new(false));
    buffer.connect_changed(move |buffer| {
        if guard.get() {
            return;
        }
        let (start, end) = (buffer.bounds().0, buffer.bounds().1);
        let text = buffer.text(&start, &end, false).to_string();
        // Every keystroke is stored (§1, no Save button), even where this machine's settings cannot write it.
        let current = *row_for_text.borrow().row();
        let mut held = session_for_text.borrow_mut();
        match paths_for_text.as_ref() {
            Some(paths) => match bench::store(paths, &mut held, &current, &text) {
                Ok(()) => failing.set(false),
                Err(why) => {
                    if !failing.replace(true) {
                        super::window_logs::say_failure(&format!(
                            "!!! could not save the prompt -- {why}"
                        ));
                    }
                }
            },
            None if bench::is_context(&current) => {
                held.context = text;
            }
            None => {}
        }
        let edited = match paths_for_text.as_ref() {
            Some(paths) => bench::edited(paths, &current),
            None => false,
        };
        mark_for_text.set_visible(bench::shows_mark(&current, edited));
        reset_for_text.set_visible(bench::shows_reset(&current, edited));
        reset_for_text.set_sensitive(bench::shows_reset(&current, edited));
    });

    (heading, scroller)
}

/// No settings folder: every read finds nothing and every shipped wording shows (no config home).
const NO_SETTINGS: crate::settings::Paths = crate::settings::Paths {
    config_dir: std::path::PathBuf::new(),
    data_dir: std::path::PathBuf::new(),
};

#[allow(clippy::too_many_arguments)] // one bench row is title, machine line, path, tick and buttons
fn paint_bench(
    row: &Rc<RefCell<bench::Bench>>,
    title: &gtk::Label,
    mark: &gtk::Label,
    picker: &gtk::DropDown,
    reset: &gtk::Button,
    editor: &gtk::TextView,
    guard: &Rc<std::cell::Cell<bool>>,
    session: &Rc<RefCell<Project>>,
    paths: &Option<crate::settings::Paths>,
) {
    let held = row.borrow();
    title.set_text(&bench::title(held.row()));
    picker.set_tooltip_text(Some(&bench::tooltip(held.row())));
    crate::ui::bench_paint::paint_marks(mark, reset, paths.as_ref(), held.row());

    // Set here only, with the store handler parked: a `changed` that stores would repaint the buffer again.
    guard.set(true);
    let buffer = editor.buffer();
    buffer.set_text(&bench::text(
        paths.as_ref().unwrap_or(&NO_SETTINGS),
        &session.borrow(),
        held.row(),
    ));
    guard.set(false);
    crate::ui::profile_form::follow_row(editor, bench::is_context(held.row()));
}

pub(crate) fn paint_tabs_for(window: &adw::ApplicationWindow, project: &Project) {
    let (Some(switcher), Some(shell)) = (
        ui::find_switcher(window.upcast_ref()),
        WINDOW_PAGE.with(
            |WindowPage {
                 window_shells: shells,
                 ..
             }| shells.borrow().last().cloned(),
        ),
    ) else {
        return;
    };
    paint_tabs(&switcher, &shell.borrow(), project);
}

/// Repaint the readings that answer from the cut (`Cut:`, `Cut at 1×:`, `Source:`, `Segments:`).
pub(crate) fn refresh_cut_readouts(window: &adw::ApplicationWindow) {
    let cut_ = ui::newest_review_cut();
    let source: f64 = crate::timeline::filmed_runs(&crate::ui::cut_folds::page_recordings())
        .iter()
        .map(|(start, end)| end - start)
        .sum();
    let rows = cut_screen::idle_readouts(
        &cut_.aspect,
        crate::ui::preview_player().playhead.unwrap_or(0.0),
        cut_select::marks(ui::selection().as_ref()),
        &cut_,
        source,
    );
    for row in rows.iter() {
        if !matches!(
            row.label,
            "Cut" | "Cut at 1\u{00d7}" | "Segments" | "Source"
        ) {
            continue;
        }
        let name = cut_screen::readout_widget(row.label);
        if let Some(label) = ui::find_widget_by_name(window.upcast_ref(), &name) {
            if let Ok(label) = label.downcast::<gtk::Label>() {
                label.set_text(&row.value);
            }
        }
    }
    refresh_cut_inputs(window, &cut_);
}

/// The Cut page's Inputs line, from the cut the page holds, so every edit repaints it with the panel's readings.
fn refresh_cut_inputs(window: &adw::ApplicationWindow, cut_: &Cut) {
    let (shell, project) = WINDOW_PAGE.with(
        |WindowPage {
             window_shells,
             session,
             ..
         }| {
            (
                window_shells.borrow().last().cloned(),
                session.borrow().last().cloned(),
            )
        },
    );
    let (Some(shell), Some(project), Some(label)) = (shell, project, ui::inputs_readout(window))
    else {
        return;
    };
    let shell = shell.borrow();
    if shell.page != Page::Cut {
        return;
    }
    let inputs = shell.inputs(None, &project.borrow(), cut_, &Narration::default());
    label.set_text(&format!("{INPUTS_PREFIX}{inputs}"));
}

pub fn paint_readouts_for(window: &adw::ApplicationWindow, project: &Project, dir: &Path) {
    let (Some(shell), Some(inputs), Some(folder), Some(outputs)) = (
        WINDOW_PAGE.with(
            |WindowPage {
                 window_shells: shells,
                 ..
             }| shells.borrow().last().cloned(),
        ),
        ui::inputs_readout(window),
        ui::outputs_folder_button(window),
        ui::outputs_readout(window),
    ) else {
        return;
    };
    let tree = layout::Tree::new(dir).ok();
    let cut = tree
        .as_ref()
        .and_then(|tree| cut::load(tree).ok())
        .unwrap_or_default();
    let narr = tree
        .as_ref()
        .and_then(|tree| narration::load(tree).ok())
        .unwrap_or_default();
    paint_readouts(
        &shell.borrow(),
        project,
        tree.as_ref(),
        &cut,
        &narr,
        inputs.upcast_ref(),
        &folder,
        outputs.upcast_ref(),
    );
}

pub(crate) fn paint_tabs(switcher: &adw::ViewSwitcher, shell: &Shell, project: &Project) {
    let buttons = tab_buttons(switcher.upcast_ref());
    for page in Page::all() {
        // `tab_states::opens` is [`crate::shell::lock`]: one rule for the table and the tab row.
        let reason = crate::shell::lock(page, project);
        // The page shown is never greyed, even locked (§1: prerequisites vanish while open).
        let dimmed = reason.is_some() && shell.page != page;
        let tooltip = match reason {
            Some(reason) if dimmed => reason,
            _ => page.tip(),
        };
        let matching = buttons
            .iter()
            .filter(|button| has_label(button, page.label()))
            .max_by_key(|button| depth(button));
        if let Some(button) = matching {
            button.set_tooltip_text(Some(tooltip));
            if dimmed {
                button.add_css_class("dim-label");
            } else {
                button.remove_css_class("dim-label");
            }
        }
    }
}

pub(crate) fn tab_buttons(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = Vec::new();
    for child in root.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Ok(widget) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        if widget.downcast_ref::<gtk::Button>().is_some() {
            out.push(widget.clone());
        }
        out.extend(tab_buttons(&widget));
    }
    out
}

pub(crate) fn has_label(widget: &gtk::Widget, text: &str) -> bool {
    descendants(widget)
        .iter()
        .filter_map(|child| child.downcast_ref::<gtk::Label>())
        .any(|label| label.text() == text)
}

pub(crate) fn depth(widget: &gtk::Widget) -> usize {
    descendants(widget).len()
}

fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = Vec::new();
    for child in root.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        if let Ok(widget) = child.downcast::<gtk::Widget>() {
            out.push(widget.clone());
            out.extend(descendants(&widget));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
struct Readings {
    inputs: String,
    inputs_tip: Option<String>,
    outputs: String,
    outputs_tip: Option<String>,
}

pub fn readouts_read_here_for_test() -> usize {
    WINDOW_PAGE.with(|page| page.read_here.get())
}

pub(crate) fn paint_readouts(
    shell: &Shell,
    project: &Project,
    tree: Option<&layout::Tree>,
    cut: &Cut,
    narration: &Narration,
    inputs_label: &gtk::Label,
    outputs_folder: &gtk::Button,
    outputs_label: &gtk::Label,
) {
    let asked = WINDOW_PAGE.with(
        |WindowPage {
             readout_asks: asks, ..
         }| {
            asks.set(asks.get() + 1);
            asks.get()
        },
    );
    let held = (
        shell.clone(),
        project.clone(),
        tree.cloned(),
        cut.clone(),
        narration.clone(),
    );
    let owed = crate::ui::settle::owe("readouts", outputs_label);
    let inputs_label = inputs_label.clone();
    let outputs_label = outputs_label.clone();
    super::background::run(
        "readouts",
        move || {
            if !super::background::on_worker() {
                WINDOW_PAGE.with(
                    |WindowPage {
                         read_here: count, ..
                     }| count.set(count.get() + 1),
                );
            }
            let (shell, project, tree, cut, narration) = held;
            let tree = tree.as_ref();
            Readings {
                inputs: shell.inputs(tree, &project, &cut, &narration),
                inputs_tip: shell.inputs_tip(tree, &project),
                outputs: shell.outputs(tree),
                outputs_tip: shell.outputs_tip(tree),
            }
        },
        move |read: Readings| {
            if WINDOW_PAGE.with(
                |WindowPage {
                     readout_asks: asks, ..
                 }| asks.get(),
            ) == asked
            {
                inputs_label.set_text(&format!("{INPUTS_PREFIX}{}", read.inputs));
                // §1 badge 6: only Prepare's Inputs row has a per-file tooltip; every other page clears it.
                match read.inputs_tip {
                    Some(tip) => {
                        inputs_label.set_tooltip_text(Some(&tip));
                        inputs_label.set_sensitive(true);
                    }
                    None => inputs_label.set_tooltip_text(None::<&str>),
                }
                outputs_label.set_text(&read.outputs);
                match read.outputs_tip {
                    Some(tip) => outputs_label.set_tooltip_text(Some(&tip)),
                    None => outputs_label.set_tooltip_text(None::<&str>),
                }
            }
            drop(owed);
        },
    );
    outputs_folder.set_sensitive(tree.is_some());
    ui::paint_project_title();
    if let Some(tree) = tree {
        let page_tip = match shell.page {
            crate::shell::Page::Prepare => format!(" ({})", prepare::OUTPUTS_TIP),
            crate::shell::Page::Produce => format!(" ({})", crate::produce_screen::FOLDER_TIP),
            _ => String::new(),
        };
        outputs_folder.set_tooltip_text(Some(&format!(
            "{}: {}{page_tip}",
            super::window::OUTPUTS_FOLDER_TIP,
            shell.output_dir(tree).display()
        )));
    }
    if let Some(info) = WINDOW_PAGE.with(
        |WindowPage {
             info_button: slots, ..
         }| slots.borrow().last().cloned(),
    ) {
        info.set_tooltip_text(Some(&shell.info_tip()));
    }
}

pub fn paint_run_bar(
    play: &gtk::Button,
    stop_: &gtk::Button,
    bar: &run::RunBar,
    page: Page,
    transport: run::Transport,
) {
    let drawn = run::controls(&bar.running, run::transport_for(page, transport));
    play.set_icon_name(drawn.icon);
    play.set_tooltip_text(Some(drawn.tooltip));
    stop_.set_sensitive(drawn.stop_sensitive);
    // F0.15: ↺ sits after ⏹, and a run's files are not to be taken from under it.
    if let Some(reset_) = stop_.next_sibling() {
        reset_.set_sensitive(bar.running.is_none());
    }
}

pub fn repaint_run_bar(window: &adw::ApplicationWindow) {
    let (Some(play), Some(stop_)) = (
        crate::ui::window::play_button(window),
        crate::ui::window::stop_button(window),
    ) else {
        return;
    };
    let Some(bar) =
        WINDOW_PAGE.with(|WindowPage { run_bars: bars, .. }| bars.borrow().last().cloned())
    else {
        return;
    };
    let Ok(bar) = bar.try_borrow() else {
        return;
    };
    paint_run_bar(
        &play,
        &stop_,
        &bar,
        crate::ui::window::state(window).page,
        crate::ui::window::preview_player().transport,
    );
}

/// §10's open log height in px (no `P.` id exists for it).
pub(crate) const LOG_OPEN_PX: i32 = 220;
/// The least an open log's text keeps; with less room the log collapses (`window_divider`).
pub(crate) const LOG_MIN_BODY_PX: i32 = 60;
/// The prompt bench's floor; the ceiling is the scroller's own (`editor_scroller`).
pub(crate) const BENCH_MIN_H: i32 = 160;

pub fn paint_progress(
    progress: &gtk::ProgressBar,
    log: &gtk::Expander,
    log_view: &gtk::TextView,
    queue: &runqueue::Queue,
    line: crate::ui::shell_beats::StatusLine<'_>,
    expanded: bool,
) {
    let (_text, tip) = queue.text_and_tip();
    // A self-driving step (Produce) reports its own fraction; the queue it leaves empty would read 0.
    progress.set_fraction(crate::run_stages::shown_fraction().unwrap_or_else(|| queue.fraction()));
    // A run with nothing queued yet leaves the standing tooltip rather than blanking it (§2).
    if !tip.is_empty() {
        progress.set_tooltip_text(Some(&tip));
    }
    crate::ui::shell_beats::status_from_queue(line.status, queue, line.owned);
    log.set_expanded(expanded);
    if expanded {
        super::log_paint::repaint_lines(log_view, &crate::log_shown::shown(&ui::window_logs()));
    }
}
