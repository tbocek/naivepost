//! §4's source rows: the controls one file gets, drawn from [`crate::sources`] and wired to it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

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
    let lines = sources::lines(&rows.session.borrow());
    for line in lines {
        match line {
            sources::Line::Row(index) => rows.list.append(&row_at(rows, index)),
            sources::Line::Group { name, members } => {
                rows.list.append(&group_row(rows, &name, members.len()));
                let folded = sources::is_folded(&rows.session.borrow(), &name);
                for index in members {
                    let row = row_at(rows, index);
                    // Under its header: stepped in, and hidden while the group is folded.
                    row.set_margin_start(GROUP_INDENT);
                    row.set_visible(!folded);
                    rows.list.append(&row);
                }
            }
        }
    }
}

/// How far a group's rows stand in from its header.
pub const GROUP_INDENT: i32 = 24;

/// §4's group header: the fold arrow, then the row's own controls in the row's own order, each setting
/// every file of the group. A control is there only when a file of the group has it.
pub fn group_row(rows: &Rows, group: &str, files: usize) -> gtk::ListBoxRow {
    let session = rows.session.clone();
    let row = gtk::ListBoxRow::new();
    row.set_widget_name(&format!("source-group-{group}"));
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 12);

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

    let has_video = sources::group_any(&session.borrow(), group, sources::is_video_row);
    if has_video {
        let footage = icon_toggle(
            FOOTAGE_ICON,
            &format!("group-footage-{group}"),
            sources::FOOTAGE_TIP,
        );
        footage.set_active(sources::group_all(&session.borrow(), group, |source| {
            sources::is_video_row(source).then_some(source.footage)
        }));
        let (rows_, group_) = (rows.clone(), group.to_string());
        footage.connect_clicked(move |button| {
            let (rows, group) = (&rows_, &group_);
            let on = button.is_active();
            let set = sources::group_set_footage(&mut rows.session.borrow_mut(), group, on);
            repaint(rows);
            rows.status.set_text(&format!(
                "group {group}: {set} video(s) {}",
                if on { "footage" } else { "not footage" }
            ));
        });
        box_.append(&footage);

        let sound = icon_toggle(
            SOUND_ICON,
            &format!("group-sound-{group}"),
            sources::SOUND_TIP,
        );
        sound.set_active(sources::group_all(&session.borrow(), group, |source| {
            sources::is_video_row(source).then_some(!source.sound_off)
        }));
        {
            let (rows, group) = (rows.clone(), group.to_string());
            sound.connect_clicked(move |button| {
                let on = button.is_active();
                let set = sources::group_set_own_sound(&mut rows.session.borrow_mut(), &group, on);
                repaint(&rows);
                rows.status.set_text(&format!(
                    "group {group}: {set} video(s), {}",
                    if on {
                        "their own sound is used"
                    } else {
                        "their own sound is off \u{2014} they hear the separate recording"
                    }
                ));
            });
        }
        box_.append(&sound);

        let clip = icon_toggle(CLIP_ICON, &format!("group-clip-{group}"), sources::CLIP_TIP);
        clip.set_active(sources::group_all(&session.borrow(), group, |source| {
            sources::is_video_row(source).then_some(source.clip)
        }));
        let (rows, group) = (rows.clone(), group.to_string());
        clip.connect_clicked(move |button| {
            let on = button.is_active();
            let set = sources::group_set_clip(&mut rows.session.borrow_mut(), &group, on);
            repaint(&rows);
            rows.status.set_text(&format!(
                "group {group}: {set} video(s), {}",
                if on {
                    "clips from elsewhere \u{2014} \u{25b6} Prepare takes only their frames"
                } else {
                    "recordings of the session again"
                }
            ));
        });
        box_.append(&clip);
    }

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
        let (rows, group) = (rows.clone(), group.to_string());
        voice.connect_clicked(move |_| {
            let slot = sources::group_cycle_voice(&mut rows.session.borrow_mut(), &group);
            repaint(&rows);
            rows.status
                .set_text(&format!("group {group}: narrator {slot}"));
        });
    }
    box_.append(&voice);

    let label = gtk::Label::new(Some(&sources::group_face(group, files)));
    label.set_widget_name(&format!("group-name-{group}"));
    label.add_css_class("heading");
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label.set_hexpand(true);
    label.set_xalign(0.0);
    box_.append(&label);

    if sources::group_any(&session.borrow(), group, sources::separable) {
        let separate = icon_toggle(
            SEPARATE_ICON,
            &format!("group-separate-{group}"),
            sources::SEPARATE_TIP,
        );
        separate.set_active(sources::group_all(&session.borrow(), group, |source| {
            sources::separable(source).then_some(source.sepvoice)
        }));
        let (rows, group) = (rows.clone(), group.to_string());
        separate.connect_clicked(move |button| {
            let on = button.is_active();
            let set = sources::group_set_sepvoice(&mut rows.session.borrow_mut(), &group, on);
            repaint(&rows);
            rows.status.set_text(&format!(
                "group {group}: {set} file(s), {}",
                if on {
                    "voice split off on \u{25b6}"
                } else {
                    "used as they stand"
                }
            ));
        });
        box_.append(&separate);
    }

    let remove = icon_button(
        "user-trash-symbolic",
        &format!("group-remove-{group}"),
        sources::GROUP_REMOVE_TIP,
    );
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
    row
}

pub fn repaint(rows: &Rows) {
    while let Some(child) = rows.list.last_child() {
        rows.list.remove(&child);
    }
    append_all(rows);
}

/// The 🎤 narrator button's face: the microphone beside the slot it holds. §4 draws "🎤 1".
pub const NARRATOR_ICON: &str = "audio-input-microphone-symbolic";
/// The 🎥 footage toggle's face: §4's camera.
pub const FOOTAGE_ICON: &str = "camera-video-symbolic";
pub const SEPARATE_ICON: &str = "audio-speakers-symbolic";
/// §4 (new): the sound button's face, a loudspeaker; pressed in while the video's own sound is used.
pub const SOUND_ICON: &str = "audio-volume-high-symbolic";
/// §4's 🎞: something brought in (a box with an arrow into it): a video from elsewhere. Adwaita draws its video and
/// videos-folder icons as the footage camera.
pub const CLIP_ICON: &str = "insert-object-symbolic";

/// A symbol control: an icon, flat so a row of them reads as one band rather than a row of boxes,
/// and carrying §4's key to the four symbols at the end of its tooltip.
fn icon_toggle(icon: &str, name: &str, tip: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::builder().icon_name(icon).build();
    button.set_widget_name(name);
    button.add_css_class("flat");
    button.set_tooltip_text(Some(&format!("{tip}{}", sources::ROW_KEY)));
    button
}

/// The same for a control that is pressed rather than ticked.
fn icon_button(icon: &str, name: &str, tip: &str) -> gtk::Button {
    let button = if icon.is_empty() {
        gtk::Button::new()
    } else {
        gtk::Button::from_icon_name(icon)
    };
    button.set_widget_name(name);
    button.add_css_class("flat");
    button.set_tooltip_text(Some(&format!("{tip}{}", sources::ROW_KEY)));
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

static PROBED: std::sync::Mutex<Vec<(Version, Vec<TrackInfo>)>> = std::sync::Mutex::new(Vec::new());

pub fn probed_here_for_test() -> usize {
    PROBED_HERE.with(std::cell::Cell::get)
}

thread_local! {
    static PROBED_HERE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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

fn probed(version: &Version) -> Option<Vec<TrackInfo>> {
    PROBED.lock().ok().and_then(|held| {
        held.iter()
            .find(|(known, _)| known == version)
            .map(|(_, tracks)| tracks.clone())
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
        move || {
            source_probe::audio_streams(&ffprobe, &file, &source_probe::run_ffprobe)
                .unwrap_or_default()
        },
        move |tracks| {
            if let Ok(mut held) = PROBED.lock() {
                held.retain(|(known, _)| known.0 != version.0);
                held.push((version.clone(), tracks));
            }
            ASKED.with(|asked| asked.borrow_mut().retain(|known| *known != version));
            repaint(&rows);
            drop(owed);
        },
    );
}

/// One row: the file's name, and the controls §4 gives it.
pub fn row_at(rows: &Rows, index: usize) -> gtk::ListBoxRow {
    let session = rows.session.clone();
    let source = session.borrow().sources[index].clone();
    let name = sources::row_name(&source.path);
    // §4's stream count, from the file itself: probed once per file version on a worker, and drawn
    // from what landed.
    let version = version_of(&resolved(&source));
    let tracks = match probed(&version) {
        Some(tracks) => tracks,
        None => {
            ask_probe(rows, version);
            Vec::new()
        }
    };
    let count = tracks.len();
    let any_track_out = false; // probe state (§5) owns "still being read"; nothing is mid-read at build.

    let row = gtk::ListBoxRow::new();
    row.set_widget_name(&format!("source-row-{index}"));
    row.set_tooltip_text(Some(&source.path));

    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let controls = sources::row_controls(&source, count);

    if controls.contains(&Control::Footage) {
        let footage = icon_toggle(
            FOOTAGE_ICON,
            &format!("footage-{index}"),
            sources::FOOTAGE_TIP,
        );
        footage.set_active(source.footage);
        wire_footage(&footage, session.clone(), &rows.status, index, name.clone());
        box_.append(&footage);
    }

    if controls.contains(&Control::Sound) {
        let sound = icon_toggle(SOUND_ICON, &format!("sound-{index}"), sources::SOUND_TIP);
        sound.set_active(!source.sound_off);
        let from = sound_from_chooser(&source, session.clone(), &rows.status, index, name.clone());
        from.set_visible(
            source.sound_off && !sources::sound_recordings(&session.borrow()).is_empty(),
        );
        wire_sound(
            &sound,
            &from,
            session.clone(),
            &rows.status,
            index,
            name.clone(),
        );
        box_.append(&sound);
        box_.append(&from);
    }

    if controls.contains(&Control::Clip) {
        let clip = icon_toggle(CLIP_ICON, &format!("clip-{index}"), sources::CLIP_TIP);
        clip.set_active(source.clip);
        let (session, status, name) = (session.clone(), rows.status.clone(), name.clone());
        let rows_ = rows.clone();
        clip.connect_clicked(move |button| {
            let on = button.is_active();
            if !sources::set_clip(&mut session.borrow_mut(), index, on) {
                button.set_active(!on);
                return;
            }
            // The row's other controls follow (footage on, the stamp warning gone).
            repaint(&rows_);
            status.set_text(&clip_said(&name, on));
        });
        box_.append(&clip);
    }

    // The row's own slot from the first paint, the tip a press leaves (first rewrite: the generic tip until a press).
    let narrator = icon_button(
        "",
        &format!("narrator-{index}"),
        &sources::slot_tip(source.narrator),
    );
    // §4's face is the mic AND the slot: the mic says what the button is for, the number says which
    // slot it holds.
    let face = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    face.append(&gtk::Image::from_icon_name(NARRATOR_ICON));
    let slot_face = gtk::Label::new(Some(&source.narrator.to_string()));
    slot_face.set_widget_name(&format!("narrator-face-{index}"));
    face.append(&slot_face);
    narrator.set_child(Some(&face));
    wire_narrator(
        &narrator,
        &slot_face,
        session.clone(),
        &rows.status,
        index,
        name.clone(),
    );
    box_.append(&narrator);

    let label = gtk::Label::new(Some(&name));
    label.set_widget_name(&format!("source-name-{index}"));
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label.set_hexpand(true);
    label.set_xalign(0.0);
    box_.append(&label);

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

    if let Some(tip) = sources::warning(&source) {
        // §4's ⚠: a name with no stamp starts where the session does, which is a guess worth
        // saying.
        let warn = gtk::Image::from_icon_name("dialog-warning-symbolic");
        warn.set_widget_name(&format!("warning-{index}"));
        warn.set_tooltip_text(Some(tip));
        box_.append(&warn);
    }

    let separate = icon_toggle(
        SEPARATE_ICON,
        &format!("separate-{index}"),
        sources::SEPARATE_TIP,
    );
    separate.set_active(source.sepvoice);
    separate.set_sensitive(sources::separable(&source));
    wire_separate(
        &separate,
        session.clone(),
        &rows.status,
        index,
        name.clone(),
    );
    box_.append(&separate);

    // §4's groups: − takes a grouped file out; a flat file has a dropdown of the groups that stand.
    if !source.group.is_empty() {
        let ungroup = icon_button(
            "list-remove-symbolic",
            &format!("ungroup-{index}"),
            sources::UNGROUP_TIP,
        );
        let (rows_, name_) = (rows.clone(), name);
        ungroup.connect_clicked(move |_| {
            let left = sources::leave_group(&mut rows_.session.borrow_mut(), index);
            if let Some(group) = left {
                repaint(&rows_);
                rows_
                    .status
                    .set_text(&format!("{name_}: out of group {group}"));
            }
        });
        box_.append(&ungroup);
    } else {
        let standing = sources::groups(&session.borrow());
        if !standing.is_empty() {
            let chooser = gtk::MenuButton::new();
            chooser.set_widget_name(&format!("to-group-{index}"));
            chooser.add_css_class("flat");
            chooser.set_icon_name("list-add-symbolic");
            // A menu button's frame is its inner button's: the class alone left a box around the +.
            chooser.set_has_frame(false);
            chooser.set_tooltip_text(Some(sources::TO_GROUP_TIP));
            let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
            let popover = gtk::Popover::new();
            for group in standing {
                let pick = gtk::Button::with_label(&group);
                pick.set_widget_name(&format!("to-group-{index}-{group}"));
                pick.add_css_class("flat");
                let (rows_, name_, popover_) = (rows.clone(), name.clone(), popover.clone());
                pick.connect_clicked(move |_| {
                    popover_.popdown();
                    if sources::join_group(&mut rows_.session.borrow_mut(), index, &group) {
                        repaint(&rows_);
                        rows_.status.set_text(&format!("{name_}: in group {group}"));
                    }
                });
                list.append(&pick);
            }
            popover.set_child(Some(&list));
            chooser.set_popover(Some(&popover));
            box_.append(&chooser);
        }
    }

    let remove = icon_button(
        "user-trash-symbolic",
        &format!("remove-{index}"),
        sources::REMOVE_TIP,
    );
    wire_remove(&remove, rows.clone(), index);
    box_.append(&remove);

    row.set_child(Some(&box_));
    row
}

/// The track menu: a `MenuButton` faced "<on>/<total>" over a popover headed §4's title, the
/// three-line explanation under it, then one check per stream.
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
        // `tracks` holds 0-based AUDIO stream indices (01 §2; ffmpeg's `0:a:N`, the first audio
        // stream 0): the track's place among the file's audio streams, not ffprobe's file-wide
        // index the label shows.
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
                // The last ticked track cannot come unticked (§4): a row hearing nothing is not a
                // choice anyone made.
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

fn wire_footage(
    footage: &gtk::ToggleButton,
    session: Rc<RefCell<Project>>,
    status: &gtk::Label,
    index: usize,
    name: String,
) {
    let status = status.clone();
    footage.connect_clicked(move |button| {
        if sources::toggle_footage(&mut session.borrow_mut(), index, button.is_active()) {
            status.set_text(&format!(
                "{name}: {}",
                if button.is_active() {
                    "footage"
                } else {
                    "not footage"
                }
            ));
            return;
        }
        // Refused (only a video may be footage): the button goes back, so it never shows what the
        // session does not hold, as 🗣's refusal does.
        button.set_active(!button.is_active());
    });
}

/// §4's sound chooser: beside the sound button while it is off, a tick per sound recording of the list. Its
/// face says what the video hears ("auto", the recording's name, "2 recordings").
fn sound_from_chooser(
    source: &crate::project::Source,
    session: Rc<RefCell<Project>>,
    status: &gtk::Label,
    index: usize,
    name: String,
) -> gtk::MenuButton {
    let chooser = gtk::MenuButton::new();
    chooser.set_widget_name(&format!("sound-from-{index}"));
    chooser.add_css_class("flat");
    chooser.set_label(&sources::sound_from_face(&source.sound_from));
    chooser.set_tooltip_text(Some(sources::SOUND_FROM_TIP));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    for recording in sources::sound_recordings(&session.borrow()) {
        let tick = gtk::CheckButton::with_label(&recording);
        tick.set_widget_name(&format!("sound-from-{index}-{recording}"));
        tick.set_active(source.sound_from.contains(&recording));
        let (session, status, face, name) = (
            session.clone(),
            status.clone(),
            chooser.clone(),
            name.clone(),
        );
        tick.connect_toggled(move |tick| {
            let mut project = session.borrow_mut();
            if sources::set_sound_link(&mut project, index, &recording, tick.is_active()) {
                let linked = project.sources[index].sound_from.clone();
                face.set_label(&sources::sound_from_face(&linked));
                status.set_text(&sources::sound_from_status(&name, &linked));
            }
        });
        list.append(&tick);
    }
    let popover = gtk::Popover::new();
    popover.set_child(Some(&list));
    chooser.set_popover(Some(&popover));
    chooser
}

/// The status line after 🎞 on a row.
pub fn clip_said(name: &str, on: bool) -> String {
    if on {
        format!(
            "{name}: a clip from elsewhere \u{2014} \u{25b6} Prepare takes only its frames; place it on its row on the Cut page"
        )
    } else {
        format!("{name}: a recording of the session again")
    }
}

fn wire_sound(
    sound: &gtk::ToggleButton,
    from: &gtk::MenuButton,
    session: Rc<RefCell<Project>>,
    status: &gtk::Label,
    index: usize,
    name: String,
) {
    let status = status.clone();
    let from = from.clone();
    sound.connect_clicked(move |button| {
        if sources::set_own_sound(&mut session.borrow_mut(), index, button.is_active()) {
            from.set_visible(
                !button.is_active() && !sources::sound_recordings(&session.borrow()).is_empty(),
            );
            status.set_text(&format!(
                "{name}: {}",
                if button.is_active() {
                    "its own sound is used"
                } else {
                    "its own sound is off \u{2014} it hears the separate recording"
                }
            ));
            return;
        }
        button.set_active(!button.is_active());
    });
}

fn wire_narrator(
    narrator: &gtk::Button,
    slot_face: &gtk::Label,
    session: Rc<RefCell<Project>>,
    status: &gtk::Label,
    index: usize,
    name: String,
) {
    let status = status.clone();
    let face = narrator.clone();
    let slot_face = slot_face.clone();
    narrator.connect_clicked(move |_| {
        let slot = sources::cycle_narrator(&mut session.borrow_mut(), index);
        slot_face.set_text(&slot.to_string());
        face.set_tooltip_text(Some(&format!(
            "{}{}",
            sources::slot_tip(slot),
            sources::ROW_KEY
        )));
        status.set_text(&format!("{name}: narrator {slot}"));
    });
}

fn wire_separate(
    separate: &gtk::ToggleButton,
    session: Rc<RefCell<Project>>,
    status: &gtk::Label,
    index: usize,
    name: String,
) {
    let status = status.clone();
    separate.connect_clicked(move |button| {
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
            return;
        }
        button.set_active(!asked);
        status.set_text(&format!(
            "{name}: already a split product \u{2014} nothing left to split"
        ));
    });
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
