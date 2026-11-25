//! §02-services.md **§1 The four servers**, the audio.cpp half: `POST /v1/tasks/run`
//! `{"model","request"}` — the envelope every audio task rides (speech to text, alignment,
//! diarization, voice separation).
//!
//! Item id: `sec_02_services_1_the_four_servers`. These tests dial a loopback server that behaves
//! like audio.cpp and assert what went on the wire and what came back, through the door the program
//! dials (`crate::audio_task`), so the endpoint rules, the timed row and the install hint are all
//! proven on the real path rather than on a copy of it.
//!
//! S-numbers here follow the item's own sentences: **s1** the task run itself (the envelope on the
//! wire, the model id, the timed row), **s2** the missing model and its install hint, **s3** the
//! bearer rule. Timeout and env-precedence halves of §1 are pinned in `tests/services.rs` already.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use naivepost::audio_task::{self, Ask};
use naivepost::bodies::{self, ServerPath};
use naivepost::layout::Tree;
use naivepost::services;
use naivepost::settings::{self, Conf, Paths};

use crate::common;

/// A per-test temp folder plus the `Paths` that point at it, so nothing here reads the real `$HOME`.
struct Dirs {
    paths: Paths,
}

impl Dirs {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "np-svcs1-{label}-{pid}-{n}",
            pid = std::process::id(),
            n = COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the temp folder");
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        Dirs { paths }
    }

    /// Write the conf, then point `AUDIOCPP_SERVER` at `url` — the seam §1 names ("the settings file
    /// is re-read per request"), and the same one every other audio test uses.
    fn point_audio_at(&self, url: &str) {
        let mut conf = Conf::default();
        conf.audio_server = url.to_string();
        settings::save(&self.paths, &conf).expect("the conf is written");
    }
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Held while any test resolves an endpoint, so the env pinning in `dial_here` is exclusive.
static ENV: Mutex<()> = Mutex::new(());

/// The dial each test makes, with the env pinned under a process-wide lock.
///
/// `AUDIOCPP_SERVER` is read out of the environment by [`services::endpoint_for`] at dial time, and
/// the environment belongs to the whole process: cargo runs these tests as threads of one binary, so
/// without this no two tests may resolve an endpoint at the same moment. Every test points its own
/// conf at its own fake server (the seam §1 names) and dials through here.
fn dial_here(
    dirs: &Dirs,
    ask: Ask<'_>,
    model: &str,
    envelope: &serde_json::Value,
) -> Result<String, String> {
    let _guard = ENV.lock().expect("the env lock");
    for name in ["NAIVEPOST_TTS_URL", "AUDIOCPP_SERVER"] {
        std::env::remove_var(name);
    }
    audio_task::dial(&None, &dirs.paths, ask, model, envelope)
}

/// The newest request to `fake` whose line holds `needle` and whose body holds `in_body`, once it arrived.
fn wait_for_recorded(fake: &common::Fake, needle: &str, in_body: &str) -> common::Seen {
    let deadline = std::time::Instant::now() + common::WAIT_LIMIT;
    loop {
        if let Some(seen) = fake
            .seen()
            .into_iter()
            .rev()
            .find(|seen| seen.line().contains(needle) && seen.body.contains(in_body))
        {
            return seen;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no request to {needle} carrying {in_body:?} reached {} within {:?}",
            fake.url(),
            common::WAIT_LIMIT
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A server that answers `status` and `body`, for the refusal tests. Its `/v1/models` still answers the
/// shipped-default catalogue — and answers it with 200 — because a missing-model refusal has to be able to
/// name what the server does serve, which is the whole point of the extra read.
fn server_refusing(status: u16, body: &'static str) -> common::Fake {
    common::Fake::answering(move |seen| {
        if seen.path.contains("/v1/models") {
            CATALOGUE.into()
        } else {
            common::Reply::status(status, body)
        }
    })
}

/// A server answering its model list with `models` and everything else (the task run, an upload) with
/// `answer`.
fn server_answering(answer: &str, models: &str) -> common::Fake {
    let (answer, models) = (answer.to_string(), models.to_string());
    common::Fake::answering(move |seen| {
        if seen.path.contains("/v1/models") {
            models.as_str().into()
        } else {
            answer.as_str().into()
        }
    })
}

/// The catalogue a fake server with the shipped defaults answers with.
const CATALOGUE: &str = r#"{"data":[{"id":"qwen3-asr","family":"qwen3","task":"asr"},{"id":"qwen3-aligner","family":"qwen3","task":"align"}]}"#;

/// `POST /v1/tasks/run` for speech to text: the envelope on the wire is exactly what §5 confirms.
#[test]
fn sec_02_services_1_the_four_servers_s1_a_task_run_is_posted_to_the_task_endpoint() {
    let dirs = Dirs::new("s1");
    let fake = server_answering(r#"{"text":"hello there","words":[]}"#, CATALOGUE);
    let url = fake.url();
    dirs.point_audio_at(&url);
    let audio = ServerPath::from_upload("/uploads/c00.wav").expect("an absolute server path");
    let envelope = bodies::asr_body(services::ASR_MODEL, &audio, "en");

    let reply = dial_here(
        &dirs,
        Ask {
            step: "Prepare",
            job: "c00.wav",
            task: "asr",
        },
        services::ASR_MODEL,
        &envelope,
    )
    .expect("the task run answers");

    assert_eq!(reply, r#"{"text":"hello there","words":[]}"#);
    let run = wait_for_recorded(&fake, "/v1/tasks/run", services::ASR_MODEL);
    assert!(
        run.line().starts_with("POST "),
        "a task run is a POST: {}",
        run.line()
    );
    assert!(
        run.line().contains("/v1/tasks/run"),
        "the path §1 names: {}",
        run.line()
    );
    let sent: serde_json::Value = serde_json::from_str(&run.body).expect("a JSON envelope");
    assert_eq!(
        sent["model"],
        services::ASR_MODEL,
        "the model id rides in the envelope"
    );
    assert_eq!(sent["request"]["audio"], "/uploads/c00.wav");
    assert_eq!(sent["request"]["language"], "en");
    // No key box means no Authorization header at all — not an empty bearer (§1, pinned again here on
    // the task leg because the task leg is the one that carries real work). Scoped to this test's own
    // fake: another test dials the same model WITH a key, and an unscoped search would read that one.
    let run = wait_for_recorded(&fake, "/v1/tasks/run", services::ASR_MODEL);
    assert_eq!(
        run.header("authorization"),
        None,
        "an empty key box sends no credential"
    );
}

/// Diarization and alignment ride the same endpoint with their own requests, so one door covers the
/// three §1 tasks rather than three copies of a client.
#[test]
fn sec_02_services_1_the_four_servers_s1_diarization_and_alignment_ride_the_same_endpoint() {
    let dirs = Dirs::new("s1b");
    let fake = server_answering(
        r#"{"turns":[{"start_sample":0,"end_sample":16000,"speaker_id":1}]}"#,
        CATALOGUE,
    );
    let url = fake.url();
    dirs.point_audio_at(&url);
    let audio = ServerPath::from_upload("/uploads/lecture.wav").expect("absolute");
    let ask = Ask {
        step: "Prepare",
        job: "lecture.wav",
        task: "diarize",
    };

    let body = dial_here(
        &dirs,
        ask,
        services::DIAR_MODEL,
        &bodies::diar_body(services::DIAR_MODEL, &audio),
    )
    .expect("the diarizer answers");
    // The turns come back through the same reading `audio_task::diar_scan` applies on its way into
    // `transcribe::run`, so what is checked is the reply this dial actually got.
    let turns =
        audio_task::diar_answer(&serde_json::from_str::<serde_json::Value>(&body).expect("JSON"))
            .expect("the turns read");
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].speaker_id, 1);

    let align = Ask {
        step: "Prepare",
        job: "w000001500.wav",
        task: "align",
    };
    let envelope = bodies::align_body("qwen3-aligner", &audio, "hello there", "en");
    // The dial is what is under test here — that alignment rides the same endpoint with its own body —
    // so the reply itself is only checked to have arrived.
    let _body = dial_here(&dirs, align, "qwen3-aligner", &envelope).expect("the aligner answers");
    // The word times come out of the reply the way the alignment stage reads them — `align::run` calls
    // `parse_words` on whatever its `ask` handed back, so this is the same door's reading rather than a
    // second copy of it. This fake answers every task with the diarizer's turns, so what is proven here
    // is that an align reply is readable as words once the stage gets it.
    let words = naivepost::align::parse_words(
        &serde_json::from_str::<serde_json::Value>(
            r#"{"words":[{"word":"hello","start":0.0,"end":0.4}]}"#,
        )
        .expect("JSON"),
    )
    .expect("word times read");
    assert_eq!(words.len(), 1);

    // The server records on its own thread, so the aligner's request can still be unwritten when the count is
    // taken: wait for it before reading the list, or the count reads 1 and this test fails at random.
    wait_for_recorded(&fake, "/v1/tasks/run", "hello there");
    let all = fake.seen();
    // Only this test's two envelopes, told apart by the text only the aligner's request carries and
    // the diarizer's own model id; other tests dial the same endpoint from other threads.
    let runs: Vec<&common::Seen> = all
        .iter()
        .filter(|seen| {
            seen.line().contains("/v1/tasks/run")
                && (seen.body.contains(services::DIAR_MODEL) || seen.body.contains("hello there"))
        })
        .collect();
    assert_eq!(
        runs.len(),
        2,
        "both kinds were dialed, once each: {runs:#?}"
    );
    assert!(
        runs.iter()
            .any(|seen| seen.body.contains("qwen3-aligner") && seen.body.contains("hello there")),
        "the aligner's request carries the text to place"
    );
}

/// The timed row: §09 §10 asks for one line per request, and the door writes it through the same leg
/// every other request uses — including the model column, which is how a reader knows which voice or
/// which ASR was dialled.
#[test]
fn sec_02_services_1_the_four_servers_s1_the_task_run_leaves_its_row_in_requests_tsv() {
    let dirs = Dirs::new("s1c");
    let fake = server_answering(r#"{"text":"hello there"}"#, CATALOGUE);
    let url = fake.url();
    dirs.point_audio_at(&url);
    let project =
        std::env::temp_dir().join(format!("np-svcs1-proj-{}.naivepost", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).expect("the project folder");
    let tree = Tree::new(&project).expect("a session tree");
    let audio = ServerPath::from_upload("/uploads/c00.wav").expect("absolute");

    let _guard = ENV.lock().expect("the env lock");
    for name in ["NAIVEPOST_TTS_URL", "AUDIOCPP_SERVER"] {
        std::env::remove_var(name);
    }
    audio_task::dial(
        &Some(tree.clone()),
        &dirs.paths,
        Ask {
            step: "Prepare",
            job: "c00.wav",
            task: "asr",
        },
        services::ASR_MODEL,
        &bodies::asr_body(services::ASR_MODEL, &audio, "en"),
    )
    .expect("the task run answers");

    let rows = std::fs::read_to_string(tree.requests_tsv()).expect("requests.tsv was written");
    let row = rows.lines().last().expect("one row");
    let fields: Vec<&str> = row.split('\t').collect();
    assert_eq!(
        fields[4], "audio",
        "the service column names audio.cpp: {row}"
    );
    assert_eq!(
        fields[5],
        services::ASR_MODEL,
        "the model column says which model: {row}"
    );
    assert_eq!(
        fields[2], "Prepare",
        "the step column says who asked: {row}"
    );
    assert_eq!(
        fields[3], "c00.wav",
        "the job column names the chunk: {row}"
    );
    assert_eq!(fields[16], "ok", "the outcome is recorded: {row}");
}

/// A shipped default the server does not serve comes back with §1's install hint, and the door pays
/// for one extra model-list read to be able to say what the server does serve.
#[test]
fn sec_02_services_1_the_four_servers_s2_a_missing_shipped_model_carries_its_install_hint() {
    let dirs = Dirs::new("s2");
    // The catalogue serves an ASR but NOT the diarization default, so the diarizer's ask is missing.
    let fake = server_refusing(404, r#"{"error":"model not found"}"#);
    let url = fake.url();
    dirs.point_audio_at(&url);
    let audio = ServerPath::from_upload("/uploads/lecture.wav").expect("absolute");

    let err = dial_here(
        &dirs,
        Ask {
            step: "Prepare",
            job: "lecture.wav",
            task: "diarize",
        },
        services::DIAR_MODEL,
        &bodies::diar_body(services::DIAR_MODEL, &audio),
    )
    .expect_err("a server without the model refuses the ask");

    assert!(
        err.contains("sortformer_diar_4spk_v1_q8_0"),
        "the shipped default names its package: {err}"
    );
    assert!(
        err.contains("docker compose exec audio python3 tools/model_manager_v2.py install"),
        "the hint is §1's own wording: {err}"
    );
    assert!(
        err.contains("--models-root models"),
        "the hint ends as §1 spells it: {err}"
    );
    assert!(
        err.contains("add it on that server"),
        "the refusal says what to do about it: {err}"
    );
}

/// A hand-picked id gets no install hint: for an id this build does not ship, the weights would be a
/// guess, and a wrong install line is worse than none (§1).
#[test]
fn sec_02_services_1_the_four_servers_s2_a_hand_picked_model_is_named_without_a_hint() {
    let dirs = Dirs::new("s2b");
    let fake = server_refusing(404, r#"{"error":"model not found"}"#);
    let url = fake.url();
    dirs.point_audio_at(&url);
    let audio = ServerPath::from_upload("/uploads/lecture.wav").expect("absolute");

    let err = dial_here(
        &dirs,
        Ask {
            step: "Prepare",
            job: "lecture.wav",
            task: "diarize",
        },
        "my-own-diarizer",
        &bodies::diar_body("my-own-diarizer", &audio),
    )
    .expect_err("a server without the model refuses the ask");

    assert!(
        err.contains("my-own-diarizer"),
        "the refusal names what was asked for: {err}"
    );
    assert!(
        !err.contains("model_manager_v2.py"),
        "no install guess for a hand-picked id: {err}"
    );
}

/// Any other failure names the model, the status and the server's own sentence, and is not dressed up
/// as a missing model (spec: failure is specific and local).
#[test]
fn sec_02_services_1_the_four_servers_s2_an_ordinary_failure_keeps_the_servers_own_words() {
    let dirs = Dirs::new("s2c");
    let fake = server_refusing(500, "gpu is busy");
    let url = fake.url();
    dirs.point_audio_at(&url);
    let audio = ServerPath::from_upload("/uploads/c00.wav").expect("absolute");

    let err = dial_here(
        &dirs,
        Ask {
            step: "Prepare",
            job: "c00.wav",
            task: "asr",
        },
        services::ASR_MODEL,
        &bodies::asr_body(services::ASR_MODEL, &audio, "en"),
    )
    .expect_err("a 500 is a failure");

    assert!(err.contains("500"), "the status is in the sentence: {err}");
    assert!(
        err.contains("gpu is busy"),
        "so is the server's own reason: {err}"
    );
    assert!(
        err.contains("qwen3-asr"),
        "and which model was dialled: {err}"
    );
    assert!(
        !err.contains("model_manager_v2"),
        "an ordinary failure is not an install hint: {err}"
    );
}

/// §1's install hint reaches a LOG, not only the caller's `Err`: the ▶ Prepare stage turns a failed audio
/// task into its `Drive::Failed` reason and logs that verbatim, so this asserts the sentence carrying the
/// install line is what the door hands over — a fine message a caller threw away would be invisible.
#[test]
fn sec_02_services_1_the_four_servers_s4_a_missing_model_reaches_the_stages_failure_reason() {
    let dirs = Dirs::new("s4");
    // The catalogue serves an ASR but not the diarization default, so the diarizer's ask is missing.
    let fake = server_refusing(404, r#"{"error":"model not found"}"#);
    let url = fake.url();
    dirs.point_audio_at(&url);
    let audio = ServerPath::from_upload("/uploads/lecture.wav").expect("absolute");

    let err = dial_here(
        &dirs,
        Ask {
            step: "Prepare",
            job: "lecture.wav",
            task: "diarize",
        },
        services::DIAR_MODEL,
        &bodies::diar_body(services::DIAR_MODEL, &audio),
    )
    .expect_err("a server without the model refuses the ask");

    assert!(
        err.contains("the weights install with:"),
        "the refusal carries §1's install hint for the run to log: {err}"
    );
    assert!(
        err.contains(services::DIAR_MODEL),
        "it names the model that was missing, which is how a log line says where it failed: {err}"
    );
}

/// §1's bearer rule on the task leg: a key typed in the box becomes `Authorization: Bearer …`, and
/// only a key does (the same rule every leg obeys, proven here on the leg that does the work).
#[test]
fn sec_02_services_1_the_four_servers_s3_a_key_goes_as_a_bearer_and_nothing_else_goes() {
    let dirs = Dirs::new("s3");
    let fake = server_answering(r#"{"text":"hello"}"#, CATALOGUE);
    let url = fake.url();
    let mut conf = Conf::default();
    conf.audio_server = url.clone();
    conf.audio_key = "  sk-audio  ".to_string();
    settings::save(&dirs.paths, &conf).expect("the conf");

    let audio = ServerPath::from_upload("/uploads/c00.wav").expect("absolute");
    dial_here(
        &dirs,
        Ask {
            step: "Prepare",
            job: "c00.wav",
            task: "asr",
        },
        services::ASR_MODEL,
        &bodies::asr_body(services::ASR_MODEL, &audio, "en"),
    )
    .expect("the task run answers");

    let last = wait_for_recorded(&fake, "/v1/tasks/run", services::ASR_MODEL);
    assert_eq!(
        last.header("authorization")
            .map(|value| value.to_ascii_lowercase()),
        Some("bearer sk-audio".to_string()),
        "the key is trimmed into a bearer"
    );
}

/// The upload that must precede every task: raw body, the name in `X-Audiocpp-Filename`, and the
/// path the server answers with — which is the only path a task may name.
#[test]
fn sec_02_services_1_the_four_servers_s1_an_upload_carries_the_bytes_and_its_name() {
    let dirs = Dirs::new("s1d");
    let fake = server_answering(r#"{"path":"/uploads/c00.wav"}"#, CATALOGUE);
    let url = fake.url();
    dirs.point_audio_at(&url);

    let path = audio_task::upload_bytes(&None, &dirs.paths, "c00.wav", b"fake wav bytes")
        .expect("the upload lands");
    assert_eq!(path.as_str(), "/uploads/c00.wav");

    let upload = wait_for_recorded(&fake, "/v1/ui/upload", "fake wav bytes");

    assert!(
        upload.line().starts_with("POST "),
        "the upload is a POST: {}",
        upload.line()
    );
    assert_eq!(
        upload.header("x-audiocpp-filename"),
        Some("c00.wav"),
        "the name rides the header §1 names"
    );
    assert_eq!(
        upload.body, "fake wav bytes",
        "the body is the raw file, not a multipart envelope"
    );
}

/// A server that refuses uploads answers with the fix rather than the status (§1's management-API
/// rule), on this door as on the narrate one.
#[test]
fn sec_02_services_1_the_four_servers_s1_an_upload_refusal_names_the_start_up_flag() {
    let dirs = Dirs::new("s1e");
    let fake = server_refusing(403, "uploads need /models mounted");
    let url = fake.url();
    dirs.point_audio_at(&url);

    let err = audio_task::upload_bytes(&None, &dirs.paths, "c00.wav", b"x")
        .expect_err("a 403 is a refusal");
    assert!(
        err.contains("--ui-management"),
        "the refusal says what to change: {err}"
    );
}

/// §1's diarization reply as audio.cpp's nemotron diarizer sends it, verbatim from a 7-news run: the list is
/// `speaker_turns` and each voice is named `speaker_N`. The first rewrite knew neither and failed Prepare with
/// "no speaker turns in it" on this very answer.
#[test]
fn sec_02_services_1_the_four_servers_s1_the_nemotron_diarizer_reply_reads() {
    let body = r#"{"speaker_turns":[{"confidence":0.997357,"end_sample":89280,"speaker_id":"speaker_0","start_sample":16640},{"confidence":0.984807,"end_sample":112160,"speaker_id":"speaker_0","start_sample":92640},{"confidence":0.998721,"end_sample":244320,"speaker_id":"speaker_0","start_sample":119360},{"confidence":0.992313,"end_sample":334080,"speaker_id":"speaker_1","start_sample":249760}],"timing":{"wall_ms":209.647}}"#;
    let turns =
        audio_task::diar_answer(&serde_json::from_str::<serde_json::Value>(body).expect("JSON"))
            .expect("the turns read");
    let read: Vec<(u64, u64, u32)> = turns
        .iter()
        .map(|turn| (turn.start_sample, turn.end_sample, turn.speaker_id))
        .collect();
    assert_eq!(
        read,
        [
            (16640, 89280, 0),
            (92640, 112160, 0),
            (119360, 244320, 0),
            (249760, 334080, 1)
        ],
        "speaker_N is voice N, so the transcript says SPEAKER_00 and SPEAKER_01"
    );
}

/// The same diarizer on 2.5 s of silence, verbatim from the live server (08-dex, 2026-10-28): no list at all,
/// only its timing. That is nobody speaking, not a failure; the first rewrite failed Prepare on it with "no
/// speaker turns in it". A reply with neither a list nor a timing is still refused.
#[test]
fn sec_02_services_1_the_four_servers_s1_the_nemotron_diarizer_silence_reads_as_nobody() {
    let silence = r#"{"timing":{"wall_ms":15.6535}}"#;
    let turns =
        audio_task::diar_answer(&serde_json::from_str::<serde_json::Value>(silence).expect("JSON"))
            .expect("silence is an answer");
    assert!(turns.is_empty(), "nobody spoke: {turns:?}");

    let refusal = r#"{"detail":"no turns here"}"#;
    let err =
        audio_task::diar_answer(&serde_json::from_str::<serde_json::Value>(refusal).expect("JSON"))
            .expect_err("a reply with nothing finished in it");
    assert!(err.contains("no speaker turns in it"), "{err}");
}
