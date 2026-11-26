//! `P.machine.briefMaxChars` (§08-produce F5.6 S1): the upload brief's bound, the fold it drives, and
//! `get_lines` reading back what the fold dropped, on the live call against a loopback fake LLM.

use std::path::PathBuf;

use crate::common::params;
use naivepost::narration::Entry;
use naivepost::produce_upload as up;
use naivepost::produce_upload_call as call;
use naivepost::project::Publish;
use naivepost::settings::{self, Conf};
use naivepost::tools;
use serde_json::Value;

use crate::common;

const MODEL: &str = "briefmax-model";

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

/// `n` twelve-second clips from 0, each with `lines` seen and said rows.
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

/// The brief's length with nothing folded; one under it forces a fold.
fn unbounded_estimate(clips: &[up::BriefClip], lines: &[Entry]) -> usize {
    up::brief(clips, lines, usize::MAX).chars().count()
}

/// `params::find()` only searches Prepare, so the produce listing is where this row lives.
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

/// The sentence naming `get_lines` is what makes a bound differ from cutting the tail off.
#[test]
fn p_machine_briefmaxchars_s1_over_the_bound_each_clip_folds_to_its_first_lines() {
    let clips = clips_with(4, 6);
    // `brief` folds on the printed length, so the bound is derived from the brief, never hard-coded.
    let full = up::brief(&clips, &[], up::BRIEF_MAX_CHARS * 2);
    assert_eq!(
        count(&full, "  SAID: "),
        24,
        "nothing folded when nothing has to be"
    );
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
    assert!(folded.contains("clip 1 spoken 1"), "{folded}");
    assert!(
        !folded.contains("clip 1 spoken 6"),
        "the tail is what got folded: {folded}"
    );
}

/// With no lines at all the brief still answers the spec's sentence, not an empty heading.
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

/// 11-scaling's first clip: 92 s at the video's head, cut from session 00:01, title slide third in what was seen.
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

/// The whole block of each clip in the window, on the video clock, with the `SEEN +s` stamps a frame answer copies.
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

    let narration = [entry(96.0, "the voice over clip two")];
    let spoken = lines_of(&up::read_back(&clips, &narration, 95.0, 99.0));
    assert!(
        spoken.contains(&format!(
            "  {}: the voice over clip two",
            tools::mm_ss(96.0)
        )),
        "{spoken:?}"
    );

    let none: Value =
        serde_json::from_str(&up::read_back(&clips, &[], 200.0, 210.0)).expect("JSON");
    assert_eq!(none["lines"].as_array().expect("lines").len(), 0);
    let note = none["note"].as_str().expect("a note naming the window");
    assert!(
        note.contains(&tools::mm_ss(200.0)) && note.contains(&tools::mm_ss(210.0)),
        "the note names the seconds it looked between: {note}"
    );
}

/// One clip longer than the cap still comes whole, so asking again from `next_from` always moves on.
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

/// The live `youtube` call answers `get_lines` itself, and the next request ties the answer to the call.
#[test]
fn p_machine_briefmaxchars_s2_the_live_upload_call_answers_get_lines_over_the_wire() {
    let llm = common::Fake::start(vec![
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
    assert_eq!(llm.seen().len(), 3, "read, write, finish — three rounds");
}

/// The call is synchronous, so every request it made is recorded by the time it returns.
fn drain_bodies(llm: &common::Fake) -> Vec<String> {
    llm.seen().into_iter().map(|seen| seen.body).collect()
}

/// FOLDED_LINES a clip, then fewer, down to the clip headings alone.
#[test]
fn p_machine_briefmaxchars_s1_the_fold_goes_on_until_the_brief_fits() {
    let clips = clips_with(4, 6);
    let three = up::brief(&clips, &[], unbounded_estimate(&clips, &[]) - 1);
    assert_eq!(count(&three, "  SAID: "), 4 * up::FOLDED_LINES);
    let bound = three.chars().count() - 1;
    let two = up::brief(&clips, &[], bound);
    assert_eq!(count(&two, "  SAID: "), 4 * 2, "{two}");
    assert!(two.chars().count() <= bound);
    let heads = up::brief(&clips, &[], 1);
    assert_eq!(count(&heads, "  SAID: "), 0, "{heads}");
    assert_eq!(count(&heads, "  SEEN"), 0);
    assert_eq!(count(&heads, "CLIP "), 4, "every clip is still named");
    assert_eq!(count(&heads, "  (folded \u{2014} get_lines from "), 4);
}

/// The prompt's budget less the system message, the User Context, and room for the reads of later rounds.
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
    let budget = brief_budget(&system, &context);
    assert!(
        system.len() + user(&context, &"b".repeat(budget)).chars().count() + READ_ROOM_CHARS
            <= naivepost::llm_budget::PROMPT_MAX_CHARS + 1
    );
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
