//! §03-shell §8, details visible only when something goes wrong: what Save as logs, which cleared settings
//! boxes go back to a default, which legacy keys survive a save, and when the Settings dialog's log opens.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;
use common::temp_dir_tagged as temp_dir;
use naivepost::checks::TestLog;
use naivepost::icons;
use naivepost::project::{self, Project};
use naivepost::save_as;
use naivepost::settings::{self, Conf, Paths};
use naivepost::{checks, probes, services};

fn paths(tag: &str) -> Paths {
    let root = temp_dir(tag);
    Paths {
        config_dir: root.join("cfg/naivepost"),
        data_dir: root.join("data/naivepost"),
    }
}

fn project_folder(dir: &Path, files: &[&str]) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join(project::PROJECT_FILE),
        serde_json::to_vec(&Project::default()).unwrap(),
    )
    .unwrap();
    for file in files {
        fs::write(dir.join(file), "x").unwrap();
    }
    dir.to_path_buf()
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_save_as_logs_only_what_it_moved(
) {
    // Nothing to move, so nothing logged even though the name changed: a never-run project's folder is empty.
    let root = temp_dir("save-quiet");
    let from = root.join("jan.naivepost");
    fs::create_dir_all(&from).unwrap();

    let saved = save_as::save_as(&Project::default(), &from, "feb").unwrap();
    assert!(saved.logs.is_empty(), "{:?}", saved.logs);

    let root = temp_dir("save-moved");
    let from = project_folder(&root.join("jan.naivepost"), &["render.mp4"]);

    let saved = save_as::save_as(&Project::default(), &from, "feb").unwrap();
    assert_eq!(
        saved.logs,
        vec![format!(
            ">>> moved the output folder to {}",
            root.join("feb.naivepost").display()
        )]
    );

    let saved = save_as::save_as(&Project::default(), &root.join("feb.naivepost"), "feb").unwrap();
    assert!(saved.logs.is_empty(), "{:?}", saved.logs);
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_a_failed_move_names_the_count_and_where_the_files_still_are(
) {
    let root = temp_dir("save-error");
    let from = project_folder(&root.join("jan.naivepost"), &["render.mp4", "cut.json"]);
    fs::create_dir_all(from.join("nested")).unwrap();
    fs::write(from.join("nested/deep.mkv"), "x").unwrap();

    // A file standing in the way makes the OS refuse the rename, the branch §8 words.
    fs::write(root.join("busy.naivepost"), "not a folder").unwrap();
    let target = root.join("busy.naivepost");
    let err = match fs::rename(&from, &target) {
        Ok(()) => panic!("renaming a folder onto a file must be refused"),
        Err(err) => save_as::move_failure(&from, &target, 4, &err.to_string()),
    };
    assert!(
        err.starts_with(&format!(
            "!!! could not move the output folder to {}: ",
            target.display()
        )),
        "{err}"
    );
    assert!(
        err.ends_with(&format!(
            " -- the 4 file(s) are still in {}",
            from.display()
        )),
        "{err}"
    );
    let why = err
        .trim_start_matches(&format!(
            "!!! could not move the output folder to {}: ",
            target.display()
        ))
        .split_once(" -- ")
        .unwrap()
        .0;
    assert!(!why.is_empty(), "{err} names no reason");
    assert!(
        from.join("render.mp4").exists(),
        "the files are still there"
    );
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_settings_file_writes_the_five_cleared_boxes_as_defaults_and_the_rest_as_typed(
) {
    // The five: a cleared box is not a usable value, so the shipped default goes back.
    for (key, default) in [
        ("AUDIOCPP_VOICES", "/mnt/models/audiocpp/voices"),
        ("AUDIOCPP_ASR_MODEL", "qwen3-asr"),
        ("AUDIOCPP_DIAR_MODEL", "sortformer-diar"),
        ("AUDIOCPP_TTS_MODEL", "index-tts2"),
        ("AUDIOCPP_SEP_MODEL", "bs-roformer"),
    ] {
        assert_eq!(
            settings::written_value(key, "", "anything"),
            "anything",
            "{key}"
        );
        assert_eq!(
            settings::written_value(key, "/typed", default),
            "/typed",
            "{key}"
        );
    }

    // Everything else is written as typed, empty included: clearing ffmpeg is an answer.
    for key in [
        "LLM_SERVER",
        "LLM_MODEL",
        "LLM_API_KEY",
        "AUDIOCPP_SERVER",
        "AUDIOCPP_API_KEY",
        "AUDIOCPP_ALIGN_MODEL",
        "FFMPEG",
        "FIREFOX",
        "SD_SERVER",
        "SD_API_KEY",
    ] {
        assert_eq!(settings::written_value(key, "", "unused"), "", "{key}");
    }

    let body = settings::render(&Conf::default());
    for line in [
        "AUDIOCPP_VOICES=\"/mnt/models/audiocpp/voices\"",
        "AUDIOCPP_ASR_MODEL=\"qwen3-asr\"",
        "AUDIOCPP_DIAR_MODEL=\"sortformer-diar\"",
        "AUDIOCPP_TTS_MODEL=\"index-tts2\"",
        "AUDIOCPP_SEP_MODEL=\"bs-roformer\"",
    ] {
        assert!(body.contains(line), "{line} missing from\n{body}");
    }
    for key in ["LLM_SERVER", "FFMPEG", "LLM_API_KEY"] {
        assert!(
            body.contains(&format!("{key}=\"\"")),
            "{key} not written empty"
        );
    }
    assert_eq!(settings::DEFAULTED_WHEN_CLEARED.len(), 5);
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_settings_file_keeps_its_explanatory_comments(
) {
    let body = settings::render(&Conf::default());
    let head: Vec<&str> = body.lines().take(2).collect();
    assert_eq!(
        head,
        vec![
            "# Endpoints and local tools used by the pipeline (written by the settings dialog).",
            "# Bash-sourceable -- keep this file chmod 600, the key is a credential.",
        ]
    );

    for key in [
        "LLM_SERVER",
        "LLM_MODEL",
        "LLM_API_KEY",
        "AUDIOCPP_SERVER",
        "AUDIOCPP_API_KEY",
        "AUDIOCPP_VOICES",
        "AUDIOCPP_ASR_MODEL",
        "AUDIOCPP_DIAR_MODEL",
        "AUDIOCPP_TTS_MODEL",
        "AUDIOCPP_SEP_MODEL",
        "AUDIOCPP_ALIGN_MODEL",
        "FFMPEG",
        "FIREFOX",
        "SD_SERVER",
        "SD_API_KEY",
    ] {
        assert!(body.contains(&format!("{key}=")), "{key} missing");
    }
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_legacy_settings_json_is_read_once_and_never_written(
) {
    let paths = paths("legacy-json");
    fs::create_dir_all(&paths.config_dir).unwrap();
    let legacy = paths.settings_path();
    let body = r#"{"projects":{"/work/jan":"/work/jan/show.naivepost/naivepost.json"}}"#;
    fs::write(&legacy, body).unwrap();

    let mut conf = Conf::default();
    conf.projects
        .insert("/here".into(), "/here/show.naivepost/naivepost.json".into());
    assert!(!settings::recover_projects(&mut conf, &paths).unwrap());
    assert_eq!(conf.projects.len(), 1);

    let mut empty = Conf::default();
    assert!(settings::recover_projects(&mut empty, &paths).unwrap());
    assert_eq!(
        empty.projects.get("/work/jan").map(String::as_str),
        Some("/work/jan/show.naivepost/naivepost.json")
    );

    settings::save(&paths, &empty).unwrap();
    assert_eq!(fs::read_to_string(&legacy).unwrap(), body);
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_legacy_keys_are_read_and_ignored(
) {
    let conf = settings::parse(
        "AUDIOCPP_MODELS=\"/srv/models\"\nPROMPT_CUT=\"be brief\"\nSD_MODEL=\"sd-v1\"\nAUDIOCPP_LANGUAGE=\"de\"\n",
    )
    .expect("an older build's keys parse");

    let body = settings::render(&conf);
    for key in [
        "AUDIOCPP_MODELS",
        "PROMPT_CUT",
        "SD_MODEL",
        "AUDIOCPP_LANGUAGE",
    ] {
        assert!(!body.contains(key), "{key} survived into\n{body}");
    }

    // `voices/` under that root is the voices folder only while AUDIOCPP_VOICES is absent.
    assert_eq!(
        settings::voices_folder("", "/srv/models", false, Path::new("/data")),
        PathBuf::from("/srv/models/voices")
    );
    assert_eq!(
        settings::voices_folder("/fast/voices", "/srv/models", false, Path::new("/data")),
        PathBuf::from("/fast/voices"),
        "the named folder wins"
    );
    assert_eq!(
        settings::voices_folder("", "", false, Path::new("/data")),
        PathBuf::from("/mnt/models/audiocpp/voices"),
        "no legacy root, no AUDIOCPP_VOICES: the platform default"
    );
    assert_eq!(
        settings::voices_folder("", "models", true, Path::new("/data")),
        PathBuf::from("/data/voices")
    );
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_settings_dialog_log_stays_collapsed_until_a_test_fails(
) {
    let mut log = TestLog::new();
    assert!(!log.open, "collapsed before anything has been pressed");

    log.push("the LLM answered in 0.4s".into(), true);
    log.push("vision saw red".into(), true);
    assert!(
        log.lines.len() == 2 && !log.open,
        "successes do not open it: {:?}",
        log.lines
    );

    log.push("no ffprobe beside ffmpeg".into(), false);
    assert!(log.open, "the first failure opens it");

    log.push("ffmpeg is fine after all".into(), true);
    assert!(log.open, "it never closes itself");
    assert_eq!(log.lines.len(), 4);
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_icons_are_searched_beside_the_binary_then_the_app_root_then_here(
) {
    let root = temp_dir("icons");
    let exe = root.join("bin");
    let app = root.join("prefix/share/naivepost");
    let cwd = root.join("checkout/rust");
    for dir in [&exe, &app, &cwd] {
        fs::create_dir_all(dir).unwrap();
    }

    assert_eq!(
        icons::search_paths(&exe, &app, &cwd),
        vec![exe.join("icons"), app.join("icons"), cwd.join("icons"),]
    );

    fs::create_dir_all(app.join("icons")).unwrap();
    fs::create_dir_all(cwd.join("icons")).unwrap();
    assert_eq!(icons::found(&exe, &app, &cwd), Some(app.join("icons")));

    fs::create_dir_all(exe.join("icons")).unwrap();
    assert_eq!(icons::found(&exe, &app, &cwd), Some(exe.join("icons")));

    let nowhere = root.join("nowhere");
    assert_eq!(icons::found(&nowhere, &nowhere, &nowhere), None);
    assert_eq!(icons::ICONS_DIR, "icons");
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_the_database_paths_are_logged_once_and_the_commands_run_in_background(
) {
    let mut log: Vec<String> = Vec::new();
    let mut databases = icons::Databases::new();
    let dir = temp_dir("databases");

    assert!(databases.refresh(false, false, &dir, &mut log).is_empty());
    assert!(log.is_empty(), "{log:?}");

    let commands = databases.refresh(true, true, &dir, &mut log);
    assert_eq!(
        commands,
        vec![
            vec![
                "update-mime-database".to_string(),
                dir.display().to_string()
            ],
            vec![
                "update-desktop-database".to_string(),
                dir.display().to_string()
            ],
        ]
    );
    assert_eq!(
        log,
        vec![format!(">>> told the desktop about {}", dir.display())]
    );

    let again = databases.refresh(true, true, &dir, &mut log);
    assert_eq!(again.len(), 2);
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(databases.logged);
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_a_missing_model_names_the_catalogue_and_only_a_default_gets_the_install_command(
) {
    let model = |id: &str, task: &str| services::AudioModel {
        id: id.into(),
        family: String::new(),
        task: task.into(),
    };
    let catalogue = vec![model("sortformer-diar", "diar"), model("qwen3-asr", "asr")];
    let url = "http://cpp:8765";
    let prepare = services::Need {
        task: "sep",
        step: "Prepare",
    };

    let msg = services::missing_model(url, &catalogue, services::SEP_MODEL, prepare);
    assert!(msg.contains(url) && msg.contains("bs-roformer"), "{msg}");
    assert!(
        msg.contains(
            "docker compose exec audio python3 tools/model_manager_v2.py install bs_roformer_q8_0 --models-root models"
        ),
        "{msg}"
    );

    let mine = services::missing_model(url, &catalogue, "my-separation-model", prepare);
    assert!(mine.contains("my-separation-model"), "{mine}");
    assert!(
        mine.contains("sortformer-diar") && mine.contains("qwen3-asr"),
        "{mine}"
    );
    assert!(!mine.contains("model_manager_v2.py"), "{mine}");
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_a_model_served_for_another_task_is_refused_by_name_and_step(
) {
    let model = |id: &str, task: &str| services::AudioModel {
        id: id.into(),
        family: String::new(),
        task: task.into(),
    };
    let catalogue = vec![model("whisper", "asr")];

    assert_eq!(
        services::missing_model(
            "http://cpp:8765",
            &catalogue,
            "whisper",
            services::Need {
                task: "sep",
                step: "Prepare"
            },
        ),
        "\"whisper\" on http://cpp:8765 is declared task \"asr\", but Prepare needs \"sep\" there"
    );

    assert_eq!(
        checks::model_verdict(
            &catalogue,
            "whisper",
            services::Need {
                task: "clon",
                step: "Narrate"
            },
        )
        .unwrap_err(),
        "\"whisper\" is declared task \"asr\", and Narrate needs \"clon\""
    );
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_a_server_refusing_uploads_gets_the_fix(
) {
    let fix = services::upload_refused(403, "uploads are disabled").expect("403 is the refusal");
    assert!(fix.contains("--ui-management"), "{fix}");
    assert!(!fix.contains("mount"), "{fix}");

    let with_path = services::upload_refused(403, "cannot read /mnt/models/uploads")
        .expect("403 is the refusal");
    assert!(with_path.contains("--ui-management"), "{with_path}");
    assert!(with_path.contains("/mnt/models/uploads"), "{with_path}");

    assert!(services::upload_refused(401, "no").is_some());
    assert!(services::upload_refused(405, "no").is_some());

    assert_eq!(services::upload_refused(500, "boom"), None);
    assert_eq!(services::upload_refused(200, "fine"), None);
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_an_upload_answering_200_without_a_path_is_a_failure(
) {
    let ok = serde_json::json!({ "path": "/x/y.wav" });
    assert_eq!(services::upload_path(&ok).unwrap(), "/x/y.wav");

    let empty = serde_json::json!({ "path": "" });
    assert!(
        services::upload_path(&empty).is_err(),
        "an empty path is no path"
    );

    let lying = serde_json::json!({ "ok": true });
    let err = services::upload_path(&lying).expect_err("200 with no path is not a success");
    assert!(
        err.contains(r#"{\"ok\":true}"#) || err.contains("\"ok\":true"),
        "{err}"
    );
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_a_duration_comes_from_the_header_or_from_decoding_once_and_is_cached_per_path_size_mtime(
) {
    // Decoding a 40-minute file to confirm what its header says is waste.
    assert_eq!(
        probes::duration("lecture.mkv", Some(2412.5), Some(9999.0)),
        Ok((2412.5, probes::Source::Header))
    );
    // A recorder killed mid-write has no header duration.
    assert_eq!(
        probes::duration("lecture.mkv", None, Some(2412.5)),
        Ok((2412.5, probes::Source::Decoded))
    );
    let err = probes::duration("lecture.mkv", None, None).unwrap_err();
    assert_eq!(
        err,
        "lecture.mkv: no duration in the header and nothing to decode it from"
    );

    let first = probes::key("lecture.mkv", 512, 100);

    let mut cache = probes::Cache::new();
    assert_eq!(cache.lookup(&first), None);
    cache.store(first.clone(), 2412.5);
    assert_eq!(cache.lookup(&first), Some(2412.5));

    let rewritten = probes::key("lecture.mkv", 640, 100);
    assert_eq!(
        cache.lookup(&rewritten),
        None,
        "a different size is a different file"
    );
    let touched = probes::key("lecture.mkv", 512, 200);
    assert_eq!(
        cache.lookup(&touched),
        None,
        "a newer mtime is a different file"
    );

    let other = probes::key("other.mkv", 512, 100);
    assert_eq!(cache.lookup(&other), None);
    cache.store(other.clone(), 3.0);
    assert_eq!(
        cache.lookup(&first),
        Some(2412.5),
        "one file's answer is not another's"
    );
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_s1_the_launch_says_what_the_old_output_folder_was(
) {
    // `ui::launch::load_for_launch` keeps `load_report`'s legacy `out_dir` line, which `project::load` drops.
    let root = temp_dir("s1-outdir");
    let dir = root.join("show.naivepost");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(project::PROJECT_FILE),
        r#"{"out_dir":"/old/out","context":"the weekly lecture"}"#,
    )
    .unwrap();

    let (loaded, lines) = naivepost::ui::launch::load_for_launch(&dir);
    assert_eq!(loaded.context, "the weekly lecture");
    assert!(
        lines
            .iter()
            .any(|line| *line == project::out_dir_note("/old/out", &dir.display().to_string())),
        "the launch lost the out_dir line: {lines:?}"
    );

    let same = root.join("same.naivepost");
    fs::create_dir_all(&same).unwrap();
    fs::write(
        same.join(project::PROJECT_FILE),
        r#"{"out_dir":"same.naivepost"}"#,
    )
    .unwrap();
    let (_, quiet) = naivepost::ui::launch::load_for_launch(&same);
    assert!(
        !quiet.iter().any(|line| line.contains("used to write into")),
        "{quiet:?}"
    );

    // An unreadable folder opens blank rather than failing the launch (F0.6).
    let missing = root.join("nope.naivepost");
    let (blank, blank_lines) = naivepost::ui::launch::load_for_launch(&missing);
    assert_eq!(blank.sources.len(), 0);
    assert!(blank_lines.is_empty(), "{blank_lines:?}");
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_s2_the_launch_searches_for_the_icon_tree(
) {
    // `icons_for_launch(exe, cwd)` derives exe-dir and app-root from the executable as `open_at_start` does.
    let root = temp_dir("s2-icons");
    let bin = root.join("prefix/bin/naivepost");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, "not really an exe").unwrap();

    assert_eq!(naivepost::ui::launch::icons_for_launch(&bin, &root), None);

    // Only the working directory holds one, the checkout case (`just run` from rust/).
    let here = root.join("icons");
    fs::create_dir_all(&here).unwrap();
    assert_eq!(
        naivepost::ui::launch::icons_for_launch(&bin, &root).as_deref(),
        Some(here.as_path()),
        "the launch must find the tree beside where it was started"
    );

    // Beside the binary beats the working directory: an installed build carries its own tree.
    let beside = bin.parent().unwrap().join("icons");
    fs::create_dir_all(&beside).unwrap();
    assert_eq!(
        naivepost::ui::launch::icons_for_launch(&bin, &root).as_deref(),
        Some(beside.as_path()),
        "the tree next to the binary outranks the working directory's"
    );
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_s3_a_header_less_file_is_decoded_once_and_the_answer_is_cached(
) {
    // Drives the seam `separate_run` runs every split through, ffprobe replaced by a counter; each part has its
    // own file so the process-wide duration cache cannot answer for another.
    let root = temp_dir("s3-duration");
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    // `RunTool` is a `'static` trait object, so the scripted answers and the counter travel in owned.
    let probe =
        |name: &str, header: String, decode: Option<String>| -> (Result<f64, String>, usize) {
            let file = root.join(name);
            fs::write(&file, "audio-bytes").unwrap();
            let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let counted = std::sync::Arc::clone(&calls);
            let lines = std::sync::Arc::clone(&log);
            let answer = naivepost::separate_run::probe_duration(
                "",
                &file,
                &mut move |line| lines.lock().unwrap().push(line.to_string()),
                &move |_program, args| {
                    counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Ok(if args.contains(&"format=duration") {
                        header.clone()
                    } else {
                        decode.clone().unwrap_or_default()
                    })
                },
            );
            (answer, calls.load(std::sync::atomic::Ordering::SeqCst))
        };

    // (a) The header answers: one ffprobe, and no log line.
    let (header_secs, header_calls) = probe("with-header.wav", "12.5".into(), None);
    assert_eq!(header_secs, Ok(12.5));
    assert_eq!(header_calls, 1, "a header that answers costs one probe");

    // (b) A recorder killed mid-write: the stream pass pays for the decode.
    let (killed_secs, killed_calls) = probe("killed.wav", "".into(), Some("8.25".into()));
    assert_eq!(killed_secs, Ok(8.25));
    assert_eq!(killed_calls, 2, "header miss, then the decode pass");
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .any(|line| line.contains("killed.wav") && line.contains("decoding")),
        "paying for a decode should be visible in the log: {:?}",
        log.lock().unwrap()
    );

    // (c) Neither answers: the failure names the file.
    let (dead, dead_calls) = probe("silent.wav", "".into(), Some(String::new()));
    let err = dead.expect_err("neither source has a duration");
    assert!(err.contains("silent.wav"), "{err}");
    assert_eq!(dead_calls, 2, "the decode is tried before giving up");

    // (d) Remembered per path + size + mtime.
    let again = root.join("with-header.wav");
    let cached_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&cached_calls);
    let cached = naivepost::separate_run::probe_duration("", &again, &mut |_| {}, &move |_, _| {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok("99".to_string())
    });
    assert_eq!(cached, Ok(12.5), "the first measurement is the answer");
    assert_eq!(
        cached_calls.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "a cached file never reaches ffprobe again"
    );

    fs::write(&again, "audio-bytes-longer-this-time").unwrap();
    let rewrote_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&rewrote_calls);
    let rewrote = naivepost::separate_run::probe_duration("", &again, &mut |_| {}, &move |_, _| {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok("30.0".to_string())
    });
    assert_eq!(rewrote, Ok(30.0));
    assert_eq!(
        rewrote_calls.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "a re-recorded file is measured again"
    );
}
