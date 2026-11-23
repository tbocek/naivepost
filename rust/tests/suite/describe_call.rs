//! §02-services.md **§2 Model roles**, the "what is on screen" row: a footage source's frames go to
//! the LLM **with vision**, **thinking off**, **four frames a call**, and the answer is one EVENT per
//! frame plus a running STATE.
//!
//! Item id: `sec_02_services_2_model_roles_which_job_asks_which_server`. Before [`naivepost::describe_call`]
//! existed, `src/describe.rs` made no request of any kind: it held F1.7's rules and said so in its own
//! header ("the model call is not made here at all"), and nothing else made it — `grep -n
//! 'server_leg\|llm_request' src/describe.rs` was empty and stayed empty. These tests drive the stage
//! the Prepare walk reaches (`run_stages::plan` → the `VISION_TASK` row → `describe_call::run_task`)
//! against a loopback LLM that answers with the §3.2 tool calls, pointed at through the Settings box
//! exactly as §1's re-read-per-request seam allows. So what is proven is the program's request and the
//! program's two files, not a substitute's.
//!
//! **s5** covers the row: the four frames and the thinking flag on the wire, the EVENT/STATE pair on
//! disk, the cache that makes an unchanged chunk free, and the plan that keeps a call at four frames.

use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use naivepost::clock::frame_name;
use naivepost::describe::{self, FRAMES_PER_REQ};
use naivepost::services;
use naivepost::settings::{self, Conf, Paths};

/// The env and the working folder belong to the process, and cargo runs these tests as threads. Every walk
/// test takes them (see `Scene::enter`), one at a time, exactly as `tests/suite/separation_run.rs` does.
static ENV: Mutex<()> = Mutex::new(());

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// The §3.2 answer for a four-frame batch: one `record_event` per frame and a `set_state`, which is
/// what the row says the job answers with. Held as one string because the fake replies to every ask
/// with it — the point is that the program's own tool surface turns it into the two files.
const FOUR_EVENTS: &str = r#"{"choices":[{"message":{"content":"","tool_calls":[
 {"function":{"name":"record_event","arguments":"{\"frame\":1,\"text\":\"a lecture slide appears\"}"}},
 {"function":{"name":"record_event","arguments":"{\"frame\":2,\"text\":\"the speaker writes a formula\"}"}},
 {"function":{"name":"record_event","arguments":"{\"frame\":3,\"text\":\"same\"}"}},
 {"function":{"name":"record_event","arguments":"{\"frame\":4,\"text\":\"the class looks up\"}"}},
 {"function":{"name":"set_state","arguments":"{\"text\":\"mid-lecture, board half full\"}"}},
 {"function":{"name":"finish","arguments":"{}"}}
]}}]}"#;

/// The §3.2 answer for a batch of ANY size: a `record_event` for every frame of it, then a
/// `set_state`, then `finish`. One builder rather than one const per chunk size because the last
/// chunk of nine frames at four a call is a batch of ONE, and an answer written for four frames would
/// report that chunk as incomplete for a reason that has nothing to do with what is being checked.
fn events_answer(frames: usize) -> String {
    let mut calls = String::new();
    for frame in 1..=frames {
        calls.push_str(&format!(
            "{{\"function\":{{\"name\":\"record_event\",\"arguments\":\"{{\\\"frame\\\":{frame},\\\"text\\\":\\\"frame {frame} of the take\\\"}}\"}}}},"
        ));
    }
    calls.push_str(
        "{\"function\":{\"name\":\"set_state\",\"arguments\":\"{\\\"text\\\":\\\"mid-lecture, board half full\\\"}\"}},",
    );
    calls.push_str("{\"function\":{\"name\":\"finish\",\"arguments\":\"{}\"}}");
    format!("{{\"choices\":[{{\"message\":{{\"content\":\"\",\"tool_calls\":[{calls}]}}}}]}}")
}

/// The reply marker that means "answer each request with exactly the frames it carried"; see `serve`.
const BY_SIZE: &str = "@by-size";

/// A prefix on the answer: a request carrying a `tools` key gets a 400 naming the field, as a server without
/// tool support answers; one without it gets the rest of the answer.
const REFUSE_TOOLS: &str = "@refuse-tools:";

/// What the fake answers with, and how many chat asks it has taken.
struct Fake {
    url: String,
    asks: std::sync::Arc<Mutex<Asks>>,
    /// The reply it gives, read at ask time so a test can answer the size of the batch it was actually
    /// sent — which is what `events_answer` is for.
    answer: std::sync::Arc<Mutex<String>>,
    /// Replies given one per ask, in order, before `answer` is used ([`Fake::script`]).
    script: std::sync::Arc<Mutex<std::collections::VecDeque<String>>>,
}

#[derive(Default)]
struct Asks {
    /// One entry per chat request received: the path it came to and its body.
    bodies: Vec<ChatAsk>,
}

#[derive(Debug, Clone)]
struct ChatAsk {
    path: String,
    body: String,
}

type Mutex<T> = std::sync::Mutex<T>;

impl Fake {
    /// A fake LLM that answers every `POST /v1/chat/completions` with `answer`.
    fn start(answer: String) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("a local address").port();
        let asks = std::sync::Arc::new(Mutex::new(Asks::default()));
        let recorder = asks.clone();
        let held = std::sync::Arc::new(Mutex::new(answer));
        let replies = held.clone();
        let script = std::sync::Arc::new(Mutex::new(std::collections::VecDeque::new()));
        let scripted = script.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let recorder = recorder.clone();
                let replies = replies.clone();
                // Taken on the accept thread, so the asks get the script in the order they arrived.
                let next: Option<String> = scripted.lock().expect("the script lock").pop_front();
                std::thread::spawn(move || {
                    let answer =
                        next.unwrap_or_else(|| replies.lock().expect("the reply lock").clone());
                    if let Some(ask) = serve(stream, &answer) {
                        if let Ok(mut row) = recorder.lock() {
                            row.bodies.push(ask);
                        }
                    }
                });
            }
        });
        Fake {
            url: format!("http://127.0.0.1:{port}"),
            asks,
            answer: held,
            script,
        }
    }

    /// Answer the next asks with `replies`, one each in order; after them, the answer the fake started with.
    fn script(&self, replies: Vec<String>) {
        self.script.lock().expect("the script lock").extend(replies);
    }

    /// Reply sizes: when set, each ask is answered with a `record_event` for exactly the frames THAT ask
    /// carried (counted off the request's own picture parts), which is the only way a chunk-size test can
    /// prove the batch the stage chose. Unset, the fake answers with whatever it was started with.
    fn answer_batch_sizes(&self) {
        *self.answer.lock().expect("the reply lock") = BY_SIZE.to_string();
    }

    /// The chat requests this fake has recorded. Recording happens on the connection's own thread, so
    /// a reply can return before its entry is in the list; callers wait for the count they expect, the
    /// same way `tests/suite/separation_run.rs` does.
    fn waited(&self, count: usize) -> Vec<ChatAsk> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let seen = self.asks.lock().expect("the record lock").bodies.clone();
            if seen.len() >= count || std::time::Instant::now() > deadline {
                return seen;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Whether any request reached this fake since the last `waited`. A walk that fails at the wire never
    /// returns, so "did it dial anything at all" cannot be read from its `Result`; this can, and the
    /// chunk-size test below is where it matters: a walk that asked nothing would otherwise be told apart
    /// from one that asked the wrong number only by an empty list.
    fn saw_any_ask(&self) -> bool {
        !self.asks.lock().expect("the record lock").bodies.is_empty()
    }
}

fn serve(mut stream: TcpStream, answer: &str) -> Option<ChatAsk> {
    let mut reader = std::io::BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    let _ = reader.read_line(&mut line);
    let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
    let mut length = 0usize;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? == 0 || header.trim().is_empty() {
            break;
        }
        if header.to_ascii_lowercase().starts_with("content-length:") {
            length = header
                .split(':')
                .nth(1)
                .unwrap_or("0")
                .trim()
                .parse()
                .unwrap_or(0);
        }
    }
    let mut body = vec![0u8; length];
    if length > 0 {
        let _ = reader.read_exact(&mut body);
    }
    // The reply is chosen from the request, because one fake answers several chunk sizes: `BY_SIZE` means
    // "one record_event per picture THIS request carried", which is the only way a chunk-size test can
    // prove the batch the stage chose without the answer giving away the frame count first.
    let (refusing, answer) = match answer.strip_prefix(REFUSE_TOOLS) {
        Some(rest) => (true, rest),
        None => (false, answer),
    };
    let offered = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .is_some_and(|value| value.get("tools").is_some());
    if refusing && offered {
        let payload = r#"{"error":{"message":"the requested tools field is not supported by this server","type":"invalid_request_error"}}"#;
        let framed = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        let _ = stream.write_all(framed.as_bytes());
        let _ = stream.flush();
        let _ = stream.shutdown(std::net::Shutdown::Both);
        return Some(ChatAsk {
            path,
            body: String::from_utf8_lossy(&body).into_owned(),
        });
    }
    let text = match answer {
        BY_SIZE => events_answer(
            String::from_utf8_lossy(&body)
                .matches("\"image_url\"")
                .count(),
        ),
        fixed => fixed.to_string(),
    };
    let payload = text.as_str();
    let framed = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let _ = stream.write_all(framed.as_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Both);
    Some(ChatAsk {
        path,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

/// What the scene hands the stage as its conf, and what `leg_conf` returns: the fake's address, or the
/// dead address the one "no server" scene plants for itself.
const UNUSED: &str = "http://unused.invalid";

/// The User Context every scene writes into its project file, and the one its request is asserted to
/// carry. Named once because `Scene::enter` re-saves the project on every entry (see its note) and the
/// two copies must never drift.
const SCENE_CONTEXT: &str = "a lecture on linear algebra";

/// The step the scenes space their frames on: describe's heartbeat, one frame every 20 s inside a scene, so
/// every frame the stage picks is one the scene planted (see `Scene::new`).
const SCENE_INTERVAL: f64 = naivepost::text_gate::HEARTBEAT_S;

/// One footage source, its frames and scaled copies on disk, and its own settings folder pointing at
/// its own fake LLM.
///
/// The scene is passed to the doors explicitly (`tree`/`paths`), but the WALK still needs the process's
/// env -- the settings folder through `XDG_CONFIG_HOME` and the session as the working folder -- because
/// that is how the app resolves both, so every walk enters the scene and takes the ENV lock (`walk`
/// below). cargo runs these tests as threads of one process, so two walks in flight would otherwise
/// move each other's cwd and settings folder mid-request, and `ask`'s re-read of the conf (§1's
/// re-read-per-request seam) would dial a server that is not this scene's.
struct Scene {
    root: PathBuf,
    paths: Paths,
    /// The fake's address, written to this scene's OWN settings folder and to no other. Written by
    /// `Scene::new` alone -- never by another thread's env -- so `leg_conf` below answers what THIS scene
    /// points at however the process's `XDG_CONFIG_HOME` is moving underneath it.
    server: String,
    /// Set when a test writes its own project file, so `enter` stops restoring the default one.
    project_locked: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Scene {
    fn new(label: &str, frames: usize, llm_url: &str) -> Scene {
        // Frames on describe's heartbeat (20 s), not on the extraction grid: `describe::pick_frames` walks one
        // frame every heartbeat inside a scene, so a folder spaced
        // any finer than that is asked for pictures that were never written, and `describe_scale::ensure`
        // names the missing one and fails the stage before a request goes out -- which reads to a test as
        // "the fake was asked 0 times". `is_every_frame` refuses a source spaced finer than the
        // grid outright as an every-frame extraction. Both rules are about the interval, so this is the one
        // spacing that lets the stage reach the wire.
        let interval = SCENE_INTERVAL;
        // The folder is named for THIS process, not just for the test: cargo runs every test binary
        // concurrently (`just test`), and a sibling binary that reuses this prefix would `remove_dir_all`
        // a scene out from under a walk in flight -- which reaches the stage as "no scaled frame ... to
        // describe", because the `.llmframes/` copies are gone mid-request.
        let root = std::env::temp_dir().join(format!(
            "np-desc-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let session = root.join("session.naivepost");
        std::fs::create_dir_all(&session).expect("the session folder");
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        // One footage row, described in the project file the walk loads.
        let project = naivepost::project::Project {
            sources: vec![naivepost::project::Source {
                path: "project:sources/lecture.mkv".to_string(),
                footage: true,
                narrator: 0,
                sepvoice: false,
                tracks: vec![],
                sound_off: false,
                sound_from: Vec::new(),
                group: String::new(),
                clip: false,
            }],
            context: SCENE_CONTEXT.to_string(),
            ..Default::default()
        };
        naivepost::project::save(&project, &session).expect("the session file");
        let lane = "lecture".to_string();
        // F1.6's output: the grid on the frames' own clock, plus F1.7's scaled copies beside them.
        let frames_dir = naivepost::layout::Tree::new(&session)
            .expect("the tree")
            .frames_dir(&lane);
        let llm_dir = naivepost::layout::Tree::new(&session)
            .expect("the tree")
            .llm_frames_dir(&lane);
        std::fs::create_dir_all(&frames_dir).expect("the frames folder");
        std::fs::create_dir_all(&llm_dir).expect("the scaled folder");
        for index in 0..frames {
            // `frames_on_disk` reads the seconds out of the names with `clock::read_frame` — whose
            // epoch is the one `clock::frame_name` writes from — and rebases them on the earliest
            // picture that exists, so a name at the epoch reads as 0.0 s and the rest follow on the
            // grid. The `.llmframes/` copy carries the stored frame's own name, because
            // `describe::scaled_name` looks it up from the folder's first instant (`describe_scale::name_base`).
            let at = index as f64 * interval;
            let name = format!("{}.jpg", frame_name(at + epoch_seconds()));
            std::fs::write(frames_dir.join(&name), b"jpeg").expect("the frame");
            std::fs::write(llm_dir.join(&name), format!("scaled-{index}"))
                .expect("the scaled copy");
        }
        settings::save(&paths, &conf_at(llm_url)).expect("the conf");
        Scene {
            root,
            paths,
            server: llm_url.to_string(),
            project_locked: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    /// Take the process into this scene for the walk's own resolution: the settings folder through
    /// `XDG_CONFIG_HOME` (the ROOT — `settings::paths_from` appends the `naivepost` folder itself) and
    /// the session by cwd. Every walk test takes it now, not just the `plan` one: `ask` re-reads the conf
    /// from `settings::from_environment()` mid-request, so a second thread's `leave()` between the
    /// stage's own read and the leg's sends the ask to `llm_default()` and the fake is never asked.
    ///
    /// The conf is written AGAIN here, not only in `Scene::new`. `Scene::new` writes it BEFORE the scene
    /// owns the env, and every other binary cargo runs at the same time moves this same process-wide
    /// `XDG_CONFIG_HOME` (`just test` runs the test programs concurrently): a sibling's write can land on
    /// this scene's path while its walk is in flight, and the leg's send-time re-read then dials whatever
    /// that sibling pointed at — which shows up as an ask count that does not match the chunk plan, or as
    /// `unused.invalid` on a scene whose fake is alive. Re-saving costs nothing when the bytes already
    /// match (`settings::save` compares before writing) and makes the file say THIS scene's server again,
    /// including for the scene that deliberately points at an address nothing resolves.
    fn enter(&self) {
        std::env::set_var("XDG_CONFIG_HOME", self.root.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", self.root.join("data"));
        std::env::set_current_dir(&self.root).expect("the scene is the working folder");
        settings::save(&self.paths, &conf_at(&self.server))
            .expect("the scene's conf stands for its walk");
        // The project file too, and only if this scene never changed it: `stage_chunk` reads the session
        // through the CWD (`run_task`'s `session_dir()`), so a sibling binary that leaves these variables
        // pointing at its own root makes this walk load a stranger's project — which answers "0 rows
        // walked" or an empty plan instead of an error, and the ask count comes back short of the chunk
        // plan. A test that added a source of its own (the `speech_around` one lists a second recording)
        // set `project_locked`, and re-saving here would erase exactly what that test wrote.
        if !self.project_locked.load(Ordering::SeqCst) {
            let project = naivepost::project::Project {
                sources: vec![naivepost::project::Source {
                    path: "project:sources/lecture.mkv".to_string(),
                    footage: true,
                    narrator: 0,
                    sepvoice: false,
                    tracks: vec![],
                    sound_off: false,
                    sound_from: Vec::new(),
                    group: String::new(),
                    clip: false,
                }],
                context: SCENE_CONTEXT.to_string(),
                ..Default::default()
            };
            naivepost::project::save(&project, &self.session())
                .expect("the session still holds its footage row");
        }
    }

    /// Write a project file of the test's own and stop `enter` from rewriting it. Every scene starts
    /// unlocked; a test that needs more than the one footage row calls this before it saves.
    fn lock_project(&self) {
        self.project_locked.store(true, Ordering::SeqCst);
    }

    fn leave() {
        crate::common::park_env("XDG_CONFIG_HOME");
        crate::common::park_env("XDG_DATA_HOME");
        std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("back to the crate folder");
    }

    /// Move this scene onto another server after it was made, and remember it so `enter` keeps the file
    /// saying that address however many other scenes pass through the same env afterwards.
    fn point_at(&mut self, url: &str) {
        self.server = url.to_string();
        settings::save(&self.paths, &conf_at(url)).expect("the conf points at the fake");
    }

    fn tree(&self) -> naivepost::layout::Tree {
        naivepost::layout::Tree::new(self.session()).expect("the session is a project")
    }

    /// Describe this scene's footage source the way the stage does, but with the scene's own tree and
    /// settings folder: [`naivepost::describe_call::stage_chunk`] is the door `run_task` opens after it
    /// resolves them from the environment, and it is the same door.
    ///
    /// The process's env stands as this scene's for the whole walk and no other thread's: every test body
    /// that calls this holds the ENV lock across it, and `enter()` says why the walk needs the env at all.
    /// The address the walk's leg will dial, read back from the settings file rather than handed over by
    /// the test, so the conf on disk and the conf the leg dials are one fact and a fake that has not been
    /// written yet reads as "no conf to dial" instead of a silent ask to the shipped default port. A scene
    /// whose folder was rewritten after it was made answers the rewrite: that is what the leg will dial.
    ///
    /// A MISSING file answers with this scene's own address rather than failing: `settings::read` gives
    /// `Conf::default()` for one, which is exactly what the leg would dial, and `unused.invalid` in the
    /// message below only pointed at the last server named — the real question is "does the file say my
    /// fake", and `leg_conf` asserts that against `dial_to`.
    fn server(&self) -> Result<String, String> {
        let on_disk =
            settings::read(&self.paths).map_err(|why| format!("{why} -- no conf to dial"))?;
        Ok(services::server_url(&on_disk.server).unwrap_or_else(|| self.server.clone()))
    }

    /// The fake's address the stage will reach, for the `conf` argument it is handed: an unwritten settings
    /// folder is this binary's own bug, so it panics here rather than letting a walk dial nothing.
    fn dial_to(&self) -> String {
        self.server()
            .expect("this scene's fake is in its own settings folder")
    }

    /// The conf the LEG will actually dial to, read back through the same door `ask` uses (`ask` throws
    /// away the `conf` argument it is handed and re-reads the settings folder at send time, §1's
    /// re-read-per-request seam) and checked against this scene's own fake. The ENV lock is held across
    /// every call of this, so the folder it finds is this scene's; the assert is what still catches a
    /// mistake rather than letting a walk dial `services::llm_default()`, answer `Ok(0)` and leave a test
    /// asserting a bare `[]`.
    fn leg_conf(&self) -> Conf {
        // THIS scene's own folder, always: `ask` re-reads the conf at send time (§1's re-read-per-request
        // seam), and the assert below is what proves the env still points here. Reading through
        // `from_environment()` instead would hand the stage whatever server another binary's settings file
        // names whenever a sibling moved `XDG_CONFIG_HOME` between this thread's `enter()` and here — the
        // walk then dials a stranger (or the shipped default port) and records asks that match no chunk.
        let mut conf = conf_at(&self.dial_to());
        if let Ok(read) = settings::read(&self.paths) {
            conf = read;
        }
        let from_env = settings::from_environment().and_then(|paths| {
            services::server_url(&settings::read(&paths).unwrap_or_default().server)
        });
        assert_eq!(
            services::server_url(&conf.server).as_deref().unwrap_or_default(),
            self.dial_to(),
            "the leg would dial a different server than this scene's fake -- the env is not this scene's"
        );
        assert_eq!(
            from_env.as_deref(),
            Some(self.dial_to().as_str()),
            "the process's settings folder is not this scene's -- a sibling binary moved XDG_CONFIG_HOME"
        );
        conf
    }

    fn describe(&self, conf: &Conf, log: &mut impl FnMut(&str)) -> Result<usize, String> {
        naivepost::describe_call::stage_chunk_reached(
            &self.tree(),
            &self.paths,
            conf,
            "lecture",
            Some(0),
            log,
            &mut |_, _| {},
        )
    }

    /// The frames this scene's footage row holds, as the stage will read them.
    /// The frames this scene's footage row holds, as the stage will read them.
    /// THIS scene's frames, counted the way the stage counts them: straight from the scene's own tree,
    /// with no cwd or settings folder involved, so an answer to "how many does this row have?" cannot come
    /// back as another thread's scene (0 of them reads exactly like a folder that was never entered).
    fn frame_count(&self) -> usize {
        naivepost::describe::frames_on_disk(&self.tree().frames_dir("lecture")).len()
    }

    fn session(&self) -> PathBuf {
        self.root.join("session.naivepost")
    }

    fn events(&self) -> String {
        std::fs::read_to_string(
            naivepost::layout::Tree::new(self.session())
                .expect("the tree")
                .events_tsv("lecture"),
        )
        .unwrap_or_default()
    }

    fn state(&self) -> String {
        std::fs::read_to_string(
            naivepost::layout::Tree::new(self.session())
                .expect("the tree")
                .describe_state("lecture"),
        )
        .unwrap_or_default()
    }

    /// The one path that goes through the walk's own planning: the stage the Prepare step builds from
    /// this session's project, and its rows run the way `drive_walk` runs them -- resolving the tree and
    /// the settings folder from the environment, which is why the caller holds the ENV lock and stands in
    /// this scene.
    fn planned_walk(&self) -> Result<(usize, Vec<String>), String> {
        let project = naivepost::project::load(&self.session()).expect("the session");
        let stages = naivepost::run_stages::plan(naivepost::run::Step::Prepare, &project);
        let stage = stages
            .iter()
            .find(|stage| stage.name == "describe")
            .ok_or("the walk planned no describe stage")?;
        let mut log = Vec::new();
        let mut ran = 0usize;
        for task in &stage.tasks {
            naivepost::describe_call::run_task(
                task,
                &mut |line| log.push(line.to_string()),
                &mut |_, _| {},
            )?;
            ran += 1;
        }
        Ok((ran, log))
    }
}

/// The walk's row for the footage source is a plan row, not a spawn: `plan(Prepare)` must carry the
/// describe stage after the ingest stages, its rows must name the vision door, and that door must run
/// end to end -- the stage's own `run_task` resolving its tree and settings folder from the environment
/// and reaching this fake with one ask per footage source.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s5_what_is_on_screen_plans_a_vision_row(
) {
    let fake = Fake::start(FOUR_EVENTS.to_string());
    let scene = Scene::new("plan", 4, &fake.url);
    let _guard = env_lock();
    scene.enter();
    let project = naivepost::project::load(&scene.session()).expect("the session");
    let stages = naivepost::run_stages::plan(naivepost::run::Step::Prepare, &project);
    let names: Vec<&str> = stages.iter().map(|stage| stage.name).collect();
    assert!(
        names.contains(&"describe"),
        "the walk plans a describe stage: {names:?}"
    );
    let describe = stages
        .iter()
        .find(|stage| stage.name == "describe")
        .expect("the describe stage");
    assert_eq!(describe.tasks.len(), 1, "one row per footage source");
    assert_eq!(
        describe.tasks[0].program,
        naivepost::run_stages::VISION_TASK,
        "the row is a chat dial, named by its own program"
    );
    // And the row runs: `run_task` takes no tree and no paths, it resolves both from this process's env
    // and from the working folder -- the half of the walk that only the planned path exercises.
    let (ran, log) = scene.planned_walk().expect("the planned row runs");
    Scene::leave();
    drop(_guard);
    assert_eq!(ran, 1, "one row walked: {log:?}");
    let asks = fake.waited(1);
    assert_eq!(asks.len(), 1, "the planned row asked once: {log:?}");
}

/// The epoch `clock::frame_name` names its frames from, found the only way that cannot drift: name
/// second 0 and second 1 and read back how far apart `clock::read_frame` says they are.
fn epoch_seconds() -> f64 {
    let zero = frame_name(0.0);
    let one = frame_name(1.0);
    let (a, b) = (
        naivepost::clock::read_frame(&zero).expect("the name just written"),
        naivepost::clock::read_frame(&one).expect("the name just written"),
    );
    // One second apart by construction, so the difference is the epoch the names encode.
    a - (b - a).round()
}

/// The conf a test hands the stage directly: the shipped shape with the fake's address and a model id,
/// written to the scene's own settings folder (the file the stage re-reads per request, §1).
fn conf_at(url: &str) -> Conf {
    let mut conf = Conf::default();
    conf.server = url.to_string();
    conf.model = "qwen-vl".to_string();
    conf
}

/// The row's shape on the wire: FOUR frames per request (P.machine.describeFramesPerReq), each sent
/// as a picture, with thinking forced off, and the §3.2 tool surface offered so the answer can be a
/// `record_event` per frame.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s5_what_is_on_screen_asks_with_four_frames_and_thinking_off(
) {
    let fake = Fake::start(FOUR_EVENTS.to_string());
    let scene = Scene::new("wire", 4, &fake.url);
    let mut log = Vec::new();
    let ran =
        walk(&scene, &mut |line| log.push(line.to_string())).expect("the stage describes the row");
    let asks = fake.waited(1);
    assert_eq!(ran, 1, "one footage row walked");
    assert_eq!(asks.len(), 1, "four frames fit one call: {asks:?}");
    assert!(
        asks[0].path.contains("/v1/chat/completions"),
        "the vision job is a chat call: {}",
        asks[0].path
    );
    let sent: serde_json::Value = serde_json::from_str(&asks[0].body).expect("a JSON body");
    // The system message §8 puts first, so the user turn is the second message on the wire.
    let parts = sent["messages"][1]["content"]
        .as_array()
        .expect("the user parts");
    let images: Vec<&serde_json::Value> = parts
        .iter()
        .filter(|part| part["type"].as_str() == Some("image_url"))
        .collect();
    assert_eq!(
        images.len(),
        FRAMES_PER_REQ,
        "P.machine.describeFramesPerReq frames go in one call"
    );
    assert!(
        images.iter().all(|image| image["image_url"]["url"]
            .as_str()
            .is_some_and(|url| url.starts_with("data:image/jpeg;base64,"))),
        "the frames travel as pictures in the request: {sent}"
    );
    // §2's thinking column for this row is OFF. `llm_request` writes the switch in both places a
    // server reads it, so both copies have to say false.
    assert_eq!(
        sent["enable_thinking"],
        serde_json::json!(false),
        "thinking OFF: {sent}"
    );
    assert_eq!(
        sent["chat_template_kwargs"]["enable_thinking"],
        serde_json::json!(false),
        "thinking OFF in the template copy too: {sent}"
    );
    let offered: Vec<&str> = sent["tools"]
        .as_array()
        .expect("the §3.2 tools are offered")
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str())
        .collect();
    for name in ["record_event", "set_state", "finish"] {
        assert!(
            offered.contains(&name),
            "{name} is offered to the describe job: {offered:?}"
        );
    }
    // The message says what §F1.7 S3 says it says, so the frames and the STATE arrive labelled.
    let text = parts[0]["text"].as_str().expect("the text part");
    assert!(
        text.contains("STATE so far:")
            && text.contains("FRAME 1 of 4")
            && text.contains("NEW SCENE"),
        "the request stamps its frames and carries the running state: {text}"
    );
    assert!(
        text.contains("a lecture on linear algebra"),
        "the User Context heads the message: {text}"
    );
    assert!(
        !log.iter().any(|line| line.contains("event log complete")),
        "a recording that went well says nothing in the log: {log:?}"
    );
}

/// A poison is another test's panic, not this one's problem: the env gets restored and the walk goes
/// ahead, because "the scene's env is intact" is a fact this function re-establishes itself by entering,
/// and reporting someone else's failure a second time here only buries the first one.
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    match ENV.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// One walk, in this binary's one-serialised world: take the ENV lock, put the process into the scene,
/// describe, then put the process back. `describe_call`'s scenes resolve the settings folder and the
/// session from the environment exactly as the app does, and cargo runs tests as threads of one process,
/// so two walks in flight hand each other's `XDG_CONFIG_HOME` and cwd -- the stage's own `conf` argument
/// survives that, `ask`'s later re-read does not, and the walk then dials `services::llm_default()` and
/// records zero asks. `tests/suite/separation_run.rs` pays the same cost the same way.
fn walk(scene: &Scene, log: &mut impl FnMut(&str)) -> Result<usize, String> {
    let _guard = env_lock();
    scene.enter();
    let outcome = scene.describe(&scene.leg_conf(), log);
    Scene::leave();
    outcome
}

/// Serialise on the env, enter the scene, run TWO walks back to back, and put the process back. The
/// resume test needs both walks inside one holding: a second `walk()` would be a second lock, and a
/// lock this binary's own thread cannot re-enter.
fn walk_twice(
    scene: &Scene,
    first: &mut impl FnMut(&str),
    second: &mut impl FnMut(&str),
) -> (Result<usize, String>, Result<usize, String>) {
    let _guard = env_lock();
    scene.enter();
    let conf = scene.leg_conf();
    let one = scene.describe(&conf, first);
    let two = scene.describe(&conf, second);
    Scene::leave();
    (one, two)
}

/// "One EVENT per frame + a running STATE" is what lands on disk: `events.tsv` gains a row per frame
/// and `state.txt` the state the model set. A chunk with a frame left unanswered never reaches these
/// two files at all, so a full file is itself the proof the answer was complete.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s5_what_is_on_screen_writes_one_event_per_frame_and_the_state(
) {
    let fake = Fake::start(FOUR_EVENTS.to_string());
    let scene = Scene::new("files", 4, &fake.url);
    let mut log = Vec::new();
    walk(&scene, &mut |line| log.push(line.to_string())).expect("the stage describes the row");
    fake.waited(1);
    let events = scene.events();
    let rows: Vec<&str> = events.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(rows.len(), FRAMES_PER_REQ, "one row per frame: {events}");
    assert!(
        rows[0].contains("a lecture slide appears")
            && rows[1].contains("the speaker writes a formula"),
        "the model's words are what the rows hold: {events}"
    );
    assert!(
        rows[2].contains("same"),
        "a frame the model called unchanged is written, not dropped: {events}"
    );
    // §6's row is `start\tend\ttext`, so the first two fields are numbers.
    for row in &rows {
        let fields: Vec<&str> = row.split('\t').collect();
        assert_eq!(fields.len(), 3, "§6's three fields: {row}");
        assert!(
            fields[0].parse::<f64>().is_ok() && fields[1].parse::<f64>().is_ok(),
            "both times are numbers: {row}"
        );
    }
    assert_eq!(
        scene.state().trim(),
        "mid-lecture, board half full",
        "the running STATE is what the model set"
    );
}

/// §01's resume rule for this stage: a chunk already answered costs no request. The second walk asks
/// nothing and says nothing about it (F1.7 S7: a resumed 95-recording Prepare printed ", 1 answered from the
/// cache" once a chunk, 2026-11-20).
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s5_what_is_on_screen_costs_nothing_when_nothing_changed(
) {
    let fake = Fake::start(FOUR_EVENTS.to_string());
    let scene = Scene::new("cache", 4, &fake.url);
    let mut first = Vec::new();
    let mut second = Vec::new();
    // Both walks inside one holding: the second is the resume, and it must see the first's cache and
    // events, which means the same scene, the same env, and no other thread's folder in between.
    let (one, two) = walk_twice(
        &scene,
        &mut |line| first.push(line.to_string()),
        &mut |line| second.push(line.to_string()),
    );
    one.expect("the first walk describes the row");
    let after_first = fake.waited(1).len();
    // The fake would answer again if it were asked; the second pass must not ask it at all.
    two.expect("the second pass describes the row");
    assert_eq!(after_first, 1, "the first pass made one ask");
    let asks = fake.asks.lock().expect("the record lock").bodies.len();
    assert_eq!(asks, 1, "the second pass made no ask at all: {asks}");
    assert!(
        !second.iter().any(|line| line.contains("from the cache")),
        "a cached chunk logs no line: {second:?}"
    );
    assert_eq!(
        scene
            .events()
            .lines()
            .filter(|line| !line.is_empty())
            .count(),
        FRAMES_PER_REQ,
        "a cached resume does not duplicate the rows"
    );
}

/// The fourth-frames-a-call bound is a plan, not a hope: nine frames are three chunks of ≤4, and the
/// walk asks once per chunk — which is also what makes the resume arithmetic (§F1.7 S2) meaningful.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s5_what_is_on_screen_batches_four_frames_a_call(
) {
    // Nine frames at four a call is chunks of 4, 4 and 1, and the third has to be answered too: the
    // fake answers each request with a `record_event` for exactly the pictures THAT request carried (see
    // `BY_SIZE`), which is more than any one batch needs only if the stage chose smaller batches than the
    // bound allows -- so the size question stays with the request, as it must.
    let mut scene = Scene::new("batch", 9, UNUSED);
    let fake = Fake::start(String::new());
    // The scene was made pointing at the dead address; this test then moves it onto its own fake, which
    // is what `Scene::enter` re-asserts on every entry (see its note).
    scene.point_at(&fake.url);
    assert_eq!(scene.frame_count(), 9, "the scene planted nine frames");
    let frames: Vec<f64> = (0..9).map(|index| index as f64 * SCENE_INTERVAL).collect();
    let chunks = describe::chunk_plan(&frames, FRAMES_PER_REQ);
    // Each ask's answer covers only the frames that ask carried: the fake reads its own reply when the
    // request arrives, so the size that reaches it is the size the stage chose.
    fake.answer_batch_sizes();
    walk(&scene, &mut |_line| {}).expect("the stage describes the row");
    let asks = fake.waited(3);
    assert!(fake.saw_any_ask(), "the walk reached the fake at all");
    assert_eq!(chunks.len(), 3, "nine frames at four a call: {chunks:?}");
    assert_eq!(asks.len(), 3, "one call per chunk: {asks:?}");
    let third: serde_json::Value = serde_json::from_str(&asks[2].body).expect("a JSON body");
    // Second message again: §8's system message now leads the request.
    let parts = third["messages"][1]["content"]
        .as_array()
        .expect("the user parts");
    let images = parts
        .iter()
        .filter(|part| part["type"].as_str() == Some("image_url"))
        .count();
    assert_eq!(
        images, 1,
        "the last chunk carries the frames that are left: {images}"
    );
}

/// A chunk the model would not answer whole is refused into the retries: `finish` reporting a frame with no
/// EVENT is put in front of the model on the next try. When the tries run out the chunk is written with what was
/// recorded and "same" for the rest, said with "!!!", and the stage goes on (F1.7 S5, 2026-11-20: one such chunk
/// failed a two-hour Prepare of 11-scaling). Named for the row it proves, because "one EVENT per frame" is the row's
/// own wording.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s5_what_is_on_screen_refuses_a_chunk_missing_an_event(
) {
    let fake = Fake::start(
        r#"{"choices":[{"message":{"content":"","tool_calls":[
          {"function":{"name":"record_event","arguments":"{\"frame\":1,\"text\":\"a slide\"}"}},
          {"function":{"name":"finish","arguments":"{}"}}
        ]}}]}"#
            .to_string(),
    );
    let scene = Scene::new("missing", 4, &fake.url);
    let mut log = Vec::new();
    let walked = walk(&scene, &mut |line| log.push(line.to_string()));
    // FRAME 1 is new the first time (free), then the same answer twice spends the two attempts.
    let asks = fake.waited(1 + naivepost::fix_transcripts::attempts() as usize);
    assert_eq!(
        asks.len(),
        1 + naivepost::fix_transcripts::attempts() as usize,
        "the model was asked again while it made no progress"
    );
    assert!(
        asks[1]
            .body
            .contains("have no EVENT yet: FRAME 2, FRAME 3, FRAME 4"),
        "and told what was missing"
    );
    walked.expect("a stubborn chunk does not stop the stage");
    assert!(
        log.contains(&naivepost::describe_call::stood_in_log(
            "lecture", 3, 4, 0.0
        )),
        "said once, with \"!!!\": {log:?}"
    );
    let events = scene.events();
    let rows: Vec<&str> = events.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(rows.len(), 4, "one row a frame: {events}");
    assert!(
        rows[0].ends_with("\ta slide") && rows[1..].iter().all(|row| row.ends_with("\tsame")),
        "what was recorded, and \"same\" for the rest: {events}"
    );
}

/// §3.2's prose floor, on the shape the user's model answers the shipped prompt with (08-dex, 2026-10-29, the
/// same in 3 of 3 replays): every frame described as an "EVENT [+Ns]:" line and a STATE line in the text, and a
/// bare `finish` as the only call. Each line lands on the frame its stamp names and the state is the model's.
/// The first rewrite read such a reply for its calls alone, found no event for any frame, and failed Prepare;
/// a prose reply without the `finish` was written as "same" for every frame.
#[test]
fn sec_02_services_3_tool_catalogue_s3_2_describe_reads_a_prose_reply_beside_a_bare_finish() {
    let at = |index: usize| index as f64 * SCENE_INTERVAL;
    let content = format!(
        "EVENT [+{:.1}s]: Calm; a swap page fills the screen.\\nEVENT [+{:.1}s]: same\\nEVENT [+{:.1}s]: He types 66 into the Sell field.\\nEVENT [+{:.1}s]: A Swapping 66 eUSD notification appears.\\nSTATE: Live demo on the swap page.",
        at(0),
        at(1),
        at(2),
        at(3)
    );
    let fake = Fake::start(format!(
        r#"{{"choices":[{{"message":{{"content":"{content}","tool_calls":[{{"function":{{"name":"finish","arguments":"{{}}"}}}}]}}}}]}}"#
    ));
    let scene = Scene::new("prose", 4, &fake.url);
    walk(&scene, &mut |_line| {}).expect("a reply describing every frame in its text is an answer");
    assert_eq!(
        fake.waited(1).len(),
        1,
        "answered on the first ask, not refused"
    );
    let events = scene.events();
    let texts: Vec<&str> = events
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.rsplit('\t').next().unwrap_or(""))
        .collect();
    assert_eq!(
        texts,
        [
            "Calm; a swap page fills the screen.",
            "same",
            "He types 66 into the Sell field.",
            "A Swapping 66 eUSD notification appears."
        ],
        "each line on the frame its stamp names: {events}"
    );
    assert_eq!(scene.state().trim(), "Live demo on the swap page.");
}

/// Review Prepare #12: rows that cannot be written stop the stage with the reason (first rewrite: the failure was
/// logged and the chunk counted as described, so a full disk ended in "prepared" with holes in `events.tsv`).
#[test]
fn sec_02_services_2_describe_a_chunk_that_cannot_be_written_fails_the_stage() {
    let fake = Fake::start(String::new());
    fake.answer_batch_sizes();
    let scene = Scene::new("unwritable", 4, &fake.url);
    // A folder where the file goes: the rename onto it fails, as a full or read-only disk does.
    std::fs::create_dir_all(scene.tree().events_tsv("lecture"))
        .expect("a folder in the file's place");
    let walked = walk(&scene, &mut |_line| {});
    let why = walked.expect_err("a chunk whose rows were not written is not described");
    assert!(
        why.contains("could not write this chunk's rows"),
        "the stage says why: {why}"
    );
}

/// §2 S5 for describe: a server that refuses the `tools` field is asked the same chunk again without it, and the
/// prose answer fills the chunk (first rewrite: describe sent the field on every ask, and every chunk failed).
#[test]
fn f6_1_s5_describe_asks_again_without_the_tools_field() {
    let at = |index: usize| index as f64 * SCENE_INTERVAL;
    let content = format!(
        "EVENT [+{:.1}s]: A slide on idempotency.\\nEVENT [+{:.1}s]: same\\nEVENT [+{:.1}s]: He points at the retry arrow.\\nEVENT [+{:.1}s]: The class looks up.\\nSTATE: Lecture on API design.",
        at(0),
        at(1),
        at(2),
        at(3)
    );
    let fake = Fake::start(format!(
        r#"{REFUSE_TOOLS}{{"choices":[{{"message":{{"content":"{content}"}}}}]}}"#
    ));
    let scene = Scene::new("refused", 4, &fake.url);
    walk(&scene, &mut |_line| {}).expect("a server without tools still describes the chunk");
    let asked = fake.waited(2);
    let offers = |body: &str| {
        serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .is_some_and(|value| value.get("tools").is_some())
    };
    assert!(
        offers(&asked[0].body),
        "the first ask offered describe's tools"
    );
    assert!(
        !offers(&asked.last().expect("an ask").body),
        "the ask that answered carried no `tools` field"
    );
    let events = scene.events();
    assert!(
        events.contains("He points at the retry arrow."),
        "the prose answer filled the chunk: {events}"
    );
}

/// The other shape the user's model answers with (08-dex 19-30-48, 1 of 4 replays): every frame as text, and
/// `record_event` beside it numbered by the frame's SECONDS (`frame: 0`, `frame: 40` in a batch of four),
/// which the tool surface refuses. The text fills what the calls did not record; a call that does name a
/// frame of the batch wins over the text for that frame. And the cached reply replays to the same words: the
/// first rewrite read its own stored calls back as none and wrote a replayed chunk "same" throughout.
#[test]
fn sec_02_services_3_tool_catalogue_s3_2_describe_text_fills_what_the_calls_did_not_record() {
    let at = |index: usize| index as f64 * SCENE_INTERVAL;
    let content = format!(
        "EVENT [+{:.1}s]: An article page fills the screen.\\nEVENT [+{:.1}s]: same\\nEVENT [+{:.1}s]: Slide 17 appears.\\nEVENT [+{:.1}s]: same\\nSTATE: Slide 17 is shown.",
        at(0),
        at(1),
        at(2),
        at(3)
    );
    let call = |frame: usize, text: &str| {
        format!(
            r#"{{"function":{{"name":"record_event","arguments":"{{\"frame\":{frame},\"text\":\"{text}\"}}"}}}}"#
        )
    };
    let fake = Fake::start(format!(
        r#"{{"choices":[{{"message":{{"content":"{content}","tool_calls":[{},{},{}]}}}}]}}"#,
        call(0, "refused, frame 0"),
        call(at(2) as usize, "refused, a second count"),
        call(3, "Slide 17 with the demo bullets."),
    ));
    let scene = Scene::new("mixed", 4, &fake.url);
    walk(&scene, &mut |_line| {}).expect("every frame is described in the text");
    assert_eq!(
        fake.waited(1).len(),
        1,
        "answered on the first ask, not refused"
    );
    let texts = |events: String| -> Vec<String> {
        events
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| line.rsplit('\t').next().unwrap_or("").to_string())
            .collect()
    };
    let want = [
        "An article page fills the screen.",
        "same",
        "Slide 17 with the demo bullets.",
        "same",
    ];
    assert_eq!(
        texts(scene.events()),
        want,
        "the text, and the one call naming a frame of the batch"
    );

    // The replay: the chunk's rows gone, its cached reply read back without a socket.
    let describe_dir = Path::new(&scene.session()).join("prepare/describe/lecture");
    std::fs::remove_file(describe_dir.join("events.tsv")).expect("the event log");
    let _ = std::fs::remove_file(describe_dir.join("state.txt"));
    walk(&scene, &mut |_line| {}).expect("the cached reply answers the chunk");
    assert_eq!(fake.waited(1).len(), 1, "the replay made no ask");
    assert_eq!(
        texts(scene.events()),
        want,
        "the replay writes the same words, not \"same\""
    );
}

/// §03-shell §2: the describe stage's line counts its requests over the whole stage, what there is and how
/// many are done: nine frames are three requests, said before the first answer and after each one, and the
/// total is the one the stage planned from disk. The first rewrite said only the recording's name.
#[test]
fn sec_03_shell_2_the_run_bar_the_describe_line_counts_the_stages_requests() {
    let mut scene = Scene::new("count", 9, UNUSED);
    let fake = Fake::start(String::new());
    scene.point_at(&fake.url);
    fake.answer_batch_sizes();
    assert_eq!(
        describe::planned_requests(&scene.tree(), "lecture"),
        3,
        "nine frames at four a request are three requests"
    );
    let _guard = env_lock();
    scene.enter();
    let project = naivepost::project::load(&scene.session()).expect("the session");
    let stage = naivepost::run_stages::plan(naivepost::run::Step::Prepare, &project)
        .into_iter()
        .find(|stage| stage.name == "describe")
        .expect("a describe stage");
    let mut queue = naivepost::runqueue::Queue::new();
    let mut lines: Vec<String> = Vec::new();
    let drive = naivepost::run_stages::drive_walk_watched_for_test(
        std::slice::from_ref(&stage),
        &mut queue,
        |_| {},
        &[],
        &mut |queue, _| lines.push(queue.text_and_tip().0),
    );
    Scene::leave();
    assert!(
        matches!(drive, naivepost::run_stages::Drive::Done { .. }),
        "{drive:?}"
    );
    for done in 0..=3 {
        let want = format!("\u{b7} {done}/3 requests");
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("describe") && line.ends_with(&want)),
            "the line says `{want}` at some point: {lines:?}"
        );
    }
}

/// A prose reply's stamps are the frames' own seconds in the recording, as the request prints them
/// (`[+80.0s] FRAME 1 of 2`), so a chunk that does not start at 0 reads its lines too. The first rewrite
/// compared them with offsets from the chunk's first frame and dropped every line of such a chunk (08-dex
/// 18-53-15, the chunk at 31.2 s refused twice and Prepare failed).
#[test]
fn sec_02_services_3_tool_catalogue_s3_2_describe_reads_a_later_chunks_prose_by_its_own_seconds() {
    let at = |index: usize| index as f64 * SCENE_INTERVAL;
    let lines: Vec<String> = (0..6)
        .map(|index| {
            format!(
                "EVENT [+{:.1}s]: Slide {index} fills the screen.",
                at(index)
            )
        })
        .collect();
    let content = format!("{}\\nSTATE: The slides go by.", lines.join("\\n"));
    let fake = Fake::start(format!(
        r#"{{"choices":[{{"message":{{"content":"{content}"}}}}]}}"#
    ));
    let scene = Scene::new("later", 6, &fake.url);
    walk(&scene, &mut |_line| {}).expect("both chunks read their own lines");
    assert_eq!(fake.waited(2).len(), 2, "one ask per chunk, none refused");
    let texts: Vec<String> = scene
        .events()
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.rsplit('\t').next().unwrap_or("").to_string())
        .collect();
    let want: Vec<String> = (0..6)
        .map(|index| format!("Slide {index} fills the screen."))
        .collect();
    assert_eq!(
        texts, want,
        "the second chunk's frames are its own lines, not \"same\""
    );
}

/// `speech_around` answers with every recording's words over the span, not the capped two-per-side extract
/// the request's own brief carries -- so a word from the OTHER recording that the brief omitted reaches the
/// model when it asks.
#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s3_speech_around_answers_with_every_recording(
) {
    let frames = 1;
    let fake = Fake::start(events_asked(frames, "speech_around"));
    let scene = Scene::new("speechread", frames, &fake.url);
    // The scene's project names one source; the tool walks EVERY source the project lists, which is what
    // the request's own per-side-capped speech block cannot carry. So the second recording has to be in the
    // project file for its words to be reachable.
    scene.lock_project();
    let project = naivepost::project::Project {
        sources: vec![
            naivepost::project::Source {
                path: "project:sources/lecture.mkv".to_string(),
                footage: true,
                narrator: 0,
                sepvoice: false,
                tracks: vec![],
                sound_off: false,
                sound_from: Vec::new(),
                group: String::new(),
                clip: false,
            },
            naivepost::project::Source {
                path: "project:sources/commentary.wav".to_string(),
                footage: false,
                narrator: 1,
                sepvoice: false,
                tracks: vec![],
                sound_off: false,
                sound_from: Vec::new(),
                group: String::new(),
                clip: false,
            },
        ],
        context: "a lecture on linear algebra".to_string(),
        ..Default::default()
    };
    naivepost::project::save(&project, &scene.session()).expect("two sources in the project");
    naivepost::requests::write_words(
        &scene.tree(),
        "commentary",
        &naivepost::requests::WordsDoc {
            text: "eigenvalue".to_string(),
            words: vec![naivepost::requests::Word {
                word: "eigenvalue".to_string(),
                start_sample: naivepost::transcribe::SAMPLE_RATE / 2,
                end_sample: naivepost::transcribe::SAMPLE_RATE,
            }],
        },
    )
    .expect("the other recording's words");
    let mut log = Vec::new();
    walk(&scene, &mut |line| log.push(line.to_string())).expect("the chunk is described");
    fake.waited(1);
    let answered = answer_of(&log, "speech_around");
    let body: serde_json::Value =
        serde_json::from_str(&answered).expect("the read answered in JSON");
    let spoken = body["lines"]
        .as_array()
        .expect("the lines spoken in the span");
    assert!(
        spoken.iter().any(|line| line
            .as_str()
            .is_some_and(|text| text.contains("eigenvalue"))),
        "the other recording's word came back: {answered}"
    );
}

/// The §3.2 answer for a batch of any size, with a READ in front of the `record_event`s: one round asks for
/// the readings and answers the batch, which is how a model that wants its events before it describes is
/// shaped. The span it asks about runs past the last frame so a word spoken over that frame is inside it.
fn events_asked(frames: usize, name: &str) -> String {
    let args = serde_json::json!({ "from": 0.0, "to": frames as f64 + 1.0 });
    let escaped = args.to_string().replace('"', "\\\"");
    let mut calls =
        format!("{{\"function\":{{\"name\":\"{name}\",\"arguments\":\"{escaped}\"}}}},");
    for frame in 1..=frames {
        calls.push_str(&format!(
            "{{\"function\":{{\"name\":\"record_event\",\"arguments\":\"{{\\\"frame\\\":{frame},\\\"text\\\":\\\"frame {frame} of the take\\\"}}\"}}}},"
        ));
    }
    calls.push_str(
        "{\"function\":{\"name\":\"set_state\",\"arguments\":\"{\\\"text\\\":\\\"board half full\\\"}\"}},",
    );
    calls.push_str("{\"function\":{\"name\":\"finish\",\"arguments\":\"{}\"}}");
    format!("{{\"choices\":[{{\"message\":{{\"content\":\"\",\"tool_calls\":[{calls}]}}}}]}}")
}

/// The answer the leg gave to one read, taken from the stage's own log: `>>> <name> answered: <json>`.
fn answer_of(log: &[String], name: &str) -> String {
    let prefix = format!(">>> {name} answered: ");
    log.iter()
        .find(|line| line.starts_with(&prefix))
        .map(|line| line[prefix.len()..].to_string())
        .unwrap_or_else(|| panic!("{name} was never answered: {log:?}"))
}

/// §3.2's Reads row offers the vision job `get_events`, `get_frames`, `get_context` and `speech_around`, and
/// nothing used to answer them: a model that asked for the readings it was continuing from got silence, and
/// the retry then told it about frames it had never been given the chance to use. The leg answers a read in
/// the SAME round that asked, so the chunk is written in full and costs no extra ask.
#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s3_the_reads_describe_is_offered_are_answered(
) {
    let frames = 4;
    let fake = Fake::start(events_asked(frames, "get_events"));
    let scene = Scene::new("reads", frames, &fake.url);
    // Two readings already on the log, at 3 s and 4 s: inside the span the read asks about (0 to frames+1
    // seconds) but past every chunk START of this four-frame grid, so `starts_already_logged` still leaves
    // the chunk to ask -- a row at 0 s would skip it and no read would ever be called.
    std::fs::write(
        scene.tree().events_tsv("lecture"),
        "3.00\t11.00\tslide one is up\n4.00\t12.00\tslide two is up\n",
    )
    .expect("the event log");
    let mut log = Vec::new();
    walk(&scene, &mut |line| log.push(line.to_string())).expect("the chunk is described");
    let asks = fake.waited(1);
    assert_eq!(
        asks.len(),
        1,
        "a read answered in the round that asked costs no extra ask: {asks:?}"
    );

    // §3.2: no read is OFFERED to describe (offered one, the model spent a request on it at nearly every chunk);
    // a model that calls one anyway is still answered, which is what the rest of this test checks.
    let offered: Vec<String> = serde_json::from_str::<serde_json::Value>(&asks[0].body)
        .expect("a JSON body")["tools"]
        .as_array()
        .expect("tools are offered")
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_string))
        .collect();
    assert_eq!(
        offered,
        ["finish", "record_event", "set_state"],
        "describe is offered its recording tools and nothing to read"
    );

    // The read came back with the chunk's own readings, and not as an error.
    let answered = answer_of(&log, "get_events");
    assert!(
        !answered.contains("\"error\""),
        "a well-formed read is not refused: {answered}"
    );
    let body: serde_json::Value =
        serde_json::from_str(&answered).expect("the read answered in JSON");
    let rows = body["events"]
        .as_array()
        .expect("the EVENT lines in the range");
    assert_eq!(rows.len(), 2, "both readings over 0-5 s: {answered}");
    assert!(
        rows[0].as_str().unwrap().contains("slide one is up"),
        "{answered}"
    );
    assert!(
        rows[1].as_str().unwrap().contains("slide two is up"),
        "{answered}"
    );

    // And the answer still lands: every frame of the chunk got its row, and the readings that stood for the same seconds
    // were replaced, not kept beside them (two rows a second was the first rewrite's duplicate, F1.7 S2).
    let events = scene.events();
    let written: Vec<&str> = events.lines().filter(|row| !row.is_empty()).collect();
    assert!(events.contains("frame 1 of the take"), "{events}");
    assert!(events.contains("frame 4 of the take"), "{events}");
    assert_eq!(
        written.len(),
        frames,
        "the four new rows, one a second: {events}"
    );
}

/// §6 on this job's live path: the chunk's answer is filed under `cache/llm/describe/<sha256 hex>` and
/// the next identical walk reads it back — no socket, and no new WIRE row, which is what "a cache hit is
/// answered before the gate and the exchange log" means for the timed log. The s5 test beside this one
/// pins the resume wording; what is pinned here is the FILE and the wire-row count. The hit's OWN line
/// is item 10's claim, and the s12 test below is where that is named.
#[test]
fn sec_09_llm_and_tools_6_cache_s7_describe_files_its_answer_and_replays_it_without_a_socket() {
    let fake = Fake::start(FOUR_EVENTS.to_string());
    let scene = Scene::new("s7-cache", 4, &fake.url);
    let mut first = Vec::new();
    let mut second = Vec::new();
    let (one, two) = walk_twice(
        &scene,
        &mut |line| first.push(line.to_string()),
        &mut |line| second.push(line.to_string()),
    );
    one.expect("the first walk describes the row");
    two.expect("the second walk describes the row");
    assert_eq!(fake.waited(1).len(), 1, "the first pass made one ask");

    let tree = scene.tree();
    // One file, named by §6's digest: sha256 hex over the deciding parts, model id included.
    let dir = tree.dir().join("cache/llm").join(describe::STEP);
    let slots: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|why| panic!("{} exists after an answered chunk: {why}", dir.display()))
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    assert_eq!(slots.len(), 1, "one chunk, one slot: {slots:?}");
    let slot = &slots[0];
    assert_eq!(
        slot.len(),
        64,
        "the file is named by a sha256 hex digest: {slot}"
    );
    assert!(
        slot.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "lowercase hex, §6's shape: {slot}"
    );
    assert!(
        tree.cache_llm(describe::STEP, slot).exists(),
        "under cache/llm/describe/"
    );

    // The replay cost nothing on the wire.
    let rows = naivepost::requests::read(&tree).expect("requests.tsv");
    assert!(
        !rows.is_empty(),
        "the request that earned the answer is recorded"
    );
    assert_eq!(
        fake.asks.lock().expect("the record lock").bodies.len(),
        1,
        "the second pass made no ask"
    );
    let wire = rows
        .iter()
        .filter(|row| row.outcome != naivepost::requests::Outcome::Cache)
        .count();
    assert_eq!(
        naivepost::requests::read(&tree)
            .expect("requests.tsv")
            .iter()
            .filter(|row| row.outcome != naivepost::requests::Outcome::Cache)
            .count(),
        wire,
        "the cached pass added no wire row"
    );
    assert_eq!(
        scene
            .events()
            .lines()
            .filter(|line| !line.is_empty())
            .count(),
        FRAMES_PER_REQ,
        "and the cached pass still writes the whole chunk: {second:?}"
    );
}

/// §10's other sentence about a re-run, on this job's live path: "A reply served from the cache is a
/// line too, marked as such with no time on the wire, so the file shows what a re-run saved."
///
/// The door under test is the one that READS `cache/llm/describe/`. A plain second walk does not reach
/// it: §F1.7 S2's resume rule fires on `events.tsv` alone, so the chunk is answered from the event log
/// and the stored slot is never opened — which is why this test removes the two files a chunk writes
/// (neither folds into §6's key) before walking again, leaving the slot as the only thing that can
/// answer. Nothing else in the app could file this line for describe: every other ask records its hit
/// where it calls `llm_cache::read`, and describe reaches the same store through `read_at`.
#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s12_a_describe_cache_hit_files_its_own_row() {
    let fake = Fake::start(FOUR_EVENTS.to_string());
    let scene = Scene::new("s12-cache-line", 4, &fake.url);
    let mut said = Vec::new();
    let first = {
        let _guard = env_lock();
        scene.enter();
        let conf = scene.leg_conf();
        let answer = scene.describe(&conf, &mut |line| said.push(line.to_string()));
        Scene::leave();
        answer
    };
    first.expect("the first walk describes the row");
    assert_eq!(fake.waited(1).len(), 1, "and paid for one ask");

    let tree = scene.tree();
    std::fs::remove_file(tree.events_tsv("lecture")).expect("the event log goes away");
    std::fs::remove_file(tree.describe_state("lecture")).expect("and the running state with it");
    let before = naivepost::requests::read(&tree).expect("requests.tsv");
    let before_wire = before
        .iter()
        .filter(|row| row.outcome != naivepost::requests::Outcome::Cache)
        .count();

    let third = {
        let _guard = env_lock();
        scene.enter();
        let conf = scene.leg_conf();
        let answer = scene.describe(&conf, &mut |_line| {});
        Scene::leave();
        answer
    };
    third.expect("the walk after the reset answers from the stored slot");
    assert_eq!(
        fake.asks.lock().expect("the record lock").bodies.len(),
        1,
        "the hit opened no socket, so any new line is the hit's own"
    );

    let after = naivepost::requests::read(&tree).expect("requests.tsv");
    assert_eq!(
        after.len(),
        before.len() + 1,
        "the hit added exactly one line: {after:?}"
    );
    let hit = after.last().expect("the line the hit appended");
    assert_eq!(
        hit.outcome,
        naivepost::requests::Outcome::Cache,
        "marked as a cache row"
    );
    assert_eq!(
        hit.step,
        describe::STEP,
        "it names the step that was served"
    );
    assert_eq!(hit.job, "describe", "and the job within it");
    assert_eq!(
        hit.service,
        naivepost::requests::Service::Llm,
        "an LLM row, like the call it replaced"
    );
    // "No time on the wire" read back as EMPTY fields, not zeros: `0.00` would say a request went out
    // and came back instantly, which is the opposite of what happened (§10).
    assert_eq!(hit.on_wire_s, None, "a hit was never on the wire");
    assert_eq!(hit.first_byte_s, None, "and there was no first byte");
    assert_eq!(
        hit.wait_s, None,
        "nor a wait for a slot: a hit is answered before the gate (§6)"
    );
    assert!(
        !hit.started.is_empty(),
        "the door stamped the moment the answer was read"
    );
    assert_eq!(
        after
            .iter()
            .filter(|row| row.outcome != naivepost::requests::Outcome::Cache)
            .count(),
        before_wire,
        "and the hit cost no wire row either"
    );
}

/// A reply that only reads, as the model sends it: one `get_frames` and nothing recorded.
fn only_a_read() -> String {
    r#"{"choices":[{"message":{"content":"","tool_calls":[
      {"function":{"name":"get_frames","arguments":"{\"from\":0,\"to\":80}"}}
    ]}}]}"#
        .to_string()
}

/// A reply that only reads is a question: its answer goes back in the next message and no attempt is spent.
/// 10-interview (2026-11-12): the model opened every second chunk with `get_frames`; that reply was counted as
/// one of the two attempts and its answer never reached the model, so two reads in a row failed the whole of
/// Prepare three hours in ("answered 2 attempts without an EVENT for every frame of the chunk starting 480.0s").
#[test]
fn f1_7_a_reply_that_only_reads_is_answered_and_spends_no_attempt() {
    let frames = 4;
    let fake = Fake::start(only_a_read());
    let scene = Scene::new("readfirst", frames, &fake.url);
    // The model reads first, then answers: the fake changes its reply once the first ask has arrived.
    let asks = fake.asks.clone();
    let answer = fake.answer.clone();
    std::thread::spawn(move || {
        for _ in 0..2000 {
            if asks
                .lock()
                .map(|row| !row.bodies.is_empty())
                .unwrap_or(false)
            {
                *answer.lock().expect("the reply lock") = events_answer(4);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    });
    let mut log = Vec::new();
    walk(&scene, &mut |line| log.push(line.to_string()))
        .expect("a chunk the model read before describing is described, not failed");
    let asked = fake.waited(2);
    assert!(
        asked.len() >= 2 && asked.len() <= 1 + naivepost::describe_call::READ_ROUNDS as usize,
        "one ask for the read, one for the answer: {}",
        asked.len()
    );
    assert!(
        asked[1].body.contains("get_frames answered:")
            && asked[1].body.contains("record_event each FRAME"),
        "the read's answer is in the next message, with the job said again"
    );
    assert!(
        !asked[1].body.contains("have no EVENT yet"),
        "a read is not told off as a failed answer"
    );
    let events = scene.events();
    assert!(
        events.contains("frame 1 of the take") && events.contains("frame 4 of the take"),
        "{events}"
    );
}

/// Reads are bounded: a model that does nothing but read ends the chunk on stand-ins, after READ_ROUNDS free reads
/// and then the usual attempts.
#[test]
fn f1_7_a_model_that_only_ever_reads_ends_the_chunk_on_stand_ins() {
    let fake = Fake::start(only_a_read());
    let scene = Scene::new("readonly", 4, &fake.url);
    let mut log = Vec::new();
    let walked = walk(&scene, &mut |line| log.push(line.to_string()));
    walked.expect("nothing was ever recorded, and the stage still goes on");
    assert!(
        log.contains(&naivepost::describe_call::stood_in_log(
            "lecture", 3, 4, 0.0
        )),
        "{log:?}"
    );
    let events = scene.events();
    assert!(
        events.contains("Calm; same view.") && events.contains("\tsame"),
        "the cold first frame's line and \"same\": {events}"
    );
    let asked = fake.waited(1).len();
    assert_eq!(
        asked,
        (naivepost::describe_call::READ_ROUNDS + naivepost::fix_transcripts::attempts()) as usize,
        "the free reads, then the attempts"
    );
}

/// A reply that records only the frames named, and nothing else.
fn only_frames(frames: &[usize]) -> String {
    let calls: Vec<String> = frames
        .iter()
        .map(|frame| {
            format!(
                "{{\"function\":{{\"name\":\"record_event\",\"arguments\":\"{{\\\"frame\\\":{frame},\\\"text\\\":\\\"frame {frame} of the take\\\"}}\"}}}}"
            )
        })
        .collect();
    format!(
        "{{\"choices\":[{{\"message\":{{\"content\":\"\",\"tool_calls\":[{}]}}}}]}}",
        calls.join(",")
    )
}

/// What a reply recorded is kept: the next message names the frames still open, and the reply that closes them
/// finishes the chunk. 10-interview (2026-11-12): the model recorded FRAME 1 of four and stopped, was told
/// "3 frame(s) ... have no EVENT yet" with no numbers, recorded FRAME 1 again, and Prepare failed at 880 s.
#[test]
fn f1_7_a_partial_reply_is_kept_and_the_open_frames_are_named() {
    let fake = Fake::start(only_frames(&[1, 2]));
    let scene = Scene::new("partial", 4, &fake.url);
    let asks = fake.asks.clone();
    let answer = fake.answer.clone();
    std::thread::spawn(move || {
        for _ in 0..2000 {
            if asks
                .lock()
                .map(|row| !row.bodies.is_empty())
                .unwrap_or(false)
            {
                *answer.lock().expect("the reply lock") = only_frames(&[3, 4]);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    });
    walk(&scene, &mut |_line| {}).expect("two partial replies make one whole chunk");
    let asked = fake.waited(2);
    let named = asked
        .iter()
        .find(|ask| ask.body.contains("have no EVENT yet"))
        .expect("a message naming the open frames");
    assert!(
        named.body.contains("FRAME 3, FRAME 4")
            && named.body.contains("recorded and kept")
            && named.body.contains("FRAME 2: frame 2 of the take"),
        "the open frames are named by number"
    );
    let events = scene.events();
    for frame in 1..=4 {
        assert!(
            events.contains(&format!("frame {frame} of the take")),
            "{events}"
        );
    }
}

/// A model that makes one call a reply, in frame order, from FRAME 1. 11-scaling 09-38-47 (2026-11-20): the first
/// chunk of a recording got `set_state` alone, then `record_event` FRAME 1; FRAME 1 was not one of the open frames, so
/// that reply was no progress, spent the second attempt and failed Prepare.
#[test]
fn f1_7_s5_a_model_that_records_one_frame_a_reply_from_frame_1_gets_there() {
    let fake = Fake::start(only_frames(&[4]));
    let state = r#"{"choices":[{"message":{"content":"","tool_calls":[{"function":{"name":"set_state","arguments":"{\"text\":\"a lecture on scaling\"}"}}]}}]}"#;
    fake.script(vec![
        state.to_string(),
        only_frames(&[1]),
        only_frames(&[2]),
        only_frames(&[3]),
    ]);
    let scene = Scene::new("onecall", 4, &fake.url);
    let mut log = Vec::new();
    walk(&scene, &mut |line| log.push(line.to_string())).expect("described, not failed");
    let asks = fake.waited(5);
    assert_eq!(
        asks.len(),
        5,
        "one ask a reply, the last one closing the chunk"
    );
    assert!(
        !log.iter().any(|line| line.contains("got no EVENT")),
        "every frame described, nothing stands in: {log:?}"
    );
    let events = scene.events();
    for frame in 1..=4 {
        assert!(
            events.contains(&format!("frame {frame} of the take")),
            "{events}"
        );
    }
    // The retry says why FRAME 1 is not in its list, and that it may be recorded.
    assert!(
        asks[1]
            .body
            .contains("FRAME 1, the recording's first picture, stands as")
            && asks[1].body.contains("FRAME 2, FRAME 3, FRAME 4"),
        "{}",
        asks[1].body
    );
    // Once recorded, FRAME 1 is kept and said back, so the next reply goes on to FRAME 2.
    assert!(asks[2].body.contains("FRAME 1: frame 1 of the take"));
}

/// Kept records are bounded too: a model that never closes another frame spends the attempts, and the chunk is
/// written with the frame it did record and "same" for frames 3 and 4.
#[test]
fn f1_7_a_model_that_never_closes_the_open_frames_is_written_with_stand_ins() {
    let fake = Fake::start(only_frames(&[2]));
    let scene = Scene::new("stuck", 4, &fake.url);
    let mut log = Vec::new();
    walk(&scene, &mut |line| log.push(line.to_string()))
        .expect("frames 3 and 4 never got an event, and the stage goes on");
    assert!(
        log.contains(&naivepost::describe_call::stood_in_log(
            "lecture", 2, 4, 0.0
        )),
        "{log:?}"
    );
    assert!(scene.events().contains("frame 2 of the take"));
    assert_eq!(
        fake.waited(1).len(),
        1 + naivepost::fix_transcripts::attempts() as usize,
        "the reply that made progress is free, the ones that made none are the attempts"
    );
}

/// The words describe hears: the aligner's when the ASR model gave no word times (`words.json` then holds only the
/// text), and the carrier's for a video that hears another row's sound. 10-interview: every chunk of both cameras
/// was sent to the model as "(no speech during these frames)" although cam1 had 8948 aligned words.
#[test]
fn f1_7_describe_hears_the_aligned_words_and_a_lent_rows_carrier() {
    let root = crate::common::temp_dir_tagged("describe-words");
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).expect("the project folder");
    let tree = naivepost::layout::Tree::new(&dir).expect("a tree");
    let word = |text: &str, start: u64| naivepost::requests::Word {
        word: text.to_string(),
        start_sample: start,
        end_sample: start + 1600,
    };
    naivepost::requests::write_words(
        &tree,
        "cam1",
        &naivepost::requests::WordsDoc {
            text: "hello there".into(),
            words: Vec::new(),
        },
    )
    .expect("words.json with the text alone");
    naivepost::requests::write_aligned(
        &tree,
        "cam1",
        &naivepost::requests::AlignedDoc {
            words: vec![word("hello", 16000), word("there", 32000)],
        },
    )
    .expect("words.aligned.json");
    let heard = naivepost::describe_call::timed_words(&tree, "cam1");
    assert_eq!(
        heard.len(),
        2,
        "the aligner's words are the ones with times"
    );

    // cam2 hears cam1's sound and was written up as silence.
    naivepost::requests::write_words(&tree, "cam2", &naivepost::requests::WordsDoc::default())
        .expect("cam2's empty words.json");
    assert!(naivepost::describe_call::timed_words(&tree, "cam2").is_empty());
    std::fs::create_dir_all(tree.prepare_dir()).expect("prepare/");
    std::fs::write(
        naivepost::sync_sound::same_sound_path(&tree),
        "cam2\tcam1\n",
    )
    .expect("same_sound.tsv");
    let lent = naivepost::describe_call::timed_words(&tree, "cam2");
    assert_eq!(
        lent.len(),
        2,
        "a row that hears cam1's sound hears cam1's words"
    );
    assert_eq!(lent[0].word, "hello");
}

/// Review Prepare #10: a video that hears another recording's sound hears it on that recording's clock. The camera
/// started a minute after the recorder, so the recorder's word at its 70 s is said over the camera's 10 s, and one at
/// its 20 s was said before the camera ran (first rewrite: taken on the camera's own clock, the minute-old word was
/// sent as "spoken during these frames").
#[test]
fn f1_7_a_video_hears_its_carrier_on_the_carrier_s_clock() {
    const VIDEO: &str = "2026-11-05 10-01-00";
    const CARRIER: &str = "2026-11-05 10-00-00";
    let fake = Fake::start(String::new());
    fake.answer_batch_sizes();
    let scene = Scene::new("carrier-clock", 4, &fake.url);
    let tree = scene.tree();
    std::fs::rename(tree.frames_dir("lecture"), tree.frames_dir(VIDEO))
        .expect("the frames under the video's name");
    std::fs::create_dir_all(
        tree.llm_frames_dir(VIDEO)
            .parent()
            .expect("a describe folder"),
    )
    .expect("the video's describe folder");
    std::fs::rename(tree.llm_frames_dir("lecture"), tree.llm_frames_dir(VIDEO))
        .expect("the scaled copies too");
    let source = |path: &str, footage: bool| naivepost::project::Source {
        path: path.to_string(),
        footage,
        ..Default::default()
    };
    let project = naivepost::project::Project {
        sources: vec![
            source(&format!("project:sources/{VIDEO}.mkv"), true),
            source(&format!("project:sources/{CARRIER}.wav"), false),
        ],
        context: SCENE_CONTEXT.to_string(),
        ..Default::default()
    };
    naivepost::project::save(&project, &scene.session()).expect("the project file");
    scene.lock_project();
    std::fs::create_dir_all(tree.prepare_dir()).expect("prepare/");
    std::fs::write(
        naivepost::sync_sound::same_sound_path(&tree),
        format!("{VIDEO}\t{CARRIER}\n"),
    )
    .expect("same_sound.tsv");
    let word = |text: &str, at: f64| naivepost::requests::Word {
        word: text.to_string(),
        start_sample: (at * 16000.0) as u64,
        end_sample: ((at + 0.5) * 16000.0) as u64,
    };
    naivepost::requests::write_aligned(
        &tree,
        CARRIER,
        &naivepost::requests::AlignedDoc {
            words: vec![word("zufrüh", 20.0), word("rechtzeitig", 70.0)],
        },
    )
    .expect("the carrier's words");

    let described = {
        let _guard = env_lock();
        scene.enter();
        let conf = scene.leg_conf();
        let out = naivepost::describe_call::stage_chunk_reached(
            &scene.tree(),
            &scene.paths,
            &conf,
            VIDEO,
            Some(0),
            &mut |_| {},
            &mut |_, _| {},
        );
        Scene::leave();
        out
    };
    described.expect("the video is described");
    let asks = fake.waited(1);
    let body = &asks.first().expect("an ask went out").body;
    let text: String = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .map(|value| value.to_string())
        .unwrap_or_default();
    let during_at = text
        .find("--- spoken during these frames ---")
        .expect("the speech sections");
    let after_at = text[during_at..]
        .find("--- context after")
        .map(|at| during_at + at)
        .unwrap_or(text.len());
    let during = &text[during_at..after_at];
    assert!(
        during.contains("rechtzeitig"),
        "the word said over the frames is heard there: {during}"
    );
    assert!(
        !during.contains("zufrüh"),
        "a word from before the camera ran is not: {during}"
    );
}
