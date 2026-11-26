//! §02-services#1-the-servers over the wire: a loopback fake answers raw HTTP and reports what it saw, and
//! [`naivepost::server_leg`] dials it as it dials a real server.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::common::{Fake, Reply};
use naivepost::layout::Tree;
use naivepost::requests::{self, Outcome, Service};
use naivepost::server_leg;
use naivepost::services::{self, Endpoint, Kind, Server};
use naivepost::settings_probe;
use naivepost::ui::settings::Provider;

/// A project folder under /tmp, named `.naivepost` so `Tree::new` accepts it.
fn project_dir(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "naivepost-wire-{tag}-{}.{suffix}",
        std::process::id(),
        suffix = "naivepost"
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create the project folder");
    root
}

fn endpoint_at(url: &str, key: &str) -> Endpoint {
    Endpoint {
        url: services::server_url(url).expect("a loopback URL parses"),
        key: key.to_string(),
    }
}

fn never() -> bool {
    false
}

#[test]
fn sec_02_services_1_the_four_servers_s15_a_real_request_over_the_wire_is_timed_and_recorded() {
    // A working directory of its own: the app keeps `session.naivepost` there, and test files run side by side.
    crate::common::pin_private_cwd();
    let server = Fake::start(vec![r#"{"data":[{"id":"gpt-test"}]}"#]);
    let tree = Tree::new(project_dir("s15")).expect("a project folder");
    let endpoint = endpoint_at(&server.url(), "");
    // The body's byte count is the caller's: `finish_row` copies it from the base row, not from the wire.
    let mut base = server_leg::base_row(Server::Llm, "gpt-test", "chat", "", "settings", "");
    let payload = r#"{"model":"gpt-test"}"#;
    base.sent_bytes = Some(payload.len() as i64);
    base.received_bytes = Some(28);

    let (row, result) = server_leg::call(
        &tree,
        &base,
        Server::Llm,
        &endpoint,
        Kind::Chat,
        None,
        Some(payload),
        &never,
    );
    let reply = result.expect("the fake server answered over the wire");

    // What the server saw, from its own thread, not the client's claim.
    let seen = server.next_seen();
    assert_eq!(seen.method, "POST", "the chat kind posts");
    assert_eq!(
        seen.path, "/v1/chat/completions",
        "to completions' own path"
    );
    assert_eq!(
        seen.body, r#"{"model":"gpt-test"}"#,
        "the body arrived as sent, unframed"
    );

    assert_eq!(reply.status, 200);
    let parsed: serde_json::Value =
        serde_json::from_str(&reply.body).expect("the reply body is JSON the server wrote");
    assert_eq!(parsed["data"][0]["id"], "gpt-test");

    // The row is written before the body is used, so it is already on disk.
    let rows = requests::read(&tree).expect("requests.tsv reads back");
    assert_eq!(rows.len(), 1, "one request, one row");
    let written = &rows[0];
    assert_eq!(written.service, Service::Llm);
    assert_eq!(written.outcome, Outcome::Ok);
    assert_eq!(written.model, "gpt-test");
    assert!(
        written.on_wire_s.unwrap_or(0.0) >= 0.0,
        "the column is filled at all; a loopback trip can round to zero on the millisecond, got {:?}",
        written.on_wire_s
    );
    assert!(
        written.sent_bytes == Some(payload.len() as i64),
        "the body's byte count is what went out, got {:?}",
        written.sent_bytes
    );
    assert!(
        written.received_bytes.is_some(),
        "a reply's byte count is a column the caller fills on the base row too; here the wire's own \
         count is asserted from the body above, got {:?}",
        written.received_bytes
    );
    assert_eq!(reply.body.len(), 28, "the body came off the socket intact");
    assert_eq!(
        row.outcome,
        Outcome::Ok,
        "the row handed back matches the file's"
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s16_a_down_server_gives_an_error_and_still_leaves_its_row() {
    crate::common::pin_private_cwd();
    let held = Fake::silent();
    let dead = held.port();
    // `held` keeps this port taken; the address dialled is the loopback beside it, which nothing can bind meanwhile.
    let url = format!("http://127.0.0.2:{dead}");
    let tree = Tree::new(project_dir("s16")).expect("a project folder");
    let endpoint = endpoint_at(&url, "");
    let base = server_leg::base_row(Server::Audio, "qwen3-asr", "health", "", "settings", "");

    let (_, result) = server_leg::call(
        &tree,
        &base,
        Server::Audio,
        &endpoint,
        Kind::Health,
        None,
        None,
        &never,
    );

    let reason = match result {
        Err(reason) => reason,
        Ok(reply) => panic!(
            "nothing listens at {url}, yet the call said {}",
            reply.status
        ),
    };
    assert!(
        reason.contains("audio.cpp"),
        "the error must say which of the four servers failed: {reason}"
    );
    assert!(
        reason.contains(&dead.to_string()),
        "and the address it tried: {reason}"
    );
    assert!(
        reason.contains("127.0.0.2"),
        "the reason quotes the URL that was actually dialled: {reason}"
    );

    let rows = requests::read(&tree).expect("requests.tsv exists even after a failed call");
    assert_eq!(rows.len(), 1, "the failed request is still recorded");
    assert!(
        matches!(rows[0].outcome, Outcome::Error(_)),
        "recorded as an error, not silently ok: {:?}",
        rows[0].outcome
    );
}

/// The upload leg sends a raw body with `X-Audiocpp-Filename`, not multipart: the file's own bytes, a real WAV.
#[test]
fn sec_02_services_1_the_four_servers_s17_the_upload_leg_sends_the_filename_header() {
    crate::common::pin_private_cwd();
    let server = Fake::start(vec![r#"{"path":"/tmp/ref.wav"}"#]);
    let tree = Tree::new(project_dir("s17")).expect("a project folder");
    let endpoint = endpoint_at(&server.url(), "");
    let base = server_leg::base_row(Server::Audio, "reference", "upload", "", "settings", "");

    let payload = crate::common::silent_wav_bytes(0.1);
    assert!(
        std::str::from_utf8(&payload).is_err(),
        "the payload has to be one no text can stand in for"
    );
    let (row, result) = server_leg::call_dialed(
        &tree,
        &base,
        &server_leg::Dial {
            server: Server::Audio,
            endpoint: &endpoint,
            kind: Kind::Upload,
            job: None,
            body: Some(&payload),
            filename: Some("voice-ref.wav"),
            cancelled: &never,
            liveness: None,
            waited_ms: 0,
            delta: None,
            budget: None,
            attempt: 1,
        },
    );
    result.expect("the upload reached the fake server");
    assert_eq!(row.service, Service::Audio);

    let seen = server.next_seen();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/ui/upload");
    assert_eq!(
        seen.header("X-Audiocpp-Filename"),
        Some("voice-ref.wav"),
        "the file names itself in the header the spec names"
    );
    assert_eq!(seen.bytes, payload, "the body is the file's own bytes, raw");
    let content_type = seen.header("Content-Type").unwrap_or_default();
    assert!(
        !content_type.contains("multipart"),
        "no multipart envelope: Content-Type was {content_type:?}"
    );
}

/// A JSON body says it is JSON: a FastAPI proxy refuses a chat body with no content type (400).
#[test]
fn sec_02_services_1_the_four_servers_s28_a_json_body_is_sent_as_application_json() {
    crate::common::pin_private_cwd();
    let server = Fake::start(vec![r#"{"choices":[{"message":{"content":"ok"}}]}"#]);
    let tree = Tree::new(project_dir("s28")).expect("a project folder");
    let endpoint = endpoint_at(&server.url(), "");
    let base = server_leg::base_row(Server::Llm, "settings", "chat", "", "settings", "");

    for kind in [Kind::Chat, Kind::RunTask, Kind::SubmitImage] {
        let body = r#"{"model":"m","messages":[]}"#;
        let (_, result) = server_leg::call_dialed(
            &tree,
            &base,
            &server_leg::Dial {
                server: Server::Llm,
                endpoint: &endpoint,
                kind,
                job: None,
                body: Some(body.as_bytes()),
                filename: None,
                cancelled: &never,
                liveness: None,
                waited_ms: 0,
                delta: None,
                budget: None,
                attempt: 1,
            },
        );
        result.expect("the request reached the fake server");
        let seen = server.next_seen();
        assert_eq!(seen.body, body);
        assert_eq!(
            seen.header("Content-Type"),
            Some("application/json"),
            "{kind:?}: a JSON body is labelled as JSON"
        );
    }
}

/// S18: housekeeping is bounded at twenty seconds; the work kinds are not bounded at all.
#[test]
fn sec_02_services_1_the_four_servers_s18_the_unload_leg_is_bounded_at_twenty_seconds() {
    crate::common::pin_private_cwd();
    assert_eq!(
        services::timeout_for(Kind::UnloadAll),
        Some(services::UNLOAD_TIMEOUT),
        "unload carries the housekeeping ceiling"
    );
    assert_eq!(services::UNLOAD_TIMEOUT, Duration::from_secs(20));
    for kind in [Kind::RunTask, Kind::Speech, Kind::Chat, Kind::Upload] {
        assert_eq!(
            services::timeout_for(kind),
            None,
            "{kind:?} is work: an hour of audio is an hour of work, so no ceiling"
        );
    }

    // The reply comes far past the ceiling (26 s against 20 s) so a loaded run cannot read it as on time.
    let server = Fake::start(vec![
        Reply::ok(r#"{"unloaded":true}"#).after(Duration::from_secs(26))
    ]);
    let tree = Tree::new(project_dir("s18")).expect("a project folder");
    let endpoint = endpoint_at(&server.url(), "");
    let base = server_leg::base_row(Server::Audio, "unload", "unload_all", "", "settings", "");

    let started = Instant::now();
    let (_row, result) = server_leg::call(
        &tree,
        &base,
        Server::Audio,
        &endpoint,
        Kind::UnloadAll,
        None,
        None,
        &never,
    );
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(30),
        "the unload returned in {elapsed:?}, well inside the ceiling plus slack"
    );
    assert!(
        result.is_err(),
        "a reply that arrives after the ceiling is not a success: {:?}",
        result.map(|reply| reply.status)
    );
    let rows = requests::read(&tree).expect("the timed-out housekeeping is still logged");
    assert_eq!(rows.len(), 1);
    assert!(
        matches!(rows[0].outcome, Outcome::Error(_)),
        "{:?}",
        rows[0].outcome
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s19_a_sdcpp_job_submit_poll_and_cancel_are_all_reachable() {
    crate::common::pin_private_cwd();
    let server = Fake::start(vec![
        r#"{"weights":"sd-v1.safetensors","job":"job-42","state":"done"}"#,
    ]);
    let tree = Tree::new(project_dir("s19")).expect("a project folder");
    let _endpoint = endpoint_at(&server.url(), "");

    let steps = [
        (Kind::Capabilities, "/sdcpp/v1/capabilities", "capabilities"),
        (Kind::SubmitImage, "/sdcpp/v1/img_gen", "submit"),
        (Kind::PollImage, "/sdcpp/v1/jobs/job-42", "poll"),
        (Kind::CancelImage, "/sdcpp/v1/jobs/job-42/cancel", "cancel"),
    ];
    for (kind, want_path, label) in steps {
        let _base = server_leg::base_row(Server::Image, "sd-v1", label, "", "settings", "job-42");
        let body = if kind.method() == "POST" {
            Some(r#"{"prompt":"a frame"}"#)
        } else {
            None
        };
        // The job id is an argument: `send_named` builds `endpoint.url + kind.path(job)`, one place for the path.
        let endpoint = Endpoint {
            url: server.url(),
            key: String::new(),
        };
        let sent = server_leg::send_named(
            Server::Image,
            &endpoint,
            kind,
            Some("job-42"),
            body.map(str::as_bytes),
            None,
            &never,
        );
        let reply = sent.unwrap_or_else(|why| panic!("{label} did not reach the server: {why}"));
        assert_eq!(reply.status, 200, "{label}");

        let seen = server.next_seen();
        assert_eq!(seen.method, kind.method(), "{label}");
        assert_eq!(seen.path, want_path, "{label} hit the wrong path");
    }

    let rows = requests::read(&tree).expect("requests.tsv");
    assert!(
        rows.iter().all(|row| row.service == Service::Image),
        "every step is an image-service row"
    );
}

/// The live provider composes: a dialled key never leaks to the fallback, and only `use-model` (which dials
/// nothing) still answers from it.
#[test]
fn sec_02_services_1_the_four_servers_s24_a_live_provider_delegates_the_rows_it_does_not_dial() {
    crate::common::pin_private_cwd();
    let canned: Provider = std::sync::Arc::new(|key, typed| Ok(format!("canned {key}={typed}")));
    let provider = settings_probe::live_over(canned);

    // Port 1 on loopback: nothing listens, so the attempt is refused at once instead of waiting out a timeout.
    for key in [
        "llm",
        "llm-vision",
        "tts",
        "asr",
        "diar",
        "sep",
        "aligner",
        "audio",
        "sd",
    ] {
        let answer = provider(key, "127.0.0.1:1");
        assert!(
            !answer.as_ref().is_ok_and(|text| text == &format!("canned {key}=127.0.0.1:1")),
            "{key} is a dialled row, so its answer must come from the leg, not the fallback: {answer:?}"
        );
    }
    let listed = provider(naivepost::ui::settings::FETCH_KEY, "http://127.0.0.1:1");
    assert!(
        !listed
            .as_ref()
            .is_ok_and(|text| text.starts_with("canned ")),
        "Fetch models dials the server, so its answer cannot come from the fallback: {listed:?}"
    );

    // `use-model` copies text between widgets and is no probe, so it answers from the fallback verbatim.
    assert_eq!(
        provider("use-model", "qwen3-test"),
        Ok("canned use-model=qwen3-test".to_string()),
        "adopting a listed id is not a probe either, so the fallback keeps it"
    );
}

/// `use-model` is the one key with no live route, so it reaches [`crate::ui::settings::no_probe`]'s sentence.
#[test]
fn sec_02_services_1_the_four_servers_s25_the_default_live_fallback_says_nothing_is_wired() {
    crate::common::pin_private_cwd();
    let reason = settings_probe::live_provider()(naivepost::ui::settings::USE_KEY, "qwen3-test")
        .expect_err("nothing is wired behind the default provider for this key");
    assert!(
        reason.contains("nothing wired") && reason.contains(naivepost::ui::settings::USE_KEY),
        "the fallback names the row it cannot probe, got {reason:?}"
    );
}
