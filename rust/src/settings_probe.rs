//! The Settings dialog's live provider: every row probes the address in its box over HTTP.

use crate::checks::{self, SdProbe};
use crate::services::{self, Endpoint, Kind, Server};
use crate::settings::Conf;
use crate::settings_probe_rows;
use crate::ui::settings::Provider;

pub fn live_over(fallback: Provider) -> Provider {
    std::sync::Arc::new(move |key: &str, typed: &str| match key {
        "llm" | "llm-vision" | "decision" | "tts" | "asr" | "diar" | "sep" | "aligner"
        | "timing" => probe(key, typed),
        "ffmpeg" => settings_probe_rows::ffmpeg_row(typed),
        "firefox" => settings_probe_rows::firefox_row(typed),
        // §9's list job, not the fallback's: Fetch models must put `GET /v1/models` on the wire.
        crate::ui::settings::FETCH_KEY => fetch_models(typed),
        "audio" | "sd" => probe(key, typed),
        "video" => {
            // The key typed in the box, so a new key can be tried before saving.
            let key = current_conf().video_key;
            crate::smooth::test(typed, &key)
        }
        _ => fallback(key, typed),
    })
}

pub fn fetch_models(typed: &str) -> Result<String, String> {
    let endpoint = settings_probe_rows::llm_endpoint(&current_conf(), typed);
    crate::model_list_fetch::models_ask(&endpoint, &crate::web_request_log::session_tree())
}

/// The HTTP rows dial out; the rest say they were never connected ([`crate::ui::settings::no_probe`]).
pub fn live_provider() -> Provider {
    live_over(crate::ui::settings::no_probe())
}

/// (settings key, declared task) per audio.cpp row, from [`checks::AUDIO_ROWS`]; the TTS row is `clon`.
pub const AUDIO_ROW_TASKS: [(&str, &str); 4] = [
    ("tts", "clon"),
    ("asr", "asr"),
    ("diar", "diar"),
    ("sep", "sep"),
];

fn audio_row_pair(key: &str) -> Option<(&'static str, &'static str)> {
    let (_, task) = AUDIO_ROW_TASKS
        .into_iter()
        .find(|(row_key, _)| *row_key == key)?;
    checks::AUDIO_ROWS
        .into_iter()
        .find(|(_, row_task)| *row_task == task)
}

pub fn probe(key: &str, typed: &str) -> Result<String, String> {
    let conf = current_conf();
    // No project open: the probe still runs, its timing just goes unrecorded.
    let tree = crate::layout::Tree::new(crate::startup::open_dir()).ok();

    match key {
        "llm" | "llm-vision" => {
            // The row's own box is a model id, never an address; the Server box names where.
            let mut conf = conf;
            if !typed.trim().is_empty() {
                conf.model = typed.trim().to_string();
            }
            let ask = settings_probe_rows::chat_ask(&conf);
            if key == "llm" {
                let verdict = settings_probe_rows::llm_row(&conf, &ask)?;
                let endpoint = services::llm_endpoint(&conf);
                let health = get(&tree, Server::Llm, &endpoint, Kind::Health, "health", None);
                Ok(
                    match health
                        .ok()
                        .as_deref()
                        .and_then(crate::rows_at_once::slots_in)
                    {
                        Some(slots) => format!("{verdict} \u{b7} {slots} slot(s)"),
                        None => format!("{verdict} \u{b7} no slot count, one request at a time"),
                    },
                )
            } else {
                settings_probe_rows::vision_row(&conf, &ask)
            }
        }
        "decision" => {
            // Empty Decision box: the gate asks the Model box's ([`Conf::decider`]).
            let mut conf = conf;
            conf.decision_model = typed.trim().to_string();
            conf.model = conf.decider();
            let ask = settings_probe_rows::chat_ask(&conf);
            let paths = crate::settings::from_environment();
            crate::text_gate_call::probe(&conf, paths.as_ref(), &ask)
        }
        "tts" | "asr" | "diar" | "sep" => {
            let models = settings_probe_rows::audio_catalogue(&conf)?;
            let (label, task) = audio_row_pair(key).unwrap_or(("the model row", key));
            settings_probe_rows::audio_model_row(&models, typed, task, label)
        }
        "aligner" => {
            let models = settings_probe_rows::audio_catalogue(&conf)?;
            settings_probe_rows::aligner_row(&models, typed)
        }
        "timing" => {
            if crate::retime::is_off(typed) {
                return crate::retime::timing_verdict(typed, &[]);
            }
            let models = settings_probe_rows::audio_catalogue(&conf)?;
            crate::retime::timing_verdict(typed, &models)
        }
        "ffmpeg" => settings_probe_rows::ffmpeg_row(typed),
        "firefox" => settings_probe_rows::firefox_row(typed),
        "audio" => {
            let endpoint = audio_at(&conf, typed);
            // Timed, so "healthy in N ms" (§5) reports what this address took.
            let began = std::time::Instant::now();
            get(
                &tree,
                Server::Audio,
                &endpoint,
                Kind::Health,
                "health",
                None,
            )?;
            let health_ms = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
            let models = services::parse_models(&get(
                &tree,
                Server::Audio,
                &endpoint,
                Kind::ListModels,
                "models",
                None,
            )?);
            Ok(checks::audio_health_verdict(health_ms, &models)?)
        }
        "sd" => {
            let endpoint = image_at(&conf, typed);
            match get(
                &tree,
                Server::Image,
                &endpoint,
                Kind::Capabilities,
                "capabilities",
                None,
            ) {
                Ok(body) => checks::sd_verdict(Ok(&checks::sd_caps(&body)?)),
                Err(_) => {
                    // Tell the two failures apart: an OpenAI-shaped tenant answers /v1/models but not the sdcpp API.
                    let openai_only = get(
                        &tree,
                        Server::Image,
                        &endpoint,
                        Kind::ListModels,
                        "models",
                        None,
                    )
                    .is_ok();
                    let probe = if openai_only {
                        SdProbe::OpenAiOnly
                    } else {
                        SdProbe::Unreachable
                    };
                    Err(checks::sd_verdict(Err(probe)).unwrap_err())
                }
            }
        }
        other => Err(format!(
            "no live probe for {other:?} -- that row is not an HTTP service"
        )),
    }
}

pub fn get(
    tree: &Option<crate::layout::Tree>,
    server: Server,
    endpoint: &Endpoint,
    kind: Kind,
    model: &str,
    body: Option<&str>,
) -> Result<String, String> {
    let base = crate::server_leg::base_row(server, model, kind.method(), "", "settings", "");
    let cancelled = crate::cancel_leg::cancel_check_now();
    // A budget only bites when nothing else bounds the call: `call` carries no per-call ceiling.
    let reply = match tree {
        Some(tree) => {
            crate::server_leg::call(tree, &base, server, endpoint, kind, None, body, &cancelled).1
        }
        None => {
            crate::server_leg::send_budget(server, endpoint, kind, None, body, None, &cancelled)
        }
    }?;
    if !reply.ok() {
        return Err(format!("{} answered {}", kind.path(None), reply.status));
    }
    Ok(reply.body)
}

pub fn chat_post(
    tree: &Option<crate::layout::Tree>,
    endpoint: &Endpoint,
    model: &str,
    body: &str,
    budget: Option<u64>,
) -> Result<String, String> {
    // F0.13's probes carry a ceiling (§9) only the socket can enforce; §1 leaves chat calls unbounded.
    let budget = budget.map(std::time::Duration::from_secs);
    ask_job(
        tree,
        Server::Llm,
        endpoint,
        Kind::Chat,
        None,
        model,
        Some(body),
        budget,
    )
}

/// [`ask_job`] with the sd.cpp job id a poll or cancel acts on; settings probes pass none today.
#[allow(clippy::too_many_arguments)] // one leg's whole request; a struct would only rename it
fn ask_job(
    tree: &Option<crate::layout::Tree>,
    server: Server,
    endpoint: &Endpoint,
    kind: Kind,
    job: Option<&str>,
    model: &str,
    body: Option<&str>,
    budget: Option<std::time::Duration>,
) -> Result<String, String> {
    let base = crate::server_leg::base_row(server, model, kind.method(), "", "settings", "");
    let cancelled = crate::cancel_leg::cancel_check_now();
    let reply = match tree {
        Some(tree) => {
            crate::server_leg::call(tree, &base, server, endpoint, kind, job, body, &cancelled).1
        }
        None => {
            crate::server_leg::send_budget(server, endpoint, kind, job, body, budget, &cancelled)
        }
    };
    let reply = reply?;
    // A non-2xx is the server's refusal in its own words, not an empty reply.
    if !reply.ok() {
        let said: String = reply.body.trim().chars().take(300).collect();
        return Err(format!("{model} answered {}: {said}", reply.status));
    }
    Ok(reply.body)
}

/// End-of-run housekeeping: unload every audio model, quietly, off-thread, best-effort.
pub fn fire_unload(kind: Kind) {
    if kind != Kind::UnloadAll {
        return;
    }
    // Spawning is the hand-off (F0.5 S4): the ended run does not wait on a server.
    let handle = std::thread::spawn(|| {
        // ⏹ while it waits means nothing more from the servers (F0.3 S3).
        if crate::cancel_leg::cancelled() {
            return;
        }
        crate::cancel_leg::leg_started();
        let conf = current_conf();
        let endpoint = Endpoint {
            url: services::server_url(&conf.audio_server).unwrap_or_else(services::audio_default),
            key: conf.audio_key.clone(),
        };
        let tree = crate::layout::Tree::new(crate::startup::open_dir()).ok();
        let _ = get(
            &tree,
            Server::Audio,
            &endpoint,
            Kind::UnloadAll,
            "unload",
            None,
        );
        crate::cancel_leg::leg_finished();
    });
    *UNLOADING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handle);
}

static UNLOADING: std::sync::Mutex<Option<std::thread::JoinHandle<()>>> =
    std::sync::Mutex::new(None);

pub fn drain_unload(budget: std::time::Duration) -> crate::cancel_leg::StoppedLegs {
    let stopped = crate::cancel_leg::await_stop(budget);
    // Released either way: joining here would bring back the 20 s wait §1 removed.
    UNLOADING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    crate::cancel_leg::StoppedLegs {
        waited: stopped.waited,
        legs: crate::cancel_leg::legs_outstanding(),
    }
}

thread_local! {
    static TYPED: std::cell::RefCell<Option<Conf>> = const { std::cell::RefCell::new(None) };
}

pub fn with_typed<T>(typed: Conf, probe: impl FnOnce() -> T) -> T {
    let before = TYPED.with(|slot| slot.replace(Some(typed)));
    let answer = probe();
    TYPED.with(|slot| *slot.borrow_mut() = before);
    answer
}

/// The typed boxes while a probe asks, else the file as on disk now, so a change lands on the next call (§1).
fn current_conf() -> Conf {
    if let Some(typed) = TYPED.with(|slot| slot.borrow().clone()) {
        return typed;
    }
    crate::settings::from_environment()
        .and_then(|paths| crate::settings::read(&paths).ok())
        .unwrap_or_default()
}

fn audio_at(conf: &Conf, typed: &str) -> Endpoint {
    Endpoint {
        url: services::server_url(typed).unwrap_or_else(services::audio_default),
        key: conf.audio_key.clone(),
    }
}

fn image_at(conf: &Conf, typed: &str) -> Endpoint {
    Endpoint {
        url: services::server_url(typed).unwrap_or_else(services::image_default),
        key: conf.sd_key.clone(),
    }
}
