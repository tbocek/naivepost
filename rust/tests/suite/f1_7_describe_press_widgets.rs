//! F1.7 Describe (§04-prepare) through a real ▶ press, read back from `events.tsv`, `state.txt` and `.llmframes/`.
//! Frames are planted with F1.6's marker, so only describe's scaling and asking remain in the walk.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::common;
use adw::prelude::*;
use common::footage;
use naivepost::clock::frame_name;
use naivepost::describe::FRAMES_PER_REQ;
use naivepost::layout::Tree;
use naivepost::project::Project;
use naivepost::settings::{self, Conf, Paths};
use naivepost::ui;

const LANE: &str = "lecture";
static RAN_FILES: AtomicBool = AtomicBool::new(false);
static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A root with `<root>/session.naivepost/` and cwd pinned to it: the ▶ handler resolves the project from cwd.
fn pin_session(tag: &str) -> (PathBuf, Tree) {
    let root = std::env::temp_dir().join(format!("naivepost-f17p-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(dir.join("sources")).expect("session + sources folders");
    std::fs::write(dir.join("sources/lecture.mkv"), b"mkv-bytes").expect("the recording");
    std::env::set_current_dir(&root).expect("cwd pinned to the session root");
    let tree = Tree::new(dir).expect("a .naivepost folder is a project");
    (root, tree)
}

/// §3.2's answer for a batch of any size: one `record_event` per frame, a `set_state`, then `finish`.
fn events_answer(frames: usize) -> String {
    let mut calls = String::new();
    for frame in 1..=frames {
        calls.push_str(&format!(
            "{{\"function\":{{\"name\":\"record_event\",\"arguments\":\"{{\\\"frame\\\":{frame},\\\"text\\\":\\\"frame {frame} of the take\\\"}}\"}}}},",
        ));
    }
    calls.push_str(
        "{\"function\":{\"name\":\"set_state\",\"arguments\":\"{\\\"text\\\":\\\"mid-lecture, board half full\\\"}\"}},",
    );
    calls.push_str("{\"function\":{\"name\":\"finish\",\"arguments\":\"{}\"}}");
    format!("{{\"choices\":[{{\"message\":{{\"content\":\"\",\"tool_calls\":[{calls}]}}}}]}}")
}

/// `ffprobe` answers a duration, and 896 (`P.machine.describeFrameWidth`) for the size read-back; `ffmpeg` writes
/// the file its argv names (`.jpg` as given, else a directory named after the `-i` file).
fn stubs() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "np-f17p-tools-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the tools folder");
    let probe = dir.join("ffprobe");
    common::write_script(
        &probe,
        "#!/bin/sh\ncase \"$*\" in\n  *stream=width*) echo \"896\" ;;\n  *) echo \"20.0\" ;;\nesac\n",
    )
    .expect("the probe stub");
    let script = dir.join("ffmpeg.sh");
    common::write_script(
        &script,
        "#!/bin/sh\ninput=''\nout=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = \"-i\" ]; then input=\"$a\"; fi\n  out=\"$a\"\n  prev=\"$a\"\ndone\ncase \"$out\" in\n  *.jpg) mkdir -p \"$(dirname -- \"$out\")\"; printf JPEG > \"$out\" ;;\n  *) base=$(basename -- \"$input\"); mkdir -p \"$out\"; printf JPEG > \"$out/$base\" ;;\nesac\n",
    )
    .expect("the ffmpeg stub");
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("it runs");
    let ffmpeg = dir.join("ffmpeg");
    common::write_script(
        &ffmpeg,
        format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", script.display()),
    )
    .expect("the wrapper");
    for tool in [&probe, &ffmpeg] {
        std::fs::set_permissions(tool, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("it runs");
    }
    dir
}

/// One conf for the whole binary, because `XDG_CONFIG_HOME` belongs to the process.
fn point_settings_at(audio_url: &str, llm_url: &str, tools: &Path) {
    let config = std::env::temp_dir().join(format!("np-f17p-cfg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&config);
    let paths = Paths {
        config_dir: config.join("naivepost"),
        data_dir: config.join("data"),
    };
    let mut conf = Conf::default();
    conf.audio_server = audio_url.to_string();
    conf.server = llm_url.to_string();
    conf.model = "qwen-vl".to_string();
    conf.ffmpeg = tools.join("ffmpeg").to_string_lossy().into_owned();
    settings::save(&paths, &conf).expect("the conf points at the fakes");
    std::env::set_var("XDG_CONFIG_HOME", &config);
}

/// F1.6's output with the `.frames` marker that says the pass is done (`<grid>|<threshold>`).
fn seed_frames(tree: &Tree, seconds: &[f64], changes: &[f64]) {
    let dir = tree.frames_dir(LANE);
    std::fs::create_dir_all(&dir).expect("frames dir");
    for at in seconds {
        std::fs::write(dir.join(format!("{}.jpg", frame_name(*at))), b"jpeg").expect("the frame");
    }
    std::fs::write(tree.frames_marker(LANE), "0.25|1.0\n").expect("the marker");
    let rows: String = changes.iter().map(|at| format!("{at}\t5.0\n")).collect();
    std::fs::write(tree.scenes_tsv(LANE), rows).expect("scenes.tsv");
}

#[test]
fn f1_7_s6_pressing_play_writes_events_tsv_and_the_state() {
    let llm = common::Fake::start(vec![events_answer(FRAMES_PER_REQ)]);
    point_settings_at(&common::fake_audio_server(), &llm.url(), &stubs());
    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        check_the_press_writes_the_two_files(app);
        RAN_FILES.store(true, Ordering::SeqCst);
        app.quit();
    });
    app.run_with_args::<String>(&[]);

    assert!(RAN_FILES.load(Ordering::SeqCst), "the file check never ran");
}

fn check_the_press_writes_the_two_files(app: &adw::Application) {
    let (_keep, tree) = pin_session("files");
    // Four frames one heartbeat apart: exactly one chunk of P.machine.describeFramesPerReq.
    let beat = naivepost::text_gate::HEARTBEAT_S;
    seed_frames(&tree, &[0.0, beat, 2.0 * beat, 3.0 * beat], &[]);
    assert!(
        !tree
            .llm_frames_dir(LANE)
            .join(format!("{}.jpg", frame_name(0.0)))
            .exists(),
        "nothing is pre-scaled by the test: the program must make the copies"
    );

    // The video's speech row finds a decoded silence and its markers, so it asks no server.
    for marker in [
        tree.voice16k_wav(LANE),
        tree.words_json(LANE),
        tree.turns_json(LANE),
    ] {
        std::fs::create_dir_all(marker.parent().unwrap()).expect("the lane's folder");
    }
    std::fs::write(
        tree.voice16k_wav(LANE),
        crate::common::silent_wav_bytes(1.0),
    )
    .expect("the decode");
    std::fs::write(tree.words_json(LANE), r#"{"text":""}"#).expect("nothing heard");
    std::fs::write(tree.turns_json(LANE), "[]").expect("no turns");

    let model = Project {
        sources: vec![footage("project:sources/lecture.mkv")],
        ..Project::default()
    };
    let window = ui::build_window(app, &model, "Prepare");
    window.set_default_size(1400, 900);
    window.present();

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    let logs = ui::window_logs();

    let rows: Vec<String> = std::fs::read_to_string(tree.events_tsv(LANE))
        .expect("the press wrote events.tsv")
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    // The gate found the 80 s one scene, so the heartbeat stretches inside it (F1.7 S0).
    assert_eq!(
        rows.len(),
        FRAMES_PER_REQ - 1,
        "one row per described frame: {rows:?} / {logs:?}"
    );
    for row in &rows {
        let fields: Vec<&str> = row.split('\t').collect();
        assert_eq!(fields.len(), 3, "§6's three fields: {row}");
        assert!(
            fields[0].parse::<f64>().is_ok() && fields[1].parse::<f64>().is_ok(),
            "both times are numbers: {row}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(tree.describe_state(LANE))
            .expect("the press wrote state.txt")
            .trim(),
        "mid-lecture, board half full",
        "the running STATE is what the model set"
    );
    let copies: Vec<String> = std::fs::read_dir(tree.llm_frames_dir(LANE))
        .expect(".llmframes after the press")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".jpg"))
        .collect();
    assert_eq!(
        copies.len(),
        FRAMES_PER_REQ,
        "one scaled copy per frame: {copies:?}"
    );
    assert!(
        !logs.iter().any(|line| line.contains("event log complete")),
        "a recording that went well says nothing in the log: {logs:?}"
    );
    window.close();
}
