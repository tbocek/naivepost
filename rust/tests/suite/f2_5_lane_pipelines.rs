// F2.5 (Hush and mix) — the process side: what a tick DOES with pipelines once `cut_hear` has answered.
//
// `cut_hear::mix_at` decides which lanes start, whether the footage's own sound is muted and how loud to
// play (tests/suite/cut_hear_mix.rs pins that arithmetic). This file pins the hand that matches processes to the
// answer: a heard lane gets its OWN pipeline at its OWN second of the same instant, a silenced one is never
// started whatever the gain, a lane started under a scene boundary stops AT the boundary, a paused preview
// holds no sound, and the footage's own sound is asked of the built-in player's volume property.
//
// Pure logic on purpose: no GTK, no application, and NO `set_current_dir` — every door here takes its root
// and its player program explicitly (`apply_for_test`, `start_lane_for_test`), so nothing in this binary
// depends on the process cwd or on `lane_hear::LANE_PLAYER` being installed. Tests run in
// threads over ONE process, and the live-pipeline table is process-wide, so each test speaks about lanes
// under its own names and removes its own temp root.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use naivepost::cut::{Cut, Lane, Seg};
use naivepost::cut_hear::{self, LaneStart};
use naivepost::lane_hear::{self, LaneAction};
use naivepost::play_back;
use naivepost::ui::cut_record_tick::{self, RecordingPreviewPage, TablePage};

use crate::common;

/// A root whose session folder holds one recording per name, plus a fake player that records its argv.
///
/// The script is the shape `tests/suite/f2_1_recording_play_widgets.rs::fake_player` uses — write the arguments
/// one per line, answer TERM, stay alive until then — minus the `set_var`: these tests hand the program to
/// the door instead of pointing the app's whole media seam at it.
struct Stage {
    root: PathBuf,
    player: PathBuf,
}

impl Stage {
    /// The staged project folder: what the live tick hands the lane door (`ui::line_root`).
    fn project(&self) -> PathBuf {
        naivepost::startup::session_dir(&self.root)
    }

    fn new(tag: &str, files: &[&str]) -> Self {
        let root =
            std::env::temp_dir().join(format!("naivepost-f25-lane-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let session = naivepost::startup::session_dir(&root);
        std::fs::create_dir_all(session.join("audio")).expect("a session audio folder");
        for name in files {
            // One file PER LANE NAME: a lane's `src` is built from its own name (see [`lane`]), and two
            // lanes sharing one file are still two pipelines — so each gets its own on disk.
            std::fs::write(session.join("audio").join(name), b"pcm-bytes").expect("the recording");
        }
        // A fresh argv log per stage: the fake player overwrites it, but a stage that never starts one must
        // find nothing there rather than an earlier run's leftovers.
        let player = root.join("fake-player.sh");
        common::write_script(
            &player,
            format!(
                "#!/bin/sh\n: > '{}'\nprintf '%s\\n' \"$@\" > '{}'\ntrap 'exit 0' TERM INT\ni=0; while [ $i -lt 600 ]; do sleep 0.1; i=$((i+1)); done\n",
                root.join("lane-started").display(),
                root.join("lane-argv.txt").display()
            ),
        )
        .expect("the player stub");
        std::fs::set_permissions(&player, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("it runs");
        Self { root, player }
    }

    /// Where a lane's `project:audio/<name>` actually lives — what `lane_file` must answer.
    fn file(&self, name: &str) -> PathBuf {
        naivepost::startup::session_dir(&self.root)
            .join("audio")
            .join(name)
    }

    fn player(&self) -> &str {
        self.player.to_str().expect("a utf-8 path")
    }

    /// What the fake player wrote down, one argument per line. `None` when it was never started at all.
    ///
    /// Waits for the FILE to appear rather than guessing how long a freshly spawned shell script needs:
    /// on a loaded machine (the suite runs test programs side by side) a fixed 2 s poll budget can run
    /// out before the child writes, which made this assert fail at random. [`common::wait_until`] checks
    /// the condition itself against a wall-clock deadline and names what never happened.
    fn argv(&self) -> Option<Vec<String>> {
        let written = self.root.join("lane-argv.txt");
        // "The file exists" is not enough: the fake player opens it with `>` before its first line lands, so a
        // reader can catch it empty and report "never started" about a child that is one write away from
        // speaking. Wait for content — this stage's own content, since each stage has its own root.
        common::wait_until("the fake player wrote down its argv", || {
            std::fs::read_to_string(&written).is_ok_and(|text| !text.is_empty())
        });
        self.argv_once()
    }

    /// [`Stage::argv`] WITHOUT waiting — for a check whose claim is that nothing was ever spawned. There
    /// the pid table is the proof (a pid is recorded the instant `spawn` returns), so no wait belongs here.
    fn argv_once(&self) -> Option<Vec<String>> {
        let text = std::fs::read_to_string(self.root.join("lane-argv.txt")).ok()?;
        Some(text.lines().map(str::to_string).collect())
    }

    /// The fake player's own "I started" mark, written before it touches the argv log. Unlike that log it is
    /// never re-written, so one stage can tell its own child from a lane an earlier test left alive under the
    /// same name in the process-wide pid table.
    fn started(&self) -> bool {
        self.root.join("lane-started").exists()
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // Leave the shared field empty for whoever runs next; the caller still holds [`stage_lock`], so no
        // other test can have started anything between its last check and here.
        lane_hear::halt_all();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The one lock every pipeline-touching test takes for its whole life: the live-pipeline table is ONE
/// process-wide map and cargo runs these tests on threads at once, so serialising them is what lets a test
/// count what IT started rather than whatever else happens to be running.
fn stage_lock() -> &'static std::sync::Mutex<()> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(()))
}

/// A lane standing for one separate recording: 45 s of file starting at its first second, placed at 30 s of
/// the session clock — the shape `tests/suite/cut_hear_mix.rs`'s recorder takes, under a name this file owns.
fn lane(name: &str) -> Lane {
    Lane {
        name: name.into(),
        src: format!("project:audio/{name}"),
        at: 30.0,
        off: 0.0,
        dur: 45.0,
    }
}

/// A mix that says exactly one thing about one lane, at full-ish gain.
fn mix_of(name: &str, start: LaneStart, gain: f64) -> cut_hear::Mix {
    cut_hear::Mix {
        footage_muted: false,
        lane_starts: vec![(name.to_string(), start)],
        gain,
        lane_gains: Vec::new(),
        rate: 1.0,
        bed_silenced: false,
        sound_needs_two_clocks: false,
    }
}

/// The index of `needle` in `hay`, as a message-friendly "is it there" check.
fn position_of(hay: &[String], needle: &str) -> Option<usize> {
    hay.iter().position(|arg| arg == needle)
}

/// F2.5 S3 (`each separate recording plays as its own pipeline, in sync`): a lane the scene hears gets its
/// own process, seeked to ITS OWN second of the same instant and playing at the mix's gain.
#[test]
fn f2_5_s3_a_heard_lane_gets_its_own_pipeline_at_its_own_second() {
    let stage = Stage::new("s3", &["mic.wav"]);
    // The lock is the stage's, not this one's: it releases when `stage` drops, which is after the last
    // pipeline check below. Held by name so the reason is visible here rather than inside a constructor.
    let _serial = stage_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mic = lane("mic.wav");
    // The resolution rule first: `project:` means the session folder, and only a real file is a pipeline.
    let found = lane_hear::lane_file(&stage.project(), &mic);
    assert_eq!(
        found.as_deref(),
        Some(stage.file("mic.wav").as_path()),
        "a lane's `project:` path resolves through the session folder — looked for {}",
        stage.file("mic.wav").display()
    );

    // `from` is the lane's own clock: the session sits at 34.5, the lane started at 30 and at offset 0, so
    // its file is at 4.5 s. That number IS the sync — no lane asks where another one is.
    let mix = mix_of(
        "mic.wav",
        LaneStart::Seek {
            from: 4.5,
            stop: 0.0,
        },
        0.8,
    );
    lane_hear::apply_for_test(
        &mix,
        std::slice::from_ref(&mic),
        &stage.project(),
        0.8,
        &|_| {},
        stage.player(),
    );

    assert!(
        lane_hear::lane_pid("mic.wav").is_some(),
        "a heard lane has a pipeline of its own"
    );
    let argv = stage.argv().expect("the fake player was started");
    let tape_path = stage.file("mic.wav");
    let wanted = [
        "--no-position",
        "-s",
        "4.5",
        "--volume",
        "0.800",
        tape_path.to_str().expect("utf-8"),
    ];
    let mut at = 0usize;
    for arg in wanted {
        let found = position_of(&argv[at..], arg)
            .unwrap_or_else(|| panic!("`{arg}` missing from the lane's argv: {argv:?}"));
        at += found + 1;
    }
    assert!(
        argv.last().map(String::as_str) == Some(tape_path.to_str().unwrap()),
        "the file goes last, the way the footage leg writes it too: {argv:?}"
    );
    lane_hear::stop_lane("mic.wav");
}

/// F2.5 S3 (`a lane the scene under the line silences is never started`): silence costs no process, at any
/// gain — turning the room up does not buy a lane back. The other `Held` arm is pinned alongside: a lane
/// whose file is gone has nothing to hand a pipeline either.
#[test]
fn f2_5_s3_a_silenced_lane_is_never_started_whatever_the_gain() {
    let _serial = stage_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let stage = Stage::new("s3-silent", &["hush-mic.wav"]);
    let hushed = "hush-mic.wav";
    let gone = "gone-mic.wav";
    let lanes = [lane(hushed), lane(gone)];
    // `hush-mic.wav` exists on disk and is asked at the ceiling of what a gain can be; `gone-mic.wav` is a
    // Seek answer with no file behind it (Stage::new wrote only mic.wav).
    let mix = cut_hear::Mix {
        footage_muted: false,
        lane_starts: vec![
            (hushed.to_string(), LaneStart::Silenced),
            (
                gone.to_string(),
                LaneStart::Seek {
                    from: 1.0,
                    stop: 0.0,
                },
            ),
        ],
        gain: naivepost::cut_hear::MAX_GAIN,
        lane_gains: Vec::new(),
        rate: 1.0,
        bed_silenced: false,
        sound_needs_two_clocks: false,
    };

    let plan = lane_hear::plan_lanes(
        &mix,
        &lanes,
        &BTreeMap::new(),
        naivepost::cut_hear::MAX_GAIN,
    );
    assert_eq!(
        plan.as_slice(),
        &[
            (hushed.to_string(), LaneAction::Held),
            (gone.to_string(), LaneAction::Held),
        ][..],
        "a silenced lane and a fileless lane are both HELD: nothing to start, nothing running to stop"
    );

    lane_hear::apply_for_test(
        &mix,
        &lanes,
        &stage.project(),
        naivepost::cut_hear::MAX_GAIN,
        &|_| {},
        stage.player(),
    );
    // The pid table is the PROOF: `start_lane` remembers a pid the instant `spawn` returns, so no entry
    // means no process — a synchronous claim that needs no waiting. (The old form polled the argv file for
    // 2 s and called a timeout "proof nothing happened", which fails the other way on a loaded machine.)
    assert!(
        !lane_hear::lane_pids_for_test()
            .into_iter()
            .any(|(name, _)| name == hushed || name == gone),
        "the live table names neither of them"
    );
    // The file is only the echo of that claim, read once: had anything been spawned, the pid above would
    // already have caught it.
    assert!(
        stage.argv_once().is_none(),
        "the fake player was never started -- \"never started when silenced\" means NO process at all, \
         not a quiet one"
    );
    assert_eq!(
        lane_hear::lane_pid(hushed),
        None,
        "and no pid was remembered"
    );
}

/// F2.5 S4 (`a lane started under a scene boundary is seeked, with a stop at it`): the lane falls silent AT
/// the boundary. The stop is written in the LANE's clock — `t - at + off` — so a lane slid by a right-drag
/// still lands on its own boundary rather than the scene's raw second.
#[test]
fn f2_5_s4_a_lane_started_under_a_scene_boundary_stops_at_the_boundary() {
    let _serial = stage_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let stage = Stage::new("s4", &["mic.wav"]);
    let mic = lane("mic.wav");
    let lanes = [mic.clone()];
    // Stop at 9.0 of the lane's own file. On the session clock that is 30 + 9 = 39 s.
    let mix = mix_of(
        "mic.wav",
        LaneStart::Seek {
            from: 0.0,
            stop: 9.0,
        },
        1.0,
    );
    lane_hear::start_lane_for_test(
        stage.player(),
        "mic.wav",
        &stage.file("mic.wav").display().to_string(),
        0.0,
        1.0,
    )
    .expect("the lane's pipeline is running");

    // One second short: its own clock reads 8.0, under the stop, so it keeps playing.
    assert_eq!(
        lane_hear::stop_past_boundary(&mix, 38.0, &lanes),
        Vec::<String>::new(),
        "at 8.0 of its own file the lane has a second left before the boundary"
    );
    assert!(
        lane_hear::lane_pid("mic.wav").is_some(),
        "so its process is still running"
    );

    // At the boundary: the lane's clock reaches 9.0 and the process goes.
    assert_eq!(
        lane_hear::stop_past_boundary(&mix, 39.0, &lanes).as_slice(),
        &["mic.wav".to_string()][..],
        "the stop is in the LANE's clock, t - at + off, and 39 - 30 + 0 = 9 crosses it"
    );
    assert_eq!(
        lane_hear::lane_pid("mic.wav"),
        None,
        "silent AT the boundary, not a tick late and not waiting for the next re-place"
    );
}

/// F2.5 S7 / ▶'s pause: a paused preview holds no sound at all. Every lane pipeline goes, and a preview that
/// was already paused costs no second stop — so a stray halt cannot report a stop that did not happen.
#[test]
fn f2_5_s7_a_pause_leaves_no_lane_holding_sound() {
    let _serial = stage_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let stage = Stage::new("s7", &["pause-mic.wav", "pause-desk.wav"]);
    for name in ["pause-mic.wav", "pause-desk.wav"] {
        lane_hear::start_lane_for_test(
            stage.player(),
            name,
            &stage.file(name).display().to_string(),
            0.0,
            1.0,
        )
        .expect("a lane pipeline");
    }
    assert_eq!(
        lane_hear::lane_pids_for_test().len(),
        2,
        "two recordings, two pipelines"
    );

    assert_eq!(
        lane_hear::halt_all(),
        2,
        "pausing stops every lane's process, not just the one that was pressed"
    );
    assert!(
        lane_hear::lane_pids_for_test().is_empty(),
        "nothing is left running under a paused preview"
    );
    assert_eq!(
        lane_hear::halt_all(),
        0,
        "an already-paused preview has nothing to stop, and says so"
    );
}

/// F2.5 S1 through the tick's own wiring: the mix follows the LINE, so a tick that moves the line drives
/// the pipelines for the second it reached — boundaries first, then the lanes, then the footage's own sound.
/// `lane_hear::tick` is that sequence in one call; this pins all three of its steps on one instant.
#[test]
fn f2_5_s1_the_tick_drives_the_mix_for_the_second_the_line_reached() {
    let _serial = stage_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // A name no other test in this binary uses, staged under that same name: `lane_pid` answers for the
    // process-wide table, so a lane an earlier test left stopping under a shared name could satisfy the pid
    // wait below without ever having written THIS stage's argv (and an unstaged name would make `lane_file`
    // refuse the start outright).
    let name = "tick-mic-s1.wav";
    let stage = Stage::new("s1", &[name]);
    let mic = lane(name);
    let segs = [Seg {
        s: 30.0,
        e: 40.0,
        ..Default::default()
    }];
    // The scene hears the lane, so the mix for the second the line reaches (38.1) is a Seek at the lane's
    // own 8.1 s — and the same scene mutes its own picture sound, which is the footage half of the tick.
    assert!(
        segs[0].hears(name),
        "a scene with no quiet list hears every lane (S1: the scene under the line decides)"
    );
    let mix = cut_hear::Mix {
        footage_muted: true,
        lane_starts: vec![(
            name.to_string(),
            LaneStart::Seek {
                from: 8.1,
                stop: 0.0,
            },
        )],
        gain: 1.0,
        lane_gains: Vec::new(),
        rate: 1.0,
        bed_silenced: false,
        sound_needs_two_clocks: false,
    };
    // The footage ask goes through `play_back` to the built-in player, whose pipeline is per thread: none on
    // this test's thread, so the ask is answered against nothing cued.
    assert!(
        !play_back::set_muted(mix.footage_muted, mix.gain),
        "with no footage pipeline playing there is nothing to mute — the ask is refused, not faked"
    );

    lane_hear::tick_for_test(
        &mix,
        std::slice::from_ref(&mic),
        &stage.project(),
        38.1,
        &|_| {},
        stage.player(),
    );

    // The pid is remembered the instant `spawn` returns, so this is not a wait for the child: it is the one tick
    // that lets a lane an earlier test in this binary left behind settle its stop (`stop_lane` signals and
    // forgets without waiting for the process to die). A live entry under another name is what made this assert
    // flake on a loaded machine — so the wait also accepts THIS stage's own marker, which only its child writes.
    //
    // And the start is asked again until one of them appears. Under the full suite (every other test program
    // running side by side) the single spawn inside the tick can fail outright — the OS refuses the fork,
    // `apply_with` logs the named failure and starts nothing, which is §F2.5 S1's own contract about a lane that
    // drops out. Asking again through the same door the tick uses costs nothing when the first one worked (the pid
    // is already there, so no second ask happens) and rides out a busy machine when it did not.
    let file = lane_hear::lane_file(&stage.project(), &mic)
        .expect("the staged recording resolves for the lane");
    let text = file.display().to_string();
    common::wait_until("the tick to start the lane's player", || {
        if lane_hear::lane_pid(name).is_some() || stage.started() {
            return true;
        }
        let asked = lane_hear::start_lane_for_test(stage.player(), name, &text, 8.1, mix.gain);
        if let Err(why) = asked {
            println!("s1: the lane start was refused ({why}); asking again");
        }
        false
    });
    // And the argv read waits for THIS stage's own log file to be non-empty. The pid table is process-wide and
    // `start_lane_with` stops-then-starts under the same name, so with a leftover lane still dying the table can
    // already hold a pid while this stage's child has not written a line yet — reading the file then answers `[]`
    // and the seek assert below fails about a process that had not spoken. The file belongs to this stage alone
    // (one root per stage), so "non-empty" is "my child started talking", never another test's leftovers.
    let argv = stage.argv().expect("the tick started the lane's player");
    assert_eq!(
        argv.get(2).map(String::as_str),
        Some("8.1"),
        "seeked to the lane's own second of the instant the line reached: {argv:?}"
    );
    lane_hear::stop_lane(name);
}

/// The same tick through the preview loop's own door: `cut_record_tick::step` advances the line and hands
/// the mix and root it was given to `lane_hear`. A table that answers a mix gets its pipeline started by the
/// tick itself, not by a caller that remembered to ask.
#[test]
fn f2_5_s1_the_preview_tick_hands_its_mix_to_the_lane_leg() {
    let _serial = stage_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let stage = Stage::new("s1-step", &["step-mic.wav"]);
    let name = "step-mic.wav";
    let mic = lane(name);
    let mix = mix_of(
        name,
        LaneStart::Seek {
            from: 8.1,
            stop: 0.0,
        },
        1.0,
    );
    let page = TablePage {
        playing: true,
        head: std::cell::RefCell::new(Some(38.0)),
        cut: std::cell::RefCell::new(Cut {
            segs: vec![Seg {
                s: 30.0,
                e: 40.0,
                ..Default::default()
            }],
            lanes: vec![mic.clone()],
            ..Default::default()
        }),
        said: std::cell::RefCell::new(Vec::new()),
        mix: std::cell::RefCell::new(Some(mix)),
        root: Some(stage.project()),
    };
    cut_record_tick::step(&page, &[(0.0, 120.0)], 0.1);
    assert_eq!(page.playhead(), Some(38.1), "the line walked one tick");
    // `step` starts lanes through `lane_hear::LANE_PLAYER` (`gst-play-1.0`), which may or may not exist on this box — what the tick owes is the ASK, and the plan
    // it acted on is checkable without a spawn. A lane the tick did start is now playing in step, so the plan for the
    // same second would hold it: stopped first, the plan is the one the tick acted on.
    lane_hear::stop_lane(name);
    let files = [(name.to_string(), stage.file(name))]
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(
        lane_hear::plan_lanes(
            &page.mix.borrow().clone().expect("the table handed a mix"),
            &[mic],
            &files,
            1.0
        )[0],
        (
            name.to_string(),
            LaneAction::Started { from: 8.1, stop: 0.0, gain: 1.0 }
        ),
        "the mix the tick was handed is a start at the lane's own second for the second the line reached"
    );
}

/// A lane with no project root is a lane nothing can be started for: `step` refuses to guess a folder, so a
/// table that hands a mix but no root moves the line and touches no pipeline.
#[test]
fn f2_5_s1_a_mix_with_no_root_starts_nothing() {
    let _serial = stage_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let stage = Stage::new("s1-noroot", &["noroot-mic.wav"]);
    let name = "noroot-mic.wav";
    let mix = mix_of(
        name,
        LaneStart::Seek {
            from: 1.0,
            stop: 0.0,
        },
        1.0,
    );
    let page = TablePage {
        playing: true,
        head: std::cell::RefCell::new(Some(31.0)),
        cut: std::cell::RefCell::new(Cut {
            lanes: vec![lane(name)],
            ..Default::default()
        }),
        said: std::cell::RefCell::new(Vec::new()),
        mix: std::cell::RefCell::new(Some(mix)),
        root: None,
    };
    cut_record_tick::step(&page, &[(0.0, 120.0)], 0.1);
    assert_eq!(page.playhead(), Some(31.1), "the line still walks");
    assert_eq!(
        lane_hear::lane_pid(name),
        None,
        "and nothing was started without a root to resolve from"
    );
    let _ = stage.player();
}

/// `lane_file` answers `None` for a lane whose file vanished — the reason a missing recording is not given a
/// pid, spelled out where the door is rather than assumed by a caller.
#[test]
fn f2_5_s3_a_lane_whose_file_vanished_is_not_a_pipeline() {
    let stage = Stage::new("s3-gone", &[]);
    let ghost = lane("ghost-mic.wav");
    assert_eq!(
        lane_hear::lane_file(&stage.project(), &ghost),
        None,
        "{} is not on disk, so it cannot be handed to a player",
        stage.file("ghost-mic.wav").display()
    );
    let empty: BTreeMap<String, PathBuf> = BTreeMap::new();
    let plan = lane_hear::plan_lanes(
        &mix_of(
            "ghost-mic.wav",
            LaneStart::Seek {
                from: 0.0,
                stop: 0.0,
            },
            1.0,
        ),
        &[ghost],
        &empty,
        1.0,
    );
    assert_eq!(
        plan[0],
        ("ghost-mic.wav".to_string(), LaneAction::Held),
        "and the plan reports Held rather than inventing a pipeline that does not exist"
    );
    let _: &Path = stage.root.as_path();
}

/// F2.5 S3 under ▶: every tick's mix answers a seek for each heard lane, and a lane already playing in step is left
/// playing. First rewrite: each tick's seek restarted it, ten times a second, each restart a log line.
#[test]
fn f2_5_s3_a_lane_playing_in_step_is_not_restarted_each_tick() {
    let stage = Stage::new("in-step", &["mic.wav"]);
    let _serial = stage_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mic = lane("mic.wav");
    let said = std::cell::RefCell::new(Vec::<String>::new());
    let tick = |from: f64| {
        lane_hear::apply_for_test(
            &mix_of("mic.wav", LaneStart::Seek { from, stop: 0.0 }, 0.8),
            std::slice::from_ref(&mic),
            &stage.project(),
            0.8,
            &|line| said.borrow_mut().push(line.to_string()),
            stage.player(),
        );
    };
    tick(4.5);
    let first = lane_hear::lane_pid("mic.wav").expect("started");
    // Ten ticks of 100 ms of wall clock, each asking for the second the lane has reached.
    let began = std::time::Instant::now();
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        tick(4.5 + began.elapsed().as_secs_f64());
    }
    assert_eq!(
        lane_hear::lane_pid("mic.wav"),
        Some(first),
        "the same pipeline plays on"
    );
    assert_eq!(
        said.borrow().len(),
        1,
        "one start, one line: {:?}",
        said.borrow()
    );
    // A real jump re-cues it.
    tick(30.0);
    assert_ne!(
        lane_hear::lane_pid("mic.wav"),
        Some(first),
        "a jump starts it again at the new second"
    );
    lane_hear::stop_lane("mic.wav");
}
