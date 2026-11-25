//! F4.5 S6 at the leg's own doors: a pause freezes both players (SIGSTOP) and a thaw walks the same ones on, read off
//! `/proc` of a real long-lived child handed in through the spawn seam.

use std::process::{Child, Stdio};

use naivepost::cut::Seg;
use naivepost::narrate_preview_leg::{self as leg, Spawn};

use crate::common;

/// Enough for `Tree::new`, with no recording, so the picture's spawn is the only child to keep alive.
struct Session {
    dir: std::path::PathBuf,
    tree: naivepost::layout::Tree,
}

fn session(tag: &str) -> Session {
    let dir = std::env::temp_dir().join(format!("naivepost-f45freeze-{tag}.naivepost"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("session folder");
    Session {
        tree: naivepost::layout::Tree::new(&dir).expect("a .naivepost folder is a project"),
        dir,
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The state letter in `/proc/<pid>/stat`: R running, S sleeping, T stopped by a signal, Z a zombie.
fn proc_state(pid: u32) -> char {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    // The comm field is parenthesised and may itself hold spaces: the state follows the LAST ')'.
    match stat.rfind(')') {
        Some(end) => stat[end + 1..].trim_start().chars().next().unwrap_or('?'),
        None => '?',
    }
}

fn alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

/// Bounded wait for a queued `SIGSTOP` to land; a player that never stops fails.
fn proc_state_after_stop(pid: u32) -> char {
    for _ in 0..100 {
        let state = proc_state(pid);
        if state != 'R' && state != 'D' {
            return state;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    proc_state(pid)
}

/// A player that outlives a pause: `sleep 30`, piped so nothing waits on it.
fn sleeper() -> Result<Child, String> {
    std::process::Command::new("sleep")
        .arg("30")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| err.to_string())
}

/// Every player spawned, so no `sleep` outlives the test; an `Rc` because the `Spawn` object lives for `'static`.
type Pids = std::rc::Rc<std::cell::RefCell<Vec<u32>>>;

fn reap(pids: &Pids) {
    for pid in pids.borrow_mut().drain(..) {
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
    }
}

#[test]
fn f4_5_s6_pause_freezes_both_players_and_a_thaw_walks_them_on() {
    common::pin_private_cwd();
    // A named picture program: the freeze under test is the process one (`SIGSTOP`), not the built-in pipeline.
    std::env::set_var("NAIVEPOST_PICTURE_PLAYER", "fake-picture-player");
    let session = session("freeze");
    let cut = leg::cut_of(
        vec![
            Seg {
                s: 0.0,
                e: 10.0,
                ins: "a.mp4".into(),
                dur: 10.0,
                ..Default::default()
            },
            Seg {
                s: 10.0,
                e: 20.0,
                ins: "b.mp4".into(),
                dur: 10.0,
                ..Default::default()
            },
        ],
        vec![],
    );
    let spawned: Pids = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut spawn_fn = {
        let recorded = spawned.clone();
        move |_program: &str, _args: &[String]| {
            let child = sleeper()?;
            recorded.borrow_mut().push(child.id());
            Ok(child)
        }
    };
    let spawn: &mut Spawn = &mut spawn_fn;

    assert_eq!(
        leg::hold_paused(true),
        None,
        "with no preview there is nothing to freeze"
    );

    // The cue spawns only onto footage (S1): the cut and one recording its camera row names.
    naivepost::cut::save(&cut, &session.tree).expect("cut written");
    // `footage_path` resolves a relative source against the process's cwd, so the recording lives here.
    std::fs::write(
        std::env::current_dir().expect("cwd").join("cam0.mp4"),
        b"stub footage",
    )
    .expect("footage on disk");
    let project = naivepost::project::Project {
        sources: vec![naivepost::project::Source {
            path: "cam0.mp4".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    naivepost::project::save(&project, session.tree.dir()).expect("project written");

    let said =
        leg::start_running(&session.tree, &cut, 0.0, 0.5, 1.0, spawn).expect("the preview started");
    assert!(
        said.contains("playing the cut from"),
        "started with: {said}"
    );
    let pids = leg::running_children();
    assert_eq!(pids.len(), 1, "one player is running: {pids:?}");
    let pid = pids[0];
    assert!(alive(pid), "the player was spawned for real");
    assert_ne!(proc_state(pid), 'T', "it plays, it does not start frozen");

    assert_eq!(
        leg::hold_paused(true),
        Some(true),
        "freezing a running preview reports the hold"
    );
    assert!(alive(pid), "a pause keeps the player alive");
    assert_eq!(
        proc_state_after_stop(pid),
        'T',
        "the player is stopped, not killed"
    );
    assert_eq!(
        leg::running_children(),
        vec![pid],
        "⏹ still owns the frozen player"
    );

    assert_eq!(
        leg::hold_paused(false),
        Some(true),
        "something WAS held, so this press walks on"
    );
    assert_eq!(
        leg::running_children(),
        vec![pid],
        "the thaw walks the same player on"
    );
    assert!(
        matches!(proc_state(pid), 'S' | 'R'),
        "the player runs again: {}",
        proc_state(pid)
    );

    // A second ▶ over a preview that was already playing answers false: that press must re-cue.
    assert_eq!(
        leg::hold_paused(false),
        Some(false),
        "nothing was held, so the next press re-cues"
    );

    // ⏹ ends a held player too (§F4.5 S6), which makes a freeze safe rather than a leak.
    assert_eq!(
        leg::hold_paused(true),
        Some(true),
        "⏸ over an already-held preview still reports a hold"
    );
    let (_stopped, killed) = leg::stop_running();
    assert_eq!(killed, vec![pid], "⏹ names the player it ended");
    // `stop` clears the held flag: the next ▶ starts a fresh preview.
    assert_eq!(
        leg::hold_paused(true),
        None,
        "with nothing running there is nothing to freeze"
    );
    assert!(
        leg::running_children().is_empty(),
        "the slot is empty after ⏹"
    );
    reap(&spawned);
}
