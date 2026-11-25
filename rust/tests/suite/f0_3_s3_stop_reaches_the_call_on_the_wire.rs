//! F0.3 S3 (`spec/03-shell.md`), §02-services#1 and §09 §1: ⏹ reaches the request already on the wire.
//!
//! "Requests ride the run's cancel context, so ⏹ aborts them" — and the first rewrite only asked the switch before a
//! request went out and after its whole body had been read. A thinking model streaming a cut (up to 65 536 tokens),
//! or audio.cpp transcribing an hour, held the worker until the server finished: the status sat on "stopping…", and
//! the server kept working for a client that had gone, so the next run queued behind the abandoned request.
//!
//! These checks put a real socket in front of the two kinds of leg: the watched chat leg (§4's guard around it,
//! `llm_retry_leg::dial`, the door every chat ask goes through) and the plain leg an audio task rides
//! (`server_leg::call_dialed` with no watch, and `audio_task::dial` with the shell's own switch). Each fake keeps
//! the request for eight seconds — streaming a model's reasoning, or saying nothing at all — and notes the moment
//! the client hangs up. ⏹ lands well inside those eight seconds; what is asserted is what the person and the server
//! see: the call comes back at once, reads as stopped (no retry, no "is not answering"), its `requests.tsv` row says
//! `cancelled`, and the server's socket is closed, which is what gives the server its slot back.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use naivepost::cancel_leg;
use naivepost::layout::Tree;
use naivepost::requests::Outcome;
use naivepost::server_leg;
use naivepost::services::{Endpoint, Kind, Server};

const STEP: &str = "f03stop";
const MODEL: &str = "f03-stop-model";
/// How long each fake would keep the request if nobody let go of it: long against every bound asserted below, short
/// enough that the old code's failure costs seconds, not minutes.
const SERVER_KEEPS: Duration = Duration::from_secs(8);
/// When ⏹ lands, measured from the moment the fake took the request.
const STOP_AFTER: Duration = Duration::from_millis(600);
/// "At once", generously: the leg polls the switch every few hundred milliseconds.
const AT_ONCE: Duration = Duration::from_millis(2000);

/// How the fake spends its eight seconds.
#[derive(Clone, Copy)]
enum Talk {
    /// A thinking model: event-stream headers straight away, then a `reasoning_content` delta every 100 ms.
    Thinking,
    /// A server that took the work and has said nothing yet (an hour of audio; a model still reading its prompt).
    Silent,
    /// A server that sent its head and is still sending the body (a wav on its way).
    HeadOnly,
}

/// What the fake saw of its one request.
struct Wire {
    url: String,
    fake: crate::common::Fake,
    /// When the client closed the socket, if it did before the fake was done with it.
    hung_up: Arc<Mutex<Option<Instant>>>,
}

impl Wire {
    fn hung_up(&self) -> Option<Instant> {
        *self.hung_up.lock().expect("the hang-up stamp")
    }

    /// Wait (briefly) for the request to have reached the fake.
    fn wait_for_request(&self) {
        assert!(
            !self.fake.wait_for(1).is_empty(),
            "the request never reached the fake"
        );
    }

    /// Wait (up to `AT_ONCE`) for the client to have hung up.
    fn wait_for_hang_up(&self, from: Instant) -> Option<Duration> {
        while from.elapsed() < AT_ONCE {
            if let Some(at) = self.hung_up() {
                return Some(at.saturating_duration_since(from));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        self.hung_up().map(|at| at.saturating_duration_since(from))
    }
}

fn fake(talk: Talk) -> Wire {
    let hung_up = Arc::new(Mutex::new(None));
    let stamping = hung_up.clone();
    let fake = crate::common::Fake::raw(move |_, stream| serve(stream, talk, &stamping));
    Wire {
        url: fake.url(),
        fake,
        hung_up,
    }
}

fn serve(mut stream: TcpStream, talk: Talk, hung_up: &Arc<Mutex<Option<Instant>>>) {
    // The client sends nothing after its request, so a read that comes back empty IS the hang-up.
    let done = Arc::new(AtomicBool::new(false));
    if let Ok(mut watch) = stream.try_clone() {
        let (done, stamp) = (done.clone(), hung_up.clone());
        std::thread::spawn(move || {
            let mut byte = [0u8; 1];
            let _ = watch.read(&mut byte);
            if !done.load(Ordering::SeqCst) {
                stamp
                    .lock()
                    .expect("the hang-up stamp")
                    .get_or_insert_with(Instant::now);
            }
        });
    }
    let started = Instant::now();
    let gone = || hung_up.lock().expect("the hang-up stamp").is_some();
    match talk {
        Talk::Thinking => {
            let head =
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
            if stream.write_all(head.as_bytes()).is_err() {
                return;
            }
            while started.elapsed() < SERVER_KEEPS && !gone() {
                let delta = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"weighing the cut \"}}]}\n\n";
                if stream.write_all(delta.as_bytes()).is_err() {
                    // A write the peer refused is the hang-up seen from this side.
                    hung_up
                        .lock()
                        .expect("the hang-up stamp")
                        .get_or_insert_with(Instant::now);
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            done.store(true, Ordering::SeqCst);
            let _ = stream.write_all(
                b"data: {\"choices\":[{\"delta\":{\"content\":\"done\"}}]}\n\ndata: [DONE]\n\n",
            );
        }
        Talk::HeadOnly => {
            let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: 44\r\nConnection: close\r\n\r\n";
            if stream.write_all(head.as_bytes()).is_err() {
                return;
            }
            let _ = stream.flush();
            while started.elapsed() < SERVER_KEEPS && !gone() {
                std::thread::sleep(Duration::from_millis(20));
            }
            done.store(true, Ordering::SeqCst);
            let _ = stream.write_all(&[0u8; 44]);
        }
        Talk::Silent => {
            while started.elapsed() < SERVER_KEEPS && !gone() {
                std::thread::sleep(Duration::from_millis(20));
            }
            done.store(true, Ordering::SeqCst);
            let body = r#"{"choices":[{"message":{"content":"done"}}],"text":"done"}"#;
            let _ = stream.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            );
        }
    }
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// The process-wide switch and the working folder are shared by every check here, so they take turns.
fn scenario_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct Scene {
    root: PathBuf,
    tree: Tree,
    paths: naivepost::settings::Paths,
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Scene {
    fn drop(&mut self) {
        // Nothing after this check may inherit its ⏹.
        cancel_leg::clear();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn scene(tag: &str, audio_server: &str) -> Scene {
    let turn = scenario_lock();
    cancel_leg::clear();
    let root = std::env::temp_dir().join(format!("naivepost-f03stop-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let project = root.join("session.naivepost");
    std::fs::create_dir_all(&project).expect("the session folder");
    std::fs::create_dir_all(root.join("cfg/naivepost")).expect("the settings folder");
    let paths = naivepost::settings::Paths {
        config_dir: root.join("cfg/naivepost"),
        data_dir: root.join("data/naivepost"),
    };
    let mut conf = naivepost::settings::Conf::default();
    conf.audio_server = audio_server.to_string();
    conf.model = MODEL.to_string();
    naivepost::settings::save(&paths, &conf).expect("the settings");
    unsafe {
        // An exported address outranks the settings box (§1); cleared so the fake is what answers.
        std::env::set_var("AUDIOCPP_SERVER", "");
        std::env::set_var("XDG_CONFIG_HOME", root.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    Scene {
        tree: Tree::new(&project).expect("a .naivepost folder is a project"),
        root,
        paths,
        _turn: turn,
    }
}

fn endpoint(url: &str) -> Endpoint {
    Endpoint {
        url: url.to_string(),
        key: String::new(),
    }
}

fn chat_body() -> String {
    format!(
        r#"{{"model":"{MODEL}","stream":true,"messages":[{{"role":"user","content":[{{"type":"text","text":"cut this"}}]}}]}}"#
    )
}

/// The last `requests.tsv` row this scene's calls wrote.
fn last_row(tree: &Tree) -> naivepost::requests::Request {
    naivepost::requests::read(tree)
        .expect("requests.tsv reads")
        .pop()
        .expect("the call left a row in requests.tsv")
}

/// One chat ask through the door every flow uses, on a worker, with a ⏹ of its own; returns what came back, when,
/// and the patience lines it logged.
fn chat_then_stop(
    wire: &Wire,
    scene: &Scene,
) -> (
    naivepost::llm_retry_leg::Dialled,
    Duration,
    Duration,
    Vec<String>,
) {
    let stop = Arc::new(AtomicBool::new(false));
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let tree = scene.tree.clone();
    let url = wire.url.clone();
    let (held_stop, held_lines) = (stop.clone(), lines.clone());
    let worker = std::thread::spawn(move || {
        let base = server_leg::base_row(Server::Llm, MODEL, "chat", "", STEP, "cut");
        let dialled = naivepost::llm_retry_leg::dial(
            STEP,
            &tree,
            &base,
            &endpoint(&url),
            &chat_body(),
            &|| held_stop.load(Ordering::SeqCst),
            &|line: &str| held_lines.lock().expect("the log").push(line.to_string()),
            // §3's waits are not what is under test: granted at once, so a retry would show as a second request.
            &|_| true,
        );
        (dialled, Instant::now())
    });
    wire.wait_for_request();
    std::thread::sleep(STOP_AFTER);
    let pressed = Instant::now();
    stop.store(true, Ordering::SeqCst);
    let (dialled, returned) = worker.join().expect("the dial returned");
    let took = returned.saturating_duration_since(pressed);
    let hung_up = wire
        .wait_for_hang_up(pressed)
        .unwrap_or(Duration::from_secs(3600));
    let said = lines.lock().expect("the log").clone();
    (dialled, took, hung_up, said)
}

fn assert_read_as_stopped(why: &str, said: &[String], asked: usize) {
    assert!(
        why.contains("cancelled"),
        "a stopped call reads as stopped, not as a server fault: {why}"
    );
    assert!(
        !why.contains("is not answering") && !why.contains("failed attempt"),
        "⏹ is not the server failing: {why}"
    );
    assert!(
        said.iter()
            .all(|line| !line.contains("asked again") && !line.contains("went away")),
        "no retry is spent on a stopped call: {said:?}"
    );
    assert_eq!(asked, 1, "one request reached the server, and no retry");
}

#[test]
fn f0_3_s3_stop_lets_go_of_a_thinking_model_still_streaming() {
    let wire = fake(Talk::Thinking);
    let scene = scene("thinking", "http://127.0.0.1:1");
    let (dialled, took, hung_up, said) = chat_then_stop(&wire, &scene);
    assert!(
        took < AT_ONCE,
        "⏹ reaches the call in flight: it came back {took:?} after the press, the server streaming on for {SERVER_KEEPS:?}"
    );
    let why = dialled
        .answer
        .expect_err("a stopped call is no answer, however much reasoning arrived");
    assert_read_as_stopped(&why, &said, wire.fake.seen().len());
    assert!(
        hung_up < AT_ONCE,
        "the server is let go of (its socket closed) {hung_up:?} after the press, so its slot is free for the next run"
    );
    assert_eq!(
        last_row(&scene.tree).outcome,
        Outcome::Cancelled,
        "§10's row says what ended it"
    );
}

#[test]
fn f0_3_s3_stop_lets_go_of_a_chat_still_waiting_for_its_first_byte() {
    let wire = fake(Talk::Silent);
    let scene = scene("first-byte", "http://127.0.0.1:1");
    let (dialled, took, hung_up, said) = chat_then_stop(&wire, &scene);
    assert!(
        took < AT_ONCE,
        "⏹ reaches a call whose answer has not begun: it came back {took:?} after the press"
    );
    let why = dialled.answer.expect_err("a stopped call is no answer");
    assert_read_as_stopped(&why, &said, wire.fake.seen().len());
    assert!(
        hung_up < AT_ONCE,
        "the server's socket closed {hung_up:?} after the press"
    );
    assert_eq!(last_row(&scene.tree).outcome, Outcome::Cancelled);
}

#[test]
fn f0_3_s3_stop_lets_go_of_an_audio_task_on_the_wire() {
    // The plain leg (no §4 watch): an audio.cpp task that runs as long as its audio does.
    let wire = fake(Talk::Silent);
    let scene = scene("audio-leg", &wire.url);
    let stop = Arc::new(AtomicBool::new(false));
    let tree = scene.tree.clone();
    let url = wire.url.clone();
    let held = stop.clone();
    let worker = std::thread::spawn(move || {
        let base = server_leg::base_row(Server::Audio, "asr-model", "POST", "", "Prepare", "asr");
        let envelope = br#"{"model":"asr-model","request":{"audio":"/v1/ui/files/a.wav"}}"#;
        let (row, reply) = server_leg::call_dialed(
            &tree,
            &base,
            &server_leg::Dial {
                server: Server::Audio,
                endpoint: &endpoint(&url),
                kind: Kind::RunTask,
                job: None,
                body: Some(envelope),
                filename: None,
                cancelled: &|| held.load(Ordering::SeqCst),
                liveness: None,
                waited_ms: 0,
                delta: None,
                budget: None,
                attempt: 1,
            },
        );
        (row, reply, Instant::now())
    });
    wire.wait_for_request();
    std::thread::sleep(STOP_AFTER);
    let pressed = Instant::now();
    stop.store(true, Ordering::SeqCst);
    let (row, reply, returned) = worker.join().expect("the task leg returned");
    let took = returned.saturating_duration_since(pressed);
    assert!(
        took < AT_ONCE,
        "⏹ reaches an audio task in flight: it came back {took:?} after the press"
    );
    let why = reply.expect_err("a stopped task is no answer");
    assert!(why.contains("cancelled"), "{why}");
    assert!(!why.contains("is not answering"), "{why}");
    assert_eq!(row.outcome, Outcome::Cancelled, "the row says cancelled");
    let hung_up = wire
        .wait_for_hang_up(pressed)
        .unwrap_or(Duration::from_secs(3600));
    assert!(
        hung_up < AT_ONCE,
        "audio.cpp's socket closed {hung_up:?} after the press"
    );
}

#[test]
fn f0_3_s3_the_shells_own_stop_reaches_a_transcription_on_the_wire() {
    // The same, through the door Prepare's ASR takes and the switch `RunBar::press_stop` throws.
    let wire = fake(Talk::Silent);
    let scene = scene("asr-door", &wire.url);
    let tree = Some(scene.tree.clone());
    let paths = scene.paths.clone();
    let worker = std::thread::spawn(move || {
        let reply = naivepost::audio_task::dial(
            &tree,
            &paths,
            naivepost::audio_task::Ask {
                step: "Prepare",
                job: "asr",
                task: "asr",
            },
            "asr-model",
            &serde_json::json!({"model": "asr-model", "request": {"audio": "/v1/ui/files/a.wav"}}),
        );
        (reply, Instant::now())
    });
    wire.wait_for_request();
    std::thread::sleep(STOP_AFTER);
    let pressed = Instant::now();
    cancel_leg::cancel_now();
    let (reply, returned) = worker.join().expect("the ASR door returned");
    let took = returned.saturating_duration_since(pressed);
    assert!(
        took < AT_ONCE,
        "⏹ reaches the transcription in flight: it came back {took:?} after the press"
    );
    let why = reply.expect_err("a stopped transcription is no answer");
    assert!(why.contains("cancelled"), "{why}");
    let hung_up = wire
        .wait_for_hang_up(pressed)
        .unwrap_or(Duration::from_secs(3600));
    assert!(
        hung_up < AT_ONCE,
        "audio.cpp let go {hung_up:?} after the press"
    );
    assert_eq!(last_row(&scene.tree).outcome, Outcome::Cancelled);
}

#[test]
fn f0_3_s3_the_shells_own_stop_reaches_a_synthesis_on_the_wire() {
    // The voice's own leg (`speak_leg::speech_call`, dialled by hand because a wav is bytes): a long line is long work,
    // and ⏹ is not left waiting for it (§02 §1: only the sd.cpp submit and poll go out without the cancel context).
    let wire = fake(Talk::Silent);
    let scene = scene("speech", &wire.url);
    let tree = scene.tree.clone();
    let url = wire.url.clone();
    let worker = std::thread::spawn(move || {
        let reply = naivepost::speak_leg::speech_call(
            &tree,
            &endpoint(&url),
            &serde_json::json!({"model": "tts-model", "input": "a long line"}),
        );
        (reply, Instant::now())
    });
    wire.wait_for_request();
    std::thread::sleep(STOP_AFTER);
    let pressed = Instant::now();
    cancel_leg::cancel_now();
    let (reply, returned) = worker.join().expect("the speech leg returned");
    let took = returned.saturating_duration_since(pressed);
    assert!(
        took < AT_ONCE,
        "⏹ reaches the synthesis in flight: it came back {took:?} after the press"
    );
    let why = reply.expect_err("a stopped synthesis is no answer");
    assert!(why.contains("cancelled"), "{why}");
    assert!(!why.contains("is not answering"), "{why}");
    let hung_up = wire
        .wait_for_hang_up(pressed)
        .unwrap_or(Duration::from_secs(3600));
    assert!(
        hung_up < AT_ONCE,
        "audio.cpp let go {hung_up:?} after the press"
    );
    assert_eq!(last_row(&scene.tree).outcome, Outcome::Cancelled);
}

#[test]
fn f0_3_s3_the_shells_own_stop_reaches_a_synthesis_whose_body_is_still_coming() {
    let wire = fake(Talk::HeadOnly);
    let scene = scene("speech-body", &wire.url);
    let tree = scene.tree.clone();
    let url = wire.url.clone();
    let (sender, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let reply = naivepost::speak_leg::speech_call(
            &tree,
            &endpoint(&url),
            &serde_json::json!({"model": "tts-model", "input": "a long line"}),
        );
        let _ = sender.send(reply);
    });
    wire.wait_for_request();
    std::thread::sleep(STOP_AFTER);
    cancel_leg::cancel_now();
    let reply = answered
        .recv_timeout(AT_ONCE)
        .expect("⏹ reaches a synthesis whose wav is still arriving");
    let why = reply.expect_err("a stopped synthesis is no answer");
    assert!(why.contains("cancelled"), "{why}");
    assert_eq!(last_row(&scene.tree).outcome, Outcome::Cancelled);
}
