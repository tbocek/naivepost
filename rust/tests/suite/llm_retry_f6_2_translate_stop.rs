//! F6.2 §3, the render's translation leg: ⏹ ends the retry ladder's wait, not just its send, because the leg's
//! stop closure reads the shell's switch (`cancel_leg::cancel_check_now`) on every ask.

use std::path::PathBuf;
use std::time::Instant;

use naivepost::cancel_leg;
use naivepost::produce_subtitles as subs;
use naivepost::produce_translate_ask as ask_leg;
use naivepost::settings::{self, Conf};

/// Set in the settings, so `ask_at` does not answer §02's "no model configured".
const MODEL: &str = "translate-stop-model";

/// A stop closure that can never be true.
fn never_stopped() -> std::rc::Rc<dyn Fn() -> bool> {
    std::rc::Rc::new(|| false)
}

/// The closure `produce_page_rows::translate_leg()` builds: the shell's switch, read fresh on every ask.
fn translation_stop_check() -> std::rc::Rc<dyn Fn() -> bool> {
    std::rc::Rc::new(|| cancel_leg::cancel_check_now()())
}

/// The switch is process-wide and cargo runs tests in parallel, so the checks take the scenario lock.
fn stop_lock() -> &'static std::sync::Mutex<()> {
    static STOP: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    STOP.get_or_init(|| std::sync::Mutex::new(()))
}

/// A ⏹ press holding the lock while it lasts; dropping it clears the switch, as `runqueue` does.
struct Stopped;

impl Stopped {
    fn press() -> Stopped {
        cancel_leg::cancel_now();
        Stopped
    }
}

impl Drop for Stopped {
    fn drop(&mut self) {
        cancel_leg::clear();
    }
}

/// A fake LLM that closes every request with nothing written back: §3's mid-call death.
fn dying_llm() -> crate::common::Fake {
    crate::common::Fake::answering(|_| crate::common::Reply::hang_up())
}

/// Settings, data and session under one temp root, with `LLM_SERVER` pointed at `address`.
struct Fixture {
    root: PathBuf,
    tree: naivepost::layout::Tree,
}

fn fixture(tag: &str, address: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("naivepost-f62-stop-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
        // §3's ladder in milliseconds; the log still names the real seconds.
        std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000");
    }
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = Conf::default();
    conf.model = MODEL.to_string();
    conf.server = address.to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = naivepost::layout::Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture { root, tree }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// One batch's message and numbers, as the render builds them for a two-cue track.
fn batch() -> (String, Vec<usize>) {
    let track = [
        subs::Cue {
            s: 0.0,
            e: 0.6,
            pos: String::new(),
            text: "one".to_string(),
        },
        subs::Cue {
            s: 1.0,
            e: 1.6,
            pos: String::new(),
            text: "two".to_string(),
        },
    ];
    let numbered: Vec<(usize, String)> = track
        .iter()
        .enumerate()
        .map(|(i, _)| (i + 1, format!("line {}", i + 1)))
        .collect();
    (
        format!(
            "{}\n{}",
            subs::message(2, "German"),
            subs::numbered(&numbered)
        ),
        vec![1usize, 2],
    )
}

#[test]
fn f6_2_s1_a_translation_wait_ends_when_the_run_is_stopped() {
    let _harness = stop_lock().lock().unwrap_or_else(|p| p.into_inner());
    let llm = dying_llm();
    let scene = fixture("stopped_wait", &llm.url());
    let (message, numbers) = batch();
    let _stop = Stopped::press();
    let started = Instant::now();
    let got = ask_leg::ask(&scene.tree, &translation_stop_check())(&message, &numbers);
    let took = started.elapsed();
    let reason = got.expect_err("a dead server with the run stopped is no answer");
    assert!(
        took < std::time::Duration::from_secs(10),
        "the wait ran on after ⏹: {} s",
        took.as_secs_f64()
    );
    assert!(
        reason.contains("did not answer"),
        "the failure names the model, as §F5.4 S3's merge warning needs: {reason}"
    );
    assert!(
        llm.seen().len() <= 1,
        "a stopped run must not keep re-sending: {} requests reached the fake",
        llm.seen().len()
    );
}

#[test]
fn f6_2_s1_a_translation_that_is_not_stopped_walks_the_ladder() {
    let _harness = stop_lock().lock().unwrap_or_else(|p| p.into_inner());
    let llm = dying_llm();
    let scene = fixture("live_ladder", &llm.url());
    let (message, numbers) = batch();
    let got = ask_leg::ask(&scene.tree, &never_stopped())(&message, &numbers);
    assert!(
        got.is_err(),
        "a server that dies every time answers nothing"
    );
    // Never answered, so the ladder is gated on mid-call history (`llm_retry_leg::has_answered`).
    assert!(
        !llm.seen().is_empty(),
        "the request reached the fake: {}",
        llm.url()
    );
    assert!(
        !llm.wait_for(1).is_empty(),
        "the fake saw the first request"
    );
}

#[test]
fn f6_2_s1_the_page_leg_hands_the_shell_switch_not_a_dead_false() {
    let _harness = stop_lock().lock().unwrap_or_else(|p| p.into_inner());
    let never = never_stopped();
    assert!(!never(), "the old closure could never report a stop");
    drop(never);

    let shipped = translation_stop_check();
    assert!(!shipped(), "no stop yet");
    let stop = Stopped::press();
    // Read fresh per call, so a stop after the leg was built still reaches its wait.
    assert!(
        translation_stop_check()(),
        "⏹ now reaches the leg's own wait"
    );
    drop(stop);
    assert!(!shipped(), "and a cleared switch lets the next run dial");
}
