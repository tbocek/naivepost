//! F6.1 S5 over the wire: a server that refuses `tools` gets the identical request again without it, the line is
//! said once, the refusal is remembered, and a dead server is not a refusal. Scenes avoid the process env.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use naivepost::settings::{self, Conf, Paths};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Must contain "tool" (`degraded::tools_refused`'s test) and not "stop"/"end of turn" (the model finished).
const REFUSAL: &str = "the requested tools field is not supported by this server";

/// The four ASR rows a fix scene starts from.
const SOURCE_ROWS: [(&str, &str, &str, &str); 4] = [
    ("0.00", "1.50", "S1", "so the algorithum recieves the input"),
    ("1.50", "3.25", "S1", "and writes it down again"),
    ("3.25", "5.00", "S1", "wich is where it gets faster"),
    ("5.00", "6.75", "S1", "than doing it twice"),
];
const LANE: &str = "lecture";

fn rows_answer() -> String {
    let rows: Vec<String> = SOURCE_ROWS
        .iter()
        .enumerate()
        .map(|(index, (start, end, speaker, text))| {
            let text = if index == 0 {
                "so the algorithm receives the input"
            } else {
                text
            };
            format!("{start}\t{end}\t{speaker}\t{text}")
        })
        .collect();
    serde_json::json!({ "choices": [ { "message": { "content": rows.join("\n") } } ] }).to_string()
}

fn plain_answer() -> String {
    serde_json::json!({ "choices": [ { "message": { "content": "{\"abandoned\":[]}" } } ] })
        .to_string()
}

/// Answers 400 to any body carrying a `tools` key, and `answer` otherwise.
fn refusing_llm(answer: String) -> crate::common::Fake {
    crate::common::Fake::answering(move |seen| {
        if offers_tools(&seen.body) {
            crate::common::Reply::status(400, refusal_body())
        } else {
            answer.as_str().into()
        }
    })
}

fn refusal_body() -> String {
    serde_json::json!({ "error": { "message": REFUSAL, "type": "invalid_request_error" } })
        .to_string()
}

fn offers_tools(body: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .is_some_and(|value| value.get("tools").is_some())
}

/// The messages array as text, so two requests can be compared apart from their `tools` key.
fn messages_of(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value.get("messages").cloned())
        .map(|messages| messages.to_string())
        .unwrap_or_default()
}

/// One recording, its transcript, and its own settings folder aimed at one fake; nothing touches the process env.
struct Scene {
    root: PathBuf,
    paths: Paths,
    llm: String,
}

impl Scene {
    fn new(label: &str, llm_url: &str) -> Scene {
        let root = std::env::temp_dir().join(format!(
            "np-f61refuse-{label}-{}",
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
        let mut conf = Conf::default();
        conf.server = llm_url.to_string();
        conf.model = "text-model".to_string();
        settings::save(&paths, &conf).expect("the conf");
        Scene {
            root,
            paths,
            llm: llm_url.to_string(),
        }
    }

    fn tree(&self) -> naivepost::layout::Tree {
        naivepost::layout::Tree::new(self.root.join("session.naivepost"))
            .expect("the session is a project")
    }

    fn conf(&self) -> Conf {
        let mut conf = Conf::default();
        conf.server = self.llm.clone();
        conf.model = "text-model".to_string();
        conf
    }

    fn fix(&self, log: &mut impl FnMut(&str)) -> Result<usize, String> {
        naivepost::fix_call::stage_chunk(
            &self.tree(),
            &self.paths,
            &self.conf(),
            LANE,
            true,
            false,
            log,
        )
    }

    /// Offers the retake job's tools, as every tool-offering step dials.
    fn ask(&self) -> Result<naivepost::server_leg::Sent, String> {
        let tree = self.tree();
        let conf = self.conf();
        let endpoint = naivepost::services::llm_endpoint(&conf);
        let tools = naivepost::tools::offered(naivepost::roles::Job::Retakes);
        let messages = vec![naivepost::exchanges::Message {
            role: "user".to_string(),
            parts: vec![naivepost::exchanges::Part::Text("BRIEF".to_string())],
        }];
        let base = naivepost::server_leg::base_row(
            naivepost::services::Server::Llm,
            &conf.model,
            "POST",
            "",
            STEP,
            STEP,
        );
        naivepost::llm_tool_refusal_leg::dial_honouring_refusal(
            STEP,
            &endpoint.url,
            Some(&tools),
            &|offer| {
                Ok(naivepost::llm_request::body(
                    STEP,
                    &conf.model,
                    &messages,
                    naivepost::prompts::mode_of(STEP),
                    offer,
                    true,
                )?
                .to_string())
            },
            &|body| {
                naivepost::llm_retry_leg::chat(STEP, &tree, &base, &endpoint, body, &|| false, &say)
            },
            &say,
        )
    }

    fn drop_root(&self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

thread_local! {
    static SAID: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn say(line: &str) {
    SAID.with(|said| said.borrow_mut().push(line.to_string()));
}

fn refusals() -> Vec<String> {
    SAID.with(|said| said.borrow().clone())
        .into_iter()
        .chain(naivepost::ui::window::window_logs())
        .filter(|line| line.contains("the server refused the request with tools"))
        .collect()
}

const STEP: &str = "retake";

#[test]
fn f6_1_s5_a_step_asks_again_without_the_tools_field() {
    let llm = refusing_llm(plain_answer());
    let scene = Scene::new("resend", &llm.url());
    naivepost::ui::window::clear_logs_for_test();
    scene
        .ask()
        .expect("a refused tools field does not lose the answer");

    let asked: Vec<String> = llm.wait_for(2).into_iter().map(|seen| seen.body).collect();
    assert_eq!(
        asked.len(),
        2,
        "the refusal and its resend both reached the server"
    );
    assert!(
        offers_tools(&asked[0]),
        "the first request offered the job's tools"
    );
    assert!(
        !offers_tools(&asked[1]),
        "the resent request carries no `tools` field"
    );
    assert_eq!(
        messages_of(&asked[0]),
        messages_of(&asked[1]),
        "S5 resends the IDENTICAL request minus the field"
    );
    let said = refusals();
    assert_eq!(said.len(), 1, "the refusal is logged once: {said:?}");
    assert!(
        said[0].contains(&format!(">>> {STEP}:")),
        "the line names the step: {}",
        said[0]
    );
    scene.drop_root();
}

/// A second call to the same server neither re-offers the field nor says the line again.
#[test]
fn f6_1_s5_a_step_that_already_heard_the_refusal_is_asked_silently() {
    let llm = refusing_llm(plain_answer());
    let scene = Scene::new("silent", &llm.url());
    naivepost::ui::window::clear_logs_for_test();
    scene.ask().expect("the first call survived the refusal");
    let after_first = refusals().len();
    assert_eq!(after_first, 1, "the first call said it once");

    scene.ask().expect("the second call too");
    assert_eq!(
        refusals().len(),
        after_first,
        "the remembered refusal is silent from then on"
    );
    let asked: Vec<String> = llm.wait_for(3).into_iter().map(|seen| seen.body).collect();
    assert_eq!(asked.len(), 3, "the second call costs one request, not two");
    assert!(
        !offers_tools(&asked[2]),
        "a remembered refusal is never re-offered"
    );
    scene.drop_root();
}

#[test]
fn f6_1_s5_a_dead_server_is_not_a_refusal() {
    // Port 1: nothing listens, so the dial dies in the connect.
    let scene = Scene::new("dead", "http://127.0.0.1:1");
    naivepost::ui::window::clear_logs_for_test();
    assert!(scene.ask().is_err(), "a dead server answers nothing");
    assert!(
        refusals().is_empty(),
        "a transport death is not reported as a refusal: {:?}",
        refusals()
    );

    // The endpoint comes alive: the next call offers the field again.
    let llm = refusing_llm(plain_answer());
    let back = Scene::at(scene.root.clone(), &llm.url());
    back.ask()
        .expect("with a server answering, the step answers");
    let asked: Vec<String> = llm.wait_for(2).into_iter().map(|seen| seen.body).collect();
    assert!(
        offers_tools(&asked[0]),
        "the field is offered again to a server that never refused it"
    );
    back.drop_root();
}

/// The fixer offers `fix_line`: a refusing server is asked again without the field, said once, and its rows are read.
#[test]
fn f6_1_s5_the_fix_step_asks_again_without_its_tool() {
    let llm = refusing_llm(rows_answer());
    let scene = Scene::new("fix", &llm.url());
    naivepost::ui::window::clear_logs_for_test();
    let blocks = scene.fix(&mut |_: &str| {}).expect("the fix ran");
    assert_eq!(blocks, 1, "one block");
    let asked: Vec<String> = llm.wait_for(2).into_iter().map(|seen| seen.body).collect();
    assert_eq!(
        asked.len(),
        2,
        "the refused request and the one without tools"
    );
    assert!(offers_tools(&asked[0]) && !offers_tools(&asked[1]));
    assert_eq!(refusals().len(), 1, "said once: {:?}", refusals());
    let fixed =
        std::fs::read_to_string(scene.tree().transcript_fixed_tsv(LANE)).unwrap_or_default();
    assert!(
        fixed.contains("so the algorithm receives the input"),
        "and the block is fixed: {fixed}"
    );
    scene.drop_root();
}

impl Scene {
    /// Re-points the scene's settings at another address (the program re-reads them per request).
    fn at(root: PathBuf, llm_url: &str) -> Scene {
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let mut conf = Conf::default();
        conf.server = llm_url.to_string();
        conf.model = "text-model".to_string();
        settings::save(&paths, &conf).expect("the conf rewritten");
        Scene {
            root,
            paths,
            llm: llm_url.to_string(),
        }
    }
}

/// §2 S5 for translate: the numbered answer §3.10's prompt asks for is read from the request without the field.
#[test]
fn f6_1_s5_translate_asks_again_without_the_tools_field() {
    let answer =
        serde_json::json!({ "choices": [ { "message": { "content": "1\tHallo Welt\n2\tZweite Zeile" } } ] })
            .to_string();
    let llm = refusing_llm(answer);
    let scene = Scene::new("translate", &llm.url());
    let got = naivepost::produce_translate_ask::ask_at(
        &scene.tree(),
        &scene.conf(),
        "1. Hello world\n2. Second line",
        &[1, 2],
        &|| false,
    )
    .expect("a server without tools still translates the batch");
    assert_eq!(got.get(&1).map(String::as_str), Some("Hallo Welt"));
    assert_eq!(got.get(&2).map(String::as_str), Some("Zweite Zeile"));
    let asked: Vec<String> = llm.wait_for(2).into_iter().map(|seen| seen.body).collect();
    assert!(
        offers_tools(&asked[0]),
        "the first ask offered translate_line and finish"
    );
    assert!(
        !offers_tools(asked.last().expect("an ask")),
        "the ask that answered carried no `tools` field"
    );
    assert_eq!(
        messages_of(&asked[0]),
        messages_of(asked.last().expect("an ask")),
        "the same batch, minus the field"
    );
    scene.drop_root();
}
