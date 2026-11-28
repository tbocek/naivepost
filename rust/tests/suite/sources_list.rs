//! §03-shell §4 Sources list: ▶ freezes these rows as the session a run works through (F0.2 S3), so the checks
//! cover what holds between two presses and across a load. `naivepost::sources` holds the rules.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::source_row as row;
use gtk4 as gtk;
use naivepost::project::Project;
use naivepost::sources::{self, Control};
use naivepost::ui;

const ITEM: &str =
    "sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it";

/// Three rows covering video, audio and an untagged row; every check takes its own copy.
fn session() -> Project {
    Project {
        sources: vec![
            row("project:sources/cam_2026-08-08_19-55-15.mkv", true, 1),
            row("card/mic.wav", false, 0),
            row("/media/screen.mkv", false, 0),
        ],
        ..Default::default()
    }
}

/// §4: the line is the name, the track menu only with ≥ 2 audio streams, ⚠ without a stamp, ⋯ and 🗑; ⋯ holds
/// the voice for every file and footage and B-roll only for one with frames.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_rows_show_footage_and_tracks_by_file_kind(
) {
    common::pin_private_cwd();
    let cam = &session().sources[0];
    assert_eq!(
        sources::row_controls(cam, 3),
        vec![
            Control::Name,
            Control::Tracks,
            Control::More,
            Control::Remove,
        ],
        "{ITEM}: a multi-stream video's line"
    );
    assert_eq!(
        sources::more_items(cam),
        vec![Control::Narrator, Control::Kind, Control::Separate],
        "{ITEM}: a video's ⋯"
    );
    assert_eq!(
        sources::row_controls(&session().sources[1], 1),
        vec![
            Control::Name,
            Control::Warning,
            Control::More,
            Control::Remove
        ],
        "{ITEM}: an audio file's line"
    );
    assert_eq!(
        sources::more_items(&session().sources[1]),
        vec![Control::Narrator, Control::Separate],
        "{ITEM}: an audio file has no frames, so no footage and no B-roll in its ⋯"
    );
    // A name with a stamp says where it starts; the mic has no stamp and carries §4's ⚠.
    let stamped = row("cam_2026-08-08_19-55-15.mkv", true, 1);
    assert!(!sources::row_controls(&stamped, 3).contains(&Control::Warning));
    // One stream is nothing to choose between, so the menu is absent rather than showing `1/1`.
    assert!(!sources::row_controls(cam, 1).contains(&Control::Tracks));
    assert_eq!(
        sources::tracks_face(cam, 1),
        None,
        "{ITEM}: a one-stream row shows no face"
    );
}

/// §4: "while any track is out" the row keeps the button in place and the menu goes insensitive.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_track_button_is_off_while_audio_is_out(
) {
    common::pin_private_cwd();
    let cam = &session().sources[0];
    assert!(sources::row_controls(cam, 3).contains(&Control::Tracks));
    assert!(
        sources::tracks_dimmed(true) && !sources::tracks_dimmed(false),
        "{ITEM}: dimmed while a track is out, live otherwise"
    );
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_row_is_named_by_its_file(
) {
    common::pin_private_cwd();
    // Two files differing only by extension are two files, so neither part is dropped.
    for (path, want) in [
        (
            "project:sources/cam_2026-08-08_19-55-15.mkv",
            "cam_2026-08-08_19-55-15.mkv",
        ),
        ("card/mic.wav", "mic.wav"),
        ("/media/screen.mkv", "screen.mkv"),
        ("take.2", "take.2"),
        ("no_extension", "no_extension"),
    ] {
        assert_eq!(
            sources::row_name(path),
            want,
            "{ITEM}: row name of `{path}`"
        );
    }
    // Whichever of the one path rule's spellings the stored path uses (01 §2).
    assert_eq!(
        sources::row_name("project:sources/lecture.mkv"),
        "lecture.mkv"
    );
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_footage_is_a_videos_to_give(
) {
    common::pin_private_cwd();
    use sources::Kind;
    let mut project = session();
    assert!(sources::set_kind(&mut project, 2, Kind::Recording));
    assert!(project.sources[2].footage);
    // The rule is about the file's kind, not about whether anything moved.
    assert!(sources::set_kind(&mut project, 2, Kind::Recording));
    assert!(
        !sources::set_kind(&mut project, 1, Kind::Recording),
        "{ITEM}: the mic has no frames"
    );
    assert!(!project.sources[1].footage);
    assert!(
        !sources::set_kind(&mut project, 9, Kind::Recording),
        "{ITEM}: no such row"
    );
    // One of three, rolled through by a click: a recording, B-roll, sound only, and round again. The two checks
    // this was allowed a fourth, B-roll with no picture, which meant nothing.
    assert_eq!(sources::kind_of(&project.sources[2]), Kind::Recording);
    assert_eq!(sources::kind_mark(&project.sources[2]), None);
    assert_eq!(sources::cycle_kind(&mut project, 2), Some(Kind::Broll));
    assert!(project.sources[2].clip && project.sources[2].footage);
    assert_eq!(sources::kind_mark(&project.sources[2]), Some(Kind::Broll));
    assert_eq!(sources::cycle_kind(&mut project, 2), Some(Kind::SoundOnly));
    assert!(!project.sources[2].clip && !project.sources[2].footage);
    assert_eq!(
        sources::kind_mark(&project.sources[2]),
        Some(Kind::SoundOnly)
    );
    assert_eq!(sources::cycle_kind(&mut project, 2), Some(Kind::Recording));
    assert_eq!(sources::cycle_kind(&mut project, 1), None, "a sound file");
    assert_eq!(
        sources::kind_mark(&project.sources[1]),
        None,
        "a sound file is sound, with nothing to mark"
    );
    assert_eq!(
        [Kind::Recording, Kind::Broll, Kind::SoundOnly].map(Kind::label),
        ["Recording", "B-roll", "Sound only"]
    );
    assert_eq!(
        Kind::Broll.tip(),
        "B-roll: picture only, placed by hand on the Cut page"
    );
    assert_eq!(
        Kind::Recording.button_tip(),
        "Recording: picture and sound, placed by its time \u{2014} click for B-roll"
    );
    assert_eq!(
        sources::kind_said("cam.mkv", Kind::SoundOnly),
        "cam.mkv: Sound only \u{2014} only its sound is used"
    );
    // The other two marks of a line: a voice past the first, and a split asked for and not yet made.
    assert_eq!(sources::voice_mark(&project.sources[2]), None, "voice 1");
    project.sources[2].narrator = 3;
    assert_eq!(sources::voice_mark(&project.sources[2]), Some(3));
    assert!(!sources::split_mark(&project.sources[2]));
    project.sources[2].sepvoice = true;
    assert!(sources::split_mark(&project.sources[2]));
}

/// Voices are shared, so a press never skips a number another row has and never moves that row.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_narrator_button_walks_the_voices(
) {
    common::pin_private_cwd();
    let mut project = session();
    let start = project.sources[1].narrator;
    let mut seen = vec![];
    for _ in 0..5 {
        seen.push(sources::cycle_narrator(&mut project, 1));
    }
    let expected: Vec<u32> = (0..5)
        .scan(start, |at, _| {
            *at = if *at >= 4 { 1 } else { *at + 1 };
            Some(*at)
        })
        .collect();
    assert_eq!(seen, expected, "{ITEM}: 1..4 and back to 1, never none");
    assert_eq!(
        project.sources[0].narrator, 1,
        "{ITEM}: the camera keeps voice 1"
    );

    let mut held = Project {
        sources: (1..=4)
            .map(|slot| row(&format!("v{slot}.wav"), false, slot))
            .collect::<Vec<_>>(),
        ..Default::default()
    };
    assert_eq!(sources::cycle_narrator(&mut held, 0), 2);
    assert_eq!(held.sources[1].narrator, 2, "{ITEM}: shared, nobody moved");
}

/// Past 4 comes back to voice 1 (there is no none).
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_click_moves_only_its_own_row(
) {
    common::pin_private_cwd();
    let mut held = Project {
        sources: vec![row("cam.mkv", true, 4), row("mic.wav", false, 2)],
        ..Default::default()
    };
    assert_eq!(sources::cycle_narrator(&mut held, 0), 1);
    assert_eq!(held.sources[0].narrator, 1, "{ITEM}: the click stands");
    assert_eq!(held.sources[1].narrator, 2, "{ITEM}: the mic keeps voice 2");
}

/// The file itself is left alone, which is why no assertion here needs a filesystem.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_removing_a_row_moves_the_others_up(
) {
    common::pin_private_cwd();
    let mut project = session();
    assert_eq!(
        sources::remove(&mut project, 0).map(|gone| gone.path),
        Some("project:sources/cam_2026-08-08_19-55-15.mkv".into())
    );
    assert_eq!(
        project.sources[0].path, "card/mic.wav",
        "{ITEM}: the rows below moved up"
    );
    // Voices are shared, so removing a row hands nothing on.
    assert!(
        sources::remove(&mut project, 9).is_none(),
        "{ITEM}: no such row"
    );

    assert_eq!(
        sources::removal_status("project:sources/lecture.mkv", 0),
        "removed lecture.mkv -- 0 source(s) left"
    );
}

/// §4: two rows of one base name would both write `inputs/<base>`; the status line is short, the log names both.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_two_rows_of_one_name_refuse_the_run(
) {
    common::pin_private_cwd();
    let clashing = Project {
        sources: vec![
            row("project:sources/clip.mkv", true, 0),
            row("/media/clip.mkv", false, 0),
        ],
        ..Default::default()
    };
    assert_eq!(
        sources::clash(&clashing),
        Some(("project:sources/clip.mkv".into(), "/media/clip.mkv".into())),
        "{ITEM}: the folder is not part of the name"
    );
    assert_eq!(
        sources::clash_log("project:sources/clip.mkv", "/media/clip.mkv"),
        "!!! project:sources/clip.mkv and /media/clip.mkv are both inputs/clip -- rename one"
    );
    assert_eq!(
        sources::clash_status("project:sources/clip.mkv", "/media/clip.mkv"),
        "clip.mkv and clip.mkv have the same name \u{2014} rename one"
    );

    let distinct = Project {
        sources: vec![
            row("cam_2026-08-08_19-55-15.mkv", true, 0),
            row("cam_2026-08-09_08-00-00.mkv", true, 0),
        ],
        ..Default::default()
    };
    assert_eq!(
        sources::clash(&distinct),
        None,
        "{ITEM}: two stamps are two files"
    );
}

/// Such a file starts where the session does.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_name_without_a_timestamp_is_warned_about(
) {
    common::pin_private_cwd();
    assert_eq!(
        sources::warning(&row("mic.wav", false, 0)),
        Some(sources::WARN_TIP)
    );
    assert_eq!(
        sources::warning(&row("cam_2026-08-08_19-55-15.mkv", true, 1)),
        None
    );
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_split_product_has_no_voice_left_to_split(
) {
    common::pin_private_cwd();
    for path in [
        "mic.split-voice.wav",
        "mic.split-novoice.mkv",
        "old.voice.wav",
        "old.novoice.wav",
    ] {
        assert!(
            !sources::separable(&row(path, false, 0)),
            "{ITEM}: `{path}` is already split"
        );
    }
    for path in ["mic.wav", "split-voice.mkv"] {
        assert!(
            sources::separable(&row(path, false, 0)),
            "{ITEM}: `{path}` still has its voice"
        );
    }
}

/// ▶ snapshots whatever the list holds, so a contradiction is cleaned at load and said.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_loaded_list_is_cleaned_and_says_what_it_changed(
) {
    common::pin_private_cwd();
    let mut project = Project {
        sources: vec![
            row("a.wav", false, 2),
            row("b.wav", false, 2),
            row("mic.wav", true, 0),
            row("cam.mkv", true, 1),
        ],
        ..Default::default()
    };
    let mut report = Vec::new();
    sources::clean_on_load(&mut project, &mut report);

    assert_eq!(
        report,
        ["mic.wav: an audio file has no frames -- not footage"],
        "{ITEM}: each clearing is reported, and a shared voice is no clearing"
    );
    assert_eq!(
        project.sources[1].narrator, 2,
        "{ITEM}: two rows may share voice 2"
    );
    assert!(!project.sources[2].footage);
    assert_eq!(project.sources[0].narrator, 2);
    assert_eq!(project.sources[3].narrator, 1);

    // A voice past the last one is voice 1, there being no "no voice".
    let mut wild = Project {
        sources: vec![row("z.wav", false, 9)],
        ..Default::default()
    };
    let mut lines = Vec::new();
    sources::clean_on_load(&mut wild, &mut lines);
    assert_eq!(lines, ["z.wav: voice 9 is past the last one -- voice 1"]);
    assert_eq!(wild.sources[0].narrator, 1);

    // A clean list is not talked to, and an older file's 0 is voice 1 without a word.
    let mut quiet = session();
    quiet.sources[0].narrator = 0;
    let mut silence = Vec::new();
    sources::clean_on_load(&mut quiet, &mut silence);
    assert!(
        silence.is_empty(),
        "{ITEM}: a good list gets no report: {silence:?}"
    );
    assert_eq!(quiet.sources[0].narrator, 1, "{ITEM}: a 0 reads as voice 1");
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_strings_are_the_specs(
) {
    common::pin_private_cwd();
    assert_eq!(
        sources::LIST_TIP,
        "Add recordings and footage with Add sources\u{2026} \u{2014} every file here is transcribed, and \
         placed on the session clock by the timestamp in its name"
    );
    assert_eq!(sources::length_face(82.4), "1:22");
    assert_eq!(sources::length_face(3723.0), "1:02:03");
    assert_eq!(sources::length_face(0.4), "0:00");
    assert_eq!(
        sources::ADD_TIP,
        "Add recordings or footage \u{2014} several at once; each is copied into the project's \
         sources/ folder, so the project holds everything it needs"
    );
    assert_eq!(sources::TRACKS_TITLE, "Audio tracks in this file");
    assert_eq!(
        sources::REMOVE_TIP,
        "Remove from this session \u{2014} the file itself is left alone"
    );
    // No legend of symbols: the row's settings are labelled checks in ⋯, and ⋯ says what it holds.
    assert_eq!(sources::MORE_TIP, "Voice, use, split voice");
    // The ⋯ menus say what each item is in a word or two; the tooltips say the rest (the person, 2026-11-27:
    // "why so much text? be brief").
    assert_eq!(
        [
            sources::ADD_TO_GROUP_LABEL,
            sources::VOICE_LABEL,
            sources::KIND_LABEL,
            sources::SEPARATE_LABEL,
        ],
        ["Add files\u{2026}", "Voice", "Use as", "Split voice"]
    );
    // Whose sound is played is said by a speaker, each with a line of its own.
    assert_eq!(
        sources::HEARS_TIP,
        "The sound of this group \u{2014} its videos play it in place of their own"
    );
    assert_eq!(
        sources::HEARD_TIP,
        "Videos play this in place of their own sound"
    );
    assert_eq!(sources::RENAME_LABEL, "Rename\u{2026}");
    // "Starts at": the group's time, for its files with none in their names.
    assert_eq!(naivepost::group_time::LABEL, "Starts at");
    assert_eq!(naivepost::group_time::UNSET, "session start");
    assert_eq!(
        naivepost::group_time::PREPARE_AGAIN,
        "-- \u{25b6} Prepare puts its pictures and words there"
    );
    assert_eq!(
        naivepost::group_time::TIP,
        "When the group's first file without a time in its name started \u{2014} the others follow it"
    );
    assert_eq!(
        naivepost::group_time::NAMED_TIP,
        "Every file of this group has a time in its name"
    );
    assert_eq!(
        sources::WARN_TIP.replace('\n', " "),
        "No time in the file name, so it starts where the session does. Set when its group starts (the group's \
         \u{22ef}), name the file by its start, like clip_2026-08-08_19-55-15.mkv, or drag it into place with the \
         right mouse button on the Cut page."
    );
    assert_eq!(
        sources::GROUP_MORE_TIP,
        "Add files, rename, start time, voice, use, split voice"
    );

    let slot = |n| sources::slot_tip(n);
    assert!(
        slot(0).starts_with("no voice yet"),
        "nought is nobody, not voice 1: {}",
        slot(0)
    );
    assert!(slot(1).starts_with("voice 1: the narration is spoken in this voice"));
    assert_eq!(slot(3), "voice 3 \u{2014} click for voice 4");
    assert_eq!(slot(4), "voice 4 \u{2014} click for voice 1");
}

/// One GTK application for this binary; the widget checks run in one `connect_activate`, each recording itself.
fn window_round() {
    common::one_app_round(|app| {
        check_the_row(app);
        RAN_ROW.store(true, Ordering::SeqCst);
        check_a_press(app);
        RAN_PRESS.store(true, Ordering::SeqCst);
        check_the_row_is_one_line_right_aligned(app);
        RAN_PLACEMENT.store(true, Ordering::SeqCst);
        check_the_tooltips_are_on_the_widgets(app);
        RAN_TIPS.store(true, Ordering::SeqCst);
        check_the_dropped_controls(app);
        RAN_FREQ.store(true, Ordering::SeqCst);
        staged_shot_draws_every_row(app);
        RAN_SHOT.store(true, Ordering::SeqCst);
        check_the_hears_line(app);
        RAN_HEARS.store(true, Ordering::SeqCst);
        check_the_clip_switch(app);
        RAN_CLIP.store(true, Ordering::SeqCst);
    });
}

static RAN_CLIP: AtomicBool = AtomicBool::new(false);

/// §4 "Use as": a click rolls a video from a recording to B-roll to sound only, in the session, on the status line
/// and as a mark on the file's line, where a plain recording shows none.
fn check_the_clip_switch(app: &adw::Application) {
    use sources::Kind;
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();
    naivepost::snapshot_sources::stage(&window);
    let drawn = naivepost::ui::source_rows_refresh::drawn_rows(&window);
    let video = (0..drawn)
        .find(|i| widget::<gtk::Button>(&window, &format!("kind-{i}")).is_some())
        .expect("a video row with what it is used as");
    let button = || widget::<gtk::Button>(&window, &format!("kind-{video}")).unwrap();
    let face = || {
        widget::<gtk::Label>(&window, &format!("kind-{video}-face"))
            .unwrap()
            .text()
            .to_string()
    };
    let mark = || {
        widget::<gtk::Image>(&window, &format!("kind-mark-{video}"))
            .map(|icon| (icon.icon_name(), icon.tooltip_text()))
    };
    let status = || {
        naivepost::ui::window::find_status(window.upcast_ref())
            .map(|label| label.text().to_string())
            .unwrap_or_default()
    };
    assert_eq!(face(), "Recording", "{ITEM}: a recording to begin with");
    assert_eq!(
        mark(),
        None,
        "{ITEM}: a plain recording's line shows no mark"
    );
    assert_eq!(
        widget::<gtk::Image>(&window, &format!("sound-{video}"))
            .and_then(|icon| icon.icon_name())
            .as_deref(),
        Some(sources::MUTED_ICON),
        "{ITEM}: a recording of the session plays the staged microphone"
    );

    button().emit_clicked();
    let session = naivepost::ui::window::session_handle();
    assert!(
        session.borrow().sources[video].clip && session.borrow().sources[video].footage,
        "{ITEM}: B-roll, and its frames are taken"
    );
    assert_eq!(
        status(),
        format!(
            "{}: B-roll \u{2014} picture only, placed by hand on the Cut page",
            sources::row_name(&session.borrow().sources[video].path)
        )
    );
    assert_eq!(face(), "B-roll");
    assert_eq!(
        button().tooltip_text().as_deref(),
        Some(Kind::Broll.button_tip().as_str())
    );
    // On the line, flat or under a header: the film strip, which says what it is.
    let (icon, tip) = mark().expect("a B-roll file's line says so");
    assert_eq!(icon.as_deref(), Some(Kind::Broll.icon()));
    assert_eq!(tip.as_deref(), Some(Kind::Broll.tip().as_str()));
    assert!(
        ui::find_source_widget(&window, &format!("sound-{video}")).is_none(),
        "{ITEM}: B-roll plays no recording"
    );

    button().emit_clicked();
    assert!(!session.borrow().sources[video].clip && !session.borrow().sources[video].footage);
    assert_eq!(face(), "Sound only");
    assert_eq!(
        mark().and_then(|(icon, _)| icon).as_deref(),
        Some(Kind::SoundOnly.icon())
    );
    button().emit_clicked();
    assert_eq!(face(), "Recording");
    assert_eq!(mark(), None, "{ITEM}: round again, and the line is plain");

    // The other marks: a voice past the first, and a split asked for.
    assert!(ui::find_source_widget(&window, &format!("voice-mark-{video}")).is_none());
    widget::<gtk::Button>(&window, &format!("narrator-{video}"))
        .unwrap()
        .emit_clicked();
    assert_eq!(
        ui::find_source_widget(&window, &format!("voice-mark-{video}"))
            .and_then(|mark| mark.tooltip_text())
            .as_deref(),
        Some("Voice 2")
    );
    assert!(ui::find_source_widget(&window, &format!("split-mark-{video}")).is_none());
    widget::<gtk::CheckButton>(&window, &format!("separate-{video}"))
        .unwrap()
        .set_active(true);
    assert_eq!(
        widget::<gtk::Image>(&window, &format!("split-mark-{video}"))
            .and_then(|icon| icon.tooltip_text())
            .as_deref(),
        Some(sources::SPLIT_MARK_TIP)
    );
    window.close();
}

/// §4 B-roll: marking a clip marks it footage, a header sets the group, and a clip's name owes no time stamp.
#[test]
fn sec_03_shell_4_a_video_can_be_marked_a_clip_from_elsewhere() {
    common::pin_private_cwd();
    let mut project = Project {
        sources: vec![row("demo.mp4", false, 1), row("card/mic.wav", false, 0)],
        ..Default::default()
    };
    project.sources[0].groups = vec!["extras".into()];
    project.sources[1].groups = vec!["extras".into()];
    assert!(
        sources::row_controls(&project.sources[0], 1).contains(&Control::Warning),
        "no stamp in the name"
    );
    assert!(sources::set_kind(&mut project, 0, sources::Kind::Broll));
    assert!(project.sources[0].clip && project.sources[0].footage);
    assert!(
        !sources::row_controls(&project.sources[0], 1).contains(&Control::Warning),
        "a clip owes no time"
    );
    assert!(
        !sources::set_kind(&mut project, 1, sources::Kind::Broll),
        "a sound recording is no clip"
    );
    assert!(!sources::more_items(&project.sources[1]).contains(&Control::Kind));
    // The header rolls the group's one video on, to sound only, and says how many took it.
    assert_eq!(
        sources::group_kind(&project, "extras"),
        Some(sources::Kind::Broll)
    );
    assert_eq!(
        sources::group_cycle_kind(&mut project, "extras"),
        Some((sources::Kind::SoundOnly, 1))
    );
    assert!(!project.sources[0].clip && !project.sources[0].footage);
}

static RAN_ROW: AtomicBool = AtomicBool::new(false);
static RAN_PRESS: AtomicBool = AtomicBool::new(false);
static RAN_PLACEMENT: AtomicBool = AtomicBool::new(false);
static RAN_TIPS: AtomicBool = AtomicBool::new(false);
static RAN_FREQ: AtomicBool = AtomicBool::new(false);
static RAN_SHOT: AtomicBool = AtomicBool::new(false);
static RAN_HEARS: AtomicBool = AtomicBool::new(false);

/// §4: a video that plays a recording in place of its own sound has the muted speaker, naming the recording; the
/// recording has the loud one; a video that plays its own has neither, and no row has a sound button.
fn check_the_hears_line(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();
    // Before the staged day: one video and no recording, so it plays its own sound and says nothing.
    assert!(ui::find_source_widget(&window, "sound-0").is_none());
    naivepost::snapshot_sources::stage(&window);
    let drawn = naivepost::ui::source_rows_refresh::drawn_rows(&window);
    let session = naivepost::ui::window::session_handle();
    let mic = (0..drawn)
        .find(|&i| !sources::is_video_row(&session.borrow().sources[i]))
        .expect("the staged day has a sound recording");
    let name = sources::row_name(&session.borrow().sources[mic].path);
    for i in 0..drawn {
        // An image, so nothing to press: the group decides whose sound is played.
        let icon = widget::<gtk::Image>(&window, &format!("sound-{i}"))
            .unwrap_or_else(|| panic!("{ITEM}: row {i} does not say whose sound is played"));
        if i == mic {
            assert_eq!(icon.icon_name().as_deref(), Some(sources::HEARD_ICON));
            assert_eq!(icon.tooltip_text().as_deref(), Some(sources::HEARD_TIP));
            continue;
        }
        assert_eq!(icon.icon_name().as_deref(), Some(sources::MUTED_ICON));
        assert_eq!(
            icon.tooltip_text().as_deref(),
            Some(format!("Own sound muted \u{2014} plays {name}").as_str())
        );
    }
    window.close();
}

/// The shipped fixture holds one source, so the shot stages its own through `snapshot_sources::stage` (the
/// `--snapshot 03-sources` arm); this asserts the staging puts every row and control on the page.
fn staged_shot_draws_every_row(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();
    naivepost::snapshot_sources::stage(&window);

    let drawn = naivepost::ui::source_rows_refresh::drawn_rows(&window);
    assert!(drawn >= 6, "{ITEM}: the staged day drew only {drawn} rows");
    for index in 0..drawn {
        assert!(
            widget::<gtk::ListBoxRow>(&window, &format!("source-row-{index}")).is_some(),
            "{ITEM}: row {index} of {drawn} has no row widget"
        );
    }
    // What a file is used as belongs to no audio row: `mic-lav.wav` is staged, so some index has no such button.
    assert!(
        widget::<gtk::Button>(&window, "kind-0").is_some(),
        "{ITEM}: the first staged row is a video and owes its use"
    );
    let audio_row =
        (0..drawn).find(|i| widget::<gtk::Button>(&window, &format!("kind-{i}")).is_none());
    assert!(
        audio_row.is_some(),
        "{ITEM}: every staged row claims to have frames"
    );

    let narrator: gtk::Button =
        widget(&window, "narrator-0").expect("every row has its narrator button");
    assert_eq!(
        narrator_slot_face(&window, 0).as_deref(),
        Some("1"),
        "{ITEM}: slot 1 is on the first staged row"
    );
    // Its tip is its own slot's from the first paint, not the generic one.
    assert!(
        narrator
            .tooltip_text()
            .is_some_and(|tip| tip.starts_with(&naivepost::sources::slot_tip(1))),
        "{ITEM}: the tip says this row's voice: {:?}",
        narrator.tooltip_text()
    );
    // §4's face is both parts: a microphone (a bare digit read as a row index) and slot 1's emphasis class.
    let mic = narrator
        .child()
        .and_then(|child| child.downcast::<gtk::Box>().ok())
        .and_then(|face| {
            face.observe_children()
                .iter::<glib::Object>()
                .filter_map(Result::ok)
                .find_map(|kid| kid.downcast::<gtk::Image>().ok())
        })
        .expect("§4's narrator face is the 🎤 icon beside the slot, so the button carries a box with an image");
    assert_eq!(
        mic.icon_name().unwrap_or_default().as_str(),
        naivepost::ui::source_rows::NARRATOR_ICON,
        "{ITEM}: the narrator button shows a 🎤 beside its slot"
    );
    // Voice 1 is drawn like every other number: every recording starts there, so a highlight marks nothing.
    assert!(
        !narrator.has_css_class("narrator-one") && !narrator.has_css_class("suggested-action"),
        "{ITEM}: voice 1 wears no emphasis"
    );
    // A click keeps the face: the number changes, the microphone stays.
    narrator.emit_clicked();
    let after = narrator
        .child()
        .and_then(|child| child.downcast::<gtk::Box>().ok())
        .and_then(|face| {
            face.observe_children()
                .iter::<glib::Object>()
                .filter_map(Result::ok)
                .find_map(|kid| kid.downcast::<gtk::Image>().ok())
        });
    assert!(
        after.is_some_and(
            |mic| mic.icon_name().as_deref() == Some(naivepost::ui::source_rows::NARRATOR_ICON)
        ),
        "{ITEM}: the microphone is still on the button after a click"
    );
    assert_eq!(
        narrator_slot_face(&window, 0).as_deref(),
        Some("2"),
        "{ITEM}: the click took voice 1 to 2, and the face says so"
    );

    let warned =
        (0..drawn).any(|i| widget::<gtk::Image>(&window, &format!("warning-{i}")).is_some());
    assert!(
        warned,
        "{ITEM}: no staged name lacked a timestamp, so ⚠ never appeared"
    );

    let names: Vec<String> = (0..drawn)
        .filter_map(|i| {
            widget::<gtk::Label>(&window, &format!("source-name-{i}"))
                .map(|label| label.label().to_string())
        })
        .collect();
    assert!(
        names.iter().any(|name| name.starts_with("2026-09-16 ")),
        "{ITEM}: no staged row wears a stamped name: {names:?}"
    );
    window.close();
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_s_shot_draws_every_row_and_its_controls(
) {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_SHOT.load(Ordering::SeqCst),
        "{ITEM}: the staged-shot check never ran"
    );
}

#[test]
fn sec_03_shell_4_a_flat_video_says_what_it_hears() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_HEARS.load(Ordering::SeqCst),
        "{ITEM}: the hears check never ran"
    );
    assert!(
        RAN_CLIP.load(Ordering::SeqCst),
        "{ITEM}: the clip switch check never ran"
    );
}

/// Badge 8's Freq went with the text gate (F1.6 S6).
fn check_the_dropped_controls(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();
    // Badge 9 frame size and badge 11 Style are dropped, though the picture still shows them.
    for dropped in [
        "freq-control",
        "freq-up",
        "freq-down",
        "frame-size-control",
        "style-control",
    ] {
        assert!(
            widget::<gtk::Widget>(&window, dropped).is_none(),
            "{ITEM}: {dropped} is gone in the rewrite and must not be drawn"
        );
    }
    window.close();
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_s8_dropped_controls_are_not_drawn(
) {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_FREQ.load(Ordering::SeqCst),
        "{ITEM}: the dropped-controls check never ran"
    );
}

/// A tooltip exists only once attached, so this asserts the property on the real widget.
fn check_the_tooltips_are_on_the_widgets(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();

    let tip_of = |name: &str| -> Option<String> {
        widget::<gtk::Widget>(&window, name).and_then(|w| w.tooltip_text().map(|t| t.to_string()))
    };

    let add_: gtk::Button =
        widget(&window, "add-sources-button").expect("Prepare has the add button");
    assert_eq!(
        add_.label().as_deref(),
        Some("Files\u{2026}"),
        "{ITEM}: badge 1's label"
    );
    assert_eq!(
        add_.tooltip_text().as_deref(),
        Some(sources::ADD_TIP),
        "{ITEM}: badge 1 carries \"Add recordings or footage \u{2014} several at once\""
    );
    assert!(
        sources::ADD_TIP.contains("Add recordings or footage"),
        "{ITEM}: the sentence is the spec's"
    );

    // 2 copy into project is gone: every added file is copied in, and badge 1's tooltip says where.
    assert!(
        widget::<gtk::CheckButton>(&window, "copy-into-project").is_none(),
        "{ITEM}: there is no copy tick"
    );
    assert!(
        sources::ADD_TIP.contains("sources/"),
        "{ITEM}: badge 1 names where the copy goes"
    );

    // Said by the empty list, not as a tooltip every row under the pointer showed.
    assert_eq!(
        tip_of("sources-list"),
        None,
        "{ITEM}: no tooltip on the list"
    );
    let empty: gtk::Label = widget(&window, "sources-empty").expect("the empty list's words");
    assert_eq!(empty.label().as_str(), sources::LIST_TIP);
    // The path is the name's tooltip, not the row's.
    assert_eq!(
        tip_of("source-row-0"),
        None,
        "{ITEM}: no tooltip on the row"
    );
    assert_eq!(
        tip_of("source-name-0").as_deref(),
        Some("project:sources/lecture.mkv")
    );

    // Each control's tooltip is its own: no legend of symbols rides along any more.
    for (name, tip) in [
        ("kind-0", sources::Kind::Recording.button_tip()),
        ("separate-0", sources::SEPARATE_TIP.to_string()),
        ("more-0", sources::MORE_TIP.to_string()),
        ("remove-0", sources::REMOVE_TIP.to_string()),
        ("narrator-0", sources::slot_tip(1)),
    ] {
        assert_eq!(
            tip_of(name).as_deref(),
            Some(tip.as_str()),
            "{ITEM}: {name}'s tooltip"
        );
    }
    // `lecture.mkv` has no timestamp, so its tooltip explains renaming or dragging into place.
    let warn = tip_of("warning-0").expect("{ITEM}: an unstamped name gets its warning");
    assert_eq!(
        warn,
        sources::WARN_TIP,
        "{ITEM}: the warning explains itself"
    );
    window.close();
}

/// See [`ui::find_source_widget`].
fn widget<T: IsA<gtk::Widget>>(window: &adw::ApplicationWindow, name: &str) -> Option<T> {
    ui::find_source_widget(window, name)?.downcast().ok()
}

/// A `gtk::Button` with a child box has no `label()`, so the number is read off the box's label.
fn narrator_slot_face(window: &adw::ApplicationWindow, index: usize) -> Option<String> {
    widget::<gtk::Label>(window, &format!("narrator-face-{index}"))
        .map(|label| label.text().to_string())
}

fn fixture() -> Project {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo.naivepost");
    naivepost::project::load(&dir).expect("the fixture loads")
}

/// One row for the fixture's one source with the footage control its kind earns, and nothing said yet.
fn check_the_row(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();

    let list: gtk::ListBox = widget(&window, "sources-list").expect("Prepare has a sources list");
    assert!(
        list.row_at_index(0).is_some(),
        "{ITEM}: the fixture's one source is one row"
    );
    assert!(
        widget::<gtk::ListBoxRow>(&window, "source-row-1").is_none(),
        "{ITEM}: no row for a file nobody added"
    );

    let name: gtk::Label = widget(&window, "source-name-0").expect("the row shows its name");
    assert_eq!(
        name.label().as_str(),
        "lecture.mkv",
        "{ITEM}: the row is named for its file, not its path"
    );
    assert!(
        widget::<gtk::Button>(&window, "kind-0").is_some(),
        "{ITEM}: a video row has what it is used as"
    );
    assert_eq!(
        ui::state(&window).status,
        "",
        "{ITEM}: drawing the list says nothing"
    );
}

fn check_a_press(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();

    let remove: gtk::Button = widget(&window, "remove-0").expect("every row can leave the list");
    remove.emit_clicked();
    // The page draws the list once (F0.9 redraws it), so only the session and the press's report are checked.
    assert_eq!(
        ui::state(&window).status,
        sources::removal_status("project:sources/lecture.mkv", 0),
        "{ITEM}: the removal is reported"
    );
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_page_draws_one_row_per_source(
) {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_ROW.load(Ordering::SeqCst),
        "{ITEM}: the row check never ran"
    );
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_press_on_a_row_is_reported(
) {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_PRESS.load(Ordering::SeqCst),
        "{ITEM}: the press check never ran"
    );
}

/// §4: "left to right on one line", the track menu before ⚠; `row_controls` is that order as data.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_controls_are_listed_left_to_right(
) {
    common::pin_private_cwd();
    let cam = row("cam_2026-08-08_19-55-15.mkv", true, 1);
    assert_eq!(
        sources::row_controls(&cam, 3),
        vec![
            Control::Name,
            Control::Tracks,
            Control::More,
            Control::Remove
        ],
        "{ITEM}: name tracks ⋯ 🗑"
    );
    let mic = row("mic.wav", false, 1);
    assert_eq!(
        sources::row_controls(&mic, 1),
        vec![
            Control::Name,
            Control::Warning,
            Control::More,
            Control::Remove
        ],
        "{ITEM}: name ⚠ ⋯ 🗑"
    );
}

/// A row that wrapped, or a control appended out of order, would render fine and be wrong here. The fixture's
/// row has one stream, so no track menu.
fn check_the_row_is_one_line_right_aligned(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();
    // present() alone does not allocate until an iteration runs; without this every bound reads 0.
    let context = glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }

    let row_w: gtk::ListBoxRow =
        widget(&window, "source-row-0").expect("the fixture's source is one row");
    let name: gtk::Label = widget(&window, "source-name-0").expect("the row shows its name");
    let more: gtk::MenuButton = widget(&window, "more-0").expect("every row has its ⋯");
    let remove: gtk::Button = widget(&window, "remove-0").expect("every row can leave the list");
    let warning = widget::<gtk::Image>(&window, "warning-0").expect("an unstamped name carries ⚠");

    let bounds = |w: &gtk::Widget| {
        let b = w.compute_bounds(&window).expect("the row is laid out");
        println!(
            "SOURCE ROW x={:.1} y={:.1} w={:.1} h={:.1}",
            b.x(),
            b.y(),
            b.width(),
            b.height()
        );
        b
    };
    let row_b = bounds(row_w.upcast_ref());
    let line: Vec<(&str, gtk::Widget)> = vec![
        ("name", name.clone().upcast()),
        ("warning", warning.upcast()),
        ("more", more.upcast()),
        ("remove", remove.upcast()),
    ];
    let mut previous_end = f32::MIN;
    let mut last_end = f32::MIN;
    for (what, w) in &line {
        let b = bounds(w);
        assert!(
            b.x() >= previous_end,
            "{ITEM}: {what} sits left of the control before it ({b:?})"
        );
        // One line: everything shares the row's vertical centre.
        let centre_delta = (b.y() + b.height() / 2.0 - (row_b.y() + row_b.height() / 2.0)).abs();
        assert!(
            centre_delta <= 6.0,
            "{ITEM}: {what} is {:.1} px off the row's centre — the row wrapped",
            centre_delta
        );
        previous_end = b.x() + b.width();
        last_end = previous_end;
    }
    assert!(
        row_b.height() <= 90.0,
        "{ITEM}: the row is {} px tall — more than one line",
        row_b.height()
    );
    let name_b = bounds(name.upcast_ref());
    assert!(
        name_b.width() > 60.0,
        "{ITEM}: the name only got {:.1} px, so it does not take the free width",
        name_b.width()
    );
    assert!(
        row_b.x() + row_b.width() - last_end <= 60.0,
        "{ITEM}: 🗑 ends {:.1} px short of the row's right edge — the controls follow the text, \
         not the row's end",
        row_b.x() + row_b.width() - last_end
    );
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_tooltips_are_on_the_widgets_the_spec_names(
) {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_TIPS.load(Ordering::SeqCst),
        "{ITEM}: the tooltip check never ran"
    );
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_controls_sit_on_one_line_in_order(
) {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_PLACEMENT.load(Ordering::SeqCst),
        "{ITEM}: the row-placement check never ran"
    );
}

#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_probe_reads_the_audio_streams_the_tool_reports(
) {
    common::pin_private_cwd();
    let file = Path::new("/tmp/cam.mkv");
    // ffprobe numbers from 0; the second names no channel count, which means mono.
    let answer = r#"{"streams": [
        {"index": 0, "channels": 2, "tags": {"title": "Camera mic"}},
        {"index": 1, "channels": 1}
    ]}"#;
    let tracks =
        naivepost::source_probe::streams_of(answer, file).expect("two streams are two tracks");
    assert_eq!(tracks.len(), 2, "{ITEM}: one entry per stream");
    assert_eq!(tracks[0].index, 1);
    assert_eq!(tracks[1].index, 2);
    assert_eq!(
        tracks[0].label(),
        "Track 1 \u{2014} Camera mic (stereo)",
        "{ITEM}: titled stereo row"
    );
    assert!(
        tracks[1].label().starts_with("Track 2 \u{2014} ") && tracks[1].label().ends_with("(mono)"),
        "{ITEM}: an untitled stream still says which one it is: {}",
        tracks[1].label()
    );

    // Never a silent single-track answer, which would hide a menu over audio nobody measured.
    let empty = match naivepost::source_probe::streams_of(r#"{"streams": []}"#, file) {
        Ok(found) => panic!("{ITEM}: no audio stream is a refusal, not a count of one: {found:?}"),
        Err(err) => err,
    };
    assert!(
        empty.contains("cam.mkv"),
        "the reason names the file: {empty}"
    );
    // The same answer carries the container's length; a header without one gives none.
    assert_eq!(
        naivepost::source_probe::seconds_of(r#"{"streams":[],"format":{"duration":"82.400000"}}"#),
        Some(82.4)
    );
    assert_eq!(
        naivepost::source_probe::seconds_of(r#"{"streams":[],"format":{"duration":"N/A"}}"#),
        None
    );
    assert_eq!(
        naivepost::source_probe::seconds_of(r#"{"streams":[]}"#),
        None
    );
    let broken = match naivepost::source_probe::streams_of("not json", file) {
        Ok(found) => panic!("{ITEM}: unparsable output is refused, not parsed: {found:?}"),
        Err(err) => err,
    };
    assert!(broken.contains("cam.mkv"), "and so does this one: {broken}");
}
