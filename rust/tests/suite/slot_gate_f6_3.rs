//! F6.3 §4's gate through the doors the program dials: a real request held on a real socket while a second is
//! asked — the waiting line, ⏹ ending a wait, the wait in `requests.tsv`. Each test has its own loopback port.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use naivepost::audio_task::{self, Ask};
use naivepost::bodies::{self, ServerPath};
use naivepost::settings::{self, Conf, Paths};
use naivepost::slot_gate;
use naivepost::ui;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Its own settings folder (audio and image boxes at one fake) and session folder, so `requests.tsv` has one writer.
struct Scene {
    paths: Paths,
    project: PathBuf,
    root: PathBuf,
}

/// `cwd` and `XDG_*` are process-wide and every door re-reads them, so a scenario must be pinned, until dropped:
/// its dials log after they return.
struct SceneGuard {
    scene: Scene,
    _pin: Pin,
}

impl std::ops::Deref for SceneGuard {
    type Target = Scene;
    fn deref(&self) -> &Scene {
        &self.scene
    }
}

static SCENARIO: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();

/// Held by name so its owner is visible at the `let`; a pinned scenario's dials finish on their own threads.
struct Pin {
    _held: std::sync::MutexGuard<'static, ()>,
}

impl Scene {
    fn new(label: &str, url: &str) -> Scene {
        Self::new_with_sd(label, url, url)
    }

    /// The draw box pointed somewhere of its own (two models, one machine).
    fn new_with_sd(label: &str, url: &str, sd_url: &str) -> Scene {
        let root = std::env::temp_dir().join(format!(
            "np-f63gate-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("cfg/naivepost")).expect("config folder");
        std::fs::create_dir_all(root.join("data/naivepost")).expect("data folder");
        let project = root.join("session.naivepost");
        std::fs::create_dir_all(&project).expect("session folder");
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let mut conf = Conf::default();
        conf.audio_server = url.to_string();
        conf.sd_server = sd_url.to_string();
        settings::save(&paths, &conf).expect("the conf");
        Scene {
            paths,
            project,
            root,
        }
    }

    fn pin(self) -> SceneGuard {
        let guard = SCENARIO
            .get_or_init(|| Mutex::new(()))
            .lock()
            // A failed scenario's lock is still ours to hand on; panicking would turn one failure into five.
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::env::set_current_dir(&self.root).expect("cwd pinned to the scenario root");
        unsafe {
            // `from_environment()` appends `naivepost`, so the pin names the parent of `Scene::paths`' folders.
            std::env::set_var("XDG_CONFIG_HOME", self.root.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", self.root.join("data"));
        }
        SceneGuard {
            scene: self,
            _pin: Pin { _held: guard },
        }
    }

    fn tree(&self) -> naivepost::layout::Tree {
        naivepost::layout::Tree::new(&self.project).expect("a .naivepost folder is a project")
    }
}

/// An inherited `SD_SERVER` would outrank the conf and point a draw at a port nothing serves.
fn pin_env() {
    std::env::remove_var("NAIVEPOST_TTS_URL");
    // Cleared rather than removed: an exported value outranks the conf by §1's precedence.
    std::env::set_var("AUDIOCPP_SERVER", "");
    std::env::set_var("SD_SERVER", "");
    // HOME too, so nothing outside the scenario outranks the conf it wrote (§1).
    std::env::set_var("HOME", std::env::temp_dir());
}

/// Reads each request and answers nothing until released, one release per request, in any order.
struct Held {
    permits: Arc<Mutex<usize>>,
    arrived: Arc<std::sync::atomic::AtomicBool>,
    queue: Arc<std::sync::atomic::AtomicUsize>,
}

impl Held {
    fn release(&self) {
        let mut permits = self.permits.lock().expect("the permit count");
        *permits += 1;
    }
    /// Marks the queue's depth on the way in, so a waiter (which never reaches the socket) is visible.
    fn wait_arrived(&self, arrived: &mut bool) {
        *arrived = false;
        self.queue.fetch_add(1, Ordering::SeqCst);
        let ok = wait_for(Duration::from_secs(15), || {
            self.arrived.load(Ordering::SeqCst)
        });
        self.queue.fetch_sub(1, Ordering::SeqCst);
        self.arrived.store(false, Ordering::SeqCst);
        *arrived = ok;
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.release();
    }
}

/// Requests handed and not yet answered: tells a dial parked in the gate from one on the wire.
#[derive(Default, Clone)]
struct Tally {
    live: Arc<std::sync::atomic::AtomicUsize>,
}

impl Tally {
    fn here(&self) -> usize {
        self.live.load(Ordering::SeqCst)
    }
}

/// `answer` is chosen by path, so one server serves the ASR task, the speech POST and the draw submit.
fn held_server(answer: fn(&str) -> (String, Vec<u8>)) -> (String, Held, Tally) {
    let tally = Tally::default();
    let live = tally.live.clone();
    let outstanding = Arc::new(Mutex::new(0usize));
    let permits = outstanding.clone();
    let arrived = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let noted = arrived.clone();
    let fake = crate::common::Fake::raw(move |seen, stream| {
        noted.store(true, Ordering::SeqCst);
        live.fetch_add(1, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let mut open = permits.lock().expect("the permit count");
            if *open > 0 {
                *open -= 1;
                break;
            }
            drop(open);
            if Instant::now() > deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let (content_type, body) = answer(&seen.path);
        crate::common::fake::write_reply(
            stream,
            &crate::common::Reply::ok(body).typed(&content_type),
        );
        live.fetch_sub(1, Ordering::SeqCst);
    });
    (
        fake.url(),
        Held {
            permits: outstanding,
            arrived,
            queue: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        },
        tally,
    )
}

fn asr_answer(_path: &str) -> (String, Vec<u8>) {
    (
        "application/json".to_string(),
        br#"{"text":"hello there","words":[]}"#.to_vec(),
    )
}

fn wait_until(check: impl Fn() -> bool, why: &str) {
    assert!(wait_for(Duration::from_secs(15), check), "timed out: {why}");
}

/// Much shorter than [`wait_until`]'s budget: this judges a waiter, that one a hand-off.
const PARKED_MS: u64 = 3000;

fn wait_for(budget: Duration, check: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + budget;
    while !check() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// Every dial here answers within 100 ms of reaching the fake, so a thread alive after [`PARKED_MS`] is parked in
/// the gate; a plain sleep-then-`is_finished` cannot say that.
fn parked(handle: &std::thread::JoinHandle<impl Send>) -> bool {
    wait_for(Duration::from_millis(PARKED_MS), || handle.is_finished())
}

fn on_the_wire(held: &Held) -> bool {
    let mut landed = false;
    held.wait_arrived(&mut landed);
    landed
}

/// `why` is echoed into the failure, so a hung thread reads as the rule it broke.
fn still_parked(handle: &std::thread::JoinHandle<impl Send>, why: &str) {
    assert!(!parked(handle), "{why}");
}

fn dial_asr(scene: &Scene, step: &str, model: &str) -> Result<String, String> {
    let audio = ServerPath::from_upload("/uploads/c00.wav").expect("absolute");
    audio_task::dial(
        &Some(scene.tree()),
        &scene.paths,
        Ask {
            step,
            job: "c00.wav",
            task: "asr",
        },
        model,
        &bodies::asr_body(model, &audio, "en"),
    )
}

/// The sink is thread-local, so a worker copies its own lines after its dial returns and hands them back.
fn take_logs(from: usize) -> Vec<String> {
    ui::window_logs()[from..].to_vec()
}

struct Dial {
    ok: bool,
    err: Option<String>,
    logs: Vec<String>,
}

fn dial_thread(
    paths: Paths,
    project: PathBuf,
    root: PathBuf,
    step: &'static str,
    model: &'static str,
) -> std::thread::JoinHandle<Dial> {
    std::thread::spawn(move || {
        let from = ui::window_logs().len();
        let scene = Scene {
            paths,
            project,
            root,
        };
        let outcome = dial_asr(&scene, step, model);
        Dial {
            ok: outcome.is_ok(),
            err: outcome.err(),
            logs: take_logs(from),
        }
    })
}

fn dial_async(
    scene: &Scene,
    step: &'static str,
    model: &'static str,
) -> std::thread::JoinHandle<Dial> {
    dial_thread(
        scene.paths.clone(),
        scene.project.clone(),
        scene.root.clone(),
        step,
        model,
    )
}

#[test]
fn f6_3_s2_a_waiting_step_says_the_line_once_and_first_come_first_served_holds() {
    pin_env();
    let (url, held, tally) = held_server(asr_answer);
    let _pin = Scene::new("once", &url).pin();
    let scene = &_pin;
    let model = "f63-once-asr";

    let first = dial_async(scene, "Prepare", model);
    assert!(on_the_wire(&held), "the first dial reached the server");
    let holders = slot_gate::holders(&url);
    assert_eq!(holders.len(), 1, "one slot, one holder: {holders:?}");
    let busy = holders[0].clone();

    let second = dial_async(scene, "Marking", model);
    // The waiter never reaches the socket: still alive after PARKED_MS with the fake seeing nothing new.
    still_parked(
        &second,
        "the second request waits rather than going out: the voice has ONE slot",
    );
    assert_eq!(
        tally.here(),
        1,
        "the waiter is parked in the gate, not on the wire: {}",
        tally.here()
    );

    held.release();
    // One release per request: releasing twice up front would answer both and prove nothing about the hand-off.
    let first_done = first.join().expect("first ends");
    assert!(
        first_done.ok,
        "the first dial succeeded: {:?}",
        first_done.err
    );
    // The waiter is admitted only now, so it needs its own release.
    held.release();
    wait_until(
        || second.is_finished(),
        "the freed slot went to whoever waited first",
    );
    let second_done = second.join().expect("second ends");
    assert!(second_done.ok, "the second succeeded after the wait");

    let said: Vec<String> = second_done
        .logs
        .iter()
        .filter(|line| line.contains("waiting for") && line.contains("busy with"))
        .cloned()
        .collect();
    assert_eq!(
        said.len(),
        1,
        "the line is said ONCE per queueing spell, not per poll: {said:?}"
    );
    // The per-ask `#N` `slot_gate::hold` keys the queue with is the queue's, not the person's.
    let busy = busy.split('#').next().unwrap_or(&busy).to_string();
    assert!(
        said[0].starts_with(">>> Marking:")
            && said[0].contains(&format!("waiting for {url} -- busy with {busy}"))
            && !said[0].contains('#'),
        "§4 spells the step, the server and the holder: {}",
        said[0]
    );
    wait_until(
        || slot_gate::holders(&url).is_empty(),
        "both slots came back",
    );
}

#[test]
fn f6_3_s2_the_wait_is_cancellable_by_stop() {
    pin_env();
    let (url, held, _tally) = held_server(asr_answer);
    let _pin = Scene::new("stop", &url).pin();
    let scene = &_pin;
    let model = "f63-stop-asr";

    let first = dial_async(scene, "Prepare", model);
    assert!(
        on_the_wire(&held),
        "the first dial is on the wire with the only slot"
    );
    let queued = dial_async(scene, "Marking", model);
    // Queued before the stop, so this is a cancelled wait and not a dial that never asked.
    still_parked(&queued, "the second ask was queued before the stop came");
    naivepost::cancel_leg::cancel_now();
    wait_until(|| queued.is_finished(), "⏹ ended the wait");
    let outcome = queued.join().expect("the queued dial returned");
    assert!(
        !outcome.ok,
        "a request that waited and was stopped reports a refusal, not a reply"
    );
    assert!(
        outcome.logs.iter().any(|line| line.contains("waiting for")),
        "it really was waiting when the stop came: {:?}",
        outcome.logs
    );
    naivepost::cancel_leg::clear();
    held.release();
    let _ = first.join();
    wait_until(
        || slot_gate::holders(&url).is_empty(),
        "the held slot came back with its call",
    );
}

/// The holder is another step: the sentence names it.
#[test]
fn f6_3_s4_a_queued_step_names_the_step_it_waited_behind() {
    pin_env();
    let (url, held, tally) = held_server(asr_answer);
    let _pin = Scene::new("names", &url).pin();
    let scene = &_pin;

    let model_a = "f63-names-other";
    let first = dial_async(scene, "Prepare", model_a);
    assert!(on_the_wire(&held), "the first dial holds the slot");
    let second = dial_async(scene, "Marking", model_a);
    still_parked(&second, "the waiter never reached the server");
    assert_eq!(
        tally.here(),
        1,
        "the waiting request never reached the server: {}",
        tally.here()
    );
    held.release();
    assert!(first.join().expect("first done").ok);
    held.release();
    held.release();
    wait_until(|| second.is_finished(), "the waiter went in");
    let second_done = second.join().expect("second done");
    assert!(second_done.ok);
    assert!(
        second_done
            .logs
            .iter()
            // The holder carries the gate's ask `#N`.
            .any(|line| line.contains(">>> Marking") && line.contains("busy with Prepare")),
        "§4's prototype line names the step it queued behind: {:?}",
        second_done.logs
    );
}

/// Its own test: two scenarios cannot be pinned at once.
#[test]
fn f6_3_s4_a_step_behind_its_own_earlier_call_waits_silently() {
    pin_env();
    let (url2, held2, _tally2) = held_server(asr_answer);
    let _pin2 = Scene::new("names-self", &url2).pin();
    let scene2 = &_pin2;
    let model_b = "f63-names-self";
    let one = dial_async(scene2, "Publish", model_b);
    assert!(on_the_wire(&held2), "the first of the two is on the wire");
    let two = dial_async(scene2, "Publish", model_b);
    still_parked(&two, "the second of the pair is queued behind the first");
    held2.release();
    assert!(one.join().expect("one done").ok);
    held2.release();
    wait_until(|| two.is_finished(), "the second of the pair went in");
    let two_done = two.join().expect("two done");
    assert!(two_done.ok);
    // §4's line names another step's slot; the holder in brackets is this step's own ask.
    assert!(
        two_done
            .logs
            .iter()
            .all(|line| !line.contains("waited for the LLM") && !line.contains("busy with Publish")),
        "a step behind its own earlier call says nothing about whom it waited for: {:?}",
        two_done.logs
    );
}

/// The column §10 gives it.
#[test]
fn f6_3_s2_a_slot_wait_lands_in_the_requests_row() {
    pin_env();
    let (url, held, _tally) = held_server(asr_answer);
    let _pin = Scene::new("row", &url).pin();
    let scene = &_pin;
    let model = "f63-row-asr";

    let first = dial_async(scene, "Prepare", model);
    assert!(on_the_wire(&held), "the first dial holds the slot");
    let second = dial_async(scene, "Marking", model);
    still_parked(&second, "the second ask is queued behind the first");
    held.release();
    assert!(first.join().expect("first").ok);
    held.release();
    wait_until(|| second.is_finished(), "the waiter went in");
    held.release();
    assert!(second.join().expect("second").ok);

    let rows = std::fs::read_to_string(scene.tree().requests_tsv()).expect("requests.tsv");
    let row = rows.lines().last().expect("a row");
    let fields: Vec<&str> = row.split('\t').collect();
    let wait_field = fields.get(12).copied().unwrap_or_default();
    assert!(
        !wait_field.is_empty(),
        "the waiting row records its wait: {row}"
    );
    let secs: f64 = wait_field.parse().expect("the wait column is seconds");
    assert!(secs > 0.0, "and it is a positive number: {row}");
}
