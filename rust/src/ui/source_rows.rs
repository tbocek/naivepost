//! §4's source rows: the controls one file gets, drawn from [`crate::sources`] and wired to it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::group_time;
use crate::project::{Project, Source};
use crate::services;
use crate::source_probe;
use crate::sources::{self, Control, TrackInfo};

#[derive(Clone)]
pub struct Rows {
    pub session: Rc<RefCell<Project>>,
    pub status: gtk::Label,
    pub list: gtk::ListBox,
}

pub fn append_all(rows: &Rows) {
    // Every way the list changes comes through here, so the groups' files are laid out again with it.
    place_group_files(&rows.session, false);
    let lines = sources::lines(&rows.session.borrow());
    for line in lines {
        match line {
            sources::Line::Row(index) => rows.list.append(&row_at(rows, index)),
            sources::Line::Group { name, members } => {
                rows.list.append(&group_row(rows, &name, members.len()));
                let folded = sources::is_folded(&rows.session.borrow(), &name);
                for index in members {
                    let row = row_at(rows, index);
                    row.set_margin_start(GROUP_INDENT);
                    row.set_visible(!folded);
                    rows.list.append(&row);
                }
            }
        }
    }
}

pub const GROUP_INDENT: i32 = 24;

/// §4's group header: what the group is (its voice, its name, what its videos hear, B-roll), each setting every file
/// of the group that has it; what is set rarely sits in ⋯.
pub fn group_row(rows: &Rows, group: &str, files: usize) -> gtk::ListBoxRow {
    let session = rows.session.clone();
    let row = gtk::ListBoxRow::new();
    row.set_widget_name(&format!("source-group-{group}"));
    // Files dragged onto the header go in.
    row.set_activatable(false);
    drop_onto(rows, &row, group);
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 12);

    // Its check checks every file of the group; the list keeps it true to them ([`wire_selection`]).
    let pick = pick_check(&format!("pick-group-{group}"));
    {
        let row = row.clone();
        pick.connect_toggled(move |pick| {
            if SYNCING.get() {
                return;
            }
            let Some(list) = row.parent().and_downcast::<gtk::ListBox>() else {
                return;
            };
            let on = pick.is_active();
            for member in members_of(&list, &row) {
                set_pick(&member, on);
            }
        });
    }
    box_.append(&pick);
    hover_shows(&row);

    let fold = icon_button(
        if sources::is_folded(&session.borrow(), group) {
            "pan-end-symbolic"
        } else {
            "pan-down-symbolic"
        },
        &format!("group-fold-{group}"),
        sources::GROUP_FOLD_TIP,
    );
    {
        let (rows, group) = (rows.clone(), group.to_string());
        fold.connect_clicked(move |_| {
            let folded = sources::is_folded(&rows.session.borrow(), &group);
            sources::set_folded(&mut rows.session.borrow_mut(), &group, !folded);
            repaint(&rows);
        });
    }
    box_.append(&fold);

    // Renamed from its ⋯, or by a double click, which the list sees first ([`wire_selection`]).
    let label = gtk::Label::new(Some(group));
    label.set_widget_name(&format!("group-name-{group}"));
    label.add_css_class("heading");
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label.set_xalign(0.0);
    box_.append(&label);
    // The free width sits after the count, as after a file's length.
    let count = dim_label(&sources::files_face(files), &format!("group-files-{group}"));
    count.set_hexpand(true);
    count.set_xalign(0.0);
    box_.append(&count);

    // What the line says of the whole group: the recordings its videos play, behind a speaker, or that they are B-roll.
    if let Some(names) = sources::group_sound(&session.borrow(), group) {
        box_.append(&sound_icon(
            sources::HEARD_ICON,
            &format!("group-sound-{group}"),
            sources::HEARS_TIP,
        ));
        box_.append(&dim_label(&names, &format!("group-hears-{group}")));
    } else if sources::group_broll(&session.borrow(), group) {
        let broll = sources::Kind::Broll;
        box_.append(&sound_icon(
            broll.icon(),
            &format!("group-kind-mark-{group}"),
            &broll.tip(),
        ));
        box_.append(&dim_label(broll.label(), &format!("group-broll-{group}")));
    }

    let has_video = sources::group_any(&session.borrow(), group, sources::is_video_row);
    let (more, items) = more_menu(&format!("group-more-{group}"), sources::GROUP_MORE_TIP);
    let add = menu_item(sources::ADD_TO_GROUP_LABEL, &format!("group-add-{group}"));
    {
        let (group, more) = (group.to_string(), more.clone());
        add.connect_clicked(move |button| {
            more.popdown();
            if let Some(window) = button.root().and_downcast::<adw::ApplicationWindow>() {
                crate::ui::window_project::ask_add_into_group(&window, &group);
            }
        });
    }
    items.append(&add);
    let rename = menu_item(sources::RENAME_LABEL, &format!("group-rename-item-{group}"));
    {
        let (rows, group, more, label) =
            (rows.clone(), group.to_string(), more.clone(), label.clone());
        rename.connect_clicked(move |_| {
            more.popdown();
            open_rename(&rows, label.upcast_ref(), &group);
        });
    }
    items.append(&rename);
    items.append(&starts_line(rows, group, &more));
    // A press here changes what the files' lines say, so the list is drawn again: when the menu closes, so the
    // rolling buttons stay under the pointer.
    let redraw = redraw_after(&more, rows);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&gtk::Label::new(Some(sources::VOICE_LABEL)));
    let voice = icon_button(
        "",
        &format!("group-narrator-{group}"),
        sources::NARRATOR_TIP,
    );
    let face = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    face.append(&gtk::Image::from_icon_name(NARRATOR_ICON));
    let voice_face = gtk::Label::new(Some(&sources::group_voice_face(sources::group_voice(
        &session.borrow(),
        group,
    ))));
    voice_face.set_widget_name(&format!("group-narrator-face-{group}"));
    face.append(&voice_face);
    voice.set_child(Some(&face));
    {
        let (rows, group, redraw) = (rows.clone(), group.to_string(), redraw.clone());
        voice.connect_clicked(move |_| {
            let slot = sources::group_cycle_voice(&mut rows.session.borrow_mut(), &group);
            voice_face.set_text(&sources::group_voice_face(Some(slot)));
            rows.status
                .set_text(&format!("group {group}: narrator {slot}"));
            redraw();
        });
    }
    line.append(&voice);
    items.append(&line);
    if has_video {
        let held = sources::group_kind(&session.borrow(), group);
        let (line, button, show) = kind_line(&format!("group-kind-{group}"), held);
        let (rows, group, redraw) = (rows.clone(), group.to_string(), redraw.clone());
        button.connect_clicked(move |_| {
            let rolled = sources::group_cycle_kind(&mut rows.session.borrow_mut(), &group);
            let Some((kind, set)) = rolled else {
                return;
            };
            show(Some(kind));
            rows.status.set_text(&format!(
                "group {group}: {set} video(s), {} \u{2014} {}",
                kind.label(),
                kind.says()
            ));
            redraw();
        });
        items.append(&line);
    }
    if sources::group_any(&session.borrow(), group, sources::separable) {
        let separate = check(
            sources::SEPARATE_LABEL,
            &format!("group-separate-{group}"),
            sources::SEPARATE_TIP,
        );
        separate.set_active(sources::group_all(&session.borrow(), group, |source| {
            sources::separable(source).then_some(source.sepvoice)
        }));
        let (rows, group) = (rows.clone(), group.to_string());
        separate.connect_toggled(move |button| {
            let on = button.is_active();
            let set = sources::group_set_sepvoice(&mut rows.session.borrow_mut(), &group, on);
            rows.status.set_text(&format!(
                "group {group}: {set} file(s), {}",
                if on {
                    "voice split off on \u{25b6}"
                } else {
                    "used as they stand"
                }
            ));
            redraw();
        });
        items.append(&separate);
    }
    more.add_css_class(ROW_TOOL);
    box_.append(&more);

    let remove = icon_button(
        "user-trash-symbolic",
        &format!("group-remove-{group}"),
        sources::GROUP_REMOVE_TIP,
    );
    remove.add_css_class(ROW_TOOL);
    {
        let (rows, group) = (rows.clone(), group.to_string());
        remove.connect_clicked(move |_| {
            let gone = sources::group_remove(&mut rows.session.borrow_mut(), &group);
            let left = rows.session.borrow().sources.len();
            repaint(&rows);
            rows.status
                .set_text(&sources::group_removal_status(&group, gone, left));
        });
    }
    box_.append(&remove);

    row.set_child(Some(&box_));
    show_tools(&row);
    row
}

/// What a video hears, dimmed: it says what ▶ will do, it is not a control.
fn dim_label(text: &str, name: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_widget_name(name);
    label.add_css_class("dim-label");
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label.set_max_width_chars(40);
    label
}

/// 03 §4 "Starts at": the time the group gives its files with none in their names, filled in from the names of the
/// others where they have one; Enter takes what is typed, and nothing typed goes back to what the names say.
fn starts_line(rows: &Rows, group: &str, more: &gtk::MenuButton) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&gtk::Label::new(Some(group_time::LABEL)));
    let entry = gtk::Entry::new();
    entry.set_widget_name(&format!("group-starts-{group}"));
    entry.set_width_chars(19);
    entry.set_placeholder_text(Some(group_time::UNSET));
    {
        let project = rows.session.borrow();
        if let Some(at) = group_time::start(&project, group) {
            entry.set_text(&group_time::face(at));
        }
        // A group whose files all name their time has nothing left to place: the time is shown, not asked.
        let places = group_time::places(&project, group);
        entry.set_sensitive(places);
        line.set_tooltip_text(Some(if places {
            group_time::TIP
        } else {
            group_time::NAMED_TIP
        }));
    }
    let (rows, group, more) = (rows.clone(), group.to_string(), more.clone());
    entry.connect_activate(move |entry| {
        let said = group_time::set(&mut rows.session.borrow_mut(), &group, &entry.text());
        match said {
            Ok(said) => {
                more.popdown();
                repaint(&rows);
                rows.status.set_text(&said);
            }
            Err(why) => rows.status.set_text(&why),
        }
    });
    line.append(&entry);
    line
}

/// Lays each group's videos with no time in their names one after another ([`group_time::place`]), from the
/// lengths the rows probed. `wait` is ▶'s: a length that has not landed is probed now, so a run never starts on
/// places older than its files.
pub fn place_group_files(session: &Rc<RefCell<Project>>, wait: bool) -> bool {
    let files: Vec<PathBuf> = session.borrow().sources.iter().map(resolved).collect();
    group_time::place(&mut session.borrow_mut(), |index| {
        let version = version_of(&files[index]);
        match probed(&version) {
            Some(probed) => Some(probed.seconds),
            None if wait => ffprobe_now().map(|ffprobe| {
                source_probe::probe(&ffprobe, &version.0, &source_probe::run_ffprobe).seconds
            }),
            None => None,
        }
    })
}

/// Draws the list again after a press in a ⋯ that changes what the lines say: at once when the menu is shut, else
/// when it closes, so a rolling button is still under the pointer for the next click.
fn redraw_after(more: &gtk::MenuButton, rows: &Rows) -> Rc<dyn Fn()> {
    let owed = Rc::new(std::cell::Cell::new(false));
    let popover = more.popover();
    if let Some(popover) = &popover {
        let (rows, owed) = (rows.clone(), owed.clone());
        popover.connect_closed(move |_| {
            if owed.replace(false) {
                let rows = rows.clone();
                glib::idle_add_local_once(move || repaint(&rows));
            }
        });
    }
    let rows = rows.clone();
    Rc::new(move || match &popover {
        Some(popover) if popover.is_visible() => owed.set(true),
        _ => repaint(&rows),
    })
}

/// "Use as" and the button a click rolls on, as the voice's is: the icon and the word of what a video is used as,
/// "mixed" for a group whose videos differ. Answers the line, the button, and how to show another use on it.
fn kind_line(
    name: &str,
    held: Option<sources::Kind>,
) -> (gtk::Box, gtk::Button, Rc<dyn Fn(Option<sources::Kind>)>) {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&gtk::Label::new(Some(sources::KIND_LABEL)));
    let button = icon_button("", name, "");
    let face = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let icon = gtk::Image::new();
    let word = gtk::Label::new(None);
    word.set_widget_name(&format!("{name}-face"));
    face.append(&icon);
    face.append(&word);
    button.set_child(Some(&face));
    let show: Rc<dyn Fn(Option<sources::Kind>)> = {
        let button = button.clone();
        Rc::new(move |kind: Option<sources::Kind>| {
            icon.set_icon_name(kind.map(sources::Kind::icon));
            icon.set_visible(kind.is_some());
            word.set_text(kind.map_or(sources::KIND_MIXED, sources::Kind::label));
            button.set_tooltip_text(kind.map(sources::Kind::button_tip).as_deref());
        })
    };
    show(held);
    line.append(&button);
    (line, button, show)
}

/// A line of a ⋯ that opens something: set left and in the weight of the checks under it ([`tint_checked_rows`]).
fn menu_item(label: &str, name: &str) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.set_widget_name(name);
    button.add_css_class("flat");
    button.add_css_class(MENU_ITEM);
    if let Some(text) = button.child() {
        text.set_halign(gtk::Align::Start);
    }
    button
}

const MENU_ITEM: &str = "source-menu-item";

/// §4's speaker: loud on the sound that is played, muted on a video whose own is not.
fn sound_icon(icon: &str, name: &str, tip: &str) -> gtk::Image {
    let image = gtk::Image::from_icon_name(icon);
    image.set_widget_name(name);
    image.add_css_class("dim-label");
    image.set_tooltip_text(Some(tip));
    image
}

/// ⋯ and the column its popover shows, for the caller to fill.
fn more_menu(name: &str, tip: &str) -> (gtk::MenuButton, gtk::Box) {
    let more = gtk::MenuButton::new();
    more.set_widget_name(name);
    more.set_icon_name("view-more-symbolic");
    // A menu button's frame is its inner button's: the class alone leaves a box around the ⋯.
    more.set_has_frame(false);
    more.set_tooltip_text(Some(tip));
    let items = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let popover = gtk::Popover::new();
    popover.set_child(Some(&items));
    more.set_popover(Some(&popover));
    (more, items)
}

fn check(label: &str, name: &str, tip: &str) -> gtk::CheckButton {
    let check = gtk::CheckButton::with_label(label);
    check.set_widget_name(name);
    check.set_tooltip_text(Some(tip));
    check
}

pub fn repaint(rows: &Rows) {
    while let Some(child) = rows.list.last_child() {
        rows.list.remove(&child);
    }
    append_all(rows);
    // The rows are made again, unchecked, and the bar hears it.
    changed(&rows.list);
}

thread_local! {
    /// Set while the list puts a header's check right, so that check does not check its files again.
    static SYNCING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The list's own "selection changed", told by hand: the checks are the selection, GTK's is off.
fn changed(list: &gtk::ListBox) {
    list.emit_by_name::<()>("selected-rows-changed", &[]);
}

/// The round check a row and a header start with (Adwaita's `selection-mode` check).
fn pick_check(name: &str) -> gtk::CheckButton {
    let pick = gtk::CheckButton::new();
    pick.set_widget_name(name);
    pick.add_css_class("selection-mode");
    pick.set_valign(gtk::Align::Center);
    // Not hit by the pointer: the list's own click does every click on it, plain, Ctrl or Shift, so a Shift+click
    // cannot set the range and then have the check turn itself over as well (the person, 2026-11-27: "shift marking
    // is now broken").
    pick.set_can_target(false);
    pick
}

/// A row's or a header's check: the first thing on its line.
fn pick_of(row: &gtk::ListBoxRow) -> Option<gtk::CheckButton> {
    row.child()?.first_child()?.downcast().ok()
}

fn is_file_row(row: &gtk::ListBoxRow) -> bool {
    row.widget_name().starts_with("source-row-")
}

fn set_pick(row: &gtk::ListBoxRow, on: bool) {
    if let Some(pick) = pick_of(row) {
        pick.set_active(on);
    }
}

fn file_rows(list: &gtk::ListBox) -> Vec<gtk::ListBoxRow> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(row) = list.row_at_index(at) {
        at += 1;
        if is_file_row(&row) {
            out.push(row);
        }
    }
    out
}

/// The stepped-in rows right under a header: its files.
fn members_of(list: &gtk::ListBox, header: &gtk::ListBoxRow) -> Vec<gtk::ListBoxRow> {
    let mut out = Vec::new();
    let mut at = header.index() + 1;
    while let Some(member) = list.row_at_index(at) {
        if member.margin_start() < GROUP_INDENT {
            break;
        }
        out.push(member);
        at += 1;
    }
    out
}

fn uncheck_all(list: &gtk::ListBox) {
    for row in file_rows(list) {
        set_pick(&row, false);
    }
}

fn any_checked(list: &gtk::ListBox) -> bool {
    file_rows(list)
        .iter()
        .any(|row| pick_of(row).is_some_and(|pick| pick.is_active()))
}

/// The row under the pointer is marked, so a check and the tools show there.
fn hover_shows(row: &gtk::ListBoxRow) {
    let hover = gtk::EventControllerMotion::new();
    {
        let row = row.clone();
        hover.connect_enter(move |_, _, _| {
            row.add_css_class(HOVERED);
            show_tools(&row);
        });
    }
    {
        let row = row.clone();
        hover.connect_leave(move |_| {
            row.remove_css_class(HOVERED);
            show_tools(&row);
        });
    }
    row.add_controller(hover);
}

/// §4: "Rename…" in a header's ⋯, or a double click on its name, opens a box holding it; Enter renames the group.
fn open_rename(rows: &Rows, label: &gtk::Widget, group: &str) {
    let entry = gtk::Entry::new();
    entry.set_widget_name(&format!("group-rename-{group}"));
    entry.set_text(group);
    let popover = gtk::Popover::new();
    popover.set_child(Some(&entry));
    popover.set_parent(label);
    let (rows, group, popover_) = (rows.clone(), group.to_string(), popover.clone());
    entry.connect_activate(move |entry| {
        popover_.popdown();
        let said = sources::rename_group(&mut rows.session.borrow_mut(), &group, &entry.text());
        match said {
            Ok(said) => {
                repaint(&rows);
                rows.status.set_text(&said);
            }
            Err(why) => rows.status.set_text(&why),
        }
    });
    popover.connect_closed(|popover| popover.unparent());
    popover.popup();
    entry.grab_focus();
}

/// The header name under a point of the list, with its group: what a double click there renames.
fn header_name_at(list: &gtk::ListBox, x: f64, y: f64) -> Option<(gtk::Widget, String)> {
    let mut at = list.pick(x, y, gtk::PickFlags::DEFAULT);
    while let Some(widget) = at {
        if let Some(group) = widget.widget_name().strip_prefix("group-name-") {
            return Some((widget.clone(), group.to_string()));
        }
        at = widget.parent();
    }
    None
}

/// Each checked file, by its place in the session, with the group it is drawn under (`None` drawn flat).
pub fn selected(list: &gtk::ListBox) -> Vec<(usize, Option<String>)> {
    let mut out = Vec::new();
    let mut under: Option<String> = None;
    let mut at = 0;
    while let Some(row) = list.row_at_index(at) {
        at += 1;
        let name = row.widget_name();
        if let Some(group) = name.strip_prefix("source-group-") {
            under = Some(group.to_string());
            continue;
        }
        let Some(index) = name
            .strip_prefix("source-row-")
            .and_then(|index| index.parse::<usize>().ok())
        else {
            continue;
        };
        // A flat row ends the group above it: only a stepped-in row is drawn under a header.
        if row.margin_start() < GROUP_INDENT {
            under = None;
        }
        if pick_of(&row).is_some_and(|pick| pick.is_active()) {
            out.push((index, under.clone()));
        }
    }
    out
}

fn files_of(chosen: &[(usize, Option<String>)]) -> Vec<usize> {
    let mut files: Vec<usize> = chosen.iter().map(|(index, _)| *index).collect();
    files.sort_unstable();
    files.dedup();
    files
}

/// §4's checks: a round check on every row and header picks files, the row itself stays the row's, Shift and Ctrl
/// as in a file manager, keys over the list and the bar, and the bar beside Add acts on what is checked. Wired once,
/// on the list the page builds; the keys are the caller's to put on what holds the list and the bar.
pub fn wire_selection(rows: &Rows) -> (gtk::Box, gtk::EventControllerKey) {
    let list = &rows.list;
    // GTK's own selection is off: a click on a row is the row's, and a check says what is picked.
    list.set_selection_mode(gtk::SelectionMode::None);
    tint_checked_rows();

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.set_widget_name("selection-bar");
    bar.set_visible(false);
    bar.set_hexpand(true);
    bar.set_halign(gtk::Align::End);

    let clear = gtk::Button::with_label(&sources::checked_face(0));
    clear.set_widget_name("selection-clear");
    {
        let list = list.clone();
        clear.connect_clicked(move |_| uncheck_all(&list));
    }
    bar.append(&clear);

    let group = gtk::MenuButton::new();
    group.set_widget_name("selection-group");
    group.set_label(sources::GROUP_PICK_LABEL);
    group.set_tooltip_text(Some(sources::GROUP_PICK_TIP));
    let picks = gtk::Box::new(gtk::Orientation::Vertical, 4);
    picks.set_widget_name("selection-group-list");
    let popover = gtk::Popover::new();
    popover.set_child(Some(&picks));
    {
        // Once it is up: a popover that is still being shown hands the focus to itself afterwards.
        let picks = picks.clone();
        popover.connect_map(move |_| {
            let picks = picks.clone();
            glib::idle_add_local_once(move || {
                if let Some(name) = picks.first_child().and_then(|line| line.first_child()) {
                    name.grab_focus();
                }
            });
        });
    }
    group.set_popover(Some(&popover));
    bar.append(&group);

    // Above the rows' 🗑, and for every checked file.
    let remove = icon_button(
        "user-trash-symbolic",
        "selection-remove",
        sources::REMOVE_SELECTED_TIP,
    );
    {
        let rows = rows.clone();
        remove.connect_clicked(move |_| remove_checked(&rows));
    }
    bar.append(&remove);

    // Where Shift's range starts: the file last checked or unchecked by a click.
    let anchor: Rc<RefCell<Option<gtk::ListBoxRow>>> = Rc::new(RefCell::new(None));
    // Seen first (capture): every click on a check, and Ctrl and Shift on a row, are done here; GTK's list, its
    // own selection off and its rows not activated, does nothing with them.
    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let (list, rows, anchor) = (list.clone(), rows.clone(), anchor.clone());
        // The list claims each click for its rows, which starts GTK's count again, so the second of two is told
        // here, by the desktop's own double-click time and distance.
        let last: std::cell::Cell<Option<(std::time::Instant, f64, f64)>> =
            std::cell::Cell::new(None);
        click.connect_pressed(move |gesture, _, x, y| {
            let settings = gtk::Settings::default();
            let (time, reach) = settings.as_ref().map_or((400, 5), |settings| {
                (
                    settings.gtk_double_click_time(),
                    settings.gtk_double_click_distance(),
                )
            });
            let second = last.take().is_some_and(|(at, x0, y0)| {
                at.elapsed().as_millis() <= time.max(0) as u128
                    && (x - x0).abs() <= f64::from(reach)
                    && (y - y0).abs() <= f64::from(reach)
            });
            if second {
                if let Some((label, group)) = header_name_at(&list, x, y) {
                    open_rename(&rows, &label, &group);
                    return;
                }
            } else {
                last.set(Some((std::time::Instant::now(), x, y)));
            }
            let Some(row) = list.row_at_y(y as i32) else {
                return;
            };
            let Some(pick) = pick_of(&row) else {
                return;
            };
            let on_check = on_the_check(&list, &pick, x, y);
            if !is_file_row(&row) {
                // A header's check: all its files, or none; a dash turns into all.
                if on_check {
                    pick.set_active(!pick.is_active());
                }
                return;
            }
            let held = held_keys(gesture);
            let ctrl = held.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            let shift = held.contains(gtk::gdk::ModifierType::SHIFT_MASK);
            let on_row = !on_check && !on_a_button(&list, x, y);
            if shift && (on_check || on_row) {
                let from = anchor
                    .borrow()
                    .clone()
                    .filter(|from| from.parent().is_some());
                check_range(&list, from.as_ref().unwrap_or(&row), &row);
            } else if on_check || (ctrl && on_row) {
                pick.set_active(!pick.is_active());
                *anchor.borrow_mut() = Some(row);
            }
        });
    }
    list.add_controller(click);

    // Ctrl+A checks every file, Esc none, Delete removes, Ctrl+G opens Group. Heard over the list and the bar both
    // (the caller puts it on what holds them), and first, since the list takes Ctrl+A for its own selection. A name
    // typed for a group is typed in a popover, whose keys stay its own.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let (rows, bar, group) = (rows.clone(), bar.clone(), group.clone());
        keys.connect_key_pressed(move |_, key, _, held| {
            let ctrl = held.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            match key {
                gtk::gdk::Key::Escape => uncheck_all(&rows.list),
                gtk::gdk::Key::a | gtk::gdk::Key::A if ctrl => {
                    for row in file_rows(&rows.list) {
                        set_pick(&row, true);
                    }
                }
                gtk::gdk::Key::Delete if bar.is_visible() => remove_checked(&rows),
                gtk::gdk::Key::g | gtk::gdk::Key::G if ctrl && bar.is_visible() => group.popup(),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
    }

    {
        let (rows, bar_) = (rows.clone(), bar.clone());
        list.connect_selected_rows_changed(move |list| {
            let chosen = selected(list);
            let files = files_of(&chosen).len();
            bar_.set_visible(files > 0);
            clear.set_label(&sources::checked_face(files));
            clear.set_tooltip_text(Some(&sources::checked_tip(files)));
            fill_group_picks(&rows, &picks, &popover, &chosen);
            let mut at = 0;
            while let Some(row) = list.row_at_index(at) {
                at += 1;
                show_tools(&row);
                if !is_file_row(&row) {
                    // A header's check: on when all its files are, a dash when some are.
                    let members = members_of(list, &row);
                    let on = members
                        .iter()
                        .filter(|member| pick_of(member).is_some_and(|pick| pick.is_active()))
                        .count();
                    if let Some(pick) = pick_of(&row) {
                        SYNCING.set(true);
                        pick.set_active(on > 0 && on == members.len());
                        pick.set_inconsistent(on > 0 && on < members.len());
                        SYNCING.set(false);
                    }
                }
            }
        });
    }
    (bar, keys)
}

/// Remove, from the bar's Group and from Delete.
fn remove_checked(rows: &Rows) {
    let files = files_of(&selected(&rows.list));
    let gone = files
        .iter()
        .rev()
        .filter(|index| sources::remove(&mut rows.session.borrow_mut(), **index).is_some())
        .count();
    let left = rows.session.borrow().sources.len();
    repaint(rows);
    rows.status.set_text(&format!(
        "removed {gone} source(s) -- {left} source(s) left"
    ));
}

/// A checked row is tinted, once for the display.
fn tint_checked_rows() {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        let provider = gtk::CssProvider::new();
        // `list > row`: the boxed list's own row colour outranks a bare `row`; Adwaita's blue as a number, since
        // neither `@accent_bg_color` nor `var(--accent-bg-color)` took here. The round check is OneDrive's (the
        // person's picture), which `selection-mode` alone does not draw round here.
        provider.load_from_string(&format!(
            "list > row.{CHECKED} {{ background-color: rgba(53, 132, 228, 0.18); }}\n\
             checkbutton.selection-mode > check {{ border-radius: 50%; }}\n\
             button.{MENU_ITEM} {{ font-weight: normal; }}"
        ));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
}

/// A checked row's class, which [`tint_checked_rows`] tints.
const CHECKED: &str = "source-checked";

/// Whether a point of the list is on a row's own check.
/// By its place, since the check itself is never the pointer's target ([`pick_check`]).
fn on_the_check(list: &gtk::ListBox, pick: &gtk::CheckButton, x: f64, y: f64) -> bool {
    pick.compute_bounds(list)
        .is_some_and(|bounds| bounds.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)))
}

/// The keys held at a click: the event's, and the keyboard's own, in case a backend leaves them off the event.
fn held_keys(gesture: &gtk::GestureClick) -> gtk::gdk::ModifierType {
    let keyboard = gtk::gdk::Display::default()
        .and_then(|display| display.default_seat())
        .and_then(|seat| seat.keyboard())
        .map(|keyboard| keyboard.modifier_state())
        .unwrap_or_else(gtk::gdk::ModifierType::empty);
    gesture.current_event_state() | keyboard
}

/// A click on a row's ⋯, 🗑 or track menu is the button's, not a selection.
fn on_a_button(list: &gtk::ListBox, x: f64, y: f64) -> bool {
    let mut at = list.pick(x, y, gtk::PickFlags::DEFAULT);
    while let Some(widget) = at {
        if widget.is::<gtk::Button>() || widget.is::<gtk::MenuButton>() {
            return true;
        }
        if widget.is::<gtk::ListBoxRow>() {
            return false;
        }
        at = widget.parent();
    }
    false
}

/// Shift: exactly the files from `from` to `to` checked, either way up, headers left out.
fn check_range(list: &gtk::ListBox, from: &gtk::ListBoxRow, to: &gtk::ListBoxRow) {
    let (a, b) = (from.index().min(to.index()), from.index().max(to.index()));
    for row in file_rows(list) {
        set_pick(&row, (a..=b).contains(&row.index()));
    }
}

/// Group ▾: a box for a new name first, then the groups that stand, either putting every checked file in; then,
/// after a line, Ungroup.
fn fill_group_picks(
    rows: &Rows,
    picks: &gtk::Box,
    popover: &gtk::Popover,
    chosen: &[(usize, Option<String>)],
) {
    while let Some(child) = picks.first_child() {
        picks.remove(&child);
    }
    let put = {
        let (rows, popover) = (rows.clone(), popover.clone());
        move |group: &str| {
            popover.popdown();
            let files = files_of(&selected(&rows.list));
            put_files(&rows, &files, group);
        }
    };
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let name = gtk::Entry::new();
    name.set_widget_name("selection-new-group");
    name.set_placeholder_text(Some(sources::NEW_GROUP_PLACEHOLDER));
    let create = gtk::Button::with_label(sources::CREATE_LABEL);
    create.set_widget_name("selection-create");
    {
        let put = put.clone();
        name.connect_activate(move |name| put(&name.text()));
    }
    {
        let (put, name) = (put.clone(), name.clone());
        create.connect_clicked(move |_| put(&name.text()));
    }
    line.append(&name);
    line.append(&create);
    picks.append(&line);
    for group in sources::groups(&rows.session.borrow()) {
        let pick = gtk::Button::with_label(&group);
        pick.set_widget_name(&format!("selection-group-{group}"));
        pick.add_css_class("flat");
        let put = put.clone();
        pick.connect_clicked(move |_| put(&group));
        picks.append(&pick);
    }
    picks.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

    let ungroup = gtk::Button::with_label(sources::UNGROUP_LABEL);
    ungroup.set_widget_name("selection-ungroup");
    ungroup.set_tooltip_text(Some(sources::UNGROUP_TIP));
    ungroup.add_css_class("flat");
    ungroup.set_sensitive(chosen.iter().any(|(_, under)| under.is_some()));
    {
        let (rows, popover) = (rows.clone(), popover.clone());
        ungroup.connect_clicked(move |_| {
            popover.popdown();
            let mut moved = 0;
            for (index, under) in selected(&rows.list) {
                if let Some(group) = under {
                    if sources::leave_group(&mut rows.session.borrow_mut(), index, &group) {
                        moved += 1;
                    }
                }
            }
            repaint(&rows);
            rows.status
                .set_text(&format!("{moved} file(s) out of their group"));
        });
    }
    picks.append(&ungroup);
}

pub const NARRATOR_ICON: &str = "audio-input-microphone-symbolic";

fn icon_button(icon: &str, name: &str, tip: &str) -> gtk::Button {
    let button = if icon.is_empty() {
        gtk::Button::new()
    } else {
        gtk::Button::from_icon_name(icon)
    };
    button.set_widget_name(name);
    button.add_css_class("flat");
    button.set_tooltip_text(Some(tip));
    button
}

fn session_roots() -> (PathBuf, PathBuf) {
    let root = std::env::current_dir().unwrap_or_default();
    (root, crate::startup::open_dir())
}

fn ffprobe_now() -> Option<String> {
    let paths = crate::settings::from_environment()?;
    let conf = crate::settings::read(&paths).unwrap_or_default();
    Some(services::ffprobe_for(&conf.ffmpeg, "ffprobe"))
}

type Version = (PathBuf, u64, Option<std::time::SystemTime>);

static PROBED: std::sync::Mutex<Vec<(Version, source_probe::Probed)>> =
    std::sync::Mutex::new(Vec::new());

thread_local! {
    static ASKED: RefCell<Vec<Version>> = const { RefCell::new(Vec::new()) };
}

fn version_of(file: &std::path::Path) -> Version {
    let meta = std::fs::metadata(file).ok();
    (
        file.to_path_buf(),
        meta.as_ref().map(|meta| meta.len()).unwrap_or(0),
        meta.and_then(|meta| meta.modified().ok()),
    )
}

fn probed(version: &Version) -> Option<source_probe::Probed> {
    PROBED.lock().ok().and_then(|held| {
        held.iter()
            .find(|(known, _)| known == version)
            .map(|(_, probed)| probed.clone())
    })
}

fn ask_probe(rows: &Rows, version: Version) {
    let asked = ASKED.with(|asked| {
        let mut asked = asked.borrow_mut();
        if asked.contains(&version) {
            return false;
        }
        asked.push(version.clone());
        true
    });
    if !asked {
        return;
    }
    let Some(ffprobe) = ffprobe_now() else {
        return;
    };
    let rows = rows.clone();
    let owed = crate::ui::settle::owe("source row probe", &rows.list);
    let file = version.0.clone();
    super::background::run(
        "probe",
        move || source_probe::probe(&ffprobe, &file, &source_probe::run_ffprobe),
        move |probed| {
            if let Ok(mut held) = PROBED.lock() {
                held.retain(|(known, _)| known.0 != version.0);
                held.push((version.clone(), probed));
            }
            ASKED.with(|asked| asked.borrow_mut().retain(|known| *known != version));
            repaint(&rows);
            drop(owed);
        },
    );
}

/// One file's line, drawn flat or under the header of one of its groups (stepped in by [`append_all`]).
pub fn row_at(rows: &Rows, index: usize) -> gtk::ListBoxRow {
    let session = rows.session.clone();
    let source = session.borrow().sources[index].clone();
    let name = sources::row_name(&source.path);
    // §4's stream count and length: probed once per file version on a worker, drawn from what landed.
    let version = version_of(&resolved(&source));
    let probed = match probed(&version) {
        Some(probed) => probed,
        None => {
            ask_probe(rows, version);
            source_probe::Probed::default()
        }
    };
    let tracks = probed.tracks;
    let count = tracks.len();
    let any_track_out = false; // probe state (§5) owns "still being read"; nothing is mid-read at build.

    let row = gtk::ListBoxRow::new();
    row.set_widget_name(&format!("source-row-{index}"));
    // A click on the row is the row's: it activates nothing and selects nothing; the check picks.
    row.set_activatable(false);

    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 12);

    let pick = pick_check(&format!("pick-{index}"));
    {
        let row = row.clone();
        pick.connect_toggled(move |pick| {
            if pick.is_active() {
                row.add_css_class(CHECKED);
            } else {
                row.remove_css_class(CHECKED);
            }
            if let Some(list) = row.parent().and_downcast::<gtk::ListBox>() {
                changed(&list);
            }
        });
    }
    box_.append(&pick);

    let label = gtk::Label::new(Some(&name));
    label.set_widget_name(&format!("source-name-{index}"));
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label.set_xalign(0.0);
    // On the name only: a tooltip on the row followed the pointer down the list, one path per row.
    label.set_tooltip_text(Some(&source.path));
    box_.append(&label);
    // The free width sits after the length, so the length stays beside the name.
    let length = gtk::Label::new(probed.seconds.map(sources::length_face).as_deref());
    length.set_widget_name(&format!("length-{index}"));
    length.add_css_class("dim-label");
    length.set_hexpand(true);
    length.set_xalign(0.0);
    box_.append(&length);

    // What the file is, where that is not what a file is by default: one dim mark each, nothing on a plain take.
    if let Some(kind) = sources::kind_mark(&source) {
        box_.append(&sound_icon(
            kind.icon(),
            &format!("kind-mark-{index}"),
            &kind.tip(),
        ));
    }
    if let Some(voice) = sources::voice_mark(&source) {
        let mark = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        mark.set_widget_name(&format!("voice-mark-{index}"));
        mark.add_css_class("dim-label");
        mark.set_tooltip_text(Some(&format!("Voice {voice}")));
        mark.append(&gtk::Image::from_icon_name(NARRATOR_ICON));
        mark.append(&gtk::Label::new(Some(&voice.to_string())));
        box_.append(&mark);
    }
    if sources::split_mark(&source) {
        box_.append(&sound_icon(
            sources::SPLIT_ICON,
            &format!("split-mark-{index}"),
            sources::SPLIT_MARK_TIP,
        ));
    }
    // Whose sound is played: the speaker on a recording videos play, the muted one on a video that plays it.
    if let Some((icon, tip)) = sources::sound_mark(&session.borrow(), index) {
        box_.append(&sound_icon(icon, &format!("sound-{index}"), &tip));
    }

    if let Some(face) = sources::tracks_face(&source, count) {
        let menu = track_menu(
            rows,
            index,
            &tracks,
            &face,
            sources::tracks_dimmed(any_track_out),
        );
        box_.append(&menu);
    }

    if sources::row_controls(&source, count).contains(&Control::Warning)
        && !group_time::timed_by_group(&session.borrow(), index)
    {
        // §4's ⚠: a name with no stamp starts where the session does, a guess worth saying, unless its group says
        // when it starts.
        let warn = gtk::Image::from_icon_name("dialog-warning-symbolic");
        warn.set_widget_name(&format!("warning-{index}"));
        warn.set_tooltip_text(sources::warning(&source));
        box_.append(&warn);
    }

    let more = more_of_row(rows, index, &source, &name);
    more.add_css_class(ROW_TOOL);
    box_.append(&more);

    let remove = icon_button(
        "user-trash-symbolic",
        &format!("remove-{index}"),
        sources::REMOVE_TIP,
    );
    remove.add_css_class(ROW_TOOL);
    wire_remove(&remove, rows.clone(), index);
    box_.append(&remove);

    row.set_child(Some(&box_));
    show_tools(&row);
    hover_shows(&row);
    drag_from(rows, &row, index);
    row
}

/// ⋯ and 🗑 of a file row, the controls [`show_tools`] draws faint.
const ROW_TOOL: &str = "row-tool";

/// The row under the pointer, where its check and its tools are drawn whole.
const HOVERED: &str = "row-hovered";

/// How strong ⋯ and 🗑 are drawn off the row under the pointer.
const TOOL_FAINT: f64 = 0.25;

/// A row's check is drawn on the row under the pointer, on a checked row, and on every row while any is checked;
/// elsewhere it is there and can be clicked, but not drawn. ⋯ and 🗑 are faint, strong under the pointer and while
/// their menu is open, checked or not: never hidden, since GTK picks what a click lands on as the pointer moves,
/// before a hover could show a button, and a hidden one left hittable would be a 🗑 nobody sees under a pointer
/// that has not moved since the list was drawn again.
fn show_tools(row: &gtk::ListBoxRow) {
    let hovered = row.has_css_class(HOVERED);
    let checking = row
        .parent()
        .and_downcast::<gtk::ListBox>()
        .is_some_and(|list| any_checked(&list));
    if let Some(pick) = pick_of(row) {
        let shown = hovered || checking || pick.is_active() || pick.is_inconsistent();
        pick.set_opacity(if shown { 1.0 } else { 0.0 });
    }
    let mut child = row.child().and_then(|line| line.first_child());
    while let Some(widget) = child {
        if widget.has_css_class(ROW_TOOL) {
            let open = widget
                .downcast_ref::<gtk::MenuButton>()
                .is_some_and(|menu| menu.is_active());
            widget.set_opacity(if open || hovered { 1.0 } else { TOOL_FAINT });
        }
        child = widget.next_sibling();
    }
}

/// §4: a row dragged onto a group's header goes into that group, and every checked file with it when it is checked.
fn drag_from(rows: &Rows, row: &gtk::ListBoxRow, index: usize) {
    let source = gtk::DragSource::new();
    source.set_actions(gtk::gdk::DragAction::MOVE);
    {
        let (list, row) = (rows.list.clone(), row.clone());
        source.connect_prepare(move |_, _, _| {
            let files = if pick_of(&row).is_some_and(|pick| pick.is_active()) {
                files_of(&selected(&list))
            } else {
                vec![index]
            };
            let carried = files
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(",");
            Some(gtk::gdk::ContentProvider::for_value(&carried.to_value()))
        });
    }
    {
        let row = row.clone();
        source.connect_drag_begin(move |source, _| {
            source.set_icon(Some(&gtk::WidgetPaintable::new(Some(&row))), 0, 0);
        });
    }
    row.add_controller(source);
}

/// A header takes the files dropped on it, as the bar's Group puts them.
fn drop_onto(rows: &Rows, header: &gtk::ListBoxRow, group: &str) {
    let target = gtk::DropTarget::new(glib::Type::STRING, gtk::gdk::DragAction::MOVE);
    let (rows, group) = (rows.clone(), group.to_string());
    target.connect_drop(move |_, value, _, _| {
        let Ok(carried) = value.get::<String>() else {
            return false;
        };
        let files: Vec<usize> = carried
            .split(',')
            .filter_map(|index| index.parse().ok())
            .collect();
        put_files(&rows, &files, &group);
        true
    });
    header.add_controller(target);
}

/// The bar's Group and a drop onto a header: each file into `group`, the list drawn again, the count said.
fn put_files(rows: &Rows, files: &[usize], group: &str) {
    let group = sources::group_name(group);
    if group.is_empty() {
        return;
    }
    let moved = files
        .iter()
        .filter(|index| sources::put_into_group(&mut rows.session.borrow_mut(), **index, &group))
        .count();
    repaint(rows);
    rows.status
        .set_text(&format!("{moved} file(s) in group {group}"));
}

/// The row's ⋯: its voice, then what a video is used as, then the split, greyed on a half of one.
fn more_of_row(rows: &Rows, index: usize, source: &Source, name: &str) -> gtk::MenuButton {
    let session = rows.session.clone();
    let (more, items) = more_menu(&format!("more-{index}"), sources::MORE_TIP);
    // Each press shows as a mark on the line (and B-roll changes what other lines say): drawn when the menu closes.
    let redraw = redraw_after(&more, rows);
    for item in sources::more_items(source) {
        match item {
            Control::Narrator => {
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                line.append(&gtk::Label::new(Some(sources::VOICE_LABEL)));
                let narrator = icon_button(
                    "",
                    &format!("narrator-{index}"),
                    &sources::slot_tip(source.narrator),
                );
                let face = gtk::Box::new(gtk::Orientation::Horizontal, 3);
                face.append(&gtk::Image::from_icon_name(NARRATOR_ICON));
                let slot_face = gtk::Label::new(Some(&source.narrator.to_string()));
                slot_face.set_widget_name(&format!("narrator-face-{index}"));
                face.append(&slot_face);
                narrator.set_child(Some(&face));
                let (session, status, name, redraw) = (
                    session.clone(),
                    rows.status.clone(),
                    name.to_string(),
                    redraw.clone(),
                );
                narrator.connect_clicked(move |button| {
                    let slot = sources::cycle_narrator(&mut session.borrow_mut(), index);
                    slot_face.set_text(&slot.to_string());
                    button.set_tooltip_text(Some(&sources::slot_tip(slot)));
                    status.set_text(&format!("{name}: narrator {slot}"));
                    redraw();
                });
                line.append(&narrator);
                items.append(&line);
            }
            Control::Kind => {
                let (line, button, show) =
                    kind_line(&format!("kind-{index}"), Some(sources::kind_of(source)));
                let (session, status, name, redraw) = (
                    session.clone(),
                    rows.status.clone(),
                    name.to_string(),
                    redraw.clone(),
                );
                button.connect_clicked(move |_| {
                    let rolled = sources::cycle_kind(&mut session.borrow_mut(), index);
                    let Some(kind) = rolled else {
                        return;
                    };
                    show(Some(kind));
                    status.set_text(&sources::kind_said(&name, kind));
                    // Its ⚠ and what the videos play change with it too.
                    redraw();
                });
                items.append(&line);
            }
            Control::Separate => {
                let separate = check(
                    sources::SEPARATE_LABEL,
                    &format!("separate-{index}"),
                    sources::SEPARATE_TIP,
                );
                separate.set_active(source.sepvoice);
                // Greyed on a split product, never dropped: what the file is stays readable.
                separate.set_sensitive(sources::separable(source));
                let (session, status, name, redraw) = (
                    session.clone(),
                    rows.status.clone(),
                    name.to_string(),
                    redraw.clone(),
                );
                separate.connect_toggled(move |button| {
                    let asked = button.is_active();
                    if sources::set_sepvoice(&mut session.borrow_mut(), index, asked) {
                        status.set_text(&format!(
                            "{name}: {}",
                            if asked {
                                "voice split off on \u{25b6}"
                            } else {
                                "used as it stands"
                            }
                        ));
                        redraw();
                    }
                });
                items.append(&separate);
            }
            _ => {}
        }
    }
    more
}

fn track_menu(
    rows: &Rows,
    index: usize,
    tracks: &[TrackInfo],
    face: &str,
    dimmed: bool,
) -> gtk::MenuButton {
    let menu = gtk::MenuButton::builder().label(face).build();
    menu.set_widget_name(&format!("track-{index}"));
    menu.add_css_class("flat");
    // §4: the track button's tooltip is its own, without the four-symbol legend.
    menu.set_tooltip_text(Some(sources::TRACKS_HELP));
    menu.set_sensitive(!dimmed);

    let popover = gtk::Popover::new();
    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    list.set_widget_name(&format!("track-popover-{index}"));
    let head = gtk::Label::new(Some(sources::TRACKS_TITLE));
    head.set_widget_name(&format!("track-title-{index}"));
    head.set_xalign(0.0);
    head.add_css_class("heading");
    list.append(&head);
    let help = gtk::Label::new(Some(sources::TRACKS_HELP));
    help.set_widget_name(&format!("track-help-{index}"));
    help.set_wrap(true);
    help.set_xalign(0.0);
    list.append(&help);

    let held = rows.session.clone();
    let status = rows.status.clone();
    let face_button = menu.clone();
    let shown = face.to_string();
    let total = tracks.len();
    for (at, track) in tracks.iter().enumerate() {
        // `tracks` holds 0-based AUDIO stream indices (ffmpeg's `0:a:N`), not the file-wide index the label shows.
        let stream = at as u32;
        let ticked = sources::ticked_tracks(&held.borrow().sources[index]).contains(&stream);
        let check = gtk::CheckButton::with_label(&track.label());
        check.set_widget_name(&format!("track-{index}-{}", track.index));
        check.set_active(ticked);
        let held = held.clone();
        let status = status.clone();
        let face_button = face_button.clone();
        let shown = shown.clone();
        let number = track.index;
        check.connect_toggled(move |box_| {
            let on = box_.is_active();
            if !sources::tick_track(&mut held.borrow_mut(), index, stream, on) {
                // The last ticked track cannot come unticked (§4).
                box_.set_active(true);
                status.set_text(&sources::last_track_says(number));
                return;
            }
            let left = sources::ticked_tracks(&held.borrow().sources[index]).len();
            face_button.set_label(&format!("{left}/{total}"));
            status.set_text(&format!(
                "{shown}: track {number} {}",
                if on { "in" } else { "out" }
            ));
        });
        list.append(&check);
    }
    popover.set_child(Some(&list));
    menu.set_popover(Some(&popover));
    menu
}

fn wire_remove(remove: &gtk::Button, rows: Rows, index: usize) {
    remove.connect_clicked(move |_| {
        // The path is read before the list changes, so the sentence can name what left.
        let Some(path) = rows
            .session
            .borrow()
            .sources
            .get(index)
            .map(|source| source.path.clone())
        else {
            return;
        };
        if sources::remove(&mut rows.session.borrow_mut(), index).is_some() {
            let left = rows.session.borrow().sources.len();
            repaint(&rows);
            rows.status.set_text(&sources::removal_status(&path, left));
        }
    });
}

fn resolved(source: &Source) -> PathBuf {
    let (root, project_dir) = session_roots();
    crate::layout::resolve(&root, &project_dir, &source.path)
}
