//! Review Narrate #10, at the leg's own doors: a jump while the preview plays ends the take that was speaking
//! and any wait for one, so the next tick speaks the line under the NEW second from that second's offset. First
//! rewrite: the old take talked on over the new picture (a jump inside the same line was "already speaking",
//! so the voice and the picture were seconds apart), and a take that landed after the jump pulled the picture
//! back to its line's start.
//!
//! No GTK: `start_running`, `tick_loop` and `seek` take the spawn seam, handed real `sleep` children so a
//! killed voice is read off `/proc`, as `f4_5_s6_pause_is_a_freeze.rs` does.

use std::process::{Child, Stdio};

use naivepost::cut::Seg;
use naivepost::narrate_preview_leg::{self as leg, Spawn, Stepped};
use naivepost::narration::Entry;

use crate::common;

fn sleeper() -> Result<Child, String> {
    std::process::Command::new("sleep")
        .arg("30")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| err.to_string())
}

/// Gone, or a zombie waiting to be reaped: either way it no longer speaks.
fn ended(pid: u32) -> bool {
    for _ in 0..100 {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let state = stat
            .rfind(')')
            .and_then(|end| stat[end + 1..].trim_start().chars().next());
        if matches!(state, None | Some('Z') | Some('X')) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

#[test]
fn narrate_10_a_jump_while_playing_restarts_the_voice_at_the_new_second() {
    common::pin_private_cwd();
    std::env::set_var("NAIVEPOST_PICTURE_PLAYER", "fake-picture-player");
    let dir = std::env::temp_dir().join(format!(
        "naivepost-n10jump-{}.naivepost",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("session folder");
    let tree = naivepost::layout::Tree::new(&dir).expect("a project folder");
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
    naivepost::cut::save(&cut, &tree).expect("cut written");
    std::fs::write(
        std::env::current_dir().expect("cwd").join("cam0.mp4"),
        b"stub",
    )
    .expect("footage");
    let project = naivepost::project::Project {
        sources: vec![naivepost::project::Source {
            path: "cam0.mp4".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    naivepost::project::save(&project, tree.dir()).expect("project written");
    // Line 0 has its take on disk; line 1 has none, so reaching it waits for the speech server.
    let entries = vec![
        Entry {
            s: 0.0,
            e: 10.0,
            at: 1.0,
            text: "the first line".into(),
            ..Default::default()
        },
        Entry {
            s: 10.0,
            e: 20.0,
            at: 1.0,
            text: "the second line".into(),
            ..Default::default()
        },
    ];
    let take = leg::take_file(&tree, &entries, 0).expect("line 0 has a take path");
    std::fs::create_dir_all(take.parent().expect("a folder")).expect("takes folder");
    std::fs::write(&take, b"RIFF").expect("take on disk");

    let spawned = std::rc::Rc::new(std::cell::RefCell::new(Vec::<u32>::new()));
    let mut spawn_fn = {
        let recorded = spawned.clone();
        move |_program: &str, _args: &[String]| {
            let child = sleeper()?;
            recorded.borrow_mut().push(child.id());
            Ok(child)
        }
    };
    let spawn: &mut Spawn = &mut spawn_fn;

    leg::start_running(&tree, &cut, 1.5, 1.0, 1.0, spawn).expect("the preview started");
    let spoke = leg::tick_loop(&tree, &cut, &entries, 1.5, 1.0, 1.0, spawn);
    assert!(
        matches!(spoke, Stepped::Speaking { line: 0, .. }),
        "line 0 speaks: {spoke:?}"
    );
    let voice = *spawned.borrow().last().expect("the voice was spawned");

    // A jump to 7.0 s, still inside line 0: the take speaking from 0.5 s is ended...
    leg::seek(&tree, &cut, 7.0, true, spawn).expect("the jump cued the picture");
    assert!(ended(voice), "the take speaking before the jump is ended");
    // ...and the next tick speaks line 0 again, from the jump's offset.
    let again = leg::tick_loop(&tree, &cut, &entries, 7.0, 1.0, 1.0, spawn);
    match again {
        Stepped::Speaking {
            line: 0, offset, ..
        } => {
            assert!(
                (offset - 6.0).abs() < 1e-9,
                "spoken from 6 s into the line: {offset}"
            )
        }
        other => panic!("after the jump, line 0 speaks from the new second: {other:?}"),
    }

    // Reaching line 1 waits for its take; a jump away ends the wait, so a late take cannot pull the picture back.
    let waits = leg::tick_loop(&tree, &cut, &entries, 11.5, 1.0, 1.0, spawn);
    assert_eq!(waits, Stepped::Synthesizing { line: 1 });
    assert_eq!(leg::waiting_on(), Some(1));
    leg::seek(&tree, &cut, 3.0, false, spawn).expect("the jump cued the picture");
    assert_eq!(
        leg::waiting_on(),
        None,
        "the jump ended the wait for line 1's take"
    );

    let _ = leg::stop_running();
    for pid in spawned.borrow().iter() {
        unsafe { libc::kill(*pid as i32, libc::SIGKILL) };
    }
    let _ = std::fs::remove_dir_all(&dir);
}
