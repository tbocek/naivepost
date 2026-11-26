//! §10-parameters.md §4 Prompts — the thirteen prompt keys and their thinking flags.

use naivepost::{bench, prompts, settings};

/// So nothing here reads or writes `$HOME`.
struct Dirs {
    root: std::path::PathBuf,
    paths: settings::Paths,
}

impl Dirs {
    fn new(name: &str) -> Self {
        // Unique per process and per call: a shared path lets one test's `remove_dir_all` race another's read.
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "np-prompts-{name}-{pid}-{n}",
            pid = std::process::id(),
            n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(&root).unwrap();
        Self {
            paths: settings::paths_from(
                Some(root.join("cfg").to_str().unwrap()),
                Some(root.to_str().unwrap()),
                None,
                None,
            )
            .expect("a config dir given explicitly always resolves"),
            root,
        }
    }
}

impl Drop for Dirs {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

#[test]
fn sec_10_parameters_4_prompts_s1_the_thirteen_keys_are_exactly_the_specs_list() {
    // §4's list: the twelve shipped under prompts/, then `policy` and `textgate` (F1.6 S6).
    assert_eq!(
        prompts::KEYS,
        [
            "system",
            "describe",
            "fix",
            "retake",
            "textedit",
            "cut",
            "captions",
            "speed",
            "effects",
            "narrate",
            "translate",
            "youtube",
            "policy",
            "textgate",
        ]
    );
    assert!(
        prompts::is_known("policy"),
        "F0.7's policy prompt must be known"
    );
    assert!(
        !prompts::is_known("tools"),
        "prompts/tools.md is tool descriptions, not a prompt key"
    );
    assert!(
        !prompts::is_known(""),
        "an empty key is the User Context, not a prompt"
    );
}

#[test]
fn sec_10_parameters_4_prompts_s2_every_key_stores_as_a_per_machine_override() {
    let d = Dirs::new("store");
    for key in prompts::KEYS {
        settings::prompt_file_ok(key)
            .unwrap_or_else(|err| panic!("{key}: not a usable prompt key: {err}"));
        assert_eq!(
            d.paths.prompt_file(key),
            d.paths.prompts_dir().join(format!("{key}.txt")),
            "{key} stores under the one-file-per-prompt layout"
        );
    }

    let shipped = "Read the context, set only the fields it speaks to.";
    assert_eq!(
        settings::prompt_text(&d.paths, "policy", shipped).unwrap(),
        shipped,
        "nothing stored yet: the shipped wording answers"
    );
    assert!(
        settings::write_prompt(
            &d.paths,
            "policy",
            "set markingPass from the context alone",
            shipped
        )
        .unwrap(),
        "an edit differs from shipped, so it is kept"
    );
    assert_eq!(
        settings::prompt_text(&d.paths, "policy", shipped).unwrap(),
        shipped,
        "a machine's file no longer steers the request: a profile's section does (§03-shell §5b)"
    );
    // Typing the shipped text back undoes an edit: nothing is stored, and the file keeps the last edit until Reset.
    assert!(
        !settings::write_prompt(&d.paths, "policy", shipped, shipped).unwrap(),
        "the shipped wording written back stores nothing"
    );
    assert_eq!(
        std::fs::read_to_string(d.paths.prompt_file("policy")).unwrap(),
        "set markingPass from the context alone",
        "a no-op write leaves the previous override where it was"
    );
    assert!(settings::clear_prompt(&d.paths, "policy").unwrap());
    assert_eq!(
        settings::prompt_text(&d.paths, "policy", shipped).unwrap(),
        shipped
    );
}

#[test]
fn sec_10_parameters_4_prompts_s3_thinking_is_on_for_exactly_the_four_named() {
    // §4: "Thinking on for textedit, cut, narrate, youtube; off elsewhere."
    assert_eq!(
        prompts::THINKING_ON,
        ["textedit", "cut", "narrate", "youtube"]
    );
    for key in prompts::THINKING_ON {
        assert!(prompts::thinking(key), "{key} is in §4's thinking set");
    }
    let off: Vec<&str> = prompts::KEYS
        .iter()
        .copied()
        .filter(|k| !prompts::thinking(k))
        .collect();
    assert_eq!(
        off,
        [
            "system",
            "describe",
            "fix",
            "retake",
            "captions",
            "speed",
            "effects",
            "translate",
            "policy",
            "textgate"
        ],
        "ten stay off — an eleventh would have to be added to THINKING_ON on purpose"
    );
    // F0.7 asks with thinking off, so `policy` is in the off list rather than missing.
    assert!(
        !prompts::thinking("policy"),
        "F0.7 S2: the policy call runs with thinking off"
    );
}

/// `None` when `spec/` is not beside the crate: an installed tree skips rather than invents.
fn shipped_spec_dir() -> Option<std::path::PathBuf> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()?
        .join("spec")
        .join("prompts");
    dir.is_dir().then_some(dir)
}

#[test]
fn sec_10_parameters_4_prompts_s5_each_key_has_shipped_wording_in_the_prompts_folder() {
    let Some(dir) = shipped_spec_dir() else {
        eprintln!("no spec/prompts beside this checkout — skipping the shipped-wording check");
        return;
    };
    for key in prompts::KEYS {
        let file = prompts::shipped_file(key).expect("every known key names a shipped file");
        assert_eq!(file, format!("prompts/{key}.md"), "{key}'s shipped path");
        let text = std::fs::read_to_string(dir.join(format!("{key}.md")))
            .unwrap_or_else(|err| panic!("{key}: no shipped wording at {file}: {err}"));
        assert!(
            !text.trim().is_empty(),
            "{key} ships an empty file — a prompt that says nothing is not a prompt"
        );
    }
    // tools.md is not a key: the web tools' descriptions travel with the tool schemas.
    assert!(dir.join("tools.md").is_file(), "tools.md is in prompts/ …");
    assert!(!prompts::is_known("tools"), "… and is not a prompt key");
}

#[test]
fn sec_10_parameters_4_prompts_s6_the_bench_rows_are_the_twelve_in_order_and_policy_is_absent() {
    // Rows 1..=12 are §4's first twelve keys in order, so the page and the catalogue cannot drift apart.
    assert!(bench::ROWS[0].key.is_empty(), "row 0 is the User Context");
    let bench_keys: Vec<&str> = bench::ROWS[1..].iter().map(|row| row.key).collect();
    assert_eq!(
        bench_keys,
        prompts::KEYS[..12],
        "the bench lists §4's twelve in order"
    );
    // `policy` is no bench row: F0.7 has no form, its values are said in the log (§04-prepare#1).
    assert!(
        !bench::ROWS.iter().any(|row| row.key == "policy"),
        "policy has no bench row while §04 leaves it a REVIEW note"
    );
    assert_eq!(bench::ROWS.len(), 13, "User Context + twelve prompts");
}

/// Every key but the `system` preamble, with §4's thinking flag; F0.7 sends `policy` with it off.
const LIVE_KEYS: [(&str, bool); 13] = [
    ("describe", false),
    ("fix", false),
    ("retake", false),
    ("textedit", true),
    ("cut", true),
    ("captions", false),
    ("speed", false),
    ("effects", false),
    ("narrate", true),
    ("translate", false),
    ("youtube", true),
    ("policy", false),
    ("textgate", false),
];

/// In both spellings a server reads: `enable_thinking` at the top level and inside `chat_template_kwargs`.
#[test]
fn sec_10_parameters_4_prompts_s7_the_wire_carries_the_thinking_flag_4_gives_each_prompt() {
    let messages = [naivepost::exchanges::Message {
        role: "user".to_string(),
        parts: vec![naivepost::exchanges::Part::Text("hello".to_string())],
    }];
    for (key, thinks) in LIVE_KEYS {
        let body = naivepost::llm_request::body(
            key,
            "test-model",
            &messages,
            prompts::mode_of(key),
            None,
            false,
        )
        .expect("a body for a configured model");
        assert_eq!(
            body["enable_thinking"],
            serde_json::json!(thinks),
            "{key}: §4 says thinking {}",
            if thinks { "ON" } else { "OFF" }
        );
        assert_eq!(
            body["chat_template_kwargs"]["enable_thinking"],
            serde_json::json!(thinks),
            "{key}: the template spelling must agree with the top-level one"
        );
        assert_eq!(
            prompts::thinking(key),
            thinks,
            "{key}: the catalogue and §4 must say the same thing"
        );
    }
    let on: Vec<&str> = LIVE_KEYS
        .iter()
        .filter(|(_, t)| *t)
        .map(|(k, _)| *k)
        .collect();
    assert_eq!(on, vec!["textedit", "cut", "narrate", "youtube"]);
}

/// Every ask reads the table, so no job can think against §4.
#[test]
fn sec_10_parameters_4_prompts_s8_no_live_ask_module_names_a_mode_of_its_own() {
    // A file may mention `Mode` in prose but must not build a body from a named variant.
    let ask_modules: [(&str, &str); 10] = [
        ("src/clip_pass_ask.rs", "the passes' shared round"),
        ("src/captions_ask.rs", "captions"),
        ("src/speeds_ask.rs", "speed"),
        ("src/effects_ask.rs", "effects"),
        ("src/join_ask.rs", "textedit"),
        ("src/describe_call.rs", "describe"),
        ("src/fix_call.rs", "fix"),
        ("src/retakes_ask.rs", "retake"),
        ("src/produce_translate_ask.rs", "translate"),
        ("src/produce_upload_call.rs", "youtube"),
    ];
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (file, key) in ask_modules {
        let text = std::fs::read_to_string(root.join(file))
            .unwrap_or_else(|why| panic!("{file} should be readable: {why}"));
        let offending: Vec<&str> = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter(|line| line.contains("Mode::Thinking") || line.contains("Mode::Execute"))
            .collect();
        assert!(
            offending.is_empty(),
            "{file} ({key}) still names a thinking mode in code; it must call \
             `prompts::mode_of({key:?})` so §4's split is the only source: {offending:?}",
        );
        // A pass may leave its body to `clip_pass_ask`, itself in this list, but may then build none of its own.
        let code: String = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        assert!(
            code.contains("prompts::mode_of") || !code.contains("llm_request::body"),
            "{file} ({key}) builds a body, so it must read §4's flag through `prompts::mode_of`",
        );
    }
}
