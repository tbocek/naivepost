//! §03-shell F0.3 Press ⏹ — the rule without a window: what one press stops, in what order, and what it says.
//! The page's preview stops first, then the run; a child killed by that stop is not a failure.

use std::os::unix::process::ExitStatusExt;
use std::time::Duration;

use naivepost::run::{self, RunBar, Subprocesses, Transport};
use naivepost::shell::Page;

fn bar_with_run(step: run::Step, paused: bool) -> RunBar {
    RunBar {
        running: Some(run::Run {
            step,
            paused,
            log_expanded: true,
            sources: Default::default(),
        }),
        status: "describe 1/2: chunk 4/12".to_string(),
        ..Default::default()
    }
}

/// S1 falls through: the transport stops and the status ends on "stopping…" as the run comes down.
#[test]
fn f0_3_s1_stops_the_page_transport_and_still_stops_the_run() {
    let _turn = crate::common::describe_flags_turn();
    let mut bar = bar_with_run(run::Step::Suggest, false);
    let mut procs = Subprocesses::default();
    procs.register(4101);

    let playing = Transport {
        playing: true,
        started: true,
    };
    let stopped = bar.press_stop(Page::Cut, playing, &mut procs);

    assert_eq!(
        stopped.status(),
        run::STOPPING,
        "S1 falls through to the run, so the line reads 'stopping…', not 'playback stopped'"
    );
    assert_ne!(
        bar.status,
        run::PLAYBACK_STOPPED,
        "the playback sentence is overwritten by the run's — one press, both stopped"
    );
    assert!(
        bar.stop_flag,
        "the run was stopped too, not only the playback"
    );
    assert!(
        bar.cancelled,
        "and its context cancelled, so model/audio calls abort"
    );
    assert_eq!(stopped, run::Stopped::RunStopped { killed: vec![4101] });
    assert_eq!(procs, Subprocesses::default(), "the registry was drained");
}

#[test]
fn f0_3_s1_a_cued_preview_counts_as_playback_too() {
    let _turn = crate::common::describe_flags_turn();
    let mut bar = bar_with_run(run::Step::Narrate, false);
    let mut procs = Subprocesses::default();

    // started but not playing == cued.
    let cued = Transport {
        playing: false,
        started: true,
    };
    assert!(cued.cued(), "the fixture really is the cued case");
    let stopped = bar.press_stop(Page::Narrate, cued, &mut procs);

    assert_eq!(
        stopped.status(),
        run::STOPPING,
        "fall-through still applies"
    );
    assert!(bar.stop_flag, "the run came down with the parked preview");
}

/// Prepare has no page preview, so a `playing` flag there is someone else's video; the run half still stops.
#[test]
fn f0_3_s1_prepare_page_has_no_transport() {
    let _turn = crate::common::describe_flags_turn();
    for page in [Page::Prepare, Page::Produce] {
        assert!(
            run::transport_for(
                page,
                Transport {
                    playing: true,
                    started: true
                }
            )
            .is_none(),
            "{page:?} has no page transport"
        );

        let mut bar = bar_with_run(run::step(page), false);
        let mut procs = Subprocesses::default();
        let stopped = bar.press_stop(
            page,
            Transport {
                playing: true,
                started: true,
            },
            &mut procs,
        );

        assert_eq!(
            stopped.status(),
            run::STOPPING,
            "{page:?}: the run half still acts"
        );
        assert!(
            bar.stop_flag,
            "{page:?}: the run stopped regardless of the playing flag"
        );
    }

    // With no run either, a playing flag on Prepare changes nothing.
    let mut bare = RunBar::default();
    let mut procs = Subprocesses::default();
    assert_eq!(
        bare.press_stop(
            Page::Prepare,
            Transport {
                playing: true,
                started: true
            },
            &mut procs
        ),
        run::Stopped::NothingToDo,
        "Prepare ignores a preview: there is nothing here for ⏹ to end"
    );
}

/// S2: the press is ignored, and the status line keeps what it said rather than being cleared.
#[test]
fn f0_3_s2_no_run_is_nothing_more() {
    let _turn = crate::common::describe_flags_turn();
    let mut bar = RunBar {
        running: None,
        status: "narration written: 42 lines".to_string(),
        ..Default::default()
    };
    let before = bar.status.clone();
    let mut procs = Subprocesses::default();
    procs.register(7);

    let stopped = bar.press_stop(Page::Cut, Transport::default(), &mut procs);

    assert_eq!(stopped, run::Stopped::NothingToDo);
    assert_eq!(stopped.status(), "", "S2 says nothing");
    assert!(!bar.stop_flag, "no run, so no stop flag");
    assert!(!bar.cancelled, "nothing to cancel");
    assert_eq!(
        procs.clone().kill_all().len(),
        1,
        "the registry was not touched by an idle press"
    );
    assert_eq!(
        bar.status, before,
        "the existing sentence survives, uncleared"
    );
}

/// S3: flag, cancel, every child handed off, and the pause cleared (a stop is not a pause).
#[test]
fn f0_3_s3_flag_cancel_and_kill_all() {
    let _turn = crate::common::describe_flags_turn();
    let mut bar = bar_with_run(run::Step::Prepare, true);
    let mut procs = Subprocesses::default();
    procs.register(9001);
    procs.register(9002);

    let stopped = bar.press_stop(Page::Prepare, Transport::default(), &mut procs);

    assert!(bar.stop_flag, "S3 sets the stop flag");
    assert!(bar.cancelled, "S3 cancels the run context");
    let run = bar
        .running
        .as_ref()
        .expect("the run record stays until the flow unwinds (F0.5)");
    assert!(
        !run.paused,
        "a stop is not a pause: the pause flag is cleared"
    );
    assert_eq!(
        stopped,
        run::Stopped::RunStopped {
            killed: vec![9001, 9002]
        },
        "both children are handed to the caller to signal"
    );
    assert_eq!(
        procs,
        Subprocesses::default(),
        "drained, so the next ⏹ cannot kill a recycled pid twice"
    );
    assert_eq!(
        bar.status,
        run::STOPPING,
        "the status line reads 'stopping…'"
    );
    // The shared switch is what an in-flight HTTP call reads, with no borrow on this bar.
    assert!(
        naivepost::cancel_leg::cancelled_at(bar.run_epoch),
        "S3 cancels THIS run's generation on the thread-shared switch"
    );
}

/// S3: the wait status proves `sleep 60` died of a signal rather than running out its minute.
#[test]
fn f0_3_s3_stop_terminates_a_registered_child_for_real() {
    let _turn = crate::common::describe_flags_turn();
    let mut child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn sleep 60");
    let pid = child.id();

    let mut bar = bar_with_run(run::Step::Prepare, false);
    let mut procs = Subprocesses::default();
    procs.register(pid);

    let stopped = bar.press_stop(Page::Prepare, Transport::default(), &mut procs);
    let killed = match &stopped {
        run::Stopped::RunStopped { killed } => killed.clone(),
        other => panic!("expected the run to stop, got {other:?}"),
    };
    let signalled = naivepost::stop_legs::signal(&killed);
    assert_eq!(signalled, vec![pid], "the pid was actually signalled");
    assert_eq!(
        procs,
        Subprocesses::default(),
        "and the registry was drained by the press"
    );

    // Polled with `try_wait`, not `wait`: an unsignalled child would hang the test for a minute.
    let status = wait_killed(&mut child);
    assert!(
        status.code().is_none(),
        "a signalled death carries no exit code: {status:?}"
    );
    // SIGTERM or SIGKILL: either means ⏹'s leg reached it.
    assert!(
        matches!(status.signal(), Some(libc::SIGTERM) | Some(libc::SIGKILL)),
        "it was ended by a signal from the stop leg, got {status:?}"
    );
}

/// Polls a child until it exits, up to five seconds (`Child::wait_timeout` is unstable).
fn wait_killed(child: &mut std::process::Child) -> std::process::ExitStatus {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait().expect("try_wait on the child") {
            Some(status) => return status,
            None if std::time::Instant::now() >= deadline => panic!(
                "child {} was still running after 5 s — nothing signalled it",
                child.id()
            ),
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// Through the one call `wire_stop` makes, so what the button reaches is what is tested.
#[test]
fn f0_3_s3_the_button_leg_terminates_every_registered_child() {
    let first = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn first sleep");
    let second = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn second sleep");
    let (one, two) = (first.id(), second.id());

    let _bar = bar_with_run(run::Step::Prepare, false);
    let mut procs = Subprocesses::default();
    procs.register(one);
    procs.register(two);

    let killed = naivepost::stop_legs::stop_registered(&mut procs);
    assert_eq!(killed.len(), 2, "both were signalled: {killed:?}");
    assert_eq!(
        procs,
        Subprocesses::default(),
        "drained, so a second press cannot kill a recycled pid"
    );

    for mut child in [first, second] {
        let status = wait_killed(&mut child);
        assert!(
            matches!(status.signal(), Some(libc::SIGTERM) | Some(libc::SIGKILL)),
            "ended by the stop leg's signal: {status:?}"
        );
    }
}

/// S5: the stage seam opens and closes around Describe.
#[test]
fn f0_3_s3_describe_stage_is_what_the_press_reads() {
    let _turn = crate::common::describe_flags_turn();
    assert!(!naivepost::stop_legs::describe_stage(), "outside the stage");
    naivepost::stop_legs::enter_describe();
    assert!(naivepost::stop_legs::describe_stage(), "inside the stage");

    naivepost::stop_legs::leave_describe();
    assert!(!naivepost::stop_legs::describe_stage(), "closed again");
}

#[test]
fn f0_3_s5_one_armed_stop_arms_exactly_one_run() {
    let _turn = crate::common::describe_flags_turn();
    assert!(
        !naivepost::stop_legs::take_describe_restart(),
        "starts unarmed"
    );
    naivepost::stop_legs::arm_describe_restart();
    assert!(
        naivepost::stop_legs::take_describe_restart(),
        "the armed stop is taken up once"
    );
    assert!(
        !naivepost::stop_legs::take_describe_restart(),
        "and never again: the arming does not leak into a third run"
    );
}
