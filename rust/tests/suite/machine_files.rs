//! §01-project-and-files#7-machine-files, with the keys and precedence of §03-shell §6 and the modes of §1.
//! Every test gets its own directories, so nothing here touches the real $HOME.

use std::fs;
use std::path::{Path, PathBuf};

use naivepost::settings::{self, Conf, Paths};

struct Dirs {
    root: PathBuf,
    paths: Paths,
}

impl Dirs {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "np-mach-{label}-{pid}-{n}",
            pid = std::process::id(),
            n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&root);
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        Self { root, paths }
    }
}

static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Every file under `root`, relative and sorted.
fn walk(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        // `prompts/` may not exist: `write_prompt` writes no file for the shipped text.
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path.strip_prefix(root).unwrap().display().to_string());
            }
        }
    }
    out.sort();
    out
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn sec_01_project_and_files_7_machine_files_s1_llm_conf_is_bash_sourceable_and_0600() {
    let d = Dirs::new("conf");
    let mut conf = Conf::default();
    conf.server = "http://127.0.0.1:1234/v1".into();
    conf.model = "qwen3-6".into();
    conf.key = "hunter2".into();
    conf.audio_server = "http://localhost:8888".into();
    conf.voices = "/mnt/models/audiocpp/voices".into();
    conf.align_model = "mfa".into();
    conf.firefox = "/usr/lib/firefox/firefox".into();
    conf.subtitle_languages = "en:English:surto|pl:Polski:kolejorz".into();

    settings::save(&d.paths, &conf).unwrap();
    let written = fs::read_to_string(d.paths.conf_path()).unwrap();
    for key in [
        "LLM_SERVER=",
        "LLM_MODEL=",
        "LLM_API_KEY=",
        "AUDIOCPP_SERVER=",
        "AUDIOCPP_API_KEY=",
        "AUDIOCPP_VOICES=",
        "AUDIOCPP_ASR_MODEL=",
        "AUDIOCPP_DIAR_MODEL=",
        "AUDIOCPP_TTS_MODEL=",
        "AUDIOCPP_SEP_MODEL=",
        "AUDIOCPP_ALIGN_MODEL=",
        "FFMPEG=",
        "FIREFOX=",
        "SD_SERVER=",
        "SD_API_KEY=",
        "SUBTITLE_LANGUAGES=",
    ] {
        assert!(written.contains(key), "{key} missing from:\n{written}");
    }

    for line in written
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let (_, value) = line
            .split_once('=')
            .unwrap_or_else(|| panic!("not KEY=value: {line}"));
        assert!(
            value.starts_with('"') && value.ends_with('"'),
            "unquoted: {line}"
        );
    }

    let back = settings::read(&d.paths).unwrap();
    assert_eq!(back.server, conf.server);
    assert_eq!(back.model, conf.model);
    assert_eq!(back.key, conf.key);
    assert_eq!(back.voices, conf.voices);
    assert_eq!(back.subtitle_languages, conf.subtitle_languages);

    // The modes §1 excepts for this file: 0600 in a directory at 0700.
    assert_eq!(mode(&d.paths.conf_path()), 0o600);
    assert_eq!(mode(&d.paths.config_dir), 0o700);

    // Written whole each time: a second save replaces the file rather than appending.
    conf.model = "qwen3-7".into();
    settings::save(&d.paths, &conf).unwrap();
    let written = fs::read_to_string(d.paths.conf_path()).unwrap();
    assert_eq!(written.matches("LLM_MODEL=").count(), 1, "{written}");
    assert!(
        !written.contains("qwen3-6"),
        "old value still there:\n{written}"
    );

    // No file at all is the empty config (a machine that never opened the dialog).
    fs::create_dir_all(Dirs::new("conf-fresh").root).unwrap();
    let fresh = Paths {
        config_dir: d.root.join("nowhere/naivepost"),
        data_dir: d.root.join("nowhere-data/naivepost"),
    };
    assert_eq!(settings::read(&fresh).unwrap(), Conf::default());

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s1_old_slot_counts_are_read_and_dropped() {
    // One request at a time per server (02 §1): old `*_SLOTS` keys are read and dropped on the next save.
    let d = Dirs::new("slots");
    fs::create_dir_all(&d.paths.config_dir).unwrap();
    fs::write(
        d.paths.conf_path(),
        "LLM_SERVER=\"http://x\"\nLLM_SLOTS=3\nAUDIOCPP_TTS_SLOTS=4\n",
    )
    .unwrap();
    let conf = settings::read(&d.paths).unwrap();
    assert_eq!(conf.server, "http://x");
    settings::save(&d.paths, &conf).unwrap();
    let written = fs::read_to_string(d.paths.conf_path()).unwrap();
    assert!(!written.contains("_SLOTS="), "{written}");
    for key in settings::RETIRED_SLOT_KEYS {
        assert!(key.ends_with("_SLOTS"), "{key} is one of the old slot keys");
    }

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s1_project_pairs_sorted_so_save_is_identical() {
    let d = Dirs::new("pairs");
    let mut conf = Conf::default();
    // Inserted out of order on purpose: the numbering must not depend on insertion.
    conf.projects.insert(
        "/mnt/media/NP".into(),
        "/mnt/media/NP/b.naivepost/project.json".into(),
    );
    conf.projects.insert(
        "/home/bocek/Videos".into(),
        "/home/bocek/Videos/a.naivepost/project.json".into(),
    );

    settings::save(&d.paths, &conf).unwrap();
    let first = fs::read_to_string(d.paths.conf_path()).unwrap();
    assert!(
        first.contains("PROJECT_1_ROOT=\"/home/bocek/Videos\""),
        "{first}"
    );
    assert!(
        first.contains("PROJECT_2_FILE=\"/mnt/media/NP/b.naivepost/project.json\""),
        "{first}"
    );

    let again = settings::save(&d.paths, &conf).unwrap();
    assert!(!again, "nothing changed, so nothing to write");
    assert_eq!(fs::read_to_string(d.paths.conf_path()).unwrap(), first);

    let back = settings::read(&d.paths).unwrap();
    assert_eq!(back.projects, conf.projects);
    assert_eq!(
        back.projects
            .iter()
            .map(|(root, file)| (root.as_str(), file.as_str()))
            .collect::<Vec<_>>(),
        [
            (
                "/home/bocek/Videos",
                "/home/bocek/Videos/a.naivepost/project.json"
            ),
            ("/mnt/media/NP", "/mnt/media/NP/b.naivepost/project.json"),
        ]
    );

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s1_a_half_pair_is_no_project() {
    let d = Dirs::new("half");
    fs::create_dir_all(&d.paths.config_dir).unwrap();
    fs::write(
        d.paths.conf_path(),
        "LLM_MODEL=qwen3-6\nPROJECT_1_ROOT=/home/bocek/Videos\n\
         PROJECT_2_ROOT=/mnt/media/NP\nPROJECT_2_FILE=/mnt/media/NP/b.naivepost/project.json\n",
    )
    .unwrap();

    let conf = settings::read(&d.paths).unwrap();
    assert_eq!(conf.model, "qwen3-6");
    // The open at start asks the pair by its root (`startup::last_project`).
    assert_eq!(
        naivepost::startup::last_project(&conf, std::path::Path::new("/home/bocek/Videos")),
        None
    );
    assert_eq!(
        conf.projects.get("/mnt/media/NP").map(String::as_str),
        Some("/mnt/media/NP/b.naivepost/project.json")
    );

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s1_unknown_keys_are_carried_through() {
    // An unknown key belongs to a newer build; writing the file whole must not erase it.
    let d = Dirs::new("unknown");
    fs::create_dir_all(&d.paths.config_dir).unwrap();
    fs::write(d.paths.conf_path(), "LLM_MODEL=qwen3-6\nWHATEVER_NEW=42\n").unwrap();

    let mut conf = settings::read(&d.paths).unwrap();
    conf.model = "qwen3-7".into();
    settings::save(&d.paths, &conf).unwrap();

    let written = fs::read_to_string(d.paths.conf_path()).unwrap();
    assert!(written.contains("WHATEVER_NEW=\"42\""), "{written}");
    assert_eq!(settings::read(&d.paths).unwrap().model, "qwen3-7");

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s2_legacy_settings_read_once_never_written() {
    let d = Dirs::new("legacy");
    fs::create_dir_all(&d.paths.config_dir).unwrap();
    let legacy = r#"{"projects":{"/mnt/media/NP":"/mnt/media/NP/b.naivepost/project.json"}}"#;
    fs::write(d.paths.settings_path(), legacy).unwrap();

    // The conf says nothing about projects, so the legacy file answers once.
    let mut conf = settings::read(&d.paths).unwrap();
    assert!(settings::recover_projects(&mut conf, &d.paths).unwrap());
    assert_eq!(conf.projects.len(), 1);

    settings::save(&d.paths, &conf).unwrap();
    assert_eq!(fs::read_to_string(d.paths.settings_path()).unwrap(), legacy);
    let written = fs::read_to_string(d.paths.conf_path()).unwrap();
    assert!(!written.contains('{'), "must not be JSON:\n{written}");
    assert!(written.contains("PROJECT_1_FILE=\"/mnt/media/NP/b.naivepost/project.json\""));

    // Once the conf has its own pairs, the legacy file is not consulted again.
    let mut conf = settings::read(&d.paths).unwrap();
    assert!(!conf.projects.is_empty());
    fs::write(
        d.paths.settings_path(),
        r#"{"projects":{"/x":"/x/y.naivepost/project.json"}}"#,
    )
    .unwrap();
    assert!(!settings::recover_projects(&mut conf, &d.paths).unwrap());
    assert_eq!(
        conf.projects.keys().next().map(String::as_str),
        Some("/mnt/media/NP")
    );

    // No legacy file is the normal case, not an error.
    let fresh = Paths {
        config_dir: d.root.join("nowhere/naivepost"),
        data_dir: d.root.join("nowhere-data/naivepost"),
    };
    assert!(!settings::recover_projects(&mut Conf::default(), &fresh).unwrap());

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s3_voices_folder_default_and_override() {
    let d = Dirs::new("voices");
    let data = d.paths.data_dir.clone();

    assert_eq!(
        settings::voices_folder("", "", true, &data),
        data.join("voices"),
        "inside Flatpak the default sits under the data dir"
    );
    assert_eq!(
        settings::voices_folder("", "", false, &data),
        PathBuf::from("/mnt/models/audiocpp/voices"),
        "outside it the default is the dev box's folder"
    );
    assert_eq!(
        settings::voices_folder("", "", false, &data),
        PathBuf::from("/mnt/models/audiocpp/voices"),
        "an empty setting is no setting"
    );
    assert_eq!(
        settings::voices_folder("/fast/models/voices", "", true, &data),
        PathBuf::from("/fast/models/voices"),
        "the override wins in both sandbox and dev box"
    );
    assert_eq!(
        settings::voices_folder("relative/voices", "", false, &data),
        PathBuf::from("/mnt/models/audiocpp/voices"),
        "a relative setting would resolve against whatever the process was started from"
    );

    // Creating it is idempotent and leaves it at 0700.
    let folder = settings::voices_folder("", "", true, &data);
    settings::ensure_voices_folder(&folder).unwrap();
    settings::ensure_voices_folder(&folder).unwrap();
    assert!(folder.is_dir());
    assert_eq!(mode(&folder), 0o700);

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s4_prompt_saved_only_when_it_differs() {
    let d = Dirs::new("prompts");
    let shipped = "Rewrite these sentences for a reader who has not seen the video.";

    assert_eq!(
        settings::stored_prompt(&d.paths, "narrate.rephrase").unwrap(),
        None
    );
    assert_eq!(
        settings::prompt_text(&d.paths, "narrate.rephrase", shipped).unwrap(),
        shipped
    );

    // Saving the shipped wording back is not an edit: no file appears.
    assert!(!settings::write_prompt(&d.paths, "narrate.rephrase", shipped, shipped).unwrap());
    assert_eq!(walk(&d.root), Vec::<String>::new());

    // An edit still lands in `<key>.txt` but steers no request; prompts are set in the profile (§03-shell §5b).
    assert!(
        settings::write_prompt(&d.paths, "narrate.rephrase", "terse, no preamble", shipped)
            .unwrap()
    );
    assert_eq!(
        settings::prompt_text(&d.paths, "narrate.rephrase", shipped).unwrap(),
        shipped
    );
    assert_eq!(
        fs::read_to_string(d.paths.prompt_file("narrate.rephrase")).unwrap(),
        "terse, no preamble"
    );
    // The exception in §1's mode list: prompts are private too.
    assert_eq!(mode(&d.paths.prompt_file("narrate.rephrase")), 0o600);
    assert_eq!(mode(&d.paths.prompts_dir()), 0o700);

    // Reverting drops the override, so no copy shadows a future change to the shipped text.
    assert!(settings::clear_prompt(&d.paths, "narrate.rephrase").unwrap());
    assert_eq!(
        settings::stored_prompt(&d.paths, "narrate.rephrase").unwrap(),
        None
    );
    assert!(!settings::clear_prompt(&d.paths, "narrate.rephrase").unwrap());

    // A key is a file name: one that climbs out of `prompts/` is refused.
    assert!(settings::prompt_file_ok("narrate.rephrase").is_ok());
    assert!(settings::prompt_file_ok("../escape").is_err());
    assert!(settings::prompt_file_ok("a/b").is_err());
    assert!(settings::prompt_file_ok("").is_err());

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s5_hang_dump_names_the_stalled_component() {
    let d = Dirs::new("hang");

    let path = settings::write_hang_dump(
        &d.paths,
        "gtk",
        4242,
        std::time::Duration::from_millis(3200),
        &settings::hang_stamp(9, 19, 14, 30, 12),
    )
    .unwrap();
    let name = path.file_name().unwrap().to_str().unwrap().to_string();
    assert_eq!(name, "hang-0919-143012.txt", "{name}");
    assert_eq!(path.parent().unwrap(), d.paths.config_dir);

    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("gtk"), "component missing:\n{text}");
    assert!(text.contains("4242"), "pid missing:\n{text}");
    assert!(text.contains("3.2s"), "how late:\n{text}");
    assert_eq!(mode(&path), 0o600);

    // One file per hang; the month-first stamp sorts them in the order they happened.
    let second = settings::write_hang_dump(
        &d.paths,
        "ffmpeg",
        99,
        std::time::Duration::from_secs(4),
        &settings::hang_stamp(9, 19, 14, 35, 0),
    )
    .unwrap();
    assert_ne!(second, path);
    let dumps: Vec<String> = fs::read_dir(&d.paths.config_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("hang-"))
        .collect();
    assert_eq!(dumps.len(), 2, "{dumps:?}");
    assert!(
        fs::read_to_string(&second).unwrap().contains("4s"),
        "whole seconds print plain"
    );

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s6_audio_url_honours_the_environment() {
    // Precedence: the box, then `NAIVEPOST_TTS_URL`, then `AUDIOCPP_SERVER`, then the loopback.
    let env = |tts: Option<&'static str>, server: Option<&'static str>| {
        move |name: &str| match name {
            "NAIVEPOST_TTS_URL" => tts.map(str::to_string),
            "AUDIOCPP_SERVER" => server.map(str::to_string),
            _ => None,
        }
    };
    let url =
        |conf: &Conf, tts, server| naivepost::services::audio_endpoint(conf, env(tts, server)).url;
    let mut boxed = Conf::default();
    boxed.audio_server = "http://box:1".into();
    let empty = Conf::default();
    let (tts, server) = (Some("http://tts:2"), Some("http://server:3"));
    assert_eq!(url(&boxed, tts, server), "http://box:1");
    assert_eq!(url(&empty, tts, server), "http://tts:2");
    assert_eq!(url(&empty, None, server), "http://server:3");
    assert_eq!(
        url(&empty, None, None),
        naivepost::services::audio_default()
    );
}

#[test]
fn sec_01_project_and_files_7_machine_files_s6_the_two_folders_come_from_the_environment() {
    // `~` is `$XDG_CONFIG_HOME` when set; a relative value is no location, so it is ignored, not made absolute.
    let p = settings::paths_from(
        Some("/home/bocek/.config"),
        Some("/home/bocek"),
        Some("/srv/share"),
        None,
    )
    .unwrap();
    assert_eq!(p.config_dir, PathBuf::from("/home/bocek/.config/naivepost"));
    assert_eq!(p.data_dir, PathBuf::from("/srv/share/naivepost"));

    let p = settings::paths_from(None, Some("/home/bocek"), None, None).unwrap();
    assert_eq!(p.config_dir, PathBuf::from("/home/bocek/.config/naivepost"));
    assert_eq!(
        p.data_dir,
        PathBuf::from("/home/bocek/.local/share/naivepost")
    );

    // `XDG_DATA_HOME` beats the `$HOME` fallback and loses to `data_home`.
    let p = settings::paths_from(None, Some("/app"), None, Some("/xdg/data")).unwrap();
    assert_eq!(p.data_dir, PathBuf::from("/xdg/data/naivepost"));

    // Nothing usable: no paths at all, rather than a relative one.
    assert!(settings::paths_from(Some("relative"), None, Some("relative-share"), None).is_none());
}

#[test]
fn sec_01_project_and_files_7_machine_files_s7_desktop_entry_points_at_the_real_launcher() {
    let d = Dirs::new("desktop");

    // Inside a Flatpak, and out of a build cache: nothing is registered.
    assert!(!settings::wants_desktop_file(
        Path::new("/usr/bin/naivepost"),
        true,
        false
    ));
    assert!(!settings::wants_desktop_file(
        Path::new("/usr/bin/naivepost"),
        false,
        true
    ));
    // A source tree that was never installed has no launcher for the entry to name.
    assert!(!settings::wants_desktop_file(
        &d.root.join("target/debug/naivepost"),
        false,
        false
    ));

    let exe = d.root.join("bin/naivepost");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "#!/bin/sh\n").unwrap();
    assert!(settings::wants_desktop_file(&exe, false, false));

    let entry = settings::desktop_file(&exe);
    assert!(entry.contains("[Desktop Entry]"), "{entry}");
    assert!(
        entry.contains(&format!("Exec={}", exe.display())),
        "{entry}"
    );
    assert!(
        entry.contains("MimeType=application/x-naivepost-project;"),
        "{entry}"
    );

    // An install path with a space has to survive as one argument.
    let spaced = settings::desktop_file(Path::new("/home/bocek my app/naivepost"));
    assert!(
        spaced.contains("Exec=\"/home/bocek my app/naivepost\""),
        "{spaced}"
    );

    settings::install_desktop_file(&d.paths, &exe).unwrap();
    assert_eq!(mode(&d.paths.desktop_file()), 0o644);
    assert_eq!(fs::read_to_string(d.paths.desktop_file()).unwrap(), entry);

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s7_mime_package_declares_the_project_type() {
    let d = Dirs::new("mime");

    let xml = settings::mime_package();
    assert!(xml.contains("application/x-naivepost-project"), "{xml}");
    assert!(xml.contains("<glob pattern=\"*.naivepost\""), "{xml}");

    // Written only when the desktop entry is; a build cache writes neither.
    assert!(!d.paths.mime_package().exists());
    settings::install_mime_package(&d.paths).unwrap();
    assert_eq!(mode(&d.paths.mime_package()), 0o644);
    assert_eq!(fs::read_to_string(d.paths.mime_package()).unwrap(), xml);

    fs::remove_dir_all(&d.root).unwrap();
}

#[test]
fn sec_01_project_and_files_7_machine_files_s8_every_machine_file_is_under_the_two_folders() {
    // §1: only prompts, the settings file and watchdog dumps are private; no machine file lands in a project.
    let d = Dirs::new("modes");
    fs::create_dir_all(d.root.join("session.naivepost")).unwrap();

    settings::save(&d.paths, &Conf::default()).unwrap();
    settings::write_prompt(&d.paths, "narrate.rephrase", "terse", "shipped").unwrap();
    let hang = settings::write_hang_dump(
        &d.paths,
        "gtk",
        1,
        std::time::Duration::from_secs(3),
        &settings::hang_stamp(9, 19, 14, 30, 12),
    )
    .unwrap();
    settings::install_desktop_file(&d.paths, Path::new("/usr/bin/naivepost")).unwrap();
    settings::install_mime_package(&d.paths).unwrap();

    assert_eq!(mode(&d.paths.conf_path()), 0o600, "the settings file");
    assert_eq!(
        mode(&d.paths.prompt_file("narrate.rephrase")),
        0o600,
        "prompts"
    );
    assert_eq!(mode(&hang), 0o600, "watchdog dumps");
    assert_eq!(mode(&d.paths.desktop_file()), 0o644);
    assert_eq!(mode(&d.paths.mime_package()), 0o644);

    assert_eq!(
        walk(&d.root),
        vec![
            "cfg/naivepost/hang-0919-143012.txt",
            "cfg/naivepost/llm.conf",
            "cfg/naivepost/prompts/narrate.rephrase.txt",
            "data/naivepost/applications/ch.bocek.naivepost.desktop",
            "data/naivepost/mime/packages/ch.bocek.naivepost.xml",
        ],
        "everything machine-wide under the config or data folder"
    );
    assert_eq!(
        fs::read_dir(d.root.join("session.naivepost"))
            .unwrap()
            .count(),
        0
    );

    fs::remove_dir_all(&d.root).unwrap();
}
