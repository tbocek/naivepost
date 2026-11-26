//! F5.6 S2 over the wire: the `youtube` call in `produce_upload_call` against a fake LLM the settings name
//! (§02-services#1); the assertions read the request body the server received.

use std::path::PathBuf;

use naivepost::produce_upload_call as call;
use naivepost::project::Publish;
use naivepost::settings::{self, Conf};

use crate::common;

const MODEL: &str = "upload-model";

/// A reply that is already a chat envelope (a tool-call reply) goes out as it stands, anything else as content.
fn fake_llm(replies: Vec<String>) -> common::Fake {
    common::Fake::start(
        replies
            .into_iter()
            .map(|reply| {
                if reply.trim_start().starts_with("{\"choices\"") {
                    reply
                } else {
                    envelope(&reply)
                }
            })
            .collect(),
    )
}

fn envelope(content: &str) -> String {
    serde_json::json!({ "choices": [ { "message": { "content": content } } ] }).to_string()
}

/// The other shape §3.9 allows: one tool call per entry.
fn tool_calls(calls: &[(&str, serde_json::Value)]) -> String {
    let list: Vec<serde_json::Value> = calls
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

/// Holds the scenario guard for the whole check.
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

fn fixture(tag: &str, address: &str) -> Fixture {
    let scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-f56wire-{tag}"));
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
    // Left empty, `image_endpoint` falls back to the loopback default and a poll sits in its connect timeout.
    conf.sd_server = "http://127.0.0.1:1".to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = naivepost::layout::Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture {
        root,
        tree,
        _scenario: scenario,
    }
}

/// The seam §1 says the program re-reads per request.
fn point_at(url: &str) {
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.server = url.to_string();
    conf.model = MODEL.to_string();
    settings::save(&paths, &conf).expect("new address written");
}

fn cancelled() -> impl Fn() -> bool {
    || false
}

fn silent(_line: &str) {}

fn empty() -> Publish {
    Publish::default()
}

/// Asserted off the body the server received: thinking on, the tools, `youtube` as system, the brief as user.
#[test]
fn f5_6_s2_the_youtube_call_offers_thinking_and_the_six_tools() {
    // The script ends with `finish`, or the loop waits on answers the script has run out of and the test hangs.
    let llm = fake_llm(vec![
        tool_calls(&[(
            "set_title",
            serde_json::json!({ "text": "A win nobody expected" }),
        )]),
        tool_calls(&[("finish", serde_json::json!({}))]),
    ]);
    let scene = fixture("thinking_and_tools", &llm.url());
    let moments = [1.0f64, 2.0, 3.0];
    let starts = [0.0f64, 20.0];
    // 1.0 is a project with no opinion (`Project::default().interval`), matching the moments below.
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    };
    let collected = call::call(
        &scene.tree,
        "",
        "THE FINISHED VIDEO: 2 clips, 00:24 long.",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");
    let seen: serde_json::Value = serde_json::from_str(&llm.next_seen().body).expect("JSON body");
    assert_eq!(
        seen["enable_thinking"].as_bool(),
        Some(true),
        "S2 says the upload call thinks: {seen}"
    );
    let offered: Vec<String> = seen["tools"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|t| t["function"]["name"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    for want in [
        "set_title",
        "set_description",
        "pick_frame",
        "set_thumbnail_instruction",
        "get_frames",
        "finish",
    ] {
        assert!(
            offered.contains(&want.to_string()),
            "§3.9 offers {want}: {offered:?}"
        );
    }
    let system = seen["messages"][0]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        !system.trim().is_empty(),
        "the system message went out empty — the youtube prompt was not assembled"
    );
    let user = seen["messages"][1]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        user.contains("THE FINISHED VIDEO"),
        "the brief is the user turn: {user}"
    );
    assert_eq!(
        seen["model"].as_str(),
        Some(MODEL),
        "the settings' model is what asks"
    );
    assert_eq!(collected.publish.thumb_title, "A win nobody expected");
}

/// Driven as the model would: one round of calls, then `finish`, in the same conversation.
#[test]
fn f5_6_s2_each_tool_answers_as_3_9_promises() {
    let rounds = vec![
        tool_calls(&[
            (
                "set_title",
                serde_json::json!({ "text": "A win nobody expected" }),
            ),
            (
                "set_description",
                serde_json::json!({ "text": "the body of the description" }),
            ),
            (
                "pick_frame",
                serde_json::json!({ "clip": 2, "offset": 12.0 }),
            ),
        ]),
        // An instruction after a picked frame must be refused, not silently clear the frame (decision 33).
        tool_calls(&[(
            "set_thumbnail_instruction",
            serde_json::json!({ "text": "brighter", "negative": "no blur" }),
        )]),
        tool_calls(&[("get_frames", serde_json::json!({ "clip": 2 }))]),
        tool_calls(&[("finish", serde_json::json!({}))]),
    ];
    let llm = fake_llm(rounds);
    let scene = fixture("six_tools", &llm.url());
    // No frame sits at 32 s: the taken one is 34 s, and §3.9's answer states that distance.
    let moments = [1.0f64, 21.0, 34.0, 40.0];
    let starts = [0.0f64, 20.0];
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    };
    let collected = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");
    let said = collected.answers.join("\n");
    // set_title: decision 35 keeps "four to seven" words as advice, not a gate.
    assert!(
        collected
            .answers
            .iter()
            .any(|answer| answer.contains("words at ") && answer.contains("px")),
        "set_title must answer with the fitted size: {said}"
    );
    let picked = collected
        .answers
        .iter()
        .find(|answer| answer.contains("frame taken at"))
        .expect("pick_frame answered with the frame it took");
    assert!(
        picked.contains("nothing is drawn"),
        "the note belongs in the result: {picked}"
    );
    assert!(picked.contains("2"), "the distance is stated: {picked}");
    assert!(
        collected.publish.own,
        "a picked frame is the thumbnail as it is (S3)"
    );
    assert_eq!(
        collected.publish.frames.len(),
        1,
        "the row holds that frame only"
    );
    assert!(
        collected
            .answers
            .iter()
            .any(|answer| answer.contains("a frame was already picked")),
        "an instruction after a pick must refuse: {said}"
    );
    assert!(
        collected.publish.prompt.is_empty(),
        "the refused instruction changed nothing"
    );
    let listed = collected
        .answers
        .iter()
        .find(|answer| answer.contains("candidate frame(s)"))
        .expect("get_frames listed candidates");
    assert!(
        listed.contains("34.0"),
        "the clip's own frames are shown: {listed}"
    );
    assert!(
        collected.answers.iter().any(|answer| answer == "finished"),
        "finish accepted: {said}"
    );
    assert_eq!(collected.publish.thumb_title, "A win nobody expected");
    assert_eq!(collected.publish.description, "the body of the description");
}

/// `finish` refuses while something is missing, and S8 keeps the previous value rather than blanking it.
#[test]
fn f5_6_s2_finish_names_what_is_still_missing() {
    // Bare content: `fake_llm` wraps anything not already an envelope.
    let rounds = vec![
        tool_calls(&[("set_title", serde_json::json!({ "text": "only a title" }))]),
        tool_calls(&[("finish", serde_json::json!({}))]),
    ];
    let llm = fake_llm(rounds);
    let scene = fixture("finish_missing", &llm.url());
    let moments = [1.0f64];
    let starts = [0.0f64];
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    };
    let mut previous = empty();
    previous.description = "last run's description".to_string();
    let collected = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &previous,
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");
    assert_eq!(
        llm.seen().len(),
        2,
        "the tool round, then the round that called finish"
    );
    // No `finish`, so the nudge ended the flow; last run's description still stands (S8).
    assert_eq!(collected.publish.thumb_title, "only a title");
    assert_eq!(
        collected.publish.description, "last run's description",
        "S8 keeps the previous value"
    );
    assert!(
        !naivepost::produce_upload::finish_needs(&collected.publish.thumb_title, "").is_empty(),
        "with no description of its own the record still needs one"
    );
}

/// A read tool first (`get_frames`, writes nothing), then the three labelled parts as prose: the prose is the record.
#[test]
fn f5_6_s2_prose_after_a_read_tool_is_the_answer() {
    let prose =
        "TITLE: Switzerland Approves First Spot Bitcoin ETF\nTHUMBNAIL: frame: clip 1 +0\n\n\
                 The weekly news, five articles.\n0:00 FINMA approves an ETF";
    let empty_call =
        serde_json::json!({ "type": "function", "function": { "name": "", "arguments": "" } });
    let spoken = serde_json::json!({ "choices": [ { "message": {
        "content": prose,
        "tool_calls": [empty_call.clone(), empty_call],
    } } ] })
    .to_string();
    let rounds = vec![
        tool_calls(&[("get_frames", serde_json::json!({ "clip": 0 }))]),
        spoken,
    ];
    let llm = fake_llm(rounds);
    let scene = fixture("prose_after_read", &llm.url());
    let moments = [1.0f64];
    let starts = [0.0f64];
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    };
    let collected = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");
    assert_eq!(
        collected.publish.thumb_title, "Switzerland Approves First Spot Bitcoin ETF",
        "{:?}",
        collected.publish
    );
    assert!(
        collected
            .publish
            .description
            .contains("The weekly news, five articles."),
        "the prose description is the record's: {:?}",
        collected.publish
    );
    assert!(collected.wrote, "and the call says it wrote something");
    // "frame: clip 1 +0" is clip 1's first second, taken as the extracted frame nearest it.
    assert!(collected.publish.own, "{:?}", collected.publish);
    assert_eq!(
        collected.publish.frames,
        vec!["frame:1.0".to_string()],
        "the picked frame is the thumbnail"
    );
}

/// Prose after a draft and a correction: the labelled lines land, the draft does not, and the frame is session time.
#[test]
fn f5_6_s2_prose_after_a_picked_frame_is_still_the_answer() {
    let prose = "The second video (news) DRAFT paragraph.\n\n#draft #tags\n\nLet me correct the hashtag list:\n\n\
                 #better #tags\n\nTITLE: Switzerland Approves First Spot Bitcoin ETF\n\n\
                 THUMBNAIL: frame: clip 2 +1\n\nThe second video (news) FINAL paragraph.\n\n#final #tags";
    let rounds = vec![
        tool_calls(&[(
            "pick_frame",
            serde_json::json!({ "clip": 1, "offset": 0.5 }),
        )]),
        serde_json::json!({ "choices": [ { "message": { "content": prose } } ] }).to_string(),
    ];
    let llm = fake_llm(rounds);
    let scene = fixture("prose_after_pick", &llm.url());
    // Two clips filmed at 100 s and 200 s, with frames named on the session clock.
    let moments = [100.0f64, 100.5, 201.0, 205.0];
    let starts = [100.0f64, 200.0];
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    };
    let collected = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");
    let publish = &collected.publish;
    assert_eq!(
        publish.thumb_title, "Switzerland Approves First Spot Bitcoin ETF",
        "{publish:?}"
    );
    assert!(
        publish.description.contains("FINAL paragraph") && publish.description.contains("#final"),
        "the description that follows the labelled lines: {publish:?}"
    );
    assert!(
        !publish.description.contains("DRAFT") && !publish.description.contains("Let me correct"),
        "and not the draft above them: {publish:?}"
    );
    assert_eq!(
        publish.frames,
        vec!["frame:201.0".to_string()],
        "clip 2 +1 is 201 s on the session clock, the frame named by it"
    );
    assert!(publish.own);
}

#[test]
fn f5_6_s2_the_finish_tool_answers_ok_or_names_what_is_missing() {
    // One conversation carries both branches: the process-wide env cannot hold two scenarios in one binary.
    let llm = fake_llm(vec![tool_calls(&[
        ("set_title", serde_json::json!({ "text": "a title" })),
        (
            "set_description",
            serde_json::json!({ "text": "a description" }),
        ),
        ("finish", serde_json::json!({})),
    ])]);
    let scene = fixture("finish_ok", &llm.url());
    let moments = [1.0f64];
    let starts = [0.0f64];
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    };
    let collected = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");
    assert!(
        collected.answers.iter().any(|answer| answer == "finished"),
        "{:?}",
        collected.answers
    );

    // Only a title: `finish` names the absent part instead of shipping last run's under this video.
    llm.set_replies(vec![tool_calls(&[
        ("set_title", serde_json::json!({ "text": "a title" })),
        ("finish", serde_json::json!({})),
    ])]);
    let second = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");
    let refusal = second
        .answers
        .iter()
        .find(|answer| answer.starts_with("still missing"))
        .expect("finish names what is absent");
    assert!(refusal.contains("description"), "{refusal}");
}
/// Nothing is written (§Failure is specific).
#[test]
fn f5_6_s2_a_down_llm_is_named() {
    let live = fake_llm(vec![]);
    let scene = fixture("down_llm", &live.url());
    let dead = { "http://127.0.0.1:1".to_string() };
    point_at(&dead);
    let moments = [1.0f64];
    let starts = [0.0f64];
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    };
    let err = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect_err("nothing listens there");
    assert!(
        err.contains(MODEL),
        "the reason must name the model (§00-principles): {err}"
    );
    assert!(err.contains(call::STEP), "and say which step failed: {err}");
    assert_eq!(
        live.seen().len(),
        0,
        "the live fake was never dialled once the address moved"
    );
    assert!(
        !naivepost::publish::is_written(&scene.tree),
        "a failed call writes no publish.json (S5 keeps the thinking, not the record)"
    );
}

/// An instruction after a pick is refused (decision 33), so the answer must not point at that call.
#[test]
fn f5_6_a_pick_over_an_instruction_points_at_no_refused_call() {
    let rounds = vec![
        tool_calls(&[(
            "set_thumbnail_instruction",
            serde_json::json!({ "text": "brighter" }),
        )]),
        tool_calls(&[(
            "pick_frame",
            serde_json::json!({ "clip": 1, "offset": 1.0 }),
        )]),
        tool_calls(&[("finish", serde_json::json!({}))]),
    ];
    let llm = fake_llm(rounds);
    let scene = fixture("pick_over_instruction", &llm.url());
    let moments = [1.0f64, 21.0];
    let starts = [0.0f64, 20.0];
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    };
    let collected = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");
    let picked = collected
        .answers
        .iter()
        .find(|answer| answer.contains("frame taken at"))
        .expect("pick_frame answered");
    assert!(
        picked.contains("(brighter) is kept but nothing will be drawn"),
        "{picked}"
    );
    assert!(
        !picked.contains("set_thumbnail_instruction"),
        "names a call that is refused once a frame is picked: {picked}"
    );
    assert!(collected.publish.own);
}

/// The call fails by name rather than handing the walk an empty answer.
#[test]
fn f5_6_s2_a_model_still_asking_when_the_rounds_run_out_gave_no_answer() {
    let asking = tool_calls(&[("get_context", serde_json::json!({}))]);
    let llm = fake_llm(vec![asking; naivepost::roles::TOOL_ROUNDS as usize + 1]);
    let scene = fixture("still_asking", &llm.url());
    let moments = [1.0f64];
    let starts = [0.0f64];
    let frames = call::Frames {
        moments: &moments,
        starts: &starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    };
    let err = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect_err("nine rounds of asking are no answer");
    assert_eq!(err, call::no_answer_reason());
    assert!(err.contains(call::STEP), "the step is named: {err}");
    assert!(
        !naivepost::publish::is_written(&scene.tree),
        "nothing is written"
    );
}

/// §02 §3.9: the clip blocks of the stretch asked about, on the produced clock the brief speaks.
#[test]
fn f5_6_s2_get_events_reads_what_was_on_screen() {
    let rounds = vec![
        tool_calls(&[("get_events", serde_json::json!({ "from": 0, "to": 30 }))]),
        tool_calls(&[
            (
                "set_title",
                serde_json::json!({ "text": "Apps anyone can build" }),
            ),
            ("set_description", serde_json::json!({ "text": "the body" })),
        ]),
        tool_calls(&[("finish", serde_json::json!({}))]),
    ];
    let llm = fake_llm(rounds);
    let scene = fixture("upload_events", &llm.url());
    let clips = [naivepost::produce_upload::BriefClip {
        number: 1,
        at_output: 0.0,
        seconds: 30.0,
        session: "00:00-00:30".into(),
        seen: vec!["a slide about apps built by AI".into()],
        seen_at: vec![4.0],
        said: vec!["the first topic".into()],
        rate: 1.0,
        marked: Vec::new(),
    }];
    let frames = call::Frames {
        moments: &[],
        starts: &[0.0],
        interval: 1.0,
        clips: &clips,
        narration: &[],
    };
    let collected = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &empty(),
        &frames,
        false,
        &cancelled(),
        silent,
    )
    .expect("the fake answers");
    let first = collected.answers.first().cloned().unwrap_or_default();
    assert!(
        !first.contains("no such tool"),
        "an offered read is answered: {first}"
    );
    assert!(
        first.contains("a slide about apps built by AI"),
        "what was on screen in those seconds is read back: {first}"
    );
}
