//! §F0.9 / §F0.10 / §F0.12: the project dialogs (＋ New, Open, Save, Rescan, Add sources) and the import run.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::add_sources;
use crate::layout;
use crate::new_project;
use crate::open_project;
use crate::project::Project;
use crate::rescan;
use crate::run;
use crate::runqueue;
use crate::shell::Shell;
use crate::startup;
use crate::ui::rescan_apply;
use crate::ui::source_rows;
use crate::ui::window::{find_status, find_widget_by_name, log_line, progress_bar};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub(crate) const NEW_TIP: &str =
    "New project \u{2014} name it, put it where you want it, and start over";

/// S3's confirmation: "Start new…" is destructive, and Cancel keeps the focus so a blind Enter does nothing.
pub fn new_project_confirm(
    parent: Option<&adw::ApplicationWindow>,
    detail: &str,
) -> adw::MessageDialog {
    let dialog = adw::MessageDialog::new(parent, Some(new_project::QUESTION), Some(detail));
    // The × answers as Cancel does; set through the object, as the binding has the method only on Window.
    dialog.set_property("close-response", "cancel");
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("start", new_project::BUTTON);
    dialog.set_response_appearance("start", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog
}

thread_local! {
    static NEW_QUESTION: RefCell<Option<adw::MessageDialog>> = const { RefCell::new(None) };
}

pub fn new_question() -> Option<adw::MessageDialog> {
    NEW_QUESTION.with(|held| held.borrow().clone())
}

pub(crate) fn wire_new(
    new_: &gtk::Button,
    bar: &Rc<RefCell<run::RunBar>>,
    status: &gtk::Label,
    session: &Rc<RefCell<Project>>,
) {
    let bar = bar.clone();
    let status = status.clone();
    let session = session.clone();
    new_.connect_clicked(move |button| {
        let root = std::env::current_dir().unwrap_or_default();
        let open = startup::open_dir();
        let empty = session.borrow().sources.is_empty();
        match new_project::press(bar.borrow().running.is_some(), empty, &open) {
            new_project::Gate::Refused { reason } => status.set_text(reason),
            new_project::Gate::Name => ask_new_project(&status, &root, &open, &session),
            new_project::Gate::Confirm { detail } => {
                // On the window the press came from, as ↺ Reset's question is.
                let parent = button
                    .root()
                    .and_then(|root| root.downcast::<adw::ApplicationWindow>().ok());
                let dialog = new_project_confirm(parent.as_ref(), &detail);
                NEW_QUESTION.with(|held| *held.borrow_mut() = Some(dialog.clone()));
                let status = status.clone();
                let open = open.clone();
                let session = session.clone();
                dialog.connect_response(None, move |dialog: &adw::MessageDialog, response| {
                    if response == "start" {
                        ask_new_project(&status, &root, &open, &session);
                    }
                    dialog.destroy();
                });
                dialog.present();
            }
        }
    });
}

/// S4's sheet: save-style, not `select_folder`, as only it shows an editable name; "Create", not "Save"
/// (a project is a folder, 01 §1).
pub fn new_project_dialog(dir: &Path, day: &str) -> gtk::FileDialog {
    let dialog = gtk::FileDialog::builder()
        .title(new_project::TITLE)
        .accept_label("Create")
        .build();
    dialog.set_initial_folder(Some(&gio::File::for_path(dir)));
    dialog.set_initial_name(Some(&new_project::free_name(dir, day)));
    dialog
}

/// S4 answered (by the sheet or a test): create and apply (S6), say the refusal (S5), or nothing on dismissal.
pub fn name_chosen(
    root: &Path,
    chosen: Option<&Path>,
    status: &gtk::Label,
    session: &Rc<RefCell<Project>>,
) {
    match new_project::answer(root, chosen) {
        new_project::Answer::Created(created) => {
            crate::ui::new_apply::apply(&created, session, status)
        }
        new_project::Answer::Refused(reason) => status.set_text(&reason),
        new_project::Answer::Dismissed => {}
    }
}

/// S4: the day is taken here because [`new_project`] is handed it rather than reading a clock.
fn ask_new_project(status: &gtk::Label, root: &Path, open: &Path, session: &Rc<RefCell<Project>>) {
    let day = glib::DateTime::now_local()
        .and_then(|today| today.format("%F").map(|day| day.to_string()))
        .unwrap_or_else(|_| "new-project".to_string());
    let dir = crate::ui::new_apply::chooser_dir()
        .or_else(|| open.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| root.to_path_buf());
    let dialog = new_project_dialog(&dir, &day);
    WINDOW_PAGE.with(
        |WindowPage {
             last_ask: asked, ..
         }| *asked.borrow_mut() = Some(dialog.clone()),
    );

    let status = status.clone();
    let root = root.to_path_buf();
    let session = session.clone();
    dialog.save(
        crate::ui::window_policy::built_window().as_ref(),
        None::<&gio::Cancellable>,
        move |chosen: Result<gio::File, glib::Error>| {
            // An error is a dismissal (GTK reports cancel that way).
            let picked = chosen.ok().and_then(|file| file.path());
            name_chosen(&root, picked.as_deref(), &status, &session);
        },
    );
}

pub fn last_ask() -> Option<gtk::FileDialog> {
    WINDOW_PAGE.with(
        |WindowPage {
             last_ask: asked, ..
         }| asked.borrow().clone(),
    )
}

pub fn last_open_ask_for_test() -> Option<gtk::FileDialog> {
    WINDOW_PAGE.with(
        |WindowPage {
             last_open: asked, ..
         }| asked.borrow().clone(),
    )
}

/// Prepare's add-files button (F0.12); every added file is copied in, so there is no tick beside it.
pub(crate) const ADD_LABEL: &str = "Files…";

pub(crate) const RESCAN_TIP: &str = "Rescan inputs and outputs";

pub(crate) const SETTINGS_TIP: &str = "Settings \u{2014} the LLM and audio.cpp endpoints";

/// Rescan: [`rescan`] decides; S1 drops what vanished whether or not a run is on, so no [`run::RunBar`] here.
pub(crate) fn wire_rescan(
    button: &gtk::Button,
    status: &gtk::Label,
    session: &Rc<RefCell<Project>>,
    shell: &Rc<RefCell<Shell>>,
) {
    let status = status.clone();
    // The scan works on the private copy shared with Add sources; [`rescan_apply`] writes the pruned list back.
    let root = std::env::current_dir().unwrap_or_default();
    let project = session.clone();
    let shell = shell.clone();
    button.connect_clicked(move |button| {
        let dir = startup::open_dir();
        let tree = layout::Tree::new(&dir).ok();
        let found = rescan::rescan(&mut project.borrow_mut(), &root, &dir, tree.as_ref());
        let scanned = project.borrow().clone();
        rescan_apply::apply(
            &found,
            &scanned,
            &project,
            &dir,
            tree.as_ref(),
            &status,
            &shell,
        );
        // Redraw from the pruned session: a stale row sends every row button below it to the wrong source.
        if let Some(list) = button
            .root()
            .and_then(|root| find_widget_by_name(root.upcast_ref(), "sources-list"))
            .and_then(|widget| widget.downcast::<gtk::ListBox>().ok())
        {
            source_rows::repaint(&source_rows::Rows {
                session: Rc::clone(&project),
                status: status.clone(),
                list,
            });
        }
    });
}

/// Add source files: [`add_sources`] decides; a copy is a run of its own (F0.12 S0) through ▶'s bookkeeping.
pub(crate) fn wire_add(
    window: &adw::ApplicationWindow,
    button: &gtk::Button,
    bar: &Rc<RefCell<run::RunBar>>,
    status: &gtk::Label,
    session: &Rc<RefCell<Project>>,
) {
    let window = window.clone();
    let bar = bar.clone();
    let status = status.clone();
    let session = session.clone();
    button.connect_clicked(move |_| {
        if let Err(reason) = add_sources::press(bar.borrow().running.is_some()) {
            status.set_text(reason);
            return;
        }
        ask_add_sources(&window, &status, &session, String::new());
    });
}

/// §4: a group header's "Add files…" in its ⋯: Add's refusal, then the same chooser, its pick into `group`.
pub fn ask_add_into_group(window: &adw::ApplicationWindow, group: &str) {
    let (Some(bar), Some(status), Some(session)) = (
        WINDOW_PAGE.with(
            |WindowPage {
                 window_bar: slots, ..
             }| slots.borrow().last().cloned(),
        ),
        find_status(window.upcast_ref()),
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned()),
    ) else {
        return;
    };
    if let Err(reason) = add_sources::press(bar.borrow().running.is_some()) {
        status.set_text(reason);
        return;
    }
    ask_add_sources(window, &status, &session, group.to_string());
}

/// "Add folder…": Add's refusal, then a folder chooser; each folder's files go through [`add_files`].
pub(crate) fn wire_add_folder(
    window: &adw::ApplicationWindow,
    button: &gtk::Button,
    bar: &Rc<RefCell<run::RunBar>>,
    status: &gtk::Label,
) {
    let window = window.clone();
    let bar = bar.clone();
    let status = status.clone();
    button.connect_clicked(move |_| {
        if let Err(reason) = add_sources::press(bar.borrow().running.is_some()) {
            status.set_text(reason);
            return;
        }
        ask_add_folder(&window, &status);
    });
}

#[expect(
    deprecated,
    reason = "the same GtkFileChooser API every chooser in the app keeps"
)]
fn ask_add_folder(window: &adw::ApplicationWindow, status: &gtk::Label) {
    let chooser = gtk::FileChooserNative::builder()
        .title(add_sources::FOLDER_CHOOSER_TITLE)
        .modal(true)
        .action(gtk::FileChooserAction::SelectFolder)
        .build();
    chooser.set_accept_label(Some("Add"));
    chooser.set_cancel_label(Some("Cancel"));
    chooser.set_select_multiple(true);
    if let Some(dir) = crate::ui::new_apply::chooser_dir() {
        let _ = chooser.set_current_folder(Some(&gio::File::for_path(&dir)));
    }
    let window = window.clone();
    let status = status.clone();
    chooser.connect_response(move |chooser, response| {
        if response != gtk::ResponseType::Accept {
            return;
        }
        let folders: Vec<std::path::PathBuf> = chooser
            .files()
            .iter::<gio::File>()
            .flatten()
            .filter_map(|file| file.path())
            .collect();
        add_folders(&window, &status, &folders);
    });
    crate::ui::chooser_hold::show(&chooser);
}

pub fn add_folders(
    window: &adw::ApplicationWindow,
    status: &gtk::Label,
    folders: &[std::path::PathBuf],
) -> bool {
    let files: Vec<std::path::PathBuf> = folders
        .iter()
        .flat_map(|folder| add_sources::media_in(folder))
        .collect();
    if files.is_empty() {
        if let Some(first) = folders.first() {
            status.set_text(&add_sources::empty_folder_status(first));
        }
        return false;
    }
    add_files(window, &files)
}

/// S1's chooser. `gtk::FileDialog` has no multiple-selection filter for a native chooser, so this stays on the
/// deprecated calls.
#[expect(
    deprecated,
    reason = "the 4.10 replacement cannot offer a filtered multi-select native chooser"
)]
fn ask_add_sources(
    window: &adw::ApplicationWindow,
    status: &gtk::Label,
    session: &Rc<RefCell<Project>>,
    group: String,
) {
    let chooser = gtk::FileChooserNative::builder()
        .title(add_sources::CHOOSER_TITLE)
        .modal(true)
        .action(gtk::FileChooserAction::Open)
        .build();
    chooser.set_accept_label(Some("Add"));
    chooser.set_cancel_label(Some("Cancel"));
    chooser.set_select_multiple(true);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(add_sources::FILTER_NAME));
    for ext in add_sources::MEDIA_EXT {
        filter.add_pattern(&format!("*{ext}"));
    }
    chooser.add_filter(&filter);
    // F0.8 S6: a project created outside the root is where its footage almost certainly is.
    if let Some(dir) = crate::ui::new_apply::chooser_dir() {
        let _ = chooser.set_current_folder(Some(&gio::File::for_path(&dir)));
    }

    let _status = status.clone();
    let _session = session.clone();
    let _root = std::env::current_dir().unwrap_or_default();
    let window = window.clone();
    chooser.connect_response(move |chooser, response| {
        if response != gtk::ResponseType::Accept {
            return;
        }
        let files: Vec<std::path::PathBuf> = chooser
            .files()
            .iter::<gio::File>()
            .flatten()
            .filter_map(|file| file.path())
            .collect();
        add_files_into(&window, &files, &group);
    });
    // Built is not shown: without this the chooser's response never comes.
    WINDOW_PAGE.with(
        |WindowPage {
             choosers_shown: shown,
             ..
         }| shown.set(shown.get() + 1),
    );
    crate::ui::chooser_hold::show(&chooser);
}

pub fn add_chooser_shown_count() -> usize {
    WINDOW_PAGE.with(
        |WindowPage {
             choosers_shown: shown,
             ..
         }| shown.get(),
    )
}

pub(crate) const SAVE_TIP: &str = "Save this project to a file";

pub fn open_from(window: &adw::ApplicationWindow, picked: &Path) -> bool {
    let (Some(bar), Some(status), Some(session)) = (
        WINDOW_PAGE.with(
            |WindowPage {
                 window_bar: slots, ..
             }| slots.borrow().last().cloned(),
        ),
        find_status(window.upcast_ref()),
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned()),
    ) else {
        panic!("the window has no run bar, status line or session");
    };
    open_folder(&bar, &status, &session, picked)
}

/// F0.12: the body the "Add source files…" response calls. One track, each file a task, the bar moving with the
/// bytes; the copy runs on a worker and ⏹ ends it between files. Returns false while another run is on (S0).
pub fn add_files(window: &adw::ApplicationWindow, files: &[std::path::PathBuf]) -> bool {
    add_files_into(window, files, "")
}

/// [`add_files`], every file of the pick into `group` (a header's "Add files…" in its ⋯; empty = none).
pub fn add_files_into(
    window: &adw::ApplicationWindow,
    files: &[std::path::PathBuf],
    group: &str,
) -> bool {
    let (Some(bar), Some(status), Some(session), Some(queue), Some(progress)) = (
        WINDOW_PAGE.with(
            |WindowPage {
                 window_bar: slots, ..
             }| slots.borrow().last().cloned(),
        ),
        find_status(window.upcast_ref()),
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned()),
        WINDOW_PAGE.with(
            |WindowPage {
                 window_queue: slots,
                 ..
             }| slots.borrow().last().cloned(),
        ),
        progress_bar(window),
    ) else {
        panic!("the window has no run bar, status line, session, queue or progress bar");
    };
    let copy = true;
    let group = crate::sources::group_name(group);
    let root = std::env::current_dir().unwrap_or_default();
    let dir = startup::open_dir();
    // S0 again at the seam; nothing here clears a ▶ run's flag (⏹ owns that).
    if let Err(reason) = add_sources::press(bar.borrow().running.is_some()) {
        status.set_text(reason);
        return false;
    }
    if copy && std::fs::create_dir_all(dir.join("sources")).is_err() {
        status.set_text(add_sources::NO_SOURCES_DIR);
        log_line(add_sources::NO_SOURCES_DIR);
        return false;
    }
    // The import marks itself as *the* run so a ▶ press during a copy is refused; only this flow clears it.
    bar.borrow_mut().running = Some(run::Run {
        step: run::Step::Prepare,
        paused: false,
        log_expanded: true,
        sources: run::snapshot_sources(&session.borrow()),
    });
    // ⏸/⏹ live for the copy, as for any run.
    repaint_run_bar(window, &bar);
    // One job on the first track; each file is one task, so the tooltip counts the pick, not survivors.
    queue.borrow_mut().job(TRACK_IMPORT, IMPORT_JOB, 0, 0);
    queue.borrow_mut().push(TRACK_IMPORT, files.len(), "file");
    let counted = Rc::new(std::cell::Cell::new((0usize, 0usize)));
    let on_landed = {
        let window = window.clone();
        let status = status.clone();
        let queue = queue.clone();
        let counted = counted.clone();
        let dir = dir.clone();
        move |landed: Landed| {
            queue.borrow_mut().take(TRACK_IMPORT);
            queue.borrow_mut().prog(
                TRACK_IMPORT,
                landed.fraction,
                &format!("copying {}", landed.name),
            );
            paint_import(&progress, &queue);
            if let Some(said) = &landed.said {
                log_line(said);
            }
            // The bytes are in; only the row is added here, so a mended copy is never written over.
            let answer = add_sources::add_rows_grouped(
                &mut session.borrow_mut(),
                &root,
                &dir,
                std::slice::from_ref(&landed.file),
                copy,
                &group,
            );
            let (went_in, already) = counted.get();
            counted.set((
                went_in + answer.added,
                already + answer.asked - answer.added,
            ));
            draw_new_rows(&window, &session, &status);
        }
    };
    let finish = {
        let window = window.clone();
        move |copied: Result<bool, String>| {
            queue.borrow_mut().done(TRACK_IMPORT, 1.0);
            bar.borrow_mut().running = None;
            bar.borrow_mut().stop_flag = false;
            crate::cancel_leg::clear();
            repaint_run_bar(&window, &bar);
            match copied {
                Ok(stopped) => {
                    let (went_in, already) = counted.get();
                    status.set_text(&add_sources::status(went_in, already));
                    if stopped {
                        log_line(">>> add sources: stopped -- the files copied so far are in");
                    }
                }
                Err(err) => {
                    status.set_text(add_sources::NO_SOURCES_DIR);
                    log_line(&err);
                }
            }
        }
    };
    let files = files.to_vec();
    super::background::run_with_notes(
        "add sources",
        move |note| copy_files(&files, &dir, copy, note),
        on_landed,
        finish,
    );
    true
}

struct Landed {
    file: std::path::PathBuf,
    name: String,
    fraction: f64,
    /// S2b's sentence when the file had to be mended, or could not be.
    said: Option<String>,
}

/// The copy half of a press, on the worker; `Ok(true)` when ⏹ ended it between two files.
fn copy_files(
    files: &[std::path::PathBuf],
    dir: &Path,
    copy: bool,
    note: &dyn Fn(Landed),
) -> Result<bool, String> {
    // The total is taken before the first byte moves, so the fraction never chases a growing sum.
    let total: u64 = files
        .iter()
        .map(|file| file.metadata().map(|meta| meta.len()).unwrap_or(0))
        .sum();
    let mut done_bytes = 0u64;
    let configured = crate::settings::from_environment()
        .map(|paths| crate::settings::read(&paths).unwrap_or_default().ffmpeg)
        .unwrap_or_default();
    let ffmpeg = crate::separate_media::program(&configured);
    let ffprobe = crate::services::ffprobe_for(&configured, "ffprobe");
    for file in files {
        if crate::cancel_leg::cancelled() {
            return Ok(true);
        }
        let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut said = None;
        if copy {
            let repair = add_sources::Repair {
                ffprobe: &ffprobe,
                ffmpeg: &ffmpeg,
                run: &crate::source_probe::run_ffprobe,
            };
            let renamed = add_sources::renamed_line(
                file,
                &add_sources::copy_target(file, &dir.join("sources")),
            );
            said = add_sources::copy_one(file, dir, Some(&repair))?.said(&name);
            if let Some(line) = renamed {
                crate::ui::window::log_line(&line);
            }
        }
        done_bytes += size;
        // The bar means bytes on disk, not task count.
        let fraction = if total == 0 {
            1.0
        } else {
            done_bytes as f64 / total as f64
        };
        note(Landed {
            file: file.clone(),
            name,
            fraction,
            said,
        });
    }
    Ok(false)
}

fn draw_new_rows(
    window: &adw::ApplicationWindow,
    session: &Rc<std::cell::RefCell<Project>>,
    status: &gtk::Label,
) {
    let total_rows = session.borrow().sources.len();
    let Some(list) = find_widget_by_name(window.upcast_ref(), "sources-list")
        .and_then(|widget| widget.downcast::<gtk::ListBox>().ok())
    else {
        return;
    };
    let drawn = list
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(|child| child.ok())
        .filter(|child| child.downcast_ref::<gtk::ListBoxRow>().is_some())
        .count();
    // A group or a new sound recording changes rows drawn earlier, so the list is drawn again.
    let regrouped = session
        .borrow()
        .sources
        .iter()
        .any(|source| !source.groups.is_empty());
    let new_sound = session
        .borrow()
        .sources
        .iter()
        .skip(drawn)
        .any(|source| !crate::add_sources::is_video(std::path::Path::new(&source.path)));
    if regrouped || new_sound {
        source_rows::repaint(&source_rows::Rows {
            session: Rc::clone(session),
            status: status.clone(),
            list,
        });
        return;
    }
    for index in drawn..total_rows {
        list.append(&source_rows::row_at(
            &source_rows::Rows {
                session: Rc::clone(session),
                status: status.clone(),
                list: list.clone(),
            },
            index,
        ));
    }
}

fn paint_import(progress: &gtk::ProgressBar, queue: &std::cell::RefCell<runqueue::Queue>) {
    let (_text, tip) = queue.borrow().text_and_tip();
    progress.set_fraction(queue.borrow().fraction());
    if !tip.is_empty() {
        progress.set_tooltip_text(Some(&tip));
    }
}

const IMPORT_JOB: &str = "import";
const TRACK_IMPORT: usize = 0;

pub(crate) const OPEN_TIP: &str = "Load a project \u{2014} sources, prompts and settings";

pub(crate) fn wire_open(
    open_: &gtk::Button,
    bar: &Rc<RefCell<run::RunBar>>,
    status: &gtk::Label,
    session: &Rc<RefCell<Project>>,
) {
    let bar = bar.clone();
    let status = status.clone();
    let session = session.clone();
    open_.connect_clicked(move |_| {
        ask_open_project(&bar, &status, &session);
    });
}

/// S1: a folder chooser, as a project is a folder (01 §1); a picked `naivepost.json` still gets its folder.
fn ask_open_project(
    bar: &Rc<RefCell<run::RunBar>>,
    status: &gtk::Label,
    session: &Rc<RefCell<Project>>,
) {
    let dialog = gtk::FileDialog::builder()
        .title(open_project::TITLE)
        .accept_label("Open")
        .build();
    if let Some(dir) = crate::ui::new_apply::chooser_dir() {
        dialog.set_initial_folder(Some(&gio::File::for_path(&dir)));
    }
    WINDOW_PAGE.with(
        |WindowPage {
             last_open: asked, ..
         }| *asked.borrow_mut() = Some(dialog.clone()),
    );

    let bar = bar.clone();
    let status = status.clone();
    let session = session.clone();
    dialog.select_folder(
        crate::ui::window_policy::built_window().as_ref(),
        None::<&gio::Cancellable>,
        move |chosen: Result<gio::File, glib::Error>| {
            let Ok(file) = chosen else {
                return; // dismissed: nothing was asked for, so nothing changed
            };
            let picked = file.path().unwrap_or_default();
            open_folder(&bar, &status, &session, &picked);
        },
    );
}

pub const OPEN_STOP_FIRST: &str =
    "stop the run first \u{2014} opening another project would leave it writing into this one";

/// S1 → S4 for one picked path. S4 rebuilds the window on the opened folder; the old one is closed first, so its
/// close hook flushes into its own folder.
pub fn open_folder(
    bar: &Rc<RefCell<run::RunBar>>,
    status: &gtk::Label,
    _session: &Rc<RefCell<Project>>,
    picked: &Path,
) -> bool {
    if bar.borrow().running.is_some() {
        status.set_text(OPEN_STOP_FIRST);
        return false;
    }
    match open_project::open(picked, |path| path.is_file(), |path| path.exists()) {
        Err(failure) => {
            log_line(&failure.log);
            status.set_text(failure.status);
            false
        }
        Ok(applied) => {
            // S3: paths settled before the read; migration first, it reads what the swap consumes.
            let migration = open_project::finish(&applied);
            let opened_project = applied.project.clone();
            let window = reopen_window_on(&opened_project, &applied.root);
            for line in &applied.lines {
                log_line(line);
            }
            for line in migration.lines.iter().chain(&migration.failures) {
                log_line(line);
            }
            let status = find_status(window.upcast_ref()).unwrap_or_else(|| status.clone());
            crate::ui::open_apply::finish(&applied, &opened_project, &status);
            true
        }
    }
}

/// Close the window and build it again on `dir`, same size, keeping the application alive meanwhile.
pub(crate) fn reopen_window_on(project: &Project, dir: &Path) -> adw::ApplicationWindow {
    let old = crate::ui::window::main_window();
    let app = old
        .application()
        .expect("a shell window belongs to the application that built it");
    let _alive = app.hold();
    let (width, height, maximized) = (old.width(), old.height(), old.is_maximized());
    old.close();
    let window = crate::ui::window::build_window_at(&app, project, "", dir);
    if width > 0 && height > 0 {
        window.set_default_size(width, height);
    }
    if maximized {
        window.maximize();
    }
    window.present();
    window
}

pub(crate) fn remember_opened(
    root: &Path,
    file: &Path,
) -> Result<open_project::Remembered, String> {
    let paths = crate::settings::from_environment().ok_or("no settings folder to write into")?;
    WINDOW_PAGE.with(
        |WindowPage {
             remembered: list, ..
         }| {
            let mut projects = list.borrow_mut();
            crate::machine_store::persist_project(&paths, &mut projects, root, file)
                .map(|_| open_project::remember(&mut projects, root, file))
        },
    )
}

fn repaint_run_bar(window: &adw::ApplicationWindow, bar: &Rc<RefCell<run::RunBar>>) {
    let (Some(play), Some(stop_)) = (
        crate::ui::window::play_button(window),
        crate::ui::window::stop_button(window),
    ) else {
        return;
    };
    crate::ui::window::paint_run_bar(
        &play,
        &stop_,
        &bar.borrow(),
        crate::ui::window::state(window).page,
        crate::ui::window::preview_player().transport,
    );
}
