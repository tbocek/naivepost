//! §02-services.md §2 Model roles, the "what is on screen" row (s5): a footage source's frames go to the LLM with
//! vision, thinking off, four frames a call, and the answer is one EVENT per frame plus a running STATE. Driven
//! through the stage the Prepare walk reaches, against a loopback LLM answering with the §3.2 tool calls.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use naivepost::clock::frame_name;
use naivepost::describe::{self, FRAMES_PER_REQ};
use naivepost::services;
use naivepost::settings::{self, Conf, Paths};

/// The env and the working folder belong to the process and cargo runs tests as threads: every walk takes them.
static ENV: Mutex<()> = Mutex::new(());

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// The §3.2 answer for a four-frame batch: one `record_event` per frame and a `set_state`.
const FOUR_EVENTS: &str = r#"{"choices":[{"message":{"content":"","tool_calls":[
 {"function":{"name":"record_event","arguments":"{\"frame\":1,\"text\":\"a lecture slide appears\"}"}},
 {"function":{"name":"record_event","arguments":"{\"frame\":2,\"text\":\"the speaker writes a formula\"}"}},
 {"function":{"name":"record_event","arguments":"{\"frame\":3,\"text\":\"same\"}"}},
 {"function":{"name":"record_event","arguments":"{\"frame\":4,\"text\":\"the class looks up\"}"}},
 {"function":{"name":"set_state","arguments":"{\"text\":\"mid-lecture, board half full\"}"}},
 {"function":{"name":"finish","arguments":"{}"}}
]}}]}"#;

/// The §3.2 answer for a batch of any size: the last chunk of nine frames at four a call is a batch of one.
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

/// Answer each request with exactly the frames it carried; see `reply_for`.
const BY_SIZE: &str = "@by-size";

/// A request carrying a `tools` key gets a 400 naming the field, as a server without tool support answers.
const REFUSE_TOOLS: &str = "@refuse-tools:";

struct Fake {
    url: String,
    server: crate::common::Fake,
    /// Read at ask time, so a test can answer the size of the batch it was actually sent.
    answer: std::sync::Arc<Mutex<String>>,
    /// Replies given one per ask, in order, before `answer` is used ([`Fake::script`]).
    script: std::sync::Arc<Mutex<std::collections::VecDeque<String>>>,
}

type Mutex<T> = std::sync::Mutex<T>;

impl Fake {
    fn start(answer: String) -> Fake {
        let held = std::sync::Arc::new(Mutex::new(answer));
        let replies = held.clone();
        let script = std::sync::Arc::new(Mutex::new(std::collections::VecDeque::new()));
        let scripted = script.clone();
        let server = crate::common::Fake::answering(move |seen| {
            let next = scripted.lock().expect("the script lock").pop_front();
            let answer = next.unwrap_or_else(|| replies.lock().expect("the reply lock").clone());
            reply_for(&answer, &seen.body)
        });
        Fake {
            url: server.url(),
            server,
            answer: held,
            script,
        }
    }

    /// Answer the next asks with `replies` in order, then with the answer the fake started with.
    fn script(&self, replies: Vec<String>) {
        self.script.lock().expect("the script lock").extend(replies);
    }

    /// Each ask is answered for exactly the frames it carried, so a chunk-size test proves the batch the stage chose.
    fn answer_batch_sizes(&self) {
        *self.answer.lock().expect("the reply lock") = BY_SIZE.to_string();
    }

    fn waited(&self, count: usize) -> Vec<crate::common::Seen> {
        self.server.wait_for(count)
    }

    /// A walk that fails at the wire never returns, so "did it dial at all" cannot be read from its `Result`.
    fn saw_any_ask(&self) -> bool {
        !self.server.seen().is_empty()
    }
}

fn reply_for(answer: &str, body: &str) -> crate::common::Reply {
    let (refusing, answer) = match answer.strip_prefix(REFUSE_TOOLS) {
        Some(rest) => (true, rest),
        None => (false, answer),
    };
    let offered = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .is_some_and(|value| value.get("tools").is_some());
    if refusing && offered {
        return crate::common::Reply::status(
            400,
            r#"{"error":{"message":"the requested tools field is not supported by this server","type":"invalid_request_error"}}"#,
        );
    }
    match answer {
        BY_SIZE => events_answer(body.matches("\"image_url\"").count()).into(),
        fixed => fixed.into(),
    }
}

/// The dead address the one "no server" scene plants for itself.
const UNUSED: &str = "http://unused.invalid";

/// Named once because `Scene::enter` re-saves the project on every entry.
const SCENE_CONTEXT: &str = "a lecture on linear algebra";

/// Describe's heartbeat, so every frame the stage picks is one the scene planted.
const SCENE_INTERVAL: f64 = naivepost::text_gate::HEARTBEAT_S;

/// One footage source, its frames and scaled copies on disk, and its own settings folder pointing at its own fake.
/// The walk still resolves both through the process's env, so it enters the scene under the ENV lock.
struct Scene {
    root: PathBuf,
    paths: Paths,
    /// Written by `Scene::new` alone, so `leg_conf` answers what this scene points at.
    server: String,
    project_locked: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Scene {
    fn new(label: &str, frames: usize, llm_url: &str) -> Scene {
        // On describe's heartbeat, not the extraction grid: finer spacing asks for pictures never written, and
        // `is_every_frame` refuses a source finer than the grid.
        let interval = SCENE_INTERVAL;
        // Named for this process too: cargo runs test binaries concurrently and a sibling would remove it mid-walk.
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
        let project = naivepost::project::Project {
            sources: vec![naivepost::project::Source {
                path: "project:sources/lecture.mkv".to_string(),
                footage: true,
                narrator: 0,
                sepvoice: false,
                tracks: vec![],
                groups: Vec::new(),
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
            // `frames_on_disk` rebases names on the earliest picture; the `.llmframes/` copy carries the frame's name.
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

    /// The settings folder through `XDG_CONFIG_HOME` (the root) and the session by cwd. The conf is written again
    /// here, as sibling test binaries move the same process-wide variable while a walk is in flight.
    fn enter(&self) {
        std::env::set_var("XDG_CONFIG_HOME", self.root.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", self.root.join("data"));
        std::env::set_current_dir(&self.root).expect("the scene is the working folder");
        settings::save(&self.paths, &conf_at(&self.server))
            .expect("the scene's conf stands for its walk");
        // The project file too, unless the test wrote its own (`project_locked`): a sibling's root would load a
        // stranger's project.
        if !self.project_locked.load(Ordering::SeqCst) {
            let project = naivepost::project::Project {
                sources: vec![naivepost::project::Source {
                    path: "project:sources/lecture.mkv".to_string(),
                    footage: true,
                    narrator: 0,
                    sepvoice: false,
                    tracks: vec![],
                    groups: Vec::new(),
                    clip: false,
                }],
                context: SCENE_CONTEXT.to_string(),
                ..Default::default()
            };
            naivepost::project::save(&project, &self.session())
                .expect("the session still holds its footage row");
        }
    }

    fn lock_project(&self) {
        self.project_locked.store(true, Ordering::SeqCst);
    }

    fn leave() {
        crate::common::park_env("XDG_CONFIG_HOME");
        crate::common::park_env("XDG_DATA_HOME");
        std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("back to the crate folder");
    }

    /// Remembered, so `enter` keeps the file saying that address.
    fn point_at(&mut self, url: &str) {
        self.server = url.to_string();
        settings::save(&self.paths, &conf_at(url)).expect("the conf points at the fake");
    }

    fn tree(&self) -> naivepost::layout::Tree {
        naivepost::layout::Tree::new(self.session()).expect("the session is a project")
    }

    /// The address the walk's leg will dial, read back from the settings file; a missing file answers this scene's
    /// own address, as `settings::read` gives `Conf::default()` for one.
    fn server(&self) -> Result<String, String> {
        let on_disk =
            settings::read(&self.paths).map_err(|why| format!("{why} -- no conf to dial"))?;
        Ok(services::server_url(&on_disk.server).unwrap_or_else(|| self.server.clone()))
    }

    /// An unwritten settings folder is this binary's own bug, so it panics rather than letting a walk dial nothing.
    fn dial_to(&self) -> String {
        self.server()
            .expect("this scene's fake is in its own settings folder")
    }

    /// The conf the leg will dial (`ask` re-reads the settings folder at send time, §1), checked against this
    /// scene's own fake.
    fn leg_conf(&self) -> Conf {
        // This scene's own folder: `from_environment()` would hand over whatever a sibling binary's file names.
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

    /// Counted straight from the scene's own tree, with no cwd or settings folder involved.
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

    /// The walk's own planning, resolving the tree and settings from the environment like `drive_walk`.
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

/// `plan(Prepare)` carries the describe stage after the ingest stages, and its row reaches this fake.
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
    // `run_task` takes no tree and no paths: it resolves both from this process's env and cwd.
    let (ran, log) = scene.planned_walk().expect("the planned row runs");
    Scene::leave();
    drop(_guard);
    assert_eq!(ran, 1, "one row walked: {log:?}");
    let asks = fake.waited(1);
    assert_eq!(asks.len(), 1, "the planned row asked once: {log:?}");
}

/// Found by naming second 0 and second 1 and reading back how far apart `clock::read_frame` says they are.
fn epoch_seconds() -> f64 {
    let zero = frame_name(0.0);
    let one = frame_name(1.0);
    let (a, b) = (
        naivepost::clock::read_frame(&zero).expect("the name just written"),
        naivepost::clock::read_frame(&one).expect("the name just written"),
    );
    a - (b - a).round()
}

/// Written to the scene's own settings folder, the file the stage re-reads per request (§1).
fn conf_at(url: &str) -> Conf {
    let mut conf = Conf::default();
    conf.server = url.to_string();
    conf.model = "qwen-vl".to_string();
    conf
}

/// P.machine.describeFramesPerReq frames per request, thinking forced off, and the §3.2 tools offered.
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
    // §8's system message is first, so the user turn is the second message.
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
    // §2's thinking column is off: `llm_request` writes the switch in both places a server reads it.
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
    // §3.2: the batch is answered by one call, asked for outright (describe does not think).
    assert_eq!(offered, ["describe_frames"], "describe's one tool");
    assert_eq!(sent["tool_choice"], "required", "{sent}");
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

/// A poison is another test's panic: the scene's env is re-established by entering it.
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    match ENV.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Take the ENV lock, enter the scene, describe, put the process back: two walks in flight would swap envs.
fn walk(scene: &Scene, log: &mut impl FnMut(&str)) -> Result<usize, String> {
    let _guard = env_lock();
    scene.enter();
    let outcome = scene.describe(&scene.leg_conf(), log);
    Scene::leave();
    outcome
}

/// Both walks inside one holding: a second lock could not be re-entered by this thread.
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

/// A chunk with a frame left unanswered never reaches these two files, so a full file proves a complete answer.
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
    // §6's row is `start\tend\ttext`.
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

/// §01's resume rule: a chunk already answered costs no request, and the second walk says nothing about it (F1.7 S7).
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s5_what_is_on_screen_costs_nothing_when_nothing_changed(
) {
    let fake = Fake::start(FOUR_EVENTS.to_string());
    let scene = Scene::new("cache", 4, &fake.url);
    let mut first = Vec::new();
    let mut second = Vec::new();
    let (one, two) = walk_twice(
        &scene,
        &mut |line| first.push(line.to_string()),
        &mut |line| second.push(line.to_string()),
    );
    one.expect("the first walk describes the row");
    let after_first = fake.waited(1).len();
    two.expect("the second pass describes the row");
    assert_eq!(after_first, 1, "the first pass made one ask");
    let asks = fake.server.seen().len();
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

/// Nine frames are three chunks of ≤4, one ask each, which is what makes §F1.7 S2's resume arithmetic meaningful.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s5_what_is_on_screen_batches_four_frames_a_call(
) {
    // Chunks of 4, 4 and 1; the fake answers each request for exactly the pictures it carried (`BY_SIZE`).
    let mut scene = Scene::new("batch", 9, UNUSED);
    let fake = Fake::start(String::new());
    scene.point_at(&fake.url);
    assert_eq!(scene.frame_count(), 9, "the scene planted nine frames");
    let frames: Vec<f64> = (0..9).map(|index| index as f64 * SCENE_INTERVAL).collect();
    let chunks = describe::chunk_plan(&frames, FRAMES_PER_REQ);
    fake.answer_batch_sizes();
    walk(&scene, &mut |_line| {}).expect("the stage describes the row");
    let asks = fake.waited(3);
    assert!(fake.saw_any_ask(), "the walk reached the fake at all");
    assert_eq!(chunks.len(), 3, "nine frames at four a call: {chunks:?}");
    assert_eq!(asks.len(), 3, "one call per chunk: {asks:?}");
    let third: serde_json::Value = serde_json::from_str(&asks[2].body).expect("a JSON body");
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

/// `finish` reporting a frame with no EVENT goes before the model on the next try; when the tries run out the chunk
/// is written with "same" for the rest, said with "!!!", and the stage goes on (F1.7 S5).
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

/// §3.2's prose floor: every frame as an "EVENT [+Ns]:" line, a STATE line, and a bare `finish` as the only call.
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

/// §2 S5: the same chunk is asked again without `tools`, and the prose answer fills it.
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

/// `record_event` numbered by seconds is refused and the text fills those frames; a call naming a batch frame wins
/// over the text, and the cached reply replays to the same words.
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

/// §03-shell §2: nine frames are three requests, said before the first answer and after each one.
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

/// Stamps are the frames' own seconds as the request prints them (`[+80.0s] FRAME 1 of 2`).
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

/// Not the brief's capped two-per-side extract: a word from the other recording the brief omitted reaches the model.
#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s3_speech_around_answers_with_every_recording(
) {
    let frames = 1;
    let fake = Fake::start(events_asked(frames, "speech_around"));
    let scene = Scene::new("speechread", frames, &fake.url);
    // The tool walks every source the project lists, so the second recording goes in the project file.
    scene.lock_project();
    let project = naivepost::project::Project {
        sources: vec![
            naivepost::project::Source {
                path: "project:sources/lecture.mkv".to_string(),
                footage: true,
                narrator: 0,
                sepvoice: false,
                tracks: vec![],
                groups: Vec::new(),
                clip: false,
            },
            naivepost::project::Source {
                path: "project:sources/commentary.wav".to_string(),
                footage: false,
                narrator: 1,
                sepvoice: false,
                tracks: vec![],
                groups: Vec::new(),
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

/// A read in front of the `record_event`s; the span runs past the last frame so a word over it is inside.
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

/// Taken from the stage's own log: `>>> <name> answered: <json>`.
fn answer_of(log: &[String], name: &str) -> String {
    let prefix = format!(">>> {name} answered: ");
    log.iter()
        .find(|line| line.starts_with(&prefix))
        .map(|line| line[prefix.len()..].to_string())
        .unwrap_or_else(|| panic!("{name} was never answered: {log:?}"))
}

/// §3.2's reads are answered in the same round that asked, so the chunk is written in full and costs no extra ask.
#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s3_the_reads_describe_is_offered_are_answered(
) {
    let frames = 4;
    let fake = Fake::start(events_asked(frames, "get_events"));
    let scene = Scene::new("reads", frames, &fake.url);
    // Readings at 3 s and 4 s: inside the read's span but past every chunk start, so the chunk still asks.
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

    // §3.2: no read is offered to describe; one called anyway is still answered.
    let offered: Vec<String> = serde_json::from_str::<serde_json::Value>(&asks[0].body)
        .expect("a JSON body")["tools"]
        .as_array()
        .expect("tools are offered")
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_string))
        .collect();
    assert_eq!(
        offered,
        ["describe_frames"],
        "describe is offered its one call and nothing to read"
    );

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

    // Every frame got its row, and readings for the same seconds were replaced, not kept beside them (F1.7 S2).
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

/// §6: filed under `cache/llm/describe/<sha256 hex>` and read back by the next walk with no new wire row.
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
    // §6's digest: sha256 hex over the deciding parts, model id included.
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

    let rows = naivepost::requests::read(&tree).expect("requests.tsv");
    assert!(
        !rows.is_empty(),
        "the request that earned the answer is recorded"
    );
    assert_eq!(fake.server.seen().len(), 1, "the second pass made no ask");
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

/// §10: "A reply served from the cache is a line too, marked as such with no time on the wire". The two files a chunk
/// writes are removed first, or §F1.7 S2's resume answers from `events.tsv` and the slot is never read.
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
        fake.server.seen().len(),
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
    // Empty fields, not zeros: `0.00` would say a request went out and came back instantly (§10).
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

fn only_a_read() -> String {
    r#"{"choices":[{"message":{"content":"","tool_calls":[
      {"function":{"name":"get_frames","arguments":"{\"from\":0,\"to\":80}"}}
    ]}}]}"#
        .to_string()
}

/// Its answer goes back in the next message and no attempt is spent.
#[test]
fn f1_7_a_reply_that_only_reads_is_answered_and_spends_no_attempt() {
    let frames = 4;
    let fake = Fake::start(events_answer(4));
    let scene = Scene::new("readfirst", frames, &fake.url);
    // The first ask gets the read, every later one the events.
    fake.script(vec![only_a_read()]);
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
            && asked[1]
                .body
                .contains("call describe_frames with an event for each FRAME"),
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

/// READ_ROUNDS free reads, then the usual attempts.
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

/// The next message names the frames still open by number, and the reply that closes them finishes the chunk.
#[test]
fn f1_7_a_partial_reply_is_kept_and_the_open_frames_are_named() {
    let fake = Fake::start(only_frames(&[3, 4]));
    let scene = Scene::new("partial", 4, &fake.url);
    fake.script(vec![only_frames(&[1, 2])]);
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

/// One call a reply, in frame order: FRAME 1 recorded while not open still counts as progress.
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

/// Spends the attempts; the chunk is written with the frame it did record and "same" for frames 3 and 4.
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

/// The aligner's words when the ASR model gave no word times, and the carrier's for a video hearing another row.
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

/// The camera started a minute after the recorder: the recorder's 70 s is the camera's 10 s, its 20 s is before it.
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

/// One `describe_frames` call holding an event for every frame and the state after them.
fn one_call_answer(frames: usize) -> String {
    let events: Vec<serde_json::Value> = (1..=frames)
        .map(|frame| serde_json::json!({ "frame": frame, "text": format!("frame {frame} of the take") }))
        .collect();
    let args = serde_json::json!({ "events": events, "state": "mid-lecture, board half full" });
    serde_json::json!({ "choices": [ { "message": { "content": "", "tool_calls": [ {
        "function": { "name": "describe_frames", "arguments": args.to_string() } } ] } } ] })
    .to_string()
}

/// §3.2: a batch is answered by one `describe_frames` call; its events land on their frames and its state is the
/// running state, in one ask.
#[test]
fn sec_02_services_3_2_describe_one_describe_frames_call_is_the_batch() {
    let fake = Fake::start(one_call_answer(4));
    let scene = Scene::new("onecall", 4, &fake.url);
    walk(&scene, &mut |_line| {}).expect("the chunk is described");
    assert_eq!(fake.waited(1).len(), 1, "one ask, nothing owed after it");
    let events = scene.events();
    for frame in 2..=4 {
        assert!(
            events.contains(&format!("frame {frame} of the take")),
            "frame {frame}'s event is written: {events}"
        );
    }
    assert_eq!(scene.state().trim(), "mid-lecture, board half full");
}
