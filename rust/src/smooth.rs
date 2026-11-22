//! 04 F1.17 (new): choppy video made smooth. A recording whose visible freezes can be filled in ([`crate::holds`]) is sent
//! to the frame-interpolation service named under Settings · Video; the service takes the repeated frames out
//! and fills the holes with RIFE, and the result's pictures replace the ones in the project's copy of the
//! recording. Its sound, its length and its name stay, so nothing made from it has to be made again.
//!
//! The service is the one at `llm/deblur` (job API): `POST api/jobs` `{name,size,mode:"rife",settings:{fps}}`,
//! `PUT api/jobs/<id>/upload?offset=N` in slices, `GET api/jobs/<id>` until `state` is `done`,
//! `GET api/jobs/<id>/download`, `DELETE api/jobs/<id>`.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::layout::Tree;
use crate::run_stages::{Stage, Task};
use crate::{settings, subprocess};

pub const SMOOTH_TASK: &str = "naivepost:smooth";
/// How much of a file goes up in one request (the service's own page sends 16 MiB).
pub const UPLOAD_SLICE: u64 = 16 << 20;
/// How often the job is asked how far it is.
pub const POLL: Duration = Duration::from_secs(5);
/// Where a recording is kept as it was before its pictures were replaced, inside `sources/`.
pub const BEFORE_DIR: &str = ".before-smooth";
/// Beside a recording's frames: the size and time of the file that was smoothed, so it is not sent again.
pub const DONE_MARKER: &str = ".smoothed";

/// The stage: one row per footage recording, planned only when a video server is set. A row whose recording
/// smoothing cannot help does nothing and says nothing.
pub fn stage(project: &crate::project::Project) -> Stage {
    let server_set = settings::from_environment()
        .and_then(|paths| settings::read(&paths).ok())
        .is_some_and(|conf| !conf.video_server.trim().is_empty());
    let tasks = if server_set {
        project
            .sources
            .iter()
            .filter(|source| source.footage && !source.clip)
            .map(|source| Task {
                label: format!("smoothing {}", crate::audio_task::source_lane(&source.path)),
                program: SMOOTH_TASK.to_string(),
                args: vec![source.path.clone()],
                already_done: false,
                session: None,
            })
            .collect()
    } else {
        Vec::new()
    };
    Stage {
        track: crate::runqueue::TRACK_FRAMES,
        name: "smooth",
        phase: 2,
        of: 2,
        kind: "recording",
        tasks,
    }
}

/// What the service says of a job.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Job {
    pub id: String,
    /// What the service took the job as: `rife` from a frame-interpolation service, nothing (or another word) from one
    /// that does something else with the pictures ([`not_interpolation`]).
    pub mode: String,
    pub state: String,
    pub received: u64,
    pub done: u64,
    pub total: u64,
    pub error: String,
    pub last: String,
}

/// `None` unless the body names the job and its state: every later call is addressed by the id, so a job without
/// one could only be polled at `api/jobs//`.
pub fn parse_job(body: &str) -> Option<Job> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let text = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let number = |key: &str| value.get(key).and_then(|v| v.as_u64()).unwrap_or(0);
    let id = text("id");
    if id.is_empty() {
        return None;
    }
    Some(Job {
        id,
        mode: text("mode"),
        state: value.get("state")?.as_str()?.to_string(),
        received: number("received"),
        done: number("done"),
        total: number("total"),
        error: text("error"),
        last: text("last"),
    })
}

/// S4: a job the service did not take as `rife` is not this stage's: the server at the address does something else
/// with pictures. 2026-11-20: the address of 11-scaling's server had become a deblur-only service ("Deblur a video"),
/// which took the job with no mode and ran its generative LTX workflow over it; had its ComfyUI not been missing a
/// node, the lecture's pictures would have been replaced by a deblur made for another video's prompt.
pub fn not_interpolation(lane: &str, base: &str, job: &Job) -> Option<String> {
    if job.mode == "rife" {
        return None;
    }
    let took = match job.mode.as_str() {
        "" => "a job with no mode".to_string(),
        other => format!("a \"{other}\" job"),
    };
    Some(format!(
        "{lane}: the video server at {base} does not smooth video -- it took the job as {took}, not \"rife\", \
         so nothing was sent; point Settings \u{b7} Video at a frame-interpolation server, or clear it to skip smoothing"
    ))
}

/// The body that opens a job: the whole video, on its own frame rate, repeated frames filled (the service's
/// default, said outright so a change of that default changes nothing here).
pub fn job_request(name: &str, size: u64, fps: f64) -> String {
    serde_json::json!({
        "name": name,
        "size": size,
        "mode": "rife",
        "settings": { "fps": fps, "start": 0, "end": "" },
    })
    .to_string()
}

/// A stream's frame rate out of ffprobe's "60/1" or "30000/1001".
pub fn frame_rate(text: &str) -> Option<f64> {
    let text = text.trim();
    let (up, down) = text.split_once('/').unwrap_or((text, "1"));
    let (up, down) = (up.parse::<f64>().ok()?, down.parse::<f64>().ok()?);
    (down > 0.0 && up > 0.0).then(|| (up / down * 1000.0).round() / 1000.0)
}

/// How far a running job is, for the status line: the frames it counts in its last line when it has one.
pub fn progress_words(job: &Job) -> String {
    let counted = job.last.split(',').next().unwrap_or("").trim();
    if job.state == "running" && counted.contains(" frames") {
        counted.to_string()
    } else {
        job.state.clone()
    }
}

/// How far through its frames a running job says it is, 0..1.
pub fn progress_fraction(job: &Job) -> f64 {
    let counted = job.last.split_whitespace().next().unwrap_or("");
    match counted.split_once('/') {
        Some((done, total)) => match (done.parse::<f64>(), total.parse::<f64>()) {
            (Ok(done), Ok(total)) if total > 0.0 => (done / total).clamp(0.0, 1.0),
            _ => 0.0,
        },
        None => 0.0,
    }
}

/// ffmpeg's arguments that put the smoothed pictures under the recording's own sound: the result's video, every
/// other stream of the original, nothing encoded again, cut to the original's length.
pub fn mux_args(result: &Path, original: &Path, out: &Path, seconds: f64) -> Vec<String> {
    vec![
        "-y".into(),
        "-i".into(),
        result.display().to_string(),
        "-i".into(),
        original.display().to_string(),
        "-map".into(),
        "0:v:0".into(),
        "-map".into(),
        "1:a?".into(),
        "-map".into(),
        "1:s?".into(),
        "-c".into(),
        "copy".into(),
        "-t".into(),
        format!("{seconds:.3}"),
        out.display().to_string(),
    ]
}

/// ffmpeg's arguments for what is sent: the recording's picture alone, not encoded again, in an MP4 (whose
/// length is its pictures' length).
pub fn picture_only_args(original: &Path, out: &Path) -> Vec<String> {
    vec![
        "-y".into(),
        "-i".into(),
        original.display().to_string(),
        "-map".into(),
        "0:v:0".into(),
        "-an".into(),
        "-c".into(),
        "copy".into(),
        out.display().to_string(),
    ]
}

/// What is said when a recording was smoothed.
pub fn done_log(lane: &str, freezes_before: usize, freezes_after: usize) -> String {
    format!(">>> [{lane}] smoothed: {freezes_before} visible freeze(s) before, {freezes_after} now")
}

fn marker_text(path: &Path) -> String {
    let meta = std::fs::metadata(path).ok();
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let time = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{size}|{time}")
}

struct Service {
    base: String,
    key: String,
}

impl Service {
    fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base.trim_end_matches('/'), path)
    }

    fn call(&self, method: &str, path: &str, body: Option<&[u8]>) -> Result<String, String> {
        let url = self.url(path);
        let config = |builder: ureq::RequestBuilder<ureq::typestate::WithBody>| {
            builder
                .config()
                .timeout_connect(Some(crate::server_leg::CONNECT_TIMEOUT))
                .http_status_as_error(false)
                .build()
        };
        let mut request = match method {
            "PUT" => config(ureq::put(&url)),
            "POST" => config(ureq::post(&url)),
            "DELETE" => config(ureq::delete(&url).force_send_body()),
            _ => config(ureq::get(&url).force_send_body()),
        };
        if let Some(bearer) = crate::services::authorization(&self.key) {
            request = request.header("Authorization", bearer);
        }
        let response = match body {
            Some(bytes) => request.send(bytes),
            None => request.send_empty(),
        }
        .map_err(|why| {
            format!(
                "the video server at {} is not reachable -- {why}",
                self.base
            )
        })?;
        let status = response.status().as_u16();
        let text = response
            .into_body()
            .read_to_string()
            .map_err(|why| format!("{url}: {why}"))?;
        // 409 is the service's "already that far" on an upload: its body still says where it stands.
        if status >= 400 && status != 409 {
            return Err(format!(
                "the video server at {} answered {status}: {}",
                self.base,
                text.trim()
            ));
        }
        Ok(text)
    }

    fn job(&self, method: &str, path: &str, body: Option<&[u8]>) -> Result<Job, String> {
        let text = self.call(method, path, body)?;
        parse_job(&text).ok_or_else(|| {
            format!(
                "the video server at {} answered no job: {}",
                self.base,
                text.trim()
            )
        })
    }

    fn download(&self, id: &str, to: &Path) -> Result<(), String> {
        let url = self.url(&format!("api/jobs/{id}/download"));
        let mut request = ureq::get(&url)
            .config()
            .timeout_connect(Some(crate::server_leg::CONNECT_TIMEOUT))
            .http_status_as_error(false)
            .build();
        if let Some(bearer) = crate::services::authorization(&self.key) {
            request = request.header("Authorization", bearer);
        }
        let response = request.call().map_err(|why| format!("{url}: {why}"))?;
        if response.status().as_u16() >= 400 {
            return Err(format!(
                "{url}: the video server answered {}",
                response.status().as_u16()
            ));
        }
        let mut reader = response.into_body().into_reader();
        let mut file =
            std::fs::File::create(to).map_err(|why| format!("{}: {why}", to.display()))?;
        let mut chunk = vec![0u8; 1 << 20];
        loop {
            let read = reader
                .read(&mut chunk)
                .map_err(|why| format!("{url}: {why}"))?;
            if read == 0 {
                return Ok(());
            }
            file.write_all(&chunk[..read])
                .map_err(|why| format!("{}: {why}", to.display()))?;
        }
    }
}

/// The Settings test: is the service there, and does it speak the job API?
pub fn test(server: &str, key: &str) -> Result<String, String> {
    let service = Service {
        base: server.trim().to_string(),
        key: key.to_string(),
    };
    if service.base.is_empty() {
        return Err("no video server set".to_string());
    }
    let text = service.call("GET", "api/state", None)?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        format!(
            "{} did not answer as the frame-interpolation service does",
            service.base
        )
    })?;
    let jobs = value.get("jobs").and_then(|v| v.as_array()).map(Vec::len);
    let problems: Vec<String> = value
        .get("problems")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    match (jobs, problems.is_empty()) {
        (Some(jobs), true) => Ok(format!(
            "the frame-interpolation service answers, {jobs} job(s) on it"
        )),
        (Some(_), false) => Err(format!("the service reports: {}", problems.join("; "))),
        (None, _) => Err(format!(
            "{} did not answer as the frame-interpolation service does",
            service.base
        )),
    }
}

/// One recording: nothing unless its freezes can be filled in and it was not smoothed as it stands; else up, wait, down, and its
/// pictures replaced. `reached` is told how far the job is (0..1 and the words for the status line).
pub fn run_task(
    task: &Task,
    log: &mut impl FnMut(&str),
    reached: &mut dyn FnMut(f64, &str),
) -> Result<(), String> {
    let paths = settings::from_environment()
        .ok_or("nowhere to keep the settings -- neither XDG_CONFIG_HOME nor HOME is set")?;
    let conf = settings::read(&paths).unwrap_or_default();
    if conf.video_server.trim().is_empty() {
        return Ok(());
    }
    let session = crate::startup::open_dir();
    let tree =
        Tree::new(&session).map_err(|_| format!("{}: not a project folder", session.display()))?;
    let source = task
        .args
        .first()
        .cloned()
        .ok_or("the smooth row names no source")?;
    smooth_source(&tree, &conf, &source, log, reached)
}

/// [`run_task`] once the settings and the project are read: one recording, `source` as the project names it.
pub fn smooth_source(
    tree: &Tree,
    conf: &settings::Conf,
    source: &str,
    log: &mut impl FnMut(&str),
    reached: &mut dyn FnMut(f64, &str),
) -> Result<(), String> {
    let service = Service {
        base: conf.video_server.trim().to_string(),
        key: conf.video_key.clone(),
    };
    if service.base.is_empty() {
        return Ok(());
    }
    let lane = crate::audio_task::source_lane(source);
    let path = crate::layout::resolve(tree.dir(), tree.dir(), source);
    if !path.exists() {
        return Err(format!(
            "{lane}: no video to smooth -- {} is not there",
            path.display()
        ));
    }
    // Only a copy inside the project is ever written over.
    if !path.starts_with(tree.dir()) {
        return Ok(());
    }
    let ffmpeg = crate::separate_media::program(&conf.ffmpeg);
    let seconds = crate::run_stages::probe_duration(&conf.ffmpeg, &path, log)?;
    let holds = crate::frames_run::scan_holds(tree, &ffmpeg, &lane, &path, seconds, &mut |_| {})?;
    if !crate::holds::worth_smoothing(&holds, seconds) {
        return Ok(());
    }
    let marker = tree.frames_dir(&lane).join(DONE_MARKER);
    if std::fs::read_to_string(&marker).is_ok_and(|was| was.trim() == marker_text(&path)) {
        return Ok(());
    }
    let cancelled = crate::cancel_leg::cancel_check_now();

    // Its own frame rate, so the result has a picture for every picture the recording has.
    let ffprobe = crate::services::ffprobe_for(&conf.ffmpeg, "ffprobe");
    let shown = path.display().to_string();
    let rate = subprocess::run(
        &ffprobe,
        &[
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=r_frame_rate",
            "-of",
            "default=nw=1:nk=1",
            &shown,
        ],
        |_| {},
    )?;
    let fps = frame_rate(&rate).ok_or_else(|| format!("{lane}: ffprobe answered no frame rate"))?;

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // What goes up is the picture alone, in an MP4: the service counts the frames it owes from the file's
    // length, and a recording whose sound outlasts its picture by a few frames (every OBS recording here)
    // failed its last check ("the joined video is not 1343 frames from time 0 (… 1340)"). The sound is not
    // the service's business anyway: the recording's own is put back under the result.
    reached(0.0, "sending");
    let upload = path.with_extension("smooth.upload.part.mp4");
    let plan = picture_only_args(&path, &upload);
    let owned: Vec<&str> = plan.iter().map(String::as_str).collect();
    // Every way out after this leaves no `.part` behind and no job on the service (first rewrite: a failed encode,
    // poll, download or mux left its part file, and the job stood on the server).
    if let Err(why) = subprocess::run(&ffmpeg, &owned, |_| {}) {
        let _ = std::fs::remove_file(&upload);
        return Err(why);
    }
    let size = match std::fs::metadata(&upload) {
        Ok(meta) => meta.len(),
        Err(why) => {
            let _ = std::fs::remove_file(&upload);
            return Err(format!("{}: {why}", upload.display()));
        }
    };
    let opened = service.job(
        "POST",
        "api/jobs",
        Some(job_request(&name, size, fps).as_bytes()),
    );
    let mut job = match opened {
        Ok(job) => job,
        Err(why) => {
            let _ = std::fs::remove_file(&upload);
            return Err(why);
        }
    };
    let id = job.id.clone();
    let abandon = |service: &Service| {
        let _ = service.call("POST", &format!("api/jobs/{id}/cancel"), None);
        let _ = service.call("DELETE", &format!("api/jobs/{id}"), None);
    };
    // Before a byte goes up: whatever else the service would do with the pictures, they are not to replace these.
    if let Some(why) = not_interpolation(&lane, &service.base, &job) {
        abandon(&service);
        let _ = std::fs::remove_file(&upload);
        return Err(why);
    }

    let sent = (|| -> Result<(), String> {
        let mut file =
            std::fs::File::open(&upload).map_err(|why| format!("{}: {why}", upload.display()))?;
        let mut at = job.received;
        while at < size && job.state == "uploading" {
            if cancelled() {
                return Err("stopped".to_string());
            }
            let take = UPLOAD_SLICE.min(size - at) as usize;
            let mut slice = vec![0u8; take];
            file.seek(SeekFrom::Start(at))
                .map_err(|why| format!("{}: {why}", upload.display()))?;
            file.read_exact(&mut slice)
                .map_err(|why| format!("{}: {why}", upload.display()))?;
            job = service.job(
                "PUT",
                &format!("api/jobs/{id}/upload?offset={at}"),
                Some(&slice),
            )?;
            at = job.received.max(at + take as u64).min(size);
            reached(0.05 * at as f64 / size as f64, "sending");
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&upload);
    if let Err(why) = sent {
        abandon(&service);
        return Err(why);
    }

    loop {
        job = match service.job("GET", &format!("api/jobs/{id}"), None) {
            Ok(job) => job,
            Err(why) => {
                abandon(&service);
                return Err(why);
            }
        };
        match job.state.as_str() {
            "done" => break,
            "failed" | "cancelled" => {
                let why = if job.error.is_empty() {
                    job.last.clone()
                } else {
                    job.error.clone()
                };
                let _ = service.call("DELETE", &format!("api/jobs/{id}"), None);
                return Err(format!(
                    "{lane}: the video server could not smooth it -- {why}"
                ));
            }
            _ => {}
        }
        reached(0.05 + 0.9 * progress_fraction(&job), &progress_words(&job));
        if cancelled() {
            abandon(&service);
            return Err("stopped".to_string());
        }
        std::thread::sleep(POLL);
    }

    reached(0.96, "fetching");
    let result = path.with_extension("smooth.part.mp4");
    let muxed = path.with_extension(format!(
        "smooth.part.{}",
        path.extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_else(|| "mkv".into())
    ));
    let fetched = service.download(&id, &result);
    let _ = service.call("DELETE", &format!("api/jobs/{id}"), None);
    if let Err(why) = fetched {
        let _ = std::fs::remove_file(&result);
        return Err(why);
    }
    let plan = mux_args(&result, &path, &muxed, seconds);
    let owned: Vec<&str> = plan.iter().map(String::as_str).collect();
    let made = subprocess::run(&ffmpeg, &owned, |_| {});
    let _ = std::fs::remove_file(&result);
    if let Err(why) = made {
        let _ = std::fs::remove_file(&muxed);
        return Err(why);
    }

    // The recording as it was is kept, once; the smoothed one takes its name and its time.
    let before_dir = path
        .parent()
        .map(|dir| dir.join(BEFORE_DIR))
        .unwrap_or_else(|| PathBuf::from(BEFORE_DIR));
    let kept = before_dir.join(&name);
    let stamped = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let swapped = (|| -> Result<(), String> {
        std::fs::create_dir_all(&before_dir)
            .map_err(|why| format!("{}: {why}", before_dir.display()))?;
        if kept.exists() {
            std::fs::remove_file(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        } else {
            std::fs::rename(&path, &kept).map_err(|why| format!("{}: {why}", kept.display()))?;
        }
        std::fs::rename(&muxed, &path).map_err(|why| format!("{}: {why}", path.display()))
    })();
    if let Err(why) = swapped {
        // The recording is never left missing: the copy kept aside comes back under its name.
        if !path.exists() && kept.exists() {
            let _ = std::fs::copy(&kept, &path);
        }
        let _ = std::fs::remove_file(&muxed);
        return Err(why);
    }
    if let Some(time) = stamped {
        if let Ok(file) = std::fs::File::options().write(true).open(&path) {
            let _ = file.set_modified(time);
        }
    }
    // The sound's curve is kept under the file's size and time, and the size is new: without this the Cut page
    // finds no curve for a smoothed recording.
    crate::wave_build::ensure(tree, &lane, &path, &mut |_| {})?;
    let _ = std::fs::remove_file(tree.frames_dir(&lane).join(crate::frames_run::HOLDS_FILE));
    let after = crate::frames_run::scan_holds(tree, &ffmpeg, &lane, &path, seconds, &mut |_| {})?;
    std::fs::write(&marker, marker_text(&path))
        .map_err(|why| format!("{}: {why}", marker.display()))?;
    log(&done_log(&lane, holds.len(), after.len()));
    Ok(())
}
