//! F6.1 §2 (`spec/09-llm-and-tools.md`): an ask that got no answer is the SERVER's failure, said by name — never
//! the model's.
//!
//! `tool_loop::run` ended on a failed ask with its outcome still at `Exhausted`, the value it starts with, so every
//! caller read "the server is down" as "the model kept calling tools": the cut told the model "finish_cut was never
//! called…" and dialled the dead server twice more (each walking §3's ladder) before "no valid cut after 3
//! attempts"; the narration logged three rejected answers, switched thinking off and ended "the reply could not be
//! read as narration entries"; captions said "still calling tools after 8 rounds"; the decorations pass took the
//! failure for "the model proposed nothing"; each retake draw was "no answer from it" and the next draw dialled the
//! same dead server again; a derivation whose second round died stood as "derived, 0 fields".
//!
//! Each check drives a caller of `tool_loop::run` against a failure it cannot mistake: an `ask` closure that answers
//! the server's sentence, or a loopback fake that answers its script and then closes every connection unanswered.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use naivepost::exchanges::{Message, Part, ToolCall};
use naivepost::layout::Tree;
use naivepost::settings::{self, Conf, Paths};
use naivepost::tool_loop::{self, Turn};
use naivepost::tools::Tool;
use serde_json::json;

const MODEL: &str = "f61-failed-model";
/// What `server_leg` says of a server that is not there, as the retry leg hands it back.
const DOWN: &str =
    "llm (http://127.0.0.1:1/v1/chat/completions) is not answering: connection refused -- no answer after 2 failed attempt(s)";

// ---- a fake that answers its script, then dies -------------------------------------------------

/// Answers each request with the next scripted body; once the script is spent, every connection is closed with
/// nothing written back (§3's transport death). Counts what reached it.
struct Fake {
    url: String,
    asked: Arc<AtomicUsize>,
}

impl Fake {
    fn start(script: Vec<String>) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("the bound address").port();
        let asked = Arc::new(AtomicUsize::new(0));
        let counting = asked.clone();
        let script = Arc::new(Mutex::new(script.into_iter()));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                drain(&stream);
                counting.fetch_add(1, Ordering::SeqCst);
                let next = script.lock().expect("the script").next();
                if let Some(body) = next {
                    let _ = stream.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .as_bytes(),
                    );
                }
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        });
        let url = format!("http://127.0.0.1:{port}");
        // A port an earlier check answered on would spend §3's long ladder where this one means a short retry.
        naivepost::llm_retry_leg::forget_answer_for_test(&url);
        Fake { url, asked }
    }

    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

fn drain(stream: &TcpStream) {
    let mut reader = BufReader::new(stream.try_clone().expect("a clone of the socket"));
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        if line.to_ascii_lowercase().starts_with("content-length:") {
            length = line[15..].trim().parse().unwrap_or(0);
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut body = vec![0u8; length];
    let _ = reader.read_exact(&mut body);
}

/// A chat completion whose answer is these tool calls.
fn calls(calls: &[(&str, serde_json::Value)]) -> String {
    let calls: Vec<serde_json::Value> = calls
        .iter()
        .enumerate()
        .map(|(i, (name, args))| {
            json!({"id": format!("c{i}"), "type": "function",
                   "function": {"name": name, "arguments": args.to_string()}})
        })
        .collect();
    json!({"choices": [{"message": {"content": "", "tool_calls": calls}, "finish_reason": "tool_calls"}]})
        .to_string()
}

// ---- one scenario at a time: settings, cwd and the window log are the process's ----------------

struct Scene {
    root: PathBuf,
    tree: Tree,
    paths: Paths,
    conf: Conf,
    logs_from: usize,
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Scene {
    /// The window log's lines since this scene began.
    fn said(&self) -> Vec<String> {
        naivepost::ui::window_logs()
            .get(self.logs_from..)
            .map(<[String]>::to_vec)
            .unwrap_or_default()
    }
}

fn scene(tag: &str, llm: &str) -> Scene {
    static LOCK: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();
    let turn = LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    naivepost::cancel_leg::clear();
    let root =
        std::env::temp_dir().join(format!("naivepost-f61failed-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("the session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
        // §3's waits in milliseconds; the log still names the seconds.
        std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000");
    }
    let paths = settings::from_environment().expect("the settings folder");
    let mut conf = Conf::default();
    conf.model = MODEL.to_string();
    conf.server = llm.to_string();
    // No browser: the web pair is not offered, so nothing here waits on a firefox.
    conf.firefox = "off".to_string();
    settings::save(&paths, &conf).expect("the settings");
    Scene {
        tree: Tree::new(&session).expect("a .naivepost folder is a project"),
        root,
        paths,
        conf,
        logs_from: naivepost::ui::window_logs().len(),
        _turn: turn,
    }
}

// ---- the loop itself ---------------------------------------------------------------------------

#[test]
fn f6_1_s8_the_loop_ends_on_a_failed_ask_with_the_servers_sentence() {
    // Round 1 fails: the outcome carries the ask's own sentence, and the loop says nothing of tools.
    let run = tool_loop::run(
        "suggest",
        vec![Message {
            role: "user".to_string(),
            parts: vec![Part::Text("cut this".to_string())],
        }],
        &[Tool::AddSegment, Tool::FinishCut],
        |_, _| Err(DOWN.to_string()),
        |_| "ok".to_string(),
    );
    assert_eq!(
        format!("{:?}", run.outcome),
        format!("Failed({DOWN:?})"),
        "the server's failure, not a model that ran out of rounds"
    );
    assert!(
        run.logs
            .iter()
            .all(|line| !line.contains("still calling tools")),
        "{:?}",
        run.logs
    );

    // Round 3 fails, after two rounds of real work: the same ending, the earlier rounds' lines kept.
    let mut round = 0;
    let run = tool_loop::run(
        "suggest",
        Vec::new(),
        &[Tool::AddSegment, Tool::FinishCut],
        |_, _| {
            round += 1;
            if round < 3 {
                Ok(Turn {
                    content: String::new(),
                    calls: vec![ToolCall {
                        name: "add_segment".to_string(),
                        args: format!("{{\"from\":{round},\"to\":{}}}", round + 1),
                        result: String::new(),
                    }],
                    finish: false,
                })
            } else {
                Err(DOWN.to_string())
            }
        },
        |_| "ok".to_string(),
    );
    assert_eq!(format!("{:?}", run.outcome), format!("Failed({DOWN:?})"));
    assert_eq!(
        run.logs
            .iter()
            .filter(|line| line.contains(" round "))
            .count(),
        2,
        "the two rounds that ran are still said: {:?}",
        run.logs
    );
}

// ---- the cut -----------------------------------------------------------------------------------

#[test]
fn f2_14_s2b_a_down_server_is_one_failure_not_three_attempts() {
    let scene = scene("cut", "http://127.0.0.1:1");
    for key in ["system", "cut"] {
        let shipped = naivepost::prompts::shipped_text(key).expect("shipped prompt text");
        std::fs::create_dir_all(scene.paths.prompts_dir()).expect("the prompts folder");
        std::fs::write(scene.paths.prompt_file(key), shipped).expect("the wording");
    }
    std::fs::create_dir_all(scene.tree.session_txt().parent().expect("a parent"))
        .expect("prepare/");
    std::fs::write(scene.tree.session_txt(), "0:00 hello there\n").expect("session.txt");
    let cut = naivepost::cut::Cut {
        segs: vec![naivepost::cut::Seg {
            s: 0.0,
            e: 60.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let project = naivepost::project::Project::default();
    let mut asked = 0;
    let made = naivepost::ui::cut_suggest_model_run::run_model(
        &scene.tree,
        &project,
        &cut,
        30.0,
        Some(&scene.paths),
        |conversation: &[Message], _: &[Tool]| {
            asked += 1;
            // Nothing the model could have been told about its own answer: no correction ever went out.
            assert!(
                conversation
                    .iter()
                    .all(|message| message.parts.iter().all(|part| match part {
                        Part::Text(text) => !text.contains("finish_cut was never called"),
                        _ => true,
                    })),
                "a dead server is not the model failing to call finish_cut"
            );
            Err(format!("cut call to {MODEL}: {DOWN}"))
        },
    );
    assert_eq!(
        asked, 1,
        "one failed ask ends the cut; the dead server is not asked twice more"
    );
    assert!(!made.wrote, "nothing landed");
    assert_ne!(
        made.said,
        naivepost::suggest::NO_VALID_CUT,
        "the model is not blamed"
    );
    assert!(
        made.said.contains("is not answering") && made.said.contains(MODEL),
        "the status names the model and the server's fault: {}",
        made.said
    );
    assert!(
        made.log
            .iter()
            .any(|line| line.starts_with("!!! suggest:") && line.contains("is not answering")),
        "the log says it, once: {:?}",
        made.log
    );
    assert_eq!(
        made.log
            .iter()
            .filter(|line| line.contains("is not answering"))
            .count(),
        1,
        "once: {:?}",
        made.log
    );
}

// ---- the narration -----------------------------------------------------------------------------

#[test]
fn f4_2_a_down_server_is_the_calls_failure_not_three_rejected_answers() {
    let fake = Fake::start(Vec::new());
    let scene = scene("narrate", &fake.url);
    let clips = vec![naivepost::cut::Seg {
        s: 0.0,
        e: 5.0,
        ..Default::default()
    }];
    let request = naivepost::narrate_call::Request {
        system: "Write the narration.".to_string(),
        user: "Clip 1: 0:00-0:05".to_string(),
    };
    let rejected = std::cell::RefCell::new(Vec::<String>::new());
    let ended = naivepost::narrate_call::drive_by_clips(
        &clips,
        |attempt, thinking| {
            naivepost::narrate_live::ask_round(
                &scene.tree,
                &request,
                &clips,
                &[],
                "",
                attempt,
                thinking,
                &|| false,
            )
        },
        |_, _| {},
        |_| Vec::new(),
        |line: &str| rejected.borrow_mut().push(line.to_string()),
    );
    let why = ended.expect_err("a dead server writes no narration");
    assert!(
        why.contains("is not answering") && why.contains(MODEL),
        "the failure names the model and the server's fault: {why}"
    );
    assert!(
        !why.contains("could not be read as narration entries"),
        "the model is not blamed: {why}"
    );
    assert!(
        rejected.borrow().is_empty(),
        "no answer was rejected, and thinking was not switched off: {:?}",
        rejected.borrow()
    );
    // One ask and §3's one short retry: the dead server is not dialled for a second attempt.
    assert_eq!(fake.asked(), 2, "requests that reached the server");
}

// ---- captions, decorations ---------------------------------------------------------------------

#[test]
fn f3_9_a_server_that_dies_mid_conversation_is_named_not_still_calling_tools() {
    // Round 1 places a caption; the server dies before round 2 can be asked.
    let fake = Fake::start(vec![calls(&[(
        "add_caption",
        json!({"clip": 1, "start": 0.5, "end": 1.5, "text": "Hello there"}),
    )])]);
    let scene = scene("captions", &fake.url);
    let asked = naivepost::captions_ask::ask_at(
        &scene.tree,
        &scene.conf,
        "",
        &[(1, 5.0)],
        &[(1, 0.5, "hello".to_string()), (1, 1.0, "there".to_string())],
        1,
        &|| false,
    );
    assert!(asked.failed, "the batch got no answer: {asked:?}");
    assert!(
        asked.reason.contains(MODEL) && asked.reason.contains("is not answering"),
        "the reason names the model and the server's fault: {}",
        asked.reason
    );
    assert!(
        !asked.reason.contains("still calling tools"),
        "{}",
        asked.reason
    );
    let said = scene.said();
    assert!(
        said.iter()
            .all(|line| !line.contains("still calling tools")),
        "the model is not said to have kept calling tools: {said:?}"
    );
}

#[test]
fn f3_11_a_server_that_dies_after_a_read_is_a_failure_not_nothing_proposed() {
    // Round 1 only looks at frames; the server dies before the decorations are asked for.
    let fake = Fake::start(vec![calls(&[("get_frames", json!({"clip": 1}))])]);
    let scene = scene("effects", &fake.url);
    let clips = naivepost::tools::clips::Clips::new(&[(1, 0.0, 5.0)]);
    let asked = naivepost::effects_ask::ask_at_noted(
        &scene.tree,
        &scene.conf,
        "",
        &clips,
        &[],
        &[],
        &[],
        1,
        &|| false,
    );
    assert!(
        asked.failed,
        "a server that died is not a model that proposed nothing: {asked:?}"
    );
    assert!(
        asked.reason.contains(MODEL) && asked.reason.contains("is not answering"),
        "{}",
        asked.reason
    );
}

// ---- retakes -----------------------------------------------------------------------------------

/// One recording of six spoken lines, so the marking pass has a brief to send.
fn six_lines(scene: &Scene) -> naivepost::project::Project {
    let mut project = naivepost::project::Project::default();
    project.sources.push(naivepost::project::Source {
        path: "talk.wav".to_string(),
        ..Default::default()
    });
    let transcript = scene.tree.transcript_tsv("talk");
    std::fs::create_dir_all(transcript.parent().expect("a parent")).expect("inputs/talk");
    let rows: String = (0..6)
        .map(|n| format!("{}.0\t{}.5\tS1\tline number {n}\n", n * 2, n * 2))
        .collect();
    std::fs::write(&transcript, rows).expect("transcript.tsv");
    project
}

#[test]
fn f1_9_s3_marks_a_draw_placed_before_its_server_died_still_stand() {
    // Round 1 marks a stretch through the tool; the server dies before round 2. The mark went through the tool like
    // a finished draw's and stands (as a draw out of rounds after marking does); the draws left are not asked.
    let fake = Fake::start(vec![calls(&[(
        "mark_abandoned",
        json!({"from": 2, "to": 3, "again": 4}),
    )])]);
    let scene = scene("retakes-marked", &fake.url);
    let project = six_lines(&scene);
    let mut said: Vec<String> = Vec::new();
    naivepost::retakes_ask::run_pass(
        &scene.tree,
        &project,
        &scene.paths,
        &scene.conf,
        &mut |line| said.push(line.to_string()),
    )
    .expect("the pass still owes retakes.tsv");
    assert!(
        said.iter()
            .all(|line| !line.starts_with("!!! retakes: no run answered")),
        "the draw that marked something answered: {said:?}"
    );
    assert!(
        said.iter().any(|line| line.contains(MODEL)
            && line.contains("is not answering")
            && line.contains("stand")),
        "the server's sentence is said, and that the marks stand: {said:?}"
    );
    // Round 1, then round 2 through §3's whole ladder (the server had answered): one draw's worth of requests.
    assert_eq!(
        fake.asked(),
        1 + 1 + naivepost::llm_retry::BACKOFF_SECONDS.len(),
        "the draws left do not dial the dead server: {said:?}"
    );
}

#[test]
fn f1_9_s3_a_down_server_ends_the_pool_with_its_own_sentence() {
    let fake = Fake::start(Vec::new());
    let scene = scene("retakes", &fake.url);
    let mut project = naivepost::project::Project::default();
    project.sources.push(naivepost::project::Source {
        path: "talk.wav".to_string(),
        ..Default::default()
    });
    let transcript = scene.tree.transcript_tsv("talk");
    std::fs::create_dir_all(transcript.parent().expect("a parent")).expect("inputs/talk");
    let rows: String = (0..6)
        .map(|n| format!("{}.0\t{}.5\tS1\tline number {n}\n", n * 2, n * 2))
        .collect();
    std::fs::write(&transcript, rows).expect("transcript.tsv");
    let mut said: Vec<String> = Vec::new();
    naivepost::retakes_ask::run_pass(
        &scene.tree,
        &project,
        &scene.paths,
        &scene.conf,
        &mut |line| said.push(line.to_string()),
    )
    .expect("the pass still owes retakes.tsv");
    assert_eq!(
        fake.asked(),
        2,
        "one draw and §3's short retry; the other draws do not dial the same dead server: {said:?}"
    );
    assert!(
        said.iter()
            .any(|line| line.starts_with("!!! retakes: no run answered")
                && line.contains(MODEL)
                && line.contains("is not answering")),
        "said once, with the server's own sentence: {said:?}"
    );
    assert!(
        said.iter()
            .all(|line| !line.contains("no answer from it") && !line.contains("going on with")),
        "{said:?}"
    );
}

// ---- the policy derivation ---------------------------------------------------------------------

#[test]
fn f0_7_s3_a_server_that_dies_after_round_one_leaves_the_context_underived() {
    // Round 1 reads the context; the server dies before the model can set anything.
    let fake = Fake::start(vec![calls(&[("get_context", json!({}))])]);
    let _scene = scene("policy", &fake.url);
    let round = naivepost::policy_call::answer_round(
        "A lecture, in English, about ten minutes long.",
        &[],
        &naivepost::project::Policy::default(),
    );
    assert!(
        round.failed,
        "a derivation whose server died is a failure, so the next ▶ asks again: {round:?}"
    );
    assert!(
        round.reason.contains(MODEL) && round.reason.contains("is not answering"),
        "{}",
        round.reason
    );
}

/// §05 F2.14 S2b: the cut prompt asks for SEGMENTS in the reply, and a reply that holds them IS the answer: placed
/// through `add_segment`, landed, with no nudge to call `finish_cut`. 11-news (2026-11-21): three such replies
/// (`{"segments":[{"start":60,"end":99},…]}`, once behind a "SEGMENTS" label) were set aside because no tool was
/// called, each after a nudge that cost another two minutes of thinking, and the cut ended "no valid cut after 3
/// attempts".
#[test]
fn f2_14_s2b_a_segments_answer_in_the_reply_is_the_cut() {
    let mut plan = naivepost::tools::cutpass::Plan::new(60.0, 30.0);
    let mut asked = 0;
    let (finished, ok, logs) = {
        let attempt = naivepost::ui::cut_suggest_model_run::attempt_asking(
            "system",
            "user",
            None,
            None,
            &mut plan,
            30.0,
            &naivepost::tools::offered(naivepost::roles::Job::ModelCut),
            &mut |_: &[Message], _: &[Tool]| {
                asked += 1;
                Ok(Turn {
                content:
                    "SEGMENTS {\"segments\":[{\"start\":2,\"end\":16},{\"start\":20,\"end\":36}]}"
                        .to_string(),
                calls: Vec::new(),
                finish: false,
            })
            },
        );
        (attempt.finished, attempt.ok, attempt.logs)
    };
    assert_eq!(
        asked, 1,
        "the answer ends the ask, with no nudge to call finish_cut: {logs:?}"
    );
    assert!(finished, "the attempt is finished: {logs:?}");
    assert!(ok, "and its cut is valid: {logs:?}");
    let placed: Vec<(f64, f64)> = plan
        .segments()
        .iter()
        .map(|seg| (seg.start, seg.end))
        .collect();
    assert_eq!(
        placed,
        vec![(2.0, 16.0), (20.0, 36.0)],
        "placed through add_segment"
    );
}

/// A SEGMENTS list too long for one reply comes in chunks (the user, 2026-11-23: "if its too large, chunk it"): the
/// segments written out in full are kept, and the model is asked for the ones after them in the same conversation.
/// First rewrite: the broken list was read as no answer, the model was told to call finish_cut, and the next whole
/// list was the cut, so everything before it was lost (the prototype asked again "with far fewer items").
#[test]
fn f2_14_s2b_a_segments_list_that_ran_out_of_room_is_asked_for_in_chunks() {
    use naivepost::ui::cut_suggest_model_run::{chunk_log, rest_of_the_list};
    let mut plan = naivepost::tools::cutpass::Plan::new(60.0, 30.0);
    let mut seen: Vec<Vec<Message>> = Vec::new();
    let mut replies = vec![
        "SEGMENTS {\"segments\":[{\"start\":2,\"end\":16},{\"start\":20,\"end\":30},{\"start\":3",
        "{\"segments\":[{\"start\":32,\"end\":40}]}",
    ]
    .into_iter();
    let (finished, logs) = {
        let attempt = naivepost::ui::cut_suggest_model_run::attempt_asking(
            "system",
            "user",
            None,
            None,
            &mut plan,
            30.0,
            &naivepost::tools::offered(naivepost::roles::Job::ModelCut),
            &mut |conversation: &[Message], _: &[Tool]| {
                seen.push(conversation.to_vec());
                Ok(Turn {
                    content: replies.next().unwrap_or_default().to_string(),
                    calls: Vec::new(),
                    finish: false,
                })
            },
        );
        (attempt.finished, attempt.logs)
    };
    assert_eq!(seen.len(), 2, "one ask for the rest: {logs:?}");
    let last = seen[1].last().expect("the second ask has messages");
    assert!(
        matches!(last.parts.as_slice(), [naivepost::exchanges::Part::Text(text)] if *text == rest_of_the_list(2, 30.0)),
        "asked for what comes after the last whole segment: {:?}",
        last.parts
    );
    assert_eq!(
        seen[1][seen[1].len() - 2].role,
        "assistant",
        "after its own broken reply"
    );
    assert!(finished, "{logs:?}");
    assert!(logs.contains(&chunk_log(2, 30.0)), "{logs:?}");
    let placed: Vec<(f64, f64)> = plan
        .segments()
        .iter()
        .map(|seg| (seg.start, seg.end))
        .collect();
    assert_eq!(placed, vec![(2.0, 16.0), (20.0, 30.0), (32.0, 40.0)]);
}

#[test]
fn f2_14_s2b_the_segments_answer_is_read_past_its_label_and_fence() {
    use naivepost::ui::cut_suggest_model_run::answered_segments;
    assert_eq!(
        answered_segments("{\"segments\":[{\"start\":60,\"end\":99}]}"),
        Some(vec![(60.0, 99.0)])
    );
    assert_eq!(
        answered_segments("SEGMENTS\n```json\n{\"segments\":[{\"start\":61,\"end\":87.53}]}\n```"),
        Some(vec![(61.0, 87.53)])
    );
    assert_eq!(
        answered_segments("Looking at the seams, lines 1-2 repeat."),
        None
    );
    assert_eq!(
        answered_segments("{\"segments\":[]}"),
        None,
        "an empty list is no cut"
    );
    // A list that ran out of room is no whole answer; its whole items are read, and it says it never closed.
    let broken = "{\"segments\":[{\"start\":1,\"end\":2},{\"start\":5,\"en";
    assert_eq!(answered_segments(broken), None);
    assert_eq!(
        naivepost::ui::cut_suggest_model_run::segments_list(broken),
        Some((vec![(1.0, 2.0)], false))
    );
}

/// A SEGMENTS answer gets no refusal back to act on, so a segment over the second or two where one recording ends
/// and the next begins is placed as its filmed pieces. 11-news (2026-11-21): the intro, 61-104, crossed the 97.2-99
/// join and was dropped whole, with three other segments the same way.
#[test]
fn f2_14_s2b_a_segment_over_a_join_keeps_its_filmed_pieces() {
    let mut plan =
        naivepost::tools::cutpass::Plan::new(140.0, 0.0).with_gaps(vec![(97.2, 99.0)], Vec::new());
    let (finished, ok, logs) = {
        let attempt = naivepost::ui::cut_suggest_model_run::attempt_asking(
            "system",
            "user",
            None,
            None,
            &mut plan,
            0.0,
            &naivepost::tools::offered(naivepost::roles::Job::ModelCut),
            &mut |_: &[Message], _: &[Tool]| {
                Ok(Turn {
                    content:
                        "{\"segments\":[{\"start\":61,\"end\":104},{\"start\":105,\"end\":135}]}"
                            .to_string(),
                    calls: Vec::new(),
                    finish: false,
                })
            },
        );
        (attempt.finished, attempt.ok, attempt.logs)
    };
    assert!(finished && ok, "{logs:?}");
    let placed: Vec<(f64, f64)> = plan
        .segments()
        .iter()
        .map(|seg| (seg.start, seg.end))
        .collect();
    assert_eq!(placed, vec![(61.0, 97.2), (99.0, 104.0), (105.0, 135.0)]);
}
