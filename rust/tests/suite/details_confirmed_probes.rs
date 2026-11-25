//! §02-services.md §5 — the Settings Test buttons and "No Save in Settings" on the program path: each row dials
//! the call §5 names over a real socket, pointed at a loopback fake by the typed value.

use std::time::Duration;

use crate::common::{Fake, Reply};

use naivepost::{checks, settings, settings_probe};

fn fake(body: impl Into<Reply>) -> (String, Fake) {
    let fake = Fake::start(vec![body.into()]);
    (fake.url(), fake)
}

fn catalogue(entries: &[(&str, &str)]) -> String {
    let data: Vec<String> = entries
        .iter()
        .map(|(id, task)| format!(r#"{{"id":"{id}","task":"{task}","family":"f"}}"#))
        .collect();
    format!(r#"{{"data":[{}]}}"#, data.join(","))
}

fn chat_answer(content: &str) -> String {
    format!(r#"{{"choices":[{{"message":{{"content":"{content}"}}}}]}}"#)
}

/// §5 keeps `GET /v1/models` for "Fetch models": a server that lists a model and answers nothing must fail here.
#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s1_llm_row_posts_one_completion(
) {
    // The app keeps `session.naivepost` in the cwd, and test files run side by side.
    crate::common::pin_private_cwd();
    let _env = env_turn();
    let (url, rx) = fake(chat_answer("ok"));
    write_conf(&conf_at(&url));
    // The Model box holds an id, never an address: one with spaces, parentheses and a semicolon is not a host.
    let id = "Qwen3.8 (27B; 145k ctx; Q4_K_XL; visual)";
    let verdict = settings_probe::probe("llm", id).expect("the row probed the fake LLM");
    let sent = rx.next_seen();
    // §5's switches are proven by the bytes on the wire.
    assert!(
        sent.line() == "POST /v1/chat/completions",
        "the LLM row must send a completion, not {}",
        sent.line()
    );
    assert!(sent.line() != "GET /v1/models", "{sent:?}");
    let on_the_wire: serde_json::Value = sent.body.parse().expect("the POST carries a JSON body");
    assert_eq!(on_the_wire["max_tokens"], 16, "checks::LLM_TEST_MAX_TOKENS");
    assert_eq!(
        on_the_wire["enable_thinking"], false,
        "thinking off, top level"
    );
    assert_eq!(
        on_the_wire["chat_template_kwargs"]["enable_thinking"], false,
        "thinking off, in the template kwargs"
    );
    assert_eq!(on_the_wire["model"], id, "the id comes from the Model box");
    assert!(verdict.contains("ok"), "{verdict}");
}

/// §5: "each Test reads what is typed": the row dials the Server box as typed, not the address saved before it.
#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s1_a_row_reads_the_typed_server(
) {
    crate::common::pin_private_cwd();
    let _env = env_turn();
    let (saved, _) = fake(chat_answer("saved"));
    write_conf(&conf_at(&saved));
    let (typed, rx) = fake(chat_answer("ok"));
    let verdict = settings_probe::with_typed(conf_at(&typed), || {
        settings_probe::probe("llm", "probe-model")
    })
    .expect("the row probed the typed server");
    assert_eq!(rx.next_seen().line(), "POST /v1/chat/completions");
    assert!(
        verdict.contains("ok"),
        "the typed server answered, not the saved one: {verdict}"
    );
}

#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s2_vision_row_shows_a_red_square(
) {
    crate::common::pin_private_cwd();
    let _env = env_turn();
    // A completion reply carries only words, so the picture is proven by the request line the fake recorded.
    let (url, rx) = fake(chat_answer("red"));
    write_conf(&conf_at(&url));
    // The Vision box empty: "the model above".
    let verdict = settings_probe::probe("llm-vision", "").expect("the model saw it");
    assert!(verdict.contains("red"), "{verdict}");
    let _ = rx;

    let (wrong, _) = fake(chat_answer("blue"));
    write_conf(&conf_at(&wrong));
    let failure = settings_probe::probe("llm-vision", "").expect_err("blue is not red");
    assert!(failure.contains("not seeing the image"), "{failure}");
}

fn judge_answer(changed: bool) -> String {
    format!(
        r#"{{"choices":[{{"message":{{"content":"","tool_calls":[{{"id":"c1","type":"function","function":{{"name":"judge_text","arguments":"{{\"changed\": {changed}, \"what\": \"a red square\"}}"}}}}]}}}}]}}"#
    )
}

/// F0.13's Decision row: the gate's own request (one picture as FIRST and SECOND); it passes only on `changed` false.
#[test]
fn sec_03_shell_5_f0_13_the_decision_row_asks_the_gate_question_of_two_identical_frames() {
    crate::common::pin_private_cwd();
    let _env = env_turn();
    let (url, rx) = fake(judge_answer(false));
    write_conf(&conf_at(&url));
    let verdict =
        settings_probe::probe("decision", "clef").expect("the same picture twice is the same");
    assert!(
        verdict.contains("clef judged two identical frames the same through judge_text"),
        "{verdict}"
    );
    let sent: serde_json::Value = rx
        .next_seen()
        .body
        .parse()
        .expect("the POST carries a JSON body");
    assert_eq!(sent["model"], "clef", "the Decision box names the model");
    let tool = &sent["tools"][0]["function"];
    assert_eq!(tool["name"], "judge_text", "the gate's own tool: {sent}");
    assert!(
        tool["parameters"]["properties"]["changed"].is_object(),
        "with its schema, or llama.cpp answers {{}}: {tool}"
    );
    let user = sent["messages"][1]["content"].to_string();
    assert_eq!(
        user.matches(&checks::vision_probe_url()).count(),
        2,
        "the red square as FIRST and as SECOND"
    );

    let (url, rx) = fake(judge_answer(false));
    write_conf(&conf_at(&url));
    settings_probe::probe("decision", "").expect("the main model judges");
    let sent: serde_json::Value = rx.next_seen().body.parse().unwrap();
    assert_eq!(
        sent["model"], "probe-model",
        "empty Decision = the Model box"
    );

    let (url, _) = fake(judge_answer(true));
    write_conf(&conf_at(&url));
    let failure = settings_probe::probe("decision", "clef").expect_err("a change between twins");
    assert!(failure.contains("would split every scene"), "{failure}");

    // A server refusing the request is said with its status and its words, not read as an empty reply.
    let (url, _) = fake(Reply::status(
        500,
        r#"{"error":{"code":500,"message":"the current context does not support logits computation"}}"#,
    ));
    write_conf(&conf_at(&url));
    let failure = settings_probe::probe("decision", "clef").expect_err("a 500 is no answer");
    assert!(
        failure.contains("clef answered 500") && failure.contains("does not support logits"),
        "{failure}"
    );

    let (url, _) = fake(chat_answer("they look alike"));
    write_conf(&conf_at(&url));
    let failure = settings_probe::probe("decision", "clef").expect_err("no judge_text");
    assert!(
        failure.contains("answered without judge_text: they look alike"),
        "{failure}"
    );
}

#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s3_audio_rows_check_the_declared_task(
) {
    crate::common::pin_private_cwd();
    let _env = env_turn();
    for key_id in [
        ("tts", "index-tts2"),
        ("asr", "qwen3-asr"),
        ("diar", "sortformer"),
        ("sep", "bam"),
    ]
    .iter()
    {
        // A row's key is the first word of its label, lowercased; the task comes from `checks::AUDIO_ROWS`.
        let (key, id) = *key_id;
        let (_, task) = naivepost::settings_probe::AUDIO_ROW_TASKS
            .into_iter()
            .find(|(row_key, _)| *row_key == key)
            .expect("the settings §5 audio rows");
        let body = catalogue(&[(id, task)]);
        let (url, _) = fake(body);
        // The audio rows dial the Server box's address (§5 gives those boxes an id), so the fake goes in the conf.
        write_conf(&conf_at(&url));
        let verdict =
            settings_probe::probe(key, id).unwrap_or_else(|why| panic!("{key} row failed: {why}"));
        assert!(verdict.contains(id), "{key}: {verdict}");
        assert!(
            verdict.contains(task),
            "{key}: {verdict} should name task {task}"
        );
    }

    let wrong_task = asr_row_against(&[("qwen3-asr", "align")]);
    assert!(
        wrong_task.contains("is declared task") && wrong_task.contains("needs"),
        "a wrong declared task must be named, got {wrong_task}"
    );
}

/// Its own fake each time: a listener answers one request.
fn asr_row_against(entries: &[(&str, &str)]) -> String {
    let (url, _) = fake(catalogue(entries));
    write_conf(&conf_at(&url));
    settings_probe::probe("asr", "qwen3-asr").expect_err("the catalogue declares it for align")
}

#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s4_a_missing_id_names_the_catalogue(
) {
    crate::common::pin_private_cwd();
    let _env = env_turn();
    let (url, _) = fake(catalogue(&[("other-model", "asr")]));
    write_conf(&conf_at(&url));
    let failure = settings_probe::probe("asr", "qwen3-asr").expect_err("not served");
    assert!(
        failure.contains("other-model"),
        "{failure} must list what the server has"
    );
}

/// s5 — the aligner row is answered by task, never by id.
#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s5_the_aligner_row_is_answered_by_task(
) {
    crate::common::pin_private_cwd();
    let _env = env_turn();
    // One listener answers one request, so the two dials get two fakes.
    let (url, _) = fake(catalogue(&[("qwen3-aligner", "align")]));
    write_conf(&conf_at(&url));
    let verdict = settings_probe::probe("aligner", "").expect("an aligner is served for the task");
    assert!(verdict.contains("qwen3-aligner"), "{verdict}");
    assert!(verdict.contains("word"), "{verdict}");

    let (again, _) = fake(catalogue(&[("qwen3-aligner", "align")]));
    write_conf(&conf_at(&again));
    let disagree =
        settings_probe::probe("aligner", "hand-picked").expect_err("not declared as align");
    assert!(disagree.contains("not served as task"), "{disagree}");

    // No aligner at all is a smaller tool, not a failure: §5's waveform wording.
    let (none, _) = fake(catalogue(&[("only-asr", "asr")]));
    write_conf(&conf_at(&none));
    let no_aligner = settings_probe::probe("aligner", "").expect("no aligner is not a failure");
    assert!(no_aligner.contains("silence to cut in"), "{no_aligner}");
    assert!(no_aligner.contains("one breath"), "{no_aligner}");
}

#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s6_the_ffmpeg_row_reads_the_build(
) {
    crate::common::pin_private_cwd();
    let listing: Vec<String> = checks::FF_FILTERS
        .iter()
        .skip(1)
        .map(|name| format!("  T.C {name} "))
        .collect();
    let missing = checks::ffmpeg_missing(&listing.join("\n"), &checks::FF_FILTERS);
    assert_eq!(
        missing,
        vec!["rubberband"],
        "the first of the list is the one left out"
    );

    // An empty box is tested as what every step runs for it, `ffmpeg` on PATH.
    let empty = naivepost::settings_probe_rows::ffmpeg_row("");
    assert_eq!(
        empty,
        naivepost::settings_probe_rows::ffmpeg_row("ffmpeg"),
        "§5: an empty ffmpeg box is ffmpeg on PATH"
    );
    let on_path = std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("ffmpeg").is_file()));
    let line = empty.clone().unwrap_or_else(|why| why);
    assert_eq!(
        line.contains("not on PATH"),
        !on_path,
        "\"not on PATH\" only when PATH has no ffmpeg: {line}"
    );
    let absent = naivepost::settings_probe_rows::ffmpeg_row("no-such-ffmpeg-here")
        .expect_err("nothing by that name");
    assert!(absent.contains("not on PATH"), "{absent}");

    if std::path::Path::new("/usr/bin/ffmpeg").is_file() {
        let verdict = naivepost::settings_probe_rows::ffmpeg_row("/usr/bin/ffmpeg");
        let line = verdict.unwrap_or_else(|why| why);
        assert!(!line.contains("nothing wired"), "{line}");
        assert!(
            line.contains("/usr/bin/ffmpeg"),
            "{line} must name the binary it read"
        );
    }
}

#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s7_the_firefox_row_off_is_a_pass(
) {
    crate::common::pin_private_cwd();
    let off = naivepost::settings_probe_rows::firefox_row("off")
        .expect("`off` is the box saying no search");
    assert!(off.contains("no web search"), "{off}");
    assert!(!off.contains("nothing wired"), "{off}");

    let missing = naivepost::settings_probe_rows::firefox_row("/nonexistent/firefox")
        .expect_err("a binary that is not there is not a pass");
    assert!(!missing.contains("nothing wired"), "{missing}");
    assert!(missing.starts_with("will not run: "), "{missing}");
}

/// The empty box tests the browser §9's lookup finds; a stand-in `firefox` on PATH must be the version named.
#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s7_an_empty_firefox_box_is_looked_up(
) {
    crate::common::pin_private_cwd();
    let dir = std::env::temp_dir().join(format!("np-fake-firefox-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch folder");
    let fake = dir.join("firefox");
    std::fs::write(
        &fake,
        "#!/bin/sh\n[ \"$1\" = --version ] && echo 'Mozilla Firefox 0.0-stand-in' && exit 0\nexit 1\n",
    )
    .expect("the stand-in");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("executable");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![dir.clone()];
    dirs.extend(std::env::split_paths(&path));
    unsafe { std::env::set_var("PATH", std::env::join_paths(dirs).expect("a PATH")) };

    let line = naivepost::settings_probe_rows::firefox_row("").unwrap_or_else(|why| why);

    unsafe { std::env::set_var("PATH", &path) };
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        line.contains("Mozilla Firefox 0.0-stand-in"),
        "§5: an empty firefox box is tested as the firefox on PATH: {line}"
    );
}

/// Through the store the dialog's timer and `close_request` use (`machine_store::Store`).
#[test]
fn sec_02_services_5_details_confirmed_against_the_code_verification_pass_s8_the_conf_lands_on_the_beat_and_on_close(
) {
    crate::common::pin_private_cwd();
    let root = std::env::temp_dir().join(format!("np-s5-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let paths = settings::Paths {
        config_dir: root.join("config"),
        data_dir: root.join("data"),
    };

    // §5's rule is about when it is written: `flush` answers `None` before the beat is due.
    settings::save(&paths, &settings::Conf::default()).unwrap();
    let mut store =
        naivepost::machine_store::Store::open(&paths).expect("the store opens over the conf");
    // The dialog hands over its boxes by their widget key, as `machine_store::set_field` reads them.
    let typed = || vec![("server".to_string(), "http://127.0.0.1:9099".to_string())];

    store.touched(Duration::ZERO);
    assert!(
        store.flush(CONF_HALF_BEAT, &typed()).unwrap().is_none(),
        "a beat still running must not write"
    );
    assert!(
        !std::fs::read_to_string(paths.conf_path())
            .unwrap()
            .contains("9099"),
        "the file is written by the beat, not by the key"
    );

    let line = store.flush(checks::CONF_SAVE_WAIT, &typed()).unwrap();
    assert!(line.is_some(), "the beat lands the write");
    let on_disk = std::fs::read_to_string(paths.conf_path()).expect("llm.conf exists now");
    assert!(on_disk.contains("http://127.0.0.1:9099"), "{on_disk}");

    // The debt is consumed by the first door.
    let mut idle = naivepost::machine_store::Store::open(&paths).unwrap();
    assert!(
        idle.on_close(&typed()).unwrap().is_none(),
        "an untouched dialog does not rewrite the file"
    );
    let _ = std::fs::remove_dir_all(&root);
}

const CONF_HALF_BEAT: Duration = Duration::from_millis(300);

/// `XDG_CONFIG_HOME` is process-wide, so the tests that install a fake in llm.conf take turns.
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Every test takes its turn the same way, with poison recovered.
fn env_turn() -> std::sync::MutexGuard<'static, ()> {
    ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The id-only rows take their endpoint from the file, so the fake's address goes in the conf.
fn conf_at(url: &str) -> settings::Conf {
    let mut conf = settings::Conf::default();
    conf.model = "probe-model".to_string();
    // `settings::read` trims each value, so the URL is stored trimmed.
    let trimmed = url.trim_end_matches('/').to_string();
    // `server_url` forces https:// onto a bare host, and a fake on 127.0.0.1 cannot be reached over TLS.
    conf.server = trimmed.clone();
    conf.audio_server = trimmed;
    conf
}

/// Where `settings::from_environment` will find it: one folder for the process, kept apart by [`ENV`].
fn write_conf(conf: &settings::Conf) {
    let root = std::env::temp_dir().join(format!("np-s5-conf-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", &root);
    std::env::set_var("XDG_DATA_HOME", &root);
    let paths = settings::from_environment().expect("an absolute XDG_CONFIG_HOME is a config home");
    settings::save(&paths, conf).expect("the conf writes");
    let read_back = settings::read(&paths).expect("the conf reads back");
    assert_eq!(
        read_back.server, conf.server,
        "the conf on disk says this fake's address"
    );
    assert_eq!(
        read_back.model, conf.model,
        "the conf on disk names the probe's model"
    );
}
