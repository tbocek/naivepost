//! §03-shell.md **§4 Sources list (lives on Prepare, specified here because the shell snapshots it)** —
//! the item's ledger id is
//! `sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it`,
//! which every test below carries.
//!
//! The reason the list is specified with the shell is that ▶ freezes these rows as the session a run
//! works through (F0.2 S3), so the checks care about what holds between two presses and across a load,
//! not only at load. `naivepost::sources` holds the rules; the page draws them (spec/00-principles.md §5).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::source_row as row;
use gtk4 as gtk;
use naivepost::project::Project;
use naivepost::sources::{self, Control};
use naivepost::ui;

/// The item's id, interpolated into every assertion message so a failure names the item.
const ITEM: &str =
    "sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it";

/// A camera recording with two voices, a separate mic, and a screen capture: three rows covering video,
/// audio and an untagged row. Every check takes its own copy so one rule cannot leak into the next.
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

/// §4's control set per row: 🎥 only for a file with frames, the track menu only once there are ≥ 2
/// audio streams to pick between, and always a narrator slot, a name and a way off the list.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_rows_show_footage_and_tracks_by_file_kind(
) {
    common::pin_private_cwd();
    let cam = &session().sources[0];
    assert_eq!(
        sources::row_controls(cam, 3),
        vec![
            Control::Footage,
            Control::Sound,
            Control::Clip,
            Control::Narrator,
            Control::Name,
            Control::Tracks,
            Control::Separate,
            Control::Remove,
        ],
        "{ITEM}: a multi-stream video gets §4's whole row"
    );
    assert_eq!(
        sources::row_controls(&session().sources[1], 1),
        vec![
            Control::Narrator,
            Control::Name,
            Control::Warning,
            Control::Separate,
            Control::Remove
        ],
        "{ITEM}: an audio file has no frames, so no footage control at all"
    );
    // A name with a stamp says where it starts, so there is nothing to warn about; the mic has no
    // stamp and carries §4's ⚠.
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

/// §4 dims the track button "while any track is out"; a dimmed menu over audio that is not there yet is
/// no menu, so `controls` drops it rather than offering a dead click.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_track_button_is_off_while_audio_is_out(
) {
    common::pin_private_cwd();
    let cam = &session().sources[0];
    assert!(sources::controls(cam, 3, false).contains(&Control::Tracks));
    assert!(
        !sources::controls(cam, 3, true).contains(&Control::Tracks),
        "{ITEM}: dimmed means not offered"
    );
    assert!(sources::tracks_dimmed(true) && !sources::tracks_dimmed(false));
}

/// §4's badge **5** is the file name: what the row is called, without turning into a path.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_row_is_named_by_its_file(
) {
    common::pin_private_cwd();
    // The name is the file, whole: a stamp is what §4 places the file by, and two files differing only
    // by extension are two files, so neither part is dropped.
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
    // The last part of a stored path whichever of the one path rule's spellings it uses (01 §2).
    assert_eq!(
        sources::row_name("project:sources/lecture.mkv"),
        "lecture.mkv"
    );
}

/// §4's 🎥 toggle refuses a file with no frames: only a video may be footage.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_footage_is_a_videos_to_give(
) {
    common::pin_private_cwd();
    let mut project = session();
    assert!(sources::toggle_footage(&mut project, 2, true));
    assert!(project.sources[2].footage);
    // Setting the same value again still reports a row that may be footage — the rule is about the
    // file's kind, not about whether anything moved.
    assert!(sources::toggle_footage(&mut project, 2, true));
    assert!(
        !sources::toggle_footage(&mut project, 1, true),
        "{ITEM}: the mic has no frames"
    );
    assert!(!project.sources[1].footage);
    assert!(
        !sources::toggle_footage(&mut project, 9, true),
        "{ITEM}: no such row"
    );
}

/// §4's 🎤 button walks the voices 1..N then none. Voices are shared (one person is usually every recording),
/// so a press never skips a number another row has and never moves that row.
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

    // Every voice taken elsewhere changes nothing: the press still goes to the next number.
    let mut held = Project {
        sources: (1..=4)
            .map(|slot| row(&format!("v{slot}.wav"), false, slot))
            .collect::<Vec<_>>(),
        ..Default::default()
    };
    assert_eq!(sources::cycle_narrator(&mut held, 0), 2);
    assert_eq!(held.sources[1].narrator, 2, "{ITEM}: shared, nobody moved");
}

/// A click is the person's own choice and stands: a row walked past 4 comes back to voice 1 (there is no
/// none), and no other row is handed anything.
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

/// §4's 🗑 takes the row off the list; rows below move up, an index off the end takes nothing, and the
/// file itself is left alone — which is why no assertion here needs a filesystem.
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
    // Voices are shared, so removing a row hands nothing on: the rows below keep the numbers they had.
    assert!(
        sources::remove(&mut project, 9).is_none(),
        "{ITEM}: no such row"
    );

    assert_eq!(
        sources::removal_status("project:sources/lecture.mkv", 0),
        "removed lecture.mkv -- 0 source(s) left"
    );
}

/// §4's clash rule: two rows of one base name would both be written into `inputs/<base>`, so ▶ refuses
/// until one is renamed. The status line is short, the log names both paths.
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

/// §4's ⚠ is a file whose name carries no timestamp: such a file starts where the session does.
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

/// §4's scissors are dead on a split product — that voice has already been taken off.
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
    // A name merely containing a suffix is not the product of one.
    for path in ["mic.wav", "split-voice.mkv"] {
        assert!(
            sources::separable(&row(path, false, 0)),
            "{ITEM}: `{path}` still has its voice"
        );
    }
}

/// §4's cleaning is not a refusal: a hand-edited project loads anyway and says what was changed. It
/// matters because ▶ snapshots whatever the list holds, so a contradiction has to be gone before a run
/// reads it. A list that loads clean keeps whatever the user left in slot 1.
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
    // The rows that meant something are untouched.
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

    // A clean list is not talked to, and an older file's 0 is voice 1 without a word: the person made no
    // mistake there.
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

/// §4's strings in the words the spec gives them (spec/03-shell.md §4).
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_strings_are_the_specs(
) {
    common::pin_private_cwd();
    assert_eq!(
        sources::LIST_TIP,
        "Every file here is transcribed, and placed on the session clock by the timestamp in its name"
    );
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
    // §4's key to a row's four symbols, and the rule about who carries it: the symbol controls end
    // their tooltip with it, while ⚠ — which explains one file, not the row — does not.
    assert_eq!(
        sources::ROW_KEY,
        "\n\nThe symbols on every row, in order:\n\
         \u{1f3a5} footage \u{2014} frames come out of it, and the cut is made of it\n\
         \u{1f508} sound \u{2014} a video's own sound is used; off, it hears the separate recording\n\
         \u{1f3a4} narrator \u{2014} which of the voices this is; 1 speaks the narration\n\
         \u{2702} split the voice off \u{2014} \u{25b6} separates it into the voice and the rest\n\
         \u{1f5d1} remove \u{2014} off this list; the file itself is left alone"
    );
    assert!(!sources::WARN_TIP.contains("The symbols on every row"));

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

/// One running GTK application for this binary: GTK's main loop may only be started by the thread that
/// runs it, so both widget checks happen in one `connect_activate`, each recording that it got there.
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
        check_the_sound_chooser(app);
        RAN_CHOOSER.store(true, Ordering::SeqCst);
        check_the_clip_switch(app);
        RAN_CLIP.store(true, Ordering::SeqCst);
    });
}

static RAN_CLIP: AtomicBool = AtomicBool::new(false);

/// §4 (new, 2026-11-22) 🎞: a video row marked a clip from elsewhere, in the session and on the status line.
fn check_the_clip_switch(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();
    naivepost::snapshot_sources::stage(&window);
    let drawn = naivepost::ui::source_rows_refresh::drawn_rows(&window);
    let video = (0..drawn)
        .find(|i| widget::<gtk::ToggleButton>(&window, &format!("clip-{i}")).is_some())
        .expect("a video row with a clip switch");
    let clip: gtk::ToggleButton = widget(&window, &format!("clip-{video}")).unwrap();
    assert!(
        !clip.is_active(),
        "{ITEM}: a recording of the session to begin with"
    );
    clip.emit_clicked();
    let session = naivepost::ui::window::session_handle();
    assert!(
        session.borrow().sources[video].clip,
        "{ITEM}: the row is a clip from elsewhere now"
    );
    assert!(
        session.borrow().sources[video].footage,
        "{ITEM}: and footage, its frames are taken"
    );
    let status = naivepost::ui::window::find_status(window.upcast_ref())
        .map(|label| label.text().to_string())
        .unwrap_or_default();
    assert!(status.contains("a clip from elsewhere"), "{ITEM}: {status}");
    window.close();
}

/// §4 (new) 🎞 by the rules: only a video can be a clip, marking one marks it footage, a header sets the group, and a
/// clip's name owes no time stamp.
#[test]
fn sec_03_shell_4_a_video_can_be_marked_a_clip_from_elsewhere() {
    common::pin_private_cwd();
    let mut project = Project {
        sources: vec![row("demo.mp4", false, 1), row("card/mic.wav", false, 0)],
        ..Default::default()
    };
    project.sources[0].group = "extras".into();
    project.sources[1].group = "extras".into();
    assert!(
        sources::row_controls(&project.sources[0], 1).contains(&Control::Warning),
        "no stamp in the name"
    );
    assert!(sources::set_clip(&mut project, 0, true));
    assert!(project.sources[0].clip && project.sources[0].footage);
    assert!(
        !sources::row_controls(&project.sources[0], 1).contains(&Control::Warning),
        "a clip owes no time"
    );
    assert!(
        !sources::set_clip(&mut project, 1, true),
        "a sound recording is no clip"
    );
    assert!(!sources::row_controls(&project.sources[1], 1).contains(&Control::Clip));
    assert_eq!(
        sources::group_set_clip(&mut project, "extras", false),
        1,
        "the header sets the group's one video"
    );
    assert!(!project.sources[0].clip);
}

static RAN_ROW: AtomicBool = AtomicBool::new(false);
static RAN_PRESS: AtomicBool = AtomicBool::new(false);
static RAN_PLACEMENT: AtomicBool = AtomicBool::new(false);
static RAN_TIPS: AtomicBool = AtomicBool::new(false);
static RAN_FREQ: AtomicBool = AtomicBool::new(false);
static RAN_SHOT: AtomicBool = AtomicBool::new(false);
static RAN_CHOOSER: AtomicBool = AtomicBool::new(false);

/// §4 (new) the sound chooser: beside a video's sound button once that is off, a tick per sound recording of
/// the list; a tick links the video to that recording in the session and the chooser's face names it.
fn check_the_sound_chooser(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();
    naivepost::snapshot_sources::stage(&window);
    let drawn = naivepost::ui::source_rows_refresh::drawn_rows(&window);
    let video = (0..drawn)
        .find(|i| widget::<gtk::ToggleButton>(&window, &format!("sound-{i}")).is_some())
        .expect("a video row with a sound button");
    let chooser: gtk::MenuButton =
        widget(&window, &format!("sound-from-{video}")).expect("the chooser is on the video's row");
    assert!(
        !chooser.is_visible(),
        "{ITEM}: hidden while the video's own sound is used"
    );
    let sound: gtk::ToggleButton = widget(&window, &format!("sound-{video}")).unwrap();
    sound.emit_clicked();
    assert!(
        chooser.is_visible(),
        "{ITEM}: shown once the video's own sound is off"
    );
    assert_eq!(
        chooser.label().as_deref(),
        Some("auto"),
        "nothing ticked yet"
    );

    let session = naivepost::ui::window::session_handle();
    let recording = sources::sound_recordings(&session.borrow())
        .first()
        .cloned()
        .expect("the staged day has a sound recording");
    let popover = chooser.popover().expect("the chooser opens a list");
    let list = popover
        .child()
        .and_downcast::<gtk::Box>()
        .expect("a list of ticks");
    let mut tick = list.first_child();
    let mut pressed = false;
    while let Some(each) = tick {
        if each.widget_name() == format!("sound-from-{video}-{recording}") {
            each.downcast_ref::<gtk::CheckButton>()
                .expect("a tick")
                .set_active(true);
            pressed = true;
        }
        tick = each.next_sibling();
    }
    assert!(pressed, "{ITEM}: a tick named after {recording}");
    assert_eq!(
        session.borrow().sources[video].sound_from,
        vec![recording.clone()]
    );
    assert_eq!(chooser.label().as_deref(), Some(recording.as_str()));
    let status = naivepost::ui::window::find_status(window.upcast_ref())
        .map(|label| label.text().to_string())
        .unwrap_or_default();
    assert!(
        status.ends_with(&format!(": it hears {recording}")),
        "{ITEM}: the status says what the video hears now: {status}"
    );
    window.close();
}

/// §4's own picture (`spec/img/03-sources.png`) is a lecture day, and the shipped fixture holds ONE source,
/// so the shot stages its own session — through `snapshot_sources::stage`, which the `--snapshot 03-sources`
/// arm calls, i.e. program code, not a test-only builder. This asserts that staging really puts every row and
/// each of §4's controls on the page: the point is the wire from the stager to the row painter, so a shot that
/// silently drew two rows again fails here rather than in a screenshot nobody compares.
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
    // Badge **3** 🎥 belongs to a video row and to NO audio row: `mic-lav.wav` is in the staged set, so some
    // index must have no footage toggle at all ("only a video may be footage").
    assert!(
        widget::<gtk::ToggleButton>(&window, "footage-0").is_some(),
        "{ITEM}: the first staged row is a video and owes its footage toggle"
    );
    let audio_row = (0..drawn)
        .find(|i| widget::<gtk::ToggleButton>(&window, &format!("footage-{i}")).is_none());
    assert!(
        audio_row.is_some(),
        "{ITEM}: every staged row claims to have frames"
    );

    // Badge **4**: slot 1 sits on the newest take, and the face is the mic beside the slot number.
    let narrator: gtk::Button =
        widget(&window, "narrator-0").expect("every row has its narrator button");
    assert_eq!(
        narrator_slot_face(&window, 0).as_deref(),
        Some("1"),
        "{ITEM}: slot 1 is on the first staged row"
    );
    // Its tip is its own slot's from the first paint, not the generic one (2026-11-21: generic until a press).
    assert!(
        narrator
            .tooltip_text()
            .is_some_and(|tip| tip.starts_with(&naivepost::sources::slot_tip(1))),
        "{ITEM}: the tip says this row's voice: {:?}",
        narrator.tooltip_text()
    );
    // …and §4's face is BOTH parts: a microphone so the button says what it is for (a bare digit read as a
    // row index), and the emphasis class that marks slot 1 as the voice the narration is spoken in.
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
    // Voice 1 is drawn like every other number: it is where every recording starts, so a highlight would
    // mark nothing (the first rewrite drew it bold in the accent colour).
    assert!(
        !narrator.has_css_class("narrator-one") && !narrator.has_css_class("suggested-action"),
        "{ITEM}: voice 1 wears no emphasis"
    );
    // A click keeps the face: the number changes, the microphone stays. The first port set the button's label
    // on a click, which replaced the microphone and its number with a bare number.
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

    // The ⚠ badge, which comes from the FILE's name: one staged name carries no timestamp.
    let warned =
        (0..drawn).any(|i| widget::<gtk::Image>(&window, &format!("warning-{i}")).is_some());
    assert!(
        warned,
        "{ITEM}: no staged name lacked a timestamp, so ⚠ never appeared"
    );

    // And the names are the stamped day the picture shows, not paths.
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
fn sec_03_shell_4_the_sound_chooser_is_on_the_row() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_CHOOSER.load(Ordering::SeqCst),
        "{ITEM}: the sound chooser check never ran"
    );
    assert!(
        RAN_CLIP.load(Ordering::SeqCst),
        "{ITEM}: the clip switch check never ran"
    );
}

/// The controls §4 drops in the rewrite stay dropped. Badge **8**'s Freq (the dropdown and its `—`/`+`) went
/// with the text gate (F1.6 S6), which decides which frames describe sees.
fn check_the_dropped_controls(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();
    // The two controls §4 drops in the rewrite stay dropped: badge **9** frame size ("frames are stored
    // at the video's own size and scaled for the model") and badge **11** Style ("the policy sets it from
    // the User Context"). The picture still shows both because it is a screenshot of the prototype; the
    // text says gone, so their absence is asserted here rather than left to be read off an image.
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

/// §4's tooltips, read off the widgets that carry them. A tooltip is invisible in a screenshot and only
/// exists once it is ATTACHED, so this asserts the property on the real widget rather than on the
/// constant (`…_the_strings_are_the_specs` already pins the wording itself).
fn check_the_tooltips_are_on_the_widgets(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();

    let tip_of = |name: &str| -> Option<String> {
        widget::<gtk::Widget>(&window, name).and_then(|w| w.tooltip_text().map(|t| t.to_string()))
    };

    // **1** Add source files… — §4 gives both its label and its tooltip.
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

    // **2** copy into project — gone: every added file is copied in, and badge 1's tooltip says where.
    assert!(
        widget::<gtk::CheckButton>(&window, "copy-into-project").is_none(),
        "{ITEM}: there is no copy tick"
    );
    assert!(
        sources::ADD_TIP.contains("sources/"),
        "{ITEM}: badge 1 names where the copy goes"
    );

    // The list itself (§4's own tooltip), pinned on the widget now.
    assert_eq!(
        tip_of("sources-list").as_deref(),
        Some(sources::LIST_TIP),
        "{ITEM}: the list says what happens to every file in it"
    );

    // The four symbol controls end their tooltip with the row's four-line legend; the track button and ⚠
    // do not (\"§4 says so outright\").
    for name in ["footage-0", "narrator-0", "separate-0", "remove-0"] {
        let tip = tip_of(name).unwrap_or_else(|| panic!("{ITEM}: {name} has no tooltip"));
        assert!(
            tip.ends_with(sources::ROW_KEY),
            "{ITEM}: {name}'s tooltip must end with the four-symbol legend: {tip}"
        );
    }
    // `lecture.mkv` carries no timestamp, so the fixture's row shows the warning -- and its tooltip
    // explains renaming or dragging into place, without the legend.
    let warn = tip_of("warning-0").expect("{ITEM}: an unstamped name gets its warning");
    assert_eq!(
        warn,
        sources::WARN_TIP,
        "{ITEM}: the warning explains itself"
    );
    assert!(
        !warn.contains("The symbols on every row"),
        "{ITEM}: the warning does not carry the legend: {warn}"
    );
    window.close();
}

/// The widget the page named `name`. `naivepost::ui` exports one accessor for §4's list, in the same
/// shape as every other widget on the window (`rescan_button`, `play_button`, …) — see
/// [`ui::find_source_widget`].
fn widget<T: IsA<gtk::Widget>>(window: &adw::ApplicationWindow, name: &str) -> Option<T> {
    ui::find_source_widget(window, name)?.downcast().ok()
}

/// The slot number the narrator button's face shows. A `gtk::Button` carrying a child box has no `label()`
/// of its own (§4's face is the 🎤 icon beside the number), so the number is read off that box's label.
fn narrator_slot_face(window: &adw::ApplicationWindow, index: usize) -> Option<String> {
    widget::<gtk::Label>(window, &format!("narrator-face-{index}"))
        .map(|label| label.text().to_string())
}

fn fixture() -> Project {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo.naivepost");
    naivepost::project::load(&dir).expect("the fixture loads")
}

/// §4's list on the page: one row for the fixture's one source, named for its file, with the footage
/// control that file's kind earns — and nothing said until something is pressed.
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
        widget::<gtk::ToggleButton>(&window, "footage-0").is_some(),
        "{ITEM}: a video row has its footage toggle"
    );
    assert_eq!(
        ui::state(&window).status,
        "",
        "{ITEM}: drawing the list says nothing"
    );
}

/// A press on a row goes through §4's rules and reports there — the widget decides nothing.
fn check_a_press(app: &adw::Application) {
    let window = ui::build_window(app, &fixture(), "Prepare");
    window.present();

    let remove: gtk::Button = widget(&window, "remove-0").expect("every row can leave the list");
    remove.emit_clicked();
    // A removed row leaves its widgets behind — the page draws the list once and F0.9's live project
    // state is what will redraw it — so this asserts only what §4 promises at a press: which file left
    // the session, and that nothing is left in it.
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

/// §4's track menu is built from a count of the FILE's audio streams, and that count comes from the real
/// ffprobe. The tool leg is the caller's argument -- `source_probe::run_ffprobe` in the program, this
/// closure here -- so the parse is exercised on the JSON ffprobe actually answers with, without any test
/// starting a binary.
/// §4's row is drawn in the order its controls are LISTED — "left to right on one line", with the
/// track menu before ⚠. `row_controls` is that order as data; the widget test below measures it off a
/// real window.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_controls_are_listed_left_to_right(
) {
    common::pin_private_cwd();
    // A stamped multi-stream video: frames, streams to choose between, nothing to warn about.
    let cam = row("cam_2026-08-08_19-55-15.mkv", true, 1);
    assert_eq!(
        sources::row_controls(&cam, 3),
        vec![
            Control::Footage,
            Control::Sound,
            Control::Clip,
            Control::Narrator,
            Control::Name,
            Control::Tracks,
            Control::Separate,
            Control::Remove
        ],
        "{ITEM}: 🎥 🔈 🎞 🎤 name tracks 🗣 🗑"
    );
    // An unstamped single-stream audio file: no frames, nothing to choose, so no 🎥 and no menu.
    let mic = row("mic.wav", false, 1);
    assert_eq!(
        sources::row_controls(&mic, 1),
        vec![
            Control::Narrator,
            Control::Name,
            Control::Warning,
            Control::Separate,
            Control::Remove
        ],
        "{ITEM}: 🎤 name ⚠ 🗣 🗑"
    );
}

/// §4's geometry, measured: the controls sit on ONE line, in §4's left-to-right order, and the file
/// name takes the free width so what follows it ends at the row's right edge. A row that wrapped, or
/// where a control was appended out of order, would render fine and be wrong here — the same reason
/// `sec_05_cut_1_screen_layout.rs` reads numbers instead of looking at a picture.
///
/// The fixture's row is an unstamped video with one stream, so it carries 🎥 but no track menu (a menu
/// needs a real ≥ 2-stream file for ffprobe): the order assertion covers the controls that appear.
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
    let narrator: gtk::Button =
        widget(&window, "narrator-0").expect("every row has its narrator button");
    let separate: gtk::ToggleButton =
        widget(&window, "separate-0").expect("every row can split the voice");
    let remove: gtk::Button = widget(&window, "remove-0").expect("every row can leave the list");
    // §4 gives this file 🎥 (a video) and ⚠ (no timestamp in `lecture.mkv`).
    let footage: gtk::ToggleButton =
        widget(&window, "footage-0").expect("a video row has its footage toggle");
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
    // Left to right exactly as §4 lists them: 🎥 🎤 name ⚠ 🗣 🗑.
    let line: Vec<(&str, gtk::Widget)> = vec![
        ("footage", footage.upcast()),
        ("narrator", narrator.upcast()),
        ("name", name.clone().upcast()),
        ("warning", warning.upcast()),
        ("separate", separate.upcast()),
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
        // ONE LINE: everything shares the row's vertical centre, so nothing wrapped onto a second.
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
    // The name takes the free width, so the controls after it are pushed to the row's right end.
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
    // Two streams: ffprobe numbers them from 0, one carries a title tag, the other has none; the second
    // names no channel count at all, which means mono.
    let answer = r#"{"streams": [
        {"index": 0, "channels": 2, "tags": {"title": "Camera mic"}},
        {"index": 1, "channels": 1}
    ]}"#;
    let tracks =
        naivepost::source_probe::streams_of(answer, file).expect("two streams are two tracks");
    assert_eq!(tracks.len(), 2, "{ITEM}: one entry per stream");
    // 1-based for the popover, whatever ffprobe numbered them as.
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

    // A probe that finds no audio, or fails outright, is an error naming the file -- never a silent
    // single-track answer, which would hide a menu over audio nobody measured.
    let empty = match naivepost::source_probe::streams_of(r#"{"streams": []}"#, file) {
        Ok(found) => panic!("{ITEM}: no audio stream is a refusal, not a count of one: {found:?}"),
        Err(err) => err,
    };
    assert!(
        empty.contains("cam.mkv"),
        "the reason names the file: {empty}"
    );
    let broken = match naivepost::source_probe::streams_of("not json", file) {
        Ok(found) => panic!("{ITEM}: unparsable output is refused, not parsed: {found:?}"),
        Err(err) => err,
    };
    assert!(broken.contains("cam.mkv"), "and so does this one: {broken}");
}

/// §4 (new) the sound chooser's rules: only a video is linked, only to a sound recording of the list; the face
/// and the status say what it hears; a recording that leaves the list leaves the links; written only when set.
#[test]
fn sec_03_shell_4_the_sound_chooser_links_a_video_to_recordings() {
    common::pin_private_cwd();
    let mut project = naivepost::project::Project {
        sources: vec![
            row("cam.mkv", true, 1),
            row("mic1.flac", false, 1),
            row("mic2.flac", false, 2),
        ],
        ..Default::default()
    };
    assert_eq!(sources::sound_recordings(&project), ["mic1", "mic2"]);
    assert_eq!(
        sources::sound_from_face(&project.sources[0].sound_from),
        "auto"
    );
    assert!(sources::set_sound_link(&mut project, 0, "mic1", true));
    assert_eq!(
        sources::sound_from_face(&project.sources[0].sound_from),
        "mic1"
    );
    assert!(sources::set_sound_link(&mut project, 0, "mic2", true));
    assert!(
        sources::set_sound_link(&mut project, 0, "mic2", true),
        "a second tick is no second link"
    );
    assert_eq!(project.sources[0].sound_from, ["mic1", "mic2"]);
    assert_eq!(
        sources::sound_from_face(&project.sources[0].sound_from),
        "2 recordings"
    );
    assert_eq!(
        sources::sound_from_status("cam", &project.sources[0].sound_from),
        "cam: it hears the mix of mic1 and mic2"
    );
    assert!(
        !sources::set_sound_link(&mut project, 0, "cam", true),
        "not to a video"
    );
    assert!(
        !sources::set_sound_link(&mut project, 0, "nobody", true),
        "not to a row that is not there"
    );
    assert!(
        !sources::set_sound_link(&mut project, 1, "mic2", true),
        "a sound recording is linked to nothing"
    );
    let written = serde_json::to_string(&project.sources[0]).unwrap();
    assert!(
        written.contains("\"sound_from\":[\"mic1\",\"mic2\"]"),
        "{written}"
    );
    assert!(!serde_json::to_string(&project.sources[1])
        .unwrap()
        .contains("sound_from"));
    sources::remove(&mut project, 1);
    assert_eq!(
        project.sources[0].sound_from,
        ["mic2"],
        "the row that left is in no link"
    );
    assert!(sources::set_sound_link(&mut project, 0, "mic2", false));
    assert!(project.sources[0].sound_from.is_empty());
}

/// §4 (new) the sound button: only on a video, pressed in on a row made by hand (adding beside a recording
/// starts it on auto, add_sources.rs), and its press reaches the session.
#[test]
fn sec_03_shell_4_the_sound_button_is_a_videos_and_stores_its_state() {
    common::pin_private_cwd();
    let mut project = naivepost::project::Project {
        sources: vec![row("cam.mkv", true, 1), row("mic.flac", false, 1)],
        ..Default::default()
    };
    assert!(sources::row_controls(&project.sources[0], 1).contains(&Control::Sound));
    assert!(
        !sources::row_controls(&project.sources[1], 1).contains(&Control::Sound),
        "a sound recording with its sound off would be a row that is nothing"
    );
    assert!(
        !project.sources[0].sound_off,
        "a video's own sound is used until someone says otherwise"
    );
    assert!(sources::set_own_sound(&mut project, 0, false));
    assert!(project.sources[0].sound_off);
    assert!(
        !sources::set_own_sound(&mut project, 1, false),
        "refused on a sound recording"
    );
    assert!(!project.sources[1].sound_off);
    // Written only when set: an older project file reads and writes as it did.
    let off = serde_json::to_string(&project.sources[0]).unwrap();
    assert!(off.contains("\"sound_off\":true"), "{off}");
    let on = serde_json::to_string(&project.sources[1]).unwrap();
    assert!(!on.contains("sound_off"), "{on}");
}
