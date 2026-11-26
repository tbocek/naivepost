//! §03-shell §1 hang watchdog (inventory/shell.md "Hang watchdog"): the pure rules on injected times, and a
//! real hang dumped through the program's doors. The beating window needs its own process: `_watchdog_window`.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use naivepost::watchdog;

use crate::common;
use common::wait_until;

const SHORT_LIMIT: Duration = common::WATCHDOG_TEST_LIMIT;

fn assert_dump_names(path: &Path, text: &str) {
    assert!(
        path.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("hang-"),
        "§7 names the file `hang-*.txt`: {}",
        path.display()
    );
    assert!(
        text.contains(watchdog::COMPONENT),
        "the dump names what stalled: {text}"
    );
    assert!(
        text.contains(&format!("pid {}", std::process::id())),
        "the dump names the pid of the process that hung: {text}"
    );
    assert!(text.contains("stack:"), "the dump carries stacks:\n{text}");
}

/// The constants §1 and §10 name ("hang watchdog 200 ms / 3 s") and the catalogue rows built from them.
#[test]
fn sec_03_shell_1_the_window_s10_the_heartbeat_is_200ms_and_the_silence_3s() {
    use crate::common::params;
    assert_eq!(watchdog::HEARTBEAT, Duration::from_millis(200));
    assert_eq!(watchdog::SILENCE_LIMIT, Duration::from_millis(3000));
    assert_eq!(
        params::find("machine.hangWatchdogBeatMs").map(|row| row.spelled),
        Some("200 ms".to_string()),
        "// machine.hangWatchdogBeatMs is catalogued from watchdog::HEARTBEAT"
    );
    assert_eq!(
        params::find("machine.hangWatchdogSilenceSeconds").map(|row| row.spelled),
        Some("3 s".to_string()),
        "// machine.hangWatchdogSilenceSeconds is catalogued from watchdog::SILENCE_LIMIT"
    );
    // The stalled thing is the GUI thread: Rust has no runtime-wide stack dump.
    assert!(
        watchdog::COMPONENT.contains("gtk"),
        "the dump names the GUI thread: {}",
        watchdog::COMPONENT
    );
}

/// The silence rule over injected times: the gap counts against the limit, a beat resets it.
#[test]
fn sec_03_shell_1_the_window_s10_the_silence_rule_measures_the_gap_against_the_limit() {
    let now = Duration::from_secs(10);
    assert_eq!(watchdog::silent_ms(now, Duration::ZERO), 10_000);
    assert_eq!(watchdog::silent_ms(now, now), 0);
    assert_eq!(
        watchdog::silent_ms(Duration::from_secs(1), now),
        0,
        "a beat stamped after `now` is no silence, not a negative one"
    );
    // Exactly at the limit has NOT yet passed it; one ms more has.
    assert!(!watchdog::stalled(
        now,
        now - watchdog::SILENCE_LIMIT,
        watchdog::SILENCE_LIMIT
    ));
    assert!(watchdog::stalled(
        now,
        now - watchdog::SILENCE_LIMIT - Duration::from_millis(1),
        watchdog::SILENCE_LIMIT
    ));
    assert!(!watchdog::stalled(
        now,
        now - Duration::from_millis(500),
        watchdog::SILENCE_LIMIT
    ));
    // A shorter limit makes the same pair a hang, so the live check need not wait §1's 3 s.
    assert!(watchdog::stalled(
        now,
        now - Duration::from_millis(500),
        SHORT_LIMIT
    ));
}

/// One body goes to stderr and to the file: component, unresponsive time, pid, then the stacks.
#[test]
fn sec_03_shell_1_the_window_s10_a_dump_names_the_stalled_thread_its_pid_and_its_stacks() {
    let body = watchdog::dump_body(
        Duration::from_millis(3200),
        4242,
        "#0 fake_frame at fake.rs:1\n",
    );
    assert!(body.contains(watchdog::COMPONENT), "{body}");
    assert!(body.contains("3.2s"), "how late it was: {body}");
    assert!(body.contains("pid 4242"), "{body}");
    assert!(
        body.contains("stack:\n#0 fake_frame"),
        "the stacks come under a heading:\n{body}"
    );
    assert!(watchdog::dump_body(Duration::from_secs(4), 1, "").contains("4s"));
}

/// §1's "every goroutine's stack": every thread is listed, named, with its state and wait call; main is marked.
#[test]
fn sec_03_shell_1_the_window_s10_a_dump_lists_every_thread() {
    let (park, parked) = std::sync::mpsc::channel::<()>();
    let (ready, is_ready) = std::sync::mpsc::channel::<u32>();
    let held = std::thread::Builder::new()
        .name("np-parked".into())
        .spawn(move || {
            // SAFETY: gettid has no arguments and cannot fail.
            ready.send(unsafe { libc::gettid() } as u32).unwrap();
            let _ = parked.recv();
        })
        .expect("a thread to park");
    let tid = is_ready.recv().expect("the parked thread's tid");
    // It sends its tid just before it blocks: wait until the kernel has it asleep, or the dump may read it running.
    let asleep = || {
        std::fs::read_to_string(format!("/proc/self/task/{tid}/stat"))
            .ok()
            .and_then(|stat| {
                stat.rsplit(')')
                    .next()
                    .map(|rest| rest.trim_start().starts_with('S'))
            })
            .unwrap_or(false)
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !asleep() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }

    let dump = watchdog::stacks();

    park.send(()).unwrap();
    held.join().unwrap();
    let line = dump
        .lines()
        .find(|line| line.starts_with(&format!("tid {tid} (np-parked)")))
        .unwrap_or_else(|| panic!("§1: the parked thread is in the dump:\n{dump}"));
    assert!(
        line.contains(" S waiting in "),
        "§1: its state and wait are named: {line}"
    );
    let pid = std::process::id();
    assert!(
        dump.lines()
            .any(|line| line.starts_with(&format!("tid {pid} "))
                && line.ends_with("<- the gtk thread")),
        "§1: the main thread is marked as the gtk thread:\n{dump}"
    );
}

/// A thread that stops beating is dumped through the program's door into the config folder, 0600, stamped.
#[test]
fn sec_03_shell_1_the_window_s10_a_live_watch_dumps_after_the_silence_passes() {
    let paths = common::watchdog_paths("hang");
    // `start_watch` is once per process, so this is the only check here that hangs on purpose.
    watchdog::start_watch(Some(paths.clone()), SHORT_LIMIT);
    let beats_before = watchdog::beats();
    // One beat proves the thread alive; the silence after it is the hang.
    watchdog::beat(watchdog::clock().as_millis() as u64);
    wait_until("the watchdog wrote its hang dump", || {
        !common::hang_dumps(&paths).is_empty()
    });
    let files = common::hang_dumps(&paths);
    assert_eq!(files.len(), 1, "one hang is one dump: {files:?}");
    let path = &files[0];
    assert_eq!(
        path.parent().unwrap(),
        paths.config_dir,
        "the dump lands beside the settings (§7)"
    );
    let stamp = path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .trim_start_matches("hang-")
        .trim_end_matches(".txt")
        .to_string();
    assert!(
        paths.has_hang_dump(&stamp),
        "`hang-{stamp}.txt` is the file §7 names, and the reader agrees it exists"
    );
    let text = std::fs::read_to_string(path).expect("the dump is readable");
    assert_dump_names(path, &text);
    assert_eq!(
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600,
        "§1's exception list: a watchdog dump is 0600"
    );
    // Once per hang: the folder still holds one file after the limit passes again. A second hang after a
    // recovery cannot be driven from a test: a test's `beat()` lands at "now".
    wait_until("the watcher had looked again", || {
        watchdog::clock() > SHORT_LIMIT * 4
    });
    assert_eq!(
        common::hang_dumps(&paths).len(),
        1,
        "one hang earns exactly one file"
    );
    assert!(
        watchdog::beats() > beats_before,
        "the beat the test rang is counted: {} -> {}",
        beats_before,
        watchdog::beats()
    );
}
