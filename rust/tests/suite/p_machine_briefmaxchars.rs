//! `P.machine.briefMaxChars` — the upload brief's bound, and the escape hatch that makes a bound
//! differ from a truncation.
//!
//! §08-produce.md F5.6 S1: "For long sessions the brief is bounded (P.machine.briefMaxChars,
//! 120 kB): each clip folded to its first lines and events; the model reads more with `get_lines`."
//! Two halves, and the tests follow them: **S1** the number and the fold it drives, **S2** the read
//! back — `get_lines` answered on the live call, over the same rows the brief was built from, so
//! what the fold dropped can actually be fetched. The wire test dials the program's own settings
//! seam at a loopback fake LLM: no answer is scripted inside the program.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use crate::common::params;
use naivepost::narration::Entry;
use naivepost::produce_upload as up;
use naivepost::produce_upload_call as call;
use naivepost::project::Publish;
use naivepost::settings::{self, Conf};
use naivepost::tools;
use serde_json::Value;

use crate::common;

/// The model name every scenario asks with.
const MODEL: &str = "briefmax-model";

// ---- the fake LLM (the shape tests/suite/produce_upload_wire.rs uses: one reply per round) ----

struct FakeLlm {
    port: u16,
    received: Receiver<Seen>,
    script: Arc<Mutex<Script>>,
}

#[derive(Debug)]
struct Seen {
    body: String,
}

#[derive(Default)]
struct Script {
    replies: Vec<String>,
    served: usize,
}

impl Script {
    fn take(&mut self) -> String {
        let index = self.served;
        self.served += 1;
        self.replies
            .get(index)
            .cloned()
            .or_else(|| self.replies.last().cloned())
            .unwrap_or_default()
    }
}

impl FakeLlm {
    fn start(replies: Vec<String>) -> FakeLlm {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
        let port = listener.local_addr().expect("a local address").port();
        let (sender, received) = mpsc::channel();
        let script = Arc::new(Mutex::new(Script { replies, served: 0 }));
        let serving = script.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let serving = serving.clone();
                let sender = sender.clone();
                std::thread::spawn(move || serve(stream, &serving, &sender));
            }
        });
        FakeLlm {
            port,
            received,
            script,
        }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// How many requests the fake has answered — what proves how many rounds ran.
    fn served(&self) -> usize {
        self.script.lock().expect("script lock").served
    }
}

fn serve(mut stream: TcpStream, script: &Arc<Mutex<Script>>, seen: &mpsc::Sender<Seen>) {
    serve_inner(&mut stream, script, seen);
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// Records the request BEFORE answering: the program's next call follows the answer, so a record
/// sent after the reply would let that call's thread report first, out of order.
fn serve_inner(
    stream: &mut TcpStream,
    script: &Arc<Mutex<Script>>,
    seen: &mpsc::Sender<Seen>,
) -> Option<()> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).ok()?;
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("content-length:") {
            length = rest.trim().parse().unwrap_or(0);
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut payload = vec![0u8; length];
    if length > 0 {
        reader.read_exact(&mut payload).ok()?;
    }
    let body = String::from_utf8_lossy(&payload).to_string();
    let _ = seen.send(Seen { body });
    let reply = script.lock().expect("script lock").take();
    let framed_reply = if reply.trim_start().starts_with("{\"choices\"") {
        reply
    } else {
        envelope(&reply)
    };
    let framed = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        framed_reply.len(),
        framed_reply
    );
    let _ = stream.write_all(framed.as_bytes());
    let _ = stream.flush();
    Some(())
}

/// Wrap one answer's content in the chat envelope.
fn envelope(content: &str) -> String {
    serde_json::json!({ "choices": [ { "message": { "content": content } } ] }).to_string()
}

/// An answer as tool calls, one entry per call.
fn tool_calls(calls: &[(&str, Value)]) -> String {
    let list: Vec<Value> = calls
        .iter()
        .map(|(name, args)| {
            serde_json::json!({
                "type": "function",
                "function": { "name": name, "arguments": args.to_string() },
            })
        })
        .collect();
    serde_json::json!({ "choices": [ { "message": { "content": "", "tool_calls": list } } ] })
        .to_string()
}

/// The `tools` array of a request body, as the names the server was handed.
fn offered_names(body: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(body).expect("the chat body is JSON");
    let tools = value
        .get("tools")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("the request carried no tools array: {body}"));
    tools
        .iter()
        .map(|tool| {
            tool.pointer("/function/name")
                .and_then(Value::as_str)
                .unwrap_or("<unnamed>")
                .to_string()
        })
        .collect()
}

// ---- the scenario folder -------------------------------------------------------------

struct Fixture {
    root: PathBuf,
    tree: naivepost::layout::Tree,
    _scenario: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Settings (model + address) and a `.naivepost` folder under one temp root, guard held throughout.
fn fixture(tag: &str, address: &str) -> Fixture {
    let scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("np-briefmax-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
    }
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = Conf::default();
    conf.model = MODEL.to_string();
    conf.server = address.to_string();
    // No drawing server in this item: point it at a closed port so nothing could wait on one.
    conf.sd_server = "http://127.0.0.1:1".to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = naivepost::layout::Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture {
        root,
        tree,
        _scenario: scenario,
    }
}

fn cancelled() -> impl Fn() -> bool {
    || false
}

fn silent(_line: &str) {}

fn empty() -> Publish {
    Publish::default()
}

// ---- fixtures for the logic half -----------------------------------------------------

/// A clip list of `n` twelve-second clips starting at 0, each carrying `lines` seen and said rows so
/// the whole thing has a size a fold can be measured against.
fn clips_with(n: usize, lines: usize) -> Vec<up::BriefClip> {
    (0..n)
        .map(|i| up::BriefClip {
            number: i + 1,
            at_output: i as f64 * 12.0,
            seconds: 12.0,
            session: format!(
                "{}\u{2013}{}",
                tools::mm_ss(i as f64 * 12.0),
                tools::mm_ss(i as f64 * 12.0 + 12.0)
            ),
            seen: (0..lines)
                .map(|k| format!("clip {} event {}", i + 1, k + 1))
                .collect(),
            seen_at: Vec::new(),
            said: (0..lines)
                .map(|k| format!("clip {} spoken {}", i + 1, k + 1))
                .collect(),
            rate: 1.0,
            marked: Vec::new(),
        })
        .collect()
}

fn entry(at: f64, text: &str) -> Entry {
    Entry {
        s: at,
        e: at + 2.0,
        at,
        text: text.to_string(),
        emotion: "calm".to_string(),
        pos: String::new(),
        roll: 0,
    }
}

fn count(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

/// The bound that forces a fold: one character under the length `brief` would need with nothing
/// folded. Derived from the printed brief rather than guessed.
fn unbounded_estimate(clips: &[up::BriefClip], lines: &[Entry]) -> usize {
    up::brief(clips, lines, usize::MAX).chars().count()
}

// ---- S1: the bound and the fold it drives --------------------------------------------

/// The number is the one §10 spells, and it is catalogued under this item's id exactly once.
/// (`params::find()` only searches the Prepare section, so it cannot see a `P.machine.` id — the
/// produce listing is where this row lives.)
#[test]
fn p_machine_briefmaxchars_s1_the_bound_is_the_number_the_catalogue_names() {
    assert_eq!(up::BRIEF_MAX_CHARS, 120_000, "§10 §4: 120 kB");
    let listed = params::produce();
    let rows: Vec<&params::Param> = listed
        .iter()
        .filter(|row| row.id == "P.machine.briefMaxChars")
        .collect();
    assert_eq!(
        rows.len(),
        1,
        "the catalogue lists this id {} times",
        rows.len()
    );
    assert_eq!(
        rows[0].from, "produce_upload::BRIEF_MAX_CHARS",
        "one home for the number"
    );
}

/// Under the bound nothing is folded: every seen and said line reaches the brief, and the fold
/// sentence appears nowhere.
#[test]
fn p_machine_briefmaxchars_s1_a_brief_under_the_bound_is_not_folded() {
    let clips = clips_with(3, 5);
    let shown = up::brief(&clips, &[], up::BRIEF_MAX_CHARS);
    assert!(
        !shown.contains("(folded"),
        "an under-bound brief must not fold:\n{shown}"
    );
    assert_eq!(count(&shown, "  SEEN: "), 15, "three clips x five events");
    assert_eq!(count(&shown, "  SAID: "), 15, "three clips x five lines");
    assert!(
        shown.starts_with("THE FINISHED VIDEO: 3 clips, 00:36 long.\n\nWHAT IS IN EACH CLIP:\n")
    );
    assert!(shown.contains("CLIP 2 (at 00:12 in the video, 12.0 s): session 00:12\u{2013}00:24"));
    assert!(shown.contains("THE NARRATION SPOKEN OVER IT, at its time in the finished video:"));
    assert!(shown.contains("(no narration has been written for this video)"));
}

/// Over the bound each clip keeps its first `FOLDED_LINES` lines and events, and says so naming
/// `get_lines` — the sentence is what makes a bound differ from cutting the tail off.
#[test]
fn p_machine_briefmaxchars_s1_over_the_bound_each_clip_folds_to_its_first_lines() {
    let clips = clips_with(4, 6);
    // `brief` decides the fold on the brief as printed, in characters — so "no fold" is shown by asking for a
    // bound above it and the fold is forced by asking for one character less than the whole needs. No size of
    // this fixture is hard-coded.
    let full = up::brief(&clips, &[], up::BRIEF_MAX_CHARS * 2);
    assert_eq!(
        count(&full, "  SAID: "),
        24,
        "nothing folded when nothing has to be"
    );
    // One character under the whole: the fold's first step, FOLDED_LINES a clip, already fits. The point the
    // test pins is HOW it folds (first FOLDED_LINES, and the sentence naming get_lines), not the size.
    let folded = up::brief(&clips, &[], unbounded_estimate(&clips, &[]) - 1);
    assert_eq!(
        count(&folded, "  SAID: "),
        4 * up::FOLDED_LINES,
        "each clip keeps its first {} said lines: {folded}",
        up::FOLDED_LINES
    );
    assert_eq!(
        count(&folded, "  SEEN: "),
        4 * up::FOLDED_LINES,
        "and the same for events"
    );
    assert_eq!(
        count(&folded, "  (folded \u{2014} get_lines from "),
        4,
        "every folded clip says so"
    );
    for clip in &clips {
        assert!(
            folded.contains(&up::fold_note(clip)),
            "clip {} names the window that reads it whole: {folded}",
            clip.number
        );
    }
    assert!(
        folded.contains("  (folded \u{2014} get_lines from 12.0 to 24.0 reads this clip whole)"),
        "on the video clock of its head (clip 2 is at 0:12, 12 s long): {folded}"
    );
    assert!(
        folded.contains("get_lines"),
        "the escape hatch is named: {folded}"
    );
    // The kept ones are the FIRST ones, not an arbitrary slice.
    assert!(folded.contains("clip 1 spoken 1"), "{folded}");
    assert!(
        !folded.contains("clip 1 spoken 6"),
        "the tail is what got folded: {folded}"
    );
}

/// The narration side folds too, and says so; with no lines at all the brief still answers the
/// spec's own sentence rather than printing an empty heading.
#[test]
fn p_machine_briefmaxchars_s1_the_fold_says_so_on_the_narration_side_too() {
    let clips = clips_with(1, 1);
    let lines: Vec<Entry> = (0..7)
        .map(|i| entry(i as f64 * 3.0, &format!("spoken line {i}")))
        .collect();
    let full = up::brief(&clips, &lines, up::BRIEF_MAX_CHARS * 2);
    assert_eq!(
        count(&full, "spoken line "),
        7,
        "under the bound every line prints"
    );
    // Same seam as above: one character below the estimate is what folds.
    let folded = up::brief(&clips, &lines, unbounded_estimate(&clips, &lines) - 1);
    assert_eq!(
        count(&folded, "spoken line "),
        up::FOLDED_LINES,
        "only the first {} narration lines survive the fold: {folded}",
        up::FOLDED_LINES
    );
    assert!(
        folded.contains("(folded \u{2014} read the rest with get_lines)"),
        "the narration fold points at get_lines too: {folded}"
    );
    let quiet = up::brief(&clips, &[], usize::MAX);
    assert!(quiet.contains("(no narration has been written for this video)"));
}

// ---- S2: reading back what the fold dropped ------------------------------------------

/// 11-scaling's first clip as the brief knew it: 92 s at the head of the video, cut from session 00:01, with the
/// title slide third among what was seen -- the line a one-line fold drops.
fn scaling_clips() -> Vec<up::BriefClip> {
    let clip =
        |number: usize, at: f64, seconds: f64, seen: &[(f64, &str)], said: &[&str]| up::BriefClip {
            number,
            at_output: at,
            seconds,
            session: format!(
                "{}\u{2013}{}",
                tools::mm_ss(at + 1.0),
                tools::mm_ss(at + 1.0 + seconds)
            ),
            seen: seen.iter().map(|(_, text)| text.to_string()).collect(),
            seen_at: seen.iter().map(|(at, _)| *at).collect(),
            said: said.iter().map(|text| text.to_string()).collect(),
            rate: 1.0,
            marked: Vec::new(),
        };
    vec![
        clip(
            1,
            0.0,
            92.0,
            &[
                (
                    2.6,
                    "New scene: outdoor shot, lecturer in front of a building",
                ),
                (6.6, "Lower-third gone; he looks down and begins speaking"),
                (
                    14.4,
                    "Title slide fades in over the video: \"Scaling and Payment Channels\"",
                ),
            ],
            &["SPEAKER_00: Guten Tag, ich begrüsse Sie ganz herzlich"],
        ),
        clip(
            2,
            92.0,
            8.0,
            &[(3.0, "Learning Goals slide")],
            &["SPEAKER_00: Schauen wir uns zuerst die Lernziele an."],
        ),
        clip(3, 100.0, 10.0, &[(4.0, "Scalability Solutions slide")], &[]),
    ]
}

fn lines_of(answer: &str) -> Vec<String> {
    let parsed: Value = serde_json::from_str(answer).expect("the answer is JSON");
    parsed["lines"]
        .as_array()
        .expect("the answer carries lines")
        .iter()
        .map(|line| line.as_str().expect("a line is text").to_string())
        .collect()
}

/// `read_back` answers with what the fold dropped in the brief's own form: the whole block of each clip in the window,
/// on the video clock its head gives, with the `SEEN +s` stamps a frame answer copies. Read over the session's rows it
/// answered on the session clock with no stamp to copy, and the 11-scaling model could not name its title slide.
#[test]
fn p_machine_briefmaxchars_s2_read_back_returns_the_folded_clips_whole_and_stamped() {
    let clips = scaling_clips();
    let folded = up::brief(&clips, &[], 300);
    assert!(
        !folded.contains("Title slide"),
        "the fold dropped the title slide: {folded}"
    );
    let answer = up::read_back(&clips, &[], 0.0, 92.0);
    assert_eq!(
        lines_of(&answer),
        [
            "CLIP 1 (at 00:00 in the video, 92.0 s): session 00:01\u{2013}01:33",
            "  SEEN +2.6: New scene: outdoor shot, lecturer in front of a building",
            "  SEEN +6.6: Lower-third gone; he looks down and begins speaking",
            "  SEEN +14.4: Title slide fades in over the video: \"Scaling and Payment Channels\"",
            "  SAID: SPEAKER_00: Guten Tag, ich begrüsse Sie ganz herzlich",
        ],
        "clip 1 whole, as the unfolded brief prints it: {answer}"
    );
    let parsed: Value = serde_json::from_str(&answer).expect("JSON");
    assert_eq!(parsed["truncated"], serde_json::json!(false));
    let unfolded = up::brief(&clips, &[], usize::MAX);
    for line in lines_of(&answer) {
        assert!(
            unfolded.contains(&line),
            "word for word the brief's line: {line}"
        );
    }

    // The window is on the video clock: 95 s is inside clip 2 (01:32-01:40), whatever the session says.
    let second = lines_of(&up::read_back(&clips, &[], 95.0, 96.0));
    assert_eq!(
        second[0],
        "CLIP 2 (at 01:32 in the video, 8.0 s): session 01:33\u{2013}01:41"
    );
    assert!(
        !second
            .iter()
            .any(|line| line.contains("CLIP 1") || line.contains("CLIP 3")),
        "{second:?}"
    );

    // Narration in the window comes with it, stamped as the brief stamps it.
    let narration = [entry(96.0, "the voice over clip two")];
    let spoken = lines_of(&up::read_back(&clips, &narration, 95.0, 99.0));
    assert!(
        spoken.contains(&format!(
            "  {}: the voice over clip two",
            tools::mm_ss(96.0)
        )),
        "{spoken:?}"
    );

    // An empty window is said, not left ambiguous.
    let none: Value =
        serde_json::from_str(&up::read_back(&clips, &[], 200.0, 210.0)).expect("JSON");
    assert_eq!(none["lines"].as_array().expect("lines").len(), 0);
    let note = none["note"].as_str().expect("a note naming the window");
    assert!(
        note.contains(&tools::mm_ss(200.0)) && note.contains(&tools::mm_ss(210.0)),
        "the note names the seconds it looked between: {note}"
    );
}

/// Whole clips up to the row cap the app already has, and where to ask next; one clip longer than the cap still comes
/// whole, so asking again from `next_from` always moves on.
#[test]
fn p_machine_briefmaxchars_s2_read_back_stops_at_a_clip_and_says_where_to_go_on() {
    let max = naivepost::narrate_pass::GET_LINES_MAX_ROWS;
    let clips = clips_with(10, 5); // ten lines a clip: four clips fit in forty
    let answer = up::read_back(&clips, &[], 0.0, 1e6);
    let parsed: Value = serde_json::from_str(&answer).expect("JSON");
    let lines = lines_of(&answer);
    assert_eq!(count(&lines.join("\n"), "CLIP "), max / 10, "{answer}");
    assert_eq!(parsed["truncated"], serde_json::json!(true));
    assert_eq!(
        parsed["next_from"],
        serde_json::json!(clips[max / 10].at_output)
    );
    let onward = lines_of(&up::read_back(&clips, &[], clips[max / 10].at_output, 1e6));
    assert!(
        onward[0].starts_with(&format!("CLIP {} ", max / 10 + 1)),
        "{onward:?}"
    );

    let long = clips_with(2, max);
    let first = lines_of(&up::read_back(&long, &[], 0.0, 1e6));
    assert_eq!(
        first.len(),
        1 + 2 * max,
        "the first clip whole, though over the cap"
    );
}

/// THE wire proof: the live `youtube` call answers `get_lines` itself, in the brief's own form, and the next request
/// shows the model the call it made and ties the answer to it.
#[test]
fn p_machine_briefmaxchars_s2_the_live_upload_call_answers_get_lines_over_the_wire() {
    let llm = FakeLlm::start(vec![
        tool_calls(&[("get_lines", serde_json::json!({ "from": 0.0, "to": 92.0 }))]),
        tool_calls(&[
            (
                "set_title",
                serde_json::json!({ "text": "A title that fits" }),
            ),
            (
                "set_description",
                serde_json::json!({ "text": "the description body" }),
            ),
        ]),
        tool_calls(&[("finish", serde_json::json!({}))]),
    ]);
    let scene = fixture("get_lines", &llm.url());
    let clips = scaling_clips();
    let moments = [1.0f64];
    let starts = [0.0f64, 92.0, 100.0];
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &clips,
        narration: &[],
    };
    let collected = call::call(
        &scene.tree,
        "",
        &up::brief(&clips, &[], 300),
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");

    // (a) the read was ANSWERED with the stamped line the fold dropped.
    let said = collected.answers.join("\n");
    assert!(
        said.contains("SEEN +14.4: Title slide fades in"),
        "the read-back carries the stamped line: {said}"
    );
    assert_eq!(
        collected.publish.thumb_title, "A title that fits",
        "the conversation continued"
    );
    assert_eq!(collected.publish.description, "the description body");

    // (b) the second request carried the tool result back, tied to the call the model made, and still offered it.
    let bodies: Vec<String> = drain_bodies(&llm);
    assert!(
        bodies.len() >= 2,
        "the call made at least two requests: {}",
        bodies.len()
    );
    let second: Value = serde_json::from_str(&bodies[1]).expect("JSON");
    let messages = second["messages"].as_array().expect("messages");
    let asked = messages
        .iter()
        .find(|m| m["role"] == "assistant")
        .expect("the model's own turn went back");
    let call_sent = &asked["tool_calls"][0];
    assert_eq!(call_sent["function"]["name"], "get_lines", "{asked}");
    assert_eq!(
        serde_json::from_str::<Value>(call_sent["function"]["arguments"].as_str().unwrap())
            .unwrap(),
        serde_json::json!({ "from": 0.0, "to": 92.0 })
    );
    let answer = messages
        .iter()
        .find(|m| m["role"] == "tool")
        .expect("the follow-up request carried the tool result back");
    assert_eq!(
        answer["tool_call_id"], call_sent["id"],
        "the answer is tied to its call"
    );
    assert!(
        answer
            .to_string()
            .contains("SEEN +14.4: Title slide fades in"),
        "the answer the model was owed is in its next request: {answer}"
    );
    assert!(
        offered_names(&bodies[1])
            .iter()
            .any(|name| name == "get_lines"),
        "get_lines stopped being offered mid-conversation: {:?}",
        offered_names(&bodies[1])
    );
    assert_eq!(llm.served(), 3, "read, write, finish — three rounds");
}

/// Everything the fake has recorded so far, oldest first. The channel is FIFO and the call is
/// synchronous, so by the time `call` returns every request it made has been recorded.
fn drain_bodies(llm: &FakeLlm) -> Vec<String> {
    let mut out = Vec::new();
    while let Ok(seen) = llm.received.try_recv() {
        out.push(seen.body);
    }
    out
}

/// The fold goes on until the brief fits: FOLDED_LINES a clip, then fewer, down to the clip headings alone. A fixed
/// fold of 3 left 11-scaling's 79 clips at about 80 000 characters, over the budget beside a 45 000-character script
/// (2026-11-20, "youtube: prompt is over the budget: 164270 chars against 120000").
#[test]
fn p_machine_briefmaxchars_s1_the_fold_goes_on_until_the_brief_fits() {
    let clips = clips_with(4, 6);
    let three = up::brief(&clips, &[], unbounded_estimate(&clips, &[]) - 1);
    assert_eq!(count(&three, "  SAID: "), 4 * up::FOLDED_LINES);
    // A bound just under the three-line fold: two lines a clip, and still inside the bound.
    let bound = three.chars().count() - 1;
    let two = up::brief(&clips, &[], bound);
    assert_eq!(count(&two, "  SAID: "), 4 * 2, "{two}");
    assert!(two.chars().count() <= bound);
    // Nothing fits: the clip headings alone, each still saying where the rest is.
    let heads = up::brief(&clips, &[], 1);
    assert_eq!(count(&heads, "  SAID: "), 0, "{heads}");
    assert_eq!(count(&heads, "  SEEN"), 0);
    assert_eq!(count(&heads, "CLIP "), 4, "every clip is still named");
    assert_eq!(count(&heads, "  (folded \u{2014} get_lines from "), 4);
}

/// The brief's bound is what the request has left: the prompt's budget less the system message, the User Context
/// sent ahead of the brief, and room for the reads that come back on later rounds.
#[test]
fn p_machine_briefmaxchars_s1_the_brief_is_bounded_by_what_the_request_has_left() {
    use naivepost::produce_upload_call::{brief_budget, user, READ_ROOM_CHARS};
    let system = "s".repeat(7_000);
    let context = "c".repeat(45_000);
    let around = system.len() + user(&context, "x").chars().count();
    assert_eq!(
        brief_budget(&system, &context),
        naivepost::llm_budget::PROMPT_MAX_CHARS - around - READ_ROOM_CHARS
    );
    // A brief built to that bound and sent with them is inside the budget, with the room for reads to spare.
    let budget = brief_budget(&system, &context);
    assert!(
        system.len() + user(&context, &"b".repeat(budget)).chars().count() + READ_ROOM_CHARS
            <= naivepost::llm_budget::PROMPT_MAX_CHARS + 1
    );
    // Never more than the brief's own bound, and nothing at all when the context alone fills the request.
    assert_eq!(
        brief_budget("", ""),
        up::BRIEF_MAX_CHARS.min(
            naivepost::llm_budget::PROMPT_MAX_CHARS
                - READ_ROOM_CHARS
                - user("", "x").chars().count()
        )
    );
    assert_eq!(brief_budget("", &"c".repeat(200_000)), 0);
}
