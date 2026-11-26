//! F4.4 over a socket and a real child process: a row's ▶ puts its take on a voice player at the render's level over
//! the cut's picture from the lead-in (07 S3), and a take already on disk replays with no second audio.cpp call
//! (B.2). The players are a recording shell script set through `P.eng.voicePlayer` / `P.eng.picturePlayer`.
//! One scenario per binary.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::layout::Tree;
use naivepost::narration::Entry;
use naivepost::project::{Project, Source};
use naivepost::settings::{self, Conf};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{hold_last_window, narrate_button, release_last_window, settle, status_text};

use crate::suite::speak_tts_wire_harness as harness;
use harness::{fake_audio, Script};

/// The one footage row's stem; `footage_path` cues a picture only when the path is a file.
static PROJECT_SOURCE: &str = "take.mp4";

/// Saved in `naivepost.json`, read back by `narrate_preview_leg::game_volume_for`.
static GAME_VOLUME: f64 = 0.4;

fn entry() -> Entry {
    Entry {
        s: 0.0,
        e: 20.0,
        at: 5.0,
        text: "The chain moved to proof of stake.".into(),
        emotion: "angry=1".into(),
        pos: String::new(),
        roll: 0,
    }
}

/// `at - P.eng.narrationRunInSeconds`, floored at the previous line's end (0 here).
fn lead_in() -> f64 {
    (entry().at - naivepost::narrate_screen::AUDITION_LEAD_SECONDS).max(0.0)
}

/// One argv value read under either spelling: `--volume=<g>` in the word, `-s <t>` in the word after it.
fn arg_of(line: &str, key: &str) -> f64 {
    let long = key.to_string();
    let short = match key {
        "start=" => "-s",
        "gain=" => "--volume=",
        other => other,
    };
    let words: Vec<&str> = line.split_whitespace().collect();
    let found = words.iter().find(|arg| arg.starts_with(&long)).map(|arg| {
        let rest = arg.trim_start_matches(&long).to_string();
        if rest.is_empty() || rest.replace('.', "").parse::<f64>().is_err() {
            let next = words
                .iter()
                .position(|w| *w == *arg)
                .and_then(|at| words.get(at + 1));
            next.unwrap_or(arg).to_string()
        } else {
            rest
        }
    });
    let value = found.or_else(|| {
        if short.ends_with('=') {
            return words
                .iter()
                .find(|w| w.starts_with(short))
                .map(|w| w.trim_start_matches(short).to_string());
        }
        words
            .iter()
            .position(|w| *w == short)
            .and_then(|at| words.get(at + 1))
            .map(|held| held.to_string())
    });
    let value = value.unwrap_or_else(|| panic!("the player call carries its {key}: {line}"));
    value
        .parse::<f64>()
        .unwrap_or_else(|why| panic!("{key} parses as a number in {line}: {why}"))
}

/// Filled once by `run_round`, which asserts its waits itself: a panic cannot unwind through libgio's activate.
struct Stage {
    status_after_first: String,
    speech_after_first: usize,
    speech_after_second: usize,
    take: PathBuf,
    bytes_after_first: Vec<u8>,
    bytes_after_second: Vec<u8>,
    voice_first: Vec<String>,
    picture_first: Vec<String>,
    voice_second: Vec<String>,
}

static STAGE: OnceLock<Stage> = OnceLock::new();
static RAN_FIRST: AtomicBool = AtomicBool::new(false);
static RAN_SECOND: AtomicBool = AtomicBool::new(false);

fn session_tree() -> Tree {
    let dir = naivepost::startup::session_dir(&std::env::current_dir().unwrap());
    Tree::new(&dir).expect("the seeded session folder ends in .naivepost")
}

/// A real child that logs the argv it was handed and exits, so no player outlives the test.
fn write_recorder(root: &Path, tag: &str, log: &Path) -> PathBuf {
    let script = root.join(tag);
    common::write_script(
        &script,
        format!(
            "#!/bin/sh\necho \"{tag} $*\" >> {}\nexit 0\n",
            log.display()
        ),
    )
    .expect("the recorder script is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
            .expect("the recorder is executable");
    }
    script
}

fn tagged(log: &Path, tag: &str) -> Vec<String> {
    let prefix = format!("{tag} ");
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with(&prefix))
        .map(str::to_string)
        .collect()
}

fn new_lines(lines: &[String], before: usize) -> Vec<String> {
    lines.iter().skip(before).cloned().collect()
}

fn last_of(lines: &[String]) -> Vec<String> {
    lines.last().cloned().into_iter().collect()
}

/// Bounded poll for new `tag` lines: the child writes its line a moment after the spawn.
fn poll_for_new(log: &Path, tag: &str, before: usize) -> Vec<String> {
    for _ in 0..1000 {
        let fresh = new_lines(&tagged(log, tag), before);
        if !fresh.is_empty() {
            return fresh;
        }
        settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!(
        "no new {tag} player call reached the recorder; log holds {:?}",
        std::fs::read_to_string(log).unwrap_or_default()
    )
}

fn run_round(app: &adw::Application) {
    let root = std::env::temp_dir().join(format!("np-f44-audition-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("config")).expect("config root");
    std::fs::create_dir_all(root.join("data")).expect("data root");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }

    // The player seam, set before anything can spawn: both programs are the recorder.
    let log = root.join("players.log");
    let voice_program = write_recorder(&root, "voice", &log);
    let picture_program = write_recorder(&root, "picture", &log);
    unsafe {
        std::env::set_var("NAIVEPOST_VOICE_PLAYER", &voice_program);
        std::env::set_var("NAIVEPOST_PICTURE_PLAYER", &picture_program);
    }

    let audio = fake_audio(Script::healthy());
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = Conf::default();
    conf.audio_server = audio.url();
    settings::save(&paths, &conf).expect("the fake address is what the Settings now say");

    let tree = session_tree();
    let mut project = Project {
        policy: naivepost::project::Policy {
            language: naivepost::project::Field {
                value: "pl".to_string(),
                origin: Default::default(),
                because: None,
            },
            ..Default::default()
        },
        ..Default::default()
    };
    project.produce.game_volume = GAME_VOLUME;
    project.sources.push(Source {
        path: PROJECT_SOURCE.into(),
        footage: true,
        ..Default::default()
    });
    naivepost::project::save(&project, tree.dir()).expect("naivepost.json written");
    let cut = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 20.0,
            dur: 20.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    naivepost::cut::save(&cut, &tree).expect("cut.json written");
    // F4.6's reference on disk (S1 passes) and NOTHING under narrate/tts/, so the first press synthesizes.
    let reference = tree.voice_ref_wav();
    std::fs::create_dir_all(reference.parent().expect("narrate/ has a parent"))
        .expect("narrate/ made");
    std::fs::write(&reference, b"RIFF fake voice reference").expect("reference written");
    // The bed is cued only if the footage row's file exists, so the stub goes to the row's own path.
    std::fs::create_dir_all(
        std::path::Path::new(PROJECT_SOURCE)
            .parent()
            .expect("the source row names a folder to write it in"),
    )
    .ok();
    std::fs::write(PROJECT_SOURCE, b"stub footage").expect("the bed's footage is on disk");

    let entry = entry();
    // The take the PROGRAM files it under: the weighted tag becomes the 8-float vector name (§4).
    let expected =
        naivepost::narrate_tts::take_path(&tree, &naivepost::narration::key_for(&entry, Some("")));

    release_last_window();
    let window = ui::build_window(app, &project, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    ui::set_state(ui::NarrateState {
        entries: vec![entry.clone()],
        segs: cut.segs.clone(),
        takes: vec![],
        voice: String::new(),
        pitch: 0.0,
        session: entry.at,
        cut_at: entry.at,
        length: 20.0,
        clips: 1,
        unwritten: 0,
        off_cut: 0,
        has_cut: true,
        has_timeline: true,
        narrators: 1,
        voice_files: vec!["warm.wav".into()],
        recording_covers_clip: true,
        playing: false,
        started: false,
        busy: false,
        sample_busy: false,
        covered_spans: vec![],
        language: "pl".to_string(),
    });
    ui::refresh(&window);
    settle();

    let button = narrate_button(&window, "line-speak-0");

    // First press: no take on disk, so S4 speaks it and the press plays it.
    let voices_before_first = tagged(&log, "voice").len();
    let pictures_before_first = tagged(&log, "picture").len();
    button.emit_by_name::<()>("clicked", &[]);
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    settle();
    let status_after_first = status_text(&window);
    let bytes_after_first = std::fs::read(&expected).expect("the first press filed the take");
    let speech_after_first = audio
        .rest()
        .iter()
        .filter(|seen| seen.path == "/v1/audio/speech")
        .count();
    // Both players are counted against the log before the click, so another flow's spawn cannot satisfy it.
    let voice_first = last_of(&poll_for_new(&log, "voice", voices_before_first));
    let picture_first = last_of(&poll_for_new(&log, "picture", pictures_before_first));
    assert!(
        !voice_first.is_empty() && !picture_first.is_empty(),
        "the first press put the take on a voice player over the cut's own picture: {:?}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    RAN_FIRST.store(true, Ordering::SeqCst);

    // Second press: the take is on disk, nothing is re-spoken, the wav still plays.
    let voices_before_second = tagged(&log, "voice").len();
    button.emit_by_name::<()>("clicked", &[]);
    settle();
    let voice_second = poll_for_new(&log, "voice", voices_before_second);
    assert!(
        !voice_second.is_empty(),
        "the warm press never put the take back on a player: {:?}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    let speech_after_second = speech_after_first
        + audio
            .rest()
            .iter()
            .filter(|seen| seen.path == "/v1/audio/speech")
            .count();
    let bytes_after_second = std::fs::read(&expected).expect("the take is still readable");
    RAN_SECOND.store(true, Ordering::SeqCst);

    let _ = STAGE.set(Stage {
        status_after_first,
        speech_after_first,
        speech_after_second,
        take: expected.clone(),
        bytes_after_first,
        bytes_after_second,
        voice_first,
        voice_second: tagged(&log, "voice"),
        picture_first,
    });
    window.close();
    settle();
}

/// Both `#[test]`s drive one scenario and `call_once` releases the loser early, so each waits on its own flag.
fn scenario_running() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(drive_app);
}

fn wait_for(flag: &AtomicBool, why: &str) {
    for _ in 0..4000 {
        if flag.load(Ordering::SeqCst) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    panic!("{why}");
}

/// S4 + the audition: the take on a real voice player at the ducked level, over the picture cued at the lead-in.
#[test]
fn f4_4_s4_the_auditioned_take_reaches_a_real_player() {
    scenario_running();
    wait_for(&RAN_FIRST, "the first-press block never ran");
    let stage = STAGE.get().expect("the scenario staged its facts");
    let take_name = stage
        .take
        .file_name()
        .expect("the take has a file name")
        .to_string_lossy()
        .into_owned();

    assert!(
        stage.status_after_first.starts_with("spoken"),
        "the row's ▶ reported the take, not a refusal: {}",
        stage.status_after_first
    );
    assert_eq!(
        stage.speech_after_first, 1,
        "the first press really asked the speech endpoint once"
    );
    assert!(
        stage.take.is_file(),
        "the take landed at {}",
        stage.take.display()
    );

    let voice = stage
        .voice_first
        .iter()
        .find(|line| line.contains(&take_name))
        .unwrap_or_else(|| {
            panic!(
                "the take {take_name} never reached a voice player: {:?}",
                stage.voice_first
            )
        });
    // S3: the take plays in full, as the render mixes it; the game volume is the bed's (§08 F5.2).
    let wanted = naivepost::narrate_preview_leg::voice_gain(GAME_VOLUME);
    let got = arg_of(voice, "gain=");
    assert!(
        (got - wanted).abs() < 5e-4,
        "the take plays at {wanted:.3}, as the render mixes it; the player was asked for {got:.3}: {voice}"
    );
    assert!(
        (arg_of(voice, "start=") - 0.0).abs() < 5e-4,
        "an auditioned take plays from its first word, not mid-wav: {voice}"
    );

    let picture = stage
        .picture_first
        .first()
        .expect("the cut's own picture player was spawned too");
    let start = arg_of(picture, "start=");
    assert!(
        (start - lead_in()).abs() < 5e-4,
        "the audition carried on down the cut from its lead-in {:.3}, not {start:.3}: {picture}",
        lead_in()
    );
}

/// The warm half: a take already on disk replays and spends nothing on audio.cpp (B.2).
#[test]
fn f4_4_s4_a_take_already_on_disk_is_auditioned_without_a_second_call() {
    scenario_running();
    wait_for(&RAN_SECOND, "the second-press block never ran");
    let stage = STAGE.get().expect("the scenario staged its facts");
    let take_name = stage
        .take
        .file_name()
        .expect("the take has a file name")
        .to_string_lossy()
        .into_owned();

    assert_eq!(
        stage.speech_after_second, stage.speech_after_first,
        "the second press dialled /v1/audio/speech again: {} calls after one press, {} after two",
        stage.speech_after_first, stage.speech_after_second
    );
    assert_eq!(
        stage.bytes_after_first, stage.bytes_after_second,
        "the replay wrote nothing to the take"
    );
    let on_take: Vec<&String> = stage
        .voice_second
        .iter()
        .filter(|line| line.contains(&take_name))
        .collect();
    assert_eq!(
        on_take.len(),
        2,
        "both presses handed the SAME take to a player: {:?}",
        stage.voice_second
    );
}

/// Our own argv: handing cargo-test's flags to libgio aborts before `activate` runs.
fn drive_app() {
    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(run_round);
    app.run_with_args(&["naivepost"]);
}
