use std::time::{Duration, Instant};

use crate::checks;
use crate::services::{self, Endpoint, Kind, Server};
use crate::settings::Conf;
use crate::subprocess;

const SUBPROCESS_WAIT: Duration = Duration::from_secs(60);

pub type Ask<'a> = dyn Fn(&str, Option<u64>) -> Result<String, String> + 'a;

/// ONE completion at [`crate::model_list::probes`]' first entry (`max_tokens` 16, thinking off, 60 s), timed.
pub fn llm_row(conf: &Conf, ask: &Ask<'_>) -> Result<String, String> {
    let model = conf.model.trim();
    if model.is_empty() {
        return Err(
            "no model id -- the box is empty, so there is nothing to ask. Use \"Fetch models\" \
                    to pick one this server lists"
                .to_string(),
        );
    }
    let probe = crate::model_list::probes()[0];
    let body = checks::llm_test_body(model).to_string();
    let began = Instant::now();
    let reply = ask(&body, Some(probe.seconds))?;
    let seconds = elapsed_seconds(began);
    let content = crate::llm_request::reply_from("application/json", &reply)
        .map(|reply| reply.content)
        .unwrap_or_default();
    // An empty answer is a failure, not a green tick beside an empty quote (F0.13).
    crate::model_list::probe_passes(&probe, &content)?;
    Ok(checks::llm_verdict(model, seconds, &content))
}

fn elapsed_seconds(began: Instant) -> f64 {
    u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX) as f64 / 1000.0
}

/// The 48 px red square at [`crate::model_list::probes`]' second entry; passes only when the reply says "red".
pub fn vision_row(conf: &Conf, ask: &Ask<'_>) -> Result<String, String> {
    let model = conf.model.trim();
    if model.is_empty() {
        return Err("no model id -- the vision test asks the model in the Model box".to_string());
    }
    let probe = crate::model_list::probes()[1];
    let mut body = checks::llm_test_body(model);
    // Drop the text probe's cap: `Probe.max_tokens` is `None` here (§5).
    if let Some(cap) = probe.max_tokens {
        body["max_tokens"] = serde_json::json!(cap);
    } else if let Some(map) = body.as_object_mut() {
        map.remove("max_tokens");
    }
    body["messages"] = serde_json::json!([{
        "role": "user",
        "content": [
            { "type": "text", "text": "What colour is this image? Answer with the colour alone." },
            { "type": "image_url", "image_url": { "url": checks::vision_probe_url() } },
        ],
    }]);
    let reply = ask(&body.to_string(), Some(probe.seconds))?;
    let content = crate::llm_request::reply_from("application/json", &reply)
        .map(|reply| reply.content)
        .unwrap_or_default();
    checks::vision_verdict(&content)
}

pub fn audio_model_row(
    models: &[services::AudioModel],
    typed_id: &str,
    task: &str,
    step: &str,
) -> Result<String, String> {
    let wanted = typed_id.trim();
    if wanted.is_empty() {
        return Err(format!(
            "no id in the box -- the server lists: {}",
            catalogue_ids(models)
        ));
    }
    checks::model_verdict(models, wanted, services::Need { task, step })
}

pub fn aligner_row(models: &[services::AudioModel], configured: &str) -> Result<String, String> {
    checks::aligner_verdict(configured, models)
}

pub fn ffmpeg_row(typed: &str) -> Result<String, String> {
    let named = if typed.trim().is_empty() {
        crate::run_stages::FFMPEG
    } else {
        typed
    };
    let Some(program) = resolve(named) else {
        return checks::ffmpeg_verdict(None, false, "", None, None);
    };
    let shown = program.display().to_string();
    let probe = services::ffprobe_for(&shown, "ffprobe");
    let ffprobe_beside =
        std::path::Path::new(&probe).is_file() || resolve_on_path("ffprobe").is_some();
    let version = run(&shown, &["-version"]).unwrap_or_default();
    // A listing that will not come is `None`, which `ffmpeg_verdict` reports as nothing checked.
    let filters = run(&shown, &["-hide_banner", "-filters"]).ok();
    let encoders = run(&shown, &["-hide_banner", "-encoders"]).ok();
    checks::ffmpeg_verdict(
        Some(&shown),
        ffprobe_beside,
        &version,
        filters.as_deref(),
        encoders.as_deref(),
    )
}

/// `off` passes; else `--version` and a real headless search: a browser that cannot be driven
/// still prints its version.
pub fn firefox_row(typed: &str) -> Result<String, String> {
    if typed.trim().eq_ignore_ascii_case(checks::FIREFOX_OFF) {
        return checks::firefox_verdict(typed, None, None);
    }
    let program =
        crate::web_browser::firefox_path(typed).map_err(|why| format!("will not run: {why}"))?;
    let version = run(&program.display().to_string(), &["--version"])?;
    let search = crate::web_browser::query_for(
        &program.display().to_string(),
        crate::web_browser::ladder_slice(),
    )("naivepost");
    let hits = search.ok().map(|hits| hits.len());
    checks::firefox_verdict(typed, Some(&version), hits)
}

pub fn resolve(typed: &str) -> Option<std::path::PathBuf> {
    let wanted = typed.trim();
    if wanted.is_empty() {
        return None;
    }
    let named = std::path::PathBuf::from(wanted);
    if named.is_file() {
        return Some(named);
    }
    resolve_on_path(wanted)
}

fn resolve_on_path(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var("PATH").ok()?;
    std::env::split_paths(&path).find_map(|dir| {
        let candidate = dir.join(name);
        candidate.is_file().then_some(candidate)
    })
}

/// Spawned piped so a wedged binary is killed at [`SUBPROCESS_WAIT`] rather than waited on forever.
fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let mut child = subprocess::spawn_piped(program, args)
        .map_err(|err| format!("{} failed: {err}", subprocess::shown(program, args)))?;
    let deadline = Instant::now() + SUBPROCESS_WAIT;
    loop {
        match child.try_wait().map_err(|err| err.to_string())? {
            Some(status) => {
                let out = child.wait_with_output().map_err(|err| err.to_string())?;
                let text = String::from_utf8_lossy(&out.stdout).into_owned();
                if status.success() {
                    return Ok(text);
                }
                return Err(subprocess::failure(
                    program,
                    args,
                    &String::from_utf8_lossy(&out.stderr),
                ));
            }
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                return Err(format!(
                    "{} did not answer in {} s",
                    subprocess::shown(program, args),
                    SUBPROCESS_WAIT.as_secs()
                ));
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

fn catalogue_ids(models: &[services::AudioModel]) -> String {
    let mut ids: Vec<&str> = models.iter().map(|model| model.id.as_str()).collect();
    ids.sort();
    ids.join(", ")
}

pub fn llm_endpoint(conf: &Conf, typed: &str) -> Endpoint {
    Endpoint {
        url: services::server_url(typed).unwrap_or_else(services::llm_default),
        key: conf.key.clone(),
    }
}

/// The file's address: §5 puts a model id in this box and the address in the row above.
pub fn audio_endpoint(conf: &Conf) -> Endpoint {
    Endpoint {
        url: services::server_url(&conf.audio_server).unwrap_or_else(services::audio_default),
        key: conf.audio_key.clone(),
    }
}

pub fn probe_tree() -> Option<crate::layout::Tree> {
    crate::layout::Tree::new(crate::startup::open_dir()).ok()
}

pub fn chat_ask(conf: &Conf) -> impl Fn(&str, Option<u64>) -> Result<String, String> + '_ {
    let endpoint = llm_endpoint(conf, &conf.server);
    let model = conf.model.clone();
    move |body: &str, budget: Option<u64>| {
        crate::settings_probe::chat_post(&probe_tree(), &endpoint, &model, body, budget)
    }
}

/// Parsed by the run's own reader, so a row cannot pass a catalogue the run would fail.
pub fn audio_catalogue(conf: &Conf) -> Result<Vec<services::AudioModel>, String> {
    let endpoint = audio_endpoint(conf);
    let body = crate::settings_probe::get(
        &probe_tree(),
        Server::Audio,
        &endpoint,
        Kind::ListModels,
        "models",
        None,
    )?;
    Ok(services::parse_models(&body))
}
