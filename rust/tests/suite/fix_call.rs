//! §02-services §2 Model roles, the "clean transcript" row: a block of ASR rows is one chat call, thinking off, no
//! tools, the User Context over it; the answer is the same rows respelled, and one whose count, times or speakers
//! moved is refused, retried once, then the ASR's own lines kept. Driven through `fix_call::stage_chunk`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use naivepost::settings::{self, Conf, Paths};

use crate::common;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Times and speakers must survive a fix, so they are uneven (not all `x.00`) and share one speaker label.
const SOURCE_ROWS: [(&str, &str, &str, &str); 4] = [
    ("0.00", "1.50", "S1", "so the algorithum recieves the input"),
    ("1.50", "3.25", "S1", "and writes it down again"),
    ("3.25", "5.00", "S1", "wich is where it gets faster"),
    ("5.00", "6.75", "S1", "than doing it twice"),
];

fn content_answer(text: &str) -> String {
    serde_json::json!({ "choices": [ { "message": { "content": text } } ] }).to_string()
}

fn rows_answer(changed: &[(usize, &str)]) -> String {
    let rows: Vec<String> = SOURCE_ROWS
        .iter()
        .enumerate()
        .map(|(index, (start, end, speaker, text))| {
            let text = changed
                .iter()
                .find(|(n, _)| *n == index + 1)
                .map_or(*text, |(_, new)| *new);
            format!("{start}\t{end}\t{speaker}\t{text}")
        })
        .collect();
    content_answer(&rows.join("\n"))
}

/// The rows answered back with line 2's start moved and its speaker changed: what the strict check refuses.
fn moved_answer() -> String {
    let rows: Vec<String> = SOURCE_ROWS
        .iter()
        .enumerate()
        .map(|(index, (start, end, speaker, text))| {
            if index == 1 {
                format!("1.75\t{end}\tINTERVIEWER\t{text}")
            } else {
                format!("{start}\t{end}\t{speaker}\t{text}")
            }
        })
        .collect();
    content_answer(&rows.join("\n"))
}

/// One recording, its transcript on disk, its own settings folder and fake LLM, handed to the door explicitly: tests
/// run as threads of one binary, so nothing here touches the environment.
struct Scene {
    root: PathBuf,
    paths: Paths,
}

impl Scene {
    fn new(label: &str, llm_url: &str) -> Scene {
        let root = std::env::temp_dir().join(format!(
            "np-fix-{label}-{}",
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let session = root.join("session.naivepost");
        std::fs::create_dir_all(&session).expect("the session folder");
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let tree = naivepost::layout::Tree::new(&session).expect("the tree");
        let lines: Vec<naivepost::textfmt::Line> = SOURCE_ROWS
            .iter()
            .map(|(start, end, speaker, text)| naivepost::textfmt::Line {
                start: start.parse().expect("a number"),
                end: end.parse().expect("a number"),
                speaker: (*speaker).to_string(),
                text: (*text).to_string(),
            })
            .collect();
        naivepost::textfmt::write_lines(&lines, &tree.transcript_tsv(LANE))
            .expect("the transcript");
        settings::save(&paths, &conf_at(llm_url)).expect("the conf");
        Scene { root, paths }
    }

    fn tree(&self) -> naivepost::layout::Tree {
        naivepost::layout::Tree::new(self.session()).expect("the session is a project")
    }

    fn fix(&self, conf: &Conf, log: &mut impl FnMut(&str)) -> Result<usize, String> {
        naivepost::fix_call::stage_chunk(&self.tree(), &self.paths, conf, LANE, true, false, log)
    }

    fn session(&self) -> PathBuf {
        self.root.join("session.naivepost")
    }

    fn read(&self, path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_default()
    }

    fn source(&self) -> String {
        self.read(&self.tree().transcript_tsv(LANE))
    }

    fn fixed(&self) -> String {
        self.read(&self.tree().transcript_fixed_tsv(LANE))
    }
}

const LANE: &str = "lecture";

fn conf_at(url: &str) -> Conf {
    let mut conf = Conf::default();
    conf.server = url.to_string();
    conf.model = "text-model".to_string();
    conf
}

fn user_text(ask: &common::Seen) -> String {
    let sent: serde_json::Value = serde_json::from_str(&ask.body).expect("a JSON body");
    sent["messages"]
        .as_array()
        .expect("the messages")
        .iter()
        .rev()
        .find(|message| message["role"].as_str() == Some("user"))
        .expect("a user message")["content"]
        .as_array()
        .expect("the user parts")
        .iter()
        .filter_map(|part| part["text"].as_str())
        .collect::<Vec<&str>>()
        .join("\n")
}

/// Fields of one §6 row: `start`, `end`, speaker, then the text (which may hold anything else).
fn fields(row: &str) -> Vec<&str> {
    row.split('\t').take(4).collect()
}

/// §2's row on the wire: the block's rows with times and speaker, the count asked, thinking off in both places it is
/// written, no tools.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s6_clean_transcript_asks_the_llm_with_the_block_and_thinking_off(
) {
    let fake = common::Fake::start(vec![rows_answer(&[(
        1,
        "So the algorithm receives the input",
    )])]);
    let scene = Scene::new("wire", &fake.url());
    let mut log = Vec::new();
    let blocks = scene
        .fix(&conf_at(&fake.url()), &mut |line| {
            log.push(line.to_string())
        })
        .expect("the stage fixes the row");
    let asks = fake.wait_for(1);
    assert_eq!(
        blocks, 1,
        "four lines fit one block of P.machine.fixBlockLines"
    );
    assert_eq!(asks.len(), 1, "one ask for one block: {asks:?}");
    assert!(
        asks[0].path.contains("/v1/chat/completions"),
        "the fix job is a chat call: {}",
        asks[0].path
    );
    let sent: serde_json::Value = serde_json::from_str(&asks[0].body).expect("a JSON body");
    let user = user_text(&asks[0]);
    assert!(
        user.contains("Transcript lines to clean (4 lines, numbered 1 to 4)"),
        "the ask names the count and how the lines are numbered: {user}"
    );
    for (index, (start, end, speaker, text)) in SOURCE_ROWS.iter().enumerate() {
        let row = format!("\n{}\t{start}\t{end}\t{speaker}\t{text}", index + 1);
        assert!(
            user.contains(&row),
            "the row went out whole, numbered: {user}"
        );
    }
    // §3.3: the answer is one `fix_line` call a line, asked for outright (the fixer does not think).
    assert_eq!(sent["tools"].as_array().map(Vec::len), Some(1), "{sent}");
    let function = &sent["tools"][0]["function"];
    assert_eq!(function["name"], "fix_line");
    assert_eq!(
        function["description"],
        naivepost::tools::fix::FIX_LINE_SAYS
    );
    assert_eq!(
        function["parameters"]["required"],
        serde_json::json!(["n", "text"])
    );
    assert_eq!(sent["tool_choice"], "required", "{sent}");
    // P.machine.fixTemperature: a heard line has one right answer, so the fixer is asked greedily.
    assert_eq!(
        sent["temperature"].as_f64(),
        Some(naivepost::fix_transcripts::FIX_TEMPERATURE),
        "the fixer is asked at its own temperature: {sent}"
    );
    assert_eq!(naivepost::fix_transcripts::FIX_TEMPERATURE, 0.0);
}

/// The session note, a script included, reaches the fixer above the block: the spellings of names come from it.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s6_the_session_note_and_its_script_reach_the_fixer(
) {
    let fake = common::Fake::start(vec![rows_answer(&[])]);
    let scene = Scene::new("context", &fake.url());
    let project = naivepost::project::Project {
        context: "My name is Thomas Bocek. Script: the algorithm receives the input.".to_string(),
        ..Default::default()
    };
    naivepost::project::save(&project, &scene.session()).expect("the project file");
    scene
        .fix(&conf_at(&fake.url()), &mut |_| {})
        .expect("the fix ran");
    let user = user_text(&fake.wait_for(1)[0]);
    assert!(
        user.starts_with(naivepost::narrate_pass::CTX_INTRO),
        "the User Context leads the message: {user}"
    );
    assert!(user.contains("My name is Thomas Bocek."), "{user}");
    let note = user.find("Thomas Bocek").unwrap();
    let rows = user.find("Transcript lines to clean").unwrap();
    assert!(note < rows, "above the block it is about: {user}");
}

/// The script between SCRIPT START and SCRIPT STOP does not reach the fixer, which would rewrite what was said to
/// match it; the rest of the note does, and changing the script asks nothing again.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s6_the_fixer_is_not_shown_the_script()
{
    let fake = common::Fake::start(vec![rows_answer(&[(
        1,
        "So the algorithm receives the input.",
    )])]);
    let scene = Scene::new("no-script", &fake.url());
    let with_script = |script: &str| naivepost::project::Project {
        context: format!(
            "A lecture by Thomas Bocek.\n\n****SCRIPT START****\n{script}\n****SCRIPT STOP****\n"
        ),
        ..Default::default()
    };
    naivepost::project::save(&with_script("DAI kostet 1 Dollar."), &scene.session())
        .expect("the project file");
    scene
        .fix(&conf_at(&fake.url()), &mut |_| {})
        .expect("the fix ran");
    let user = user_text(&fake.wait_for(1)[0]);
    assert!(
        user.contains("A lecture by Thomas Bocek."),
        "the note still leads: {user}"
    );
    assert!(
        !user.contains("DAI") && !user.contains("SCRIPT"),
        "the script stays out: {user}"
    );

    naivepost::project::save(&with_script("USDC kostet 1 Dollar."), &scene.session())
        .expect("the project file");
    scene
        .fix(&conf_at(&fake.url()), &mut |_| {})
        .expect("the second fix ran");
    assert_eq!(
        fake.seen().len(),
        1,
        "a changed script is not a changed question"
    );
}

/// Line 1 keeps its own times and speaker with the respelling; the rows nobody fixed stand untouched.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s6_clean_transcript_rewrites_only_the_text_column(
) {
    let respelled = "so the algorithm receives the input";
    let fake = common::Fake::start(vec![rows_answer(&[(1, respelled)])]);
    let scene = Scene::new("files", &fake.url());
    let source = scene.source();
    let mut log = Vec::new();
    scene
        .fix(&conf_at(&fake.url()), &mut |line| {
            log.push(line.to_string())
        })
        .expect("the fix ran");
    fake.wait_for(1);
    let fixed = scene.fixed();
    let before: Vec<&str> = source.lines().filter(|row| !row.is_empty()).collect();
    let after: Vec<&str> = fixed.lines().filter(|row| !row.is_empty()).collect();
    assert_eq!(
        after.len(),
        before.len(),
        "a fix never adds or drops a row: {fixed}"
    );
    let first = fields(after[0]);
    assert_eq!(
        first[3], respelled,
        "the model's spelling is what the row holds: {fixed}"
    );
    let origin = fields(before[0]);
    assert_eq!(
        first[..3],
        origin[..3],
        "start, end and speaker are untouched: {fixed}"
    );
    for (index, (row, origin)) in after.iter().zip(&before).enumerate().skip(1) {
        assert_eq!(
            fields(row),
            fields(origin),
            "line {} came back unchanged: {row}",
            index + 1
        );
    }
}

/// A reply that moves a time or a speaker is refused and told why on its one retry; refused twice, the block keeps
/// every field as the ASR wrote it.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s6_clean_transcript_a_reply_cannot_move_a_time_or_a_speaker(
) {
    let fake = common::Fake::start(vec![moved_answer()]);
    let scene = Scene::new("moved", &fake.url());
    let source = scene.source();
    let mut log = Vec::new();
    scene
        .fix(&conf_at(&fake.url()), &mut |line| {
            log.push(line.to_string())
        })
        .expect("the fix ran");
    let asks = fake.wait_for(2);
    assert_eq!(asks.len(), 2, "the refusal costs its one retry: {asks:?}");
    assert!(
        user_text(&asks[1])
            .contains("line 2 must keep its start, end and speaker exactly as given"),
        "the model hears what it got wrong: {}",
        user_text(&asks[1])
    );
    assert_eq!(
        scene.fixed(),
        source,
        "every field stands as the ASR wrote it"
    );
    assert!(
        log.contains(&naivepost::fix_transcripts::give_up_log(LANE, 0, 1)),
        "and the block says it kept its lines: {log:?}"
    );
}

/// Out of tries is a block outcome, not a crash: an answer short of a row is refused twice and the block keeps its
/// lines.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s6_clean_transcript_a_block_that_runs_out_of_tries_keeps_the_asr_lines(
) {
    // Three rows back for a four-line block: refused, twice, which is all `P.machine.fixTries` allows.
    let three = rows_answer(&[]);
    let short: serde_json::Value = serde_json::from_str(&three).expect("json");
    let text = short["choices"][0]["message"]["content"].as_str().unwrap();
    let fake = common::Fake::start(vec![content_answer(
        &text.lines().take(3).collect::<Vec<&str>>().join("\n"),
    )]);
    let scene = Scene::new("gaveup", &fake.url());
    let source = scene.source();
    let mut log = Vec::new();
    let blocks = scene
        .fix(&conf_at(&fake.url()), &mut |line| {
            log.push(line.to_string())
        })
        .expect("a failed block does not fail the stage");
    fake.wait_for(1);
    assert_eq!(blocks, 1, "one block walked");
    assert!(
        log.contains(&naivepost::fix_transcripts::give_up_log(LANE, 0, 1)),
        "the give-up line is what §F1.8 S4 says: {log:?}"
    );
    assert_eq!(scene.fixed(), source, "the originals stand, byte for byte");
}

/// An answer with no rows is refused with the reason, asked once more, and the block keeps its lines.
#[test]
fn sec_02_services_2_model_roles_which_job_asks_which_server_s6_an_answer_with_no_rows_is_refused_and_asked_again(
) {
    let fake = common::Fake::start(vec![
        content_answer("Sure, I can clean these lines for you."),
        rows_answer(&[(2, "And writes it down again.")]),
    ]);
    let scene = Scene::new("norows", &fake.url());
    scene
        .fix(&conf_at(&fake.url()), &mut |_| {})
        .expect("the fix ran");
    let asks = fake.wait_for(2);
    assert_eq!(asks.len(), 2, "a talking answer costs the retry");
    assert!(
        user_text(&asks[1]).contains("the answer held no lines"),
        "and the model hears why: {}",
        user_text(&asks[1])
    );
    assert!(
        scene.fixed().contains("And writes it down again."),
        "the retry's rows land: {}",
        scene.fixed()
    );
}

/// §6: a block's answer is filed under `cache/llm/fix/<sha256 hex>` of its rows, and the next pass reads it back with
/// no ask and no new `requests.tsv` row.
#[test]
fn sec_09_llm_and_tools_6_cache_s7_the_fixer_files_its_answer_and_replays_it_without_a_socket() {
    let respelled = "so the algorithm receives the input";
    let fake = common::Fake::start(vec![rows_answer(&[(1, respelled)])]);
    let scene = Scene::new("s7-cache", &fake.url());
    let conf = conf_at(&fake.url());
    let mut log = Vec::new();
    scene
        .fix(&conf, &mut |line| log.push(line.to_string()))
        .expect("the fix ran");
    assert_eq!(fake.wait_for(1).len(), 1, "the first pass made one ask");

    let tree = scene.tree();
    let dir = tree
        .dir()
        .join("cache/llm")
        .join(naivepost::fix_transcripts::FIX_STEP);
    let slots: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|why| panic!("{} exists after an answered block: {why}", dir.display()))
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    assert!(
        !slots.is_empty(),
        "an answered block leaves a slot under cache/llm/fix/"
    );
    for slot in &slots {
        assert_eq!(
            slot.len(),
            64,
            "every slot is named by a sha256 hex digest: {slot}"
        );
        assert!(
            slot.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "lowercase hex, §6's shape: {slot}"
        );
        assert!(tree
            .cache_llm(naivepost::fix_transcripts::FIX_STEP, slot)
            .exists());
    }
    // The key `fix_transcripts` resumes from is one of them: §6's digest over the block's rows.
    let lines = naivepost::fix_transcripts::load_transcript(&tree, LANE).expect("the source rows");
    let blocks = naivepost::fix_transcripts::blocks(&lines);
    assert_eq!(blocks.len(), 1, "four rows fit one block");
    let context = naivepost::project::load(scene.tree().dir())
        .map(|project| project.context)
        .unwrap_or_default();
    let prompt = naivepost::fix_call::cache_prompt(&scene.paths, &context);
    let block_key = naivepost::fix_transcripts::block_key(&prompt, &blocks[0]);
    assert_eq!(
        block_key.len(),
        64,
        "§6's digest names the resume marker: {block_key}"
    );
    assert!(
        slots.contains(&block_key),
        "the resume slot is filed: {slots:?}"
    );

    let rows = naivepost::requests::read(&tree).expect("requests.tsv");
    assert!(
        !rows.is_empty(),
        "the request that earned the answer is recorded"
    );
    let fixed = scene.fixed();
    assert!(fixed.contains(respelled), "{fixed}");

    // The second pass: the cache answers before the gate and the exchange log (§6 + §10).
    let mut again = Vec::new();
    scene
        .fix(&conf, &mut |line| again.push(line.to_string()))
        .expect("the second fix ran");
    assert_eq!(fake.seen().len(), 1, "the replay made no ask: {again:?}");
    assert!(
        !again.iter().any(|line| line.contains("from the cache")),
        "the second pass logs no cache line: {again:?}"
    );
    let cached_rows = naivepost::requests::read(&tree)
        .expect("requests.tsv")
        .iter()
        .filter(|row| row.outcome == naivepost::requests::Outcome::Cache)
        .count();
    assert_eq!(
        cached_rows, 1,
        "§10: the cached block wrote its own marked row, and no wire row"
    );
    assert_eq!(
        scene.fixed(),
        fixed,
        "and the cached pass writes the same fixed transcript"
    );
}

fn slots_under(tree: &naivepost::layout::Tree) -> Vec<String> {
    let dir = tree
        .dir()
        .join("cache/llm")
        .join(naivepost::fix_transcripts::FIX_STEP);
    std::fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn sec_09_llm_and_tools_6_cache_s7_the_fixer_files_its_answer_by_input_whichever_try_earned_it() {
    let respelled = "so the algorithm receives the input";
    // Round one moves a time, so a second attempt happens; round two answers properly.
    let fake = common::Fake::start(vec![moved_answer(), rows_answer(&[(1, respelled)])]);
    let scene = Scene::new("s7-first-attempt", &fake.url());
    let conf = conf_at(&fake.url());
    let mut log = Vec::new();
    scene
        .fix(&conf, &mut |line| log.push(line.to_string()))
        .expect("the repair still fixes the block");
    assert_eq!(fake.wait_for(2).len(), 2, "a refusal costs a second ask");

    let fixed = scene.fixed();
    assert!(
        fixed.contains(respelled),
        "the repaired answer writes the file: {fixed}"
    );
    let slots = slots_under(&scene.tree());
    assert_eq!(slots.len(), 1, "the repaired block is filed -- {slots:?}");
    let mut replay_log = Vec::new();
    scene
        .fix(&conf, &mut |line| replay_log.push(line.to_string()))
        .expect("the replay ran");
    assert_eq!(
        fake.seen().len(),
        2,
        "the replay of the unchanged block cost no ask: {replay_log:?}"
    );
    assert!(
        scene.fixed().contains(respelled),
        "and wrote the same fix: {}",
        scene.fixed()
    );

    // The other half: a first-try answer IS filed, under §6's digest, and the next pass replays it.
    let other = common::Fake::start(vec![rows_answer(&[(1, respelled)])]);
    let first_scene = Scene::new("s7-first-try", &other.url());
    let first_conf = conf_at(&other.url());
    let mut again_log = Vec::new();
    first_scene
        .fix(&first_conf, &mut |line| again_log.push(line.to_string()))
        .expect("the first try fixes the block");
    assert_eq!(other.wait_for(1).len(), 1, "one ask, answered straight off");
    let tree = first_scene.tree();
    let slots: Vec<String> = std::fs::read_dir(
        tree.dir()
            .join("cache/llm")
            .join(naivepost::fix_transcripts::FIX_STEP),
    )
    .expect("a first-try answer leaves a slot")
    .flatten()
    .filter_map(|entry| entry.file_name().into_string().ok())
    .collect();
    assert!(!slots.is_empty(), "the first attempt is filed");
    for slot in &slots {
        assert_eq!(slot.len(), 64, "named by a sha256 hex digest: {slot}");
        assert!(
            slot.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "lowercase hex, §6's shape: {slot}"
        );
    }
    let mut replay = Vec::new();
    first_scene
        .fix(&first_conf, &mut |line| replay.push(line.to_string()))
        .expect("the replay ran");
    assert_eq!(other.seen().len(), 1, "the replay cost no ask: {replay:?}");
    assert!(
        !replay.iter().any(|line| line.contains("from the cache")),
        "and logs no cache line for it: {replay:?}"
    );
}

/// A block no answer reached (a ⏹ during the fix pass) keeps its lines for this run and files nothing.
#[test]
fn sec_09_llm_and_tools_6_cache_a_block_the_server_never_answered_is_not_filed() {
    let port = common::dead_port();
    let url = format!("http://127.0.0.1:{port}");
    naivepost::llm_retry_leg::forget_answer_for_test(&url);
    let scene = Scene::new("no-answer", &url);
    let conf = conf_at(&url);
    scene.fix(&conf, &mut |_| {}).expect("the walk carries on");
    assert!(
        !scene.fixed().is_empty(),
        "the block keeps its lines for this run"
    );
    let dir = scene
        .tree()
        .dir()
        .join("cache/llm")
        .join(naivepost::fix_transcripts::FIX_STEP);
    let slots = std::fs::read_dir(&dir)
        .map(|found| found.count())
        .unwrap_or(0);
    assert_eq!(slots, 0, "nothing is filed for a block nobody answered");
}

/// A reply of `fix_line` calls, one per `(n, text)`, and no text.
fn calls_answer(lines: &[(usize, &str)]) -> String {
    let calls: Vec<serde_json::Value> = lines
        .iter()
        .enumerate()
        .map(|(index, (n, text))| {
            serde_json::json!({ "id": format!("call_{index}"), "type": "function", "function": {
                "name": "fix_line",
                "arguments": serde_json::json!({ "n": n, "text": text }).to_string() } })
        })
        .collect();
    serde_json::json!({ "choices": [ { "message": { "content": "", "tool_calls": calls } } ] })
        .to_string()
}

const CLEANED: [(usize, &str); 4] = [
    (1, "So the algorithm receives the input"),
    (2, "and writes it down again,"),
    (3, "which is where it gets faster"),
    (4, "than doing it twice."),
];

/// §3.3: the block is answered by one `fix_line` call a line; each text lands on the line its number names, the
/// times and the speaker the block's own.
#[test]
fn sec_02_services_3_3_fix_a_reply_of_fix_line_calls_is_the_fixed_block() {
    let fake = common::Fake::start(vec![calls_answer(&CLEANED)]);
    let scene = Scene::new("calls", &fake.url());
    scene
        .fix(&conf_at(&fake.url()), &mut |_| {})
        .expect("the stage fixes the block");
    assert_eq!(fake.wait_for(1).len(), 1, "one ask, nothing refused");
    let fixed = scene.fixed();
    let rows: Vec<&str> = fixed.lines().collect();
    assert_eq!(rows.len(), 4, "{fixed}");
    for (row, ((start, end, speaker, _), (_, text))) in
        rows.iter().zip(SOURCE_ROWS.iter().zip(CLEANED.iter()))
    {
        assert_eq!(fields(row), vec![*start, *end, *speaker, *text], "{fixed}");
    }
}

/// A line with no call is not taken as unchanged: the answer is refused and the retry is told how many came.
#[test]
fn sec_02_services_3_3_fix_a_line_left_without_its_call_refuses_the_answer() {
    let fake = common::Fake::start(vec![
        calls_answer(&[CLEANED[0], CLEANED[1], CLEANED[3]]),
        calls_answer(&CLEANED),
    ]);
    let scene = Scene::new("left-out", &fake.url());
    scene
        .fix(&conf_at(&fake.url()), &mut |_| {})
        .expect("the stage fixes the block on its second ask");
    let asks = fake.wait_for(2);
    assert_eq!(asks.len(), 2, "the short answer was asked again");
    let second = user_text(&asks[1]);
    assert!(
        second.contains(
            "3 of the 4 lines were answered -- call fix_line once for every line, 1 to 4"
        ),
        "the retry hears what was missing: {second}"
    );
    assert!(scene.fixed().contains("which is where it gets faster"));
}

/// A profile's older wording asks for the rows back: copied with their numbers in front, they are still the rows.
#[test]
fn sec_02_services_3_3_fix_rows_answered_as_text_with_their_numbers_are_read() {
    let rows: Vec<String> = SOURCE_ROWS
        .iter()
        .zip(CLEANED.iter())
        .map(|((start, end, speaker, _), (n, text))| {
            format!("{n}\t{start}\t{end}\t{speaker}\t{text}")
        })
        .collect();
    let fake = common::Fake::start(vec![content_answer(&rows.join("\n"))]);
    let scene = Scene::new("numbered-rows", &fake.url());
    scene
        .fix(&conf_at(&fake.url()), &mut |_| {})
        .expect("the stage fixes the block");
    assert_eq!(fake.wait_for(1).len(), 1, "nothing refused");
    assert!(scene
        .fixed()
        .contains("0.00\t1.50\tS1\tSo the algorithm receives the input"));
}
