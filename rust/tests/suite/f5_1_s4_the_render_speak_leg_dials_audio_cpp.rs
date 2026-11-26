//! F5.1 S4 over a socket: the render's speak leg, [`naivepost::ui::produce_page_rows::speak_a_line`] (what
//! `render_half` hands `run_render`), really dials a fake audio.cpp named by the Settings. One scenario per binary.

use crate::suite::speak_tts_wire_harness as harness;

use harness::{fake_audio, Script};
use naivepost::layout::Tree;
use naivepost::produce_exec::ToSpeak;
use naivepost::settings::{self, Conf};

const ITEM: &str = "F5.1";

/// The line the render asks for and where its plan says the take belongs, named from words, emotion and voice.
fn to_speak(text: &str) -> ToSpeak {
    ToSpeak {
        index: 0,
        text: text.into(),
        wav: std::path::PathBuf::from("unused.wav"),
    }
}

#[test]
fn f5_1_s4_a_line_with_no_wav_is_spoken_for_real_by_the_render_leg() {
    let root = std::env::temp_dir().join(format!("np-f51-speak-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("config")).expect("config root");
    std::fs::create_dir_all(root.join("data")).expect("data root");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let conf = Conf::default();
    settings::save(&paths, &conf).expect("settings written");

    // A project with a language of its own: the run must speak the project's language, not "en".
    let project = naivepost::project::Project {
        policy: naivepost::project::Policy {
            language: naivepost::project::Field {
                value: "pl".to_string(),
                origin: Default::default(),
                because: None,
            },
            ..Default::default()
        },
        ..Default::default()
    };
    naivepost::project::save(&project, tree.dir()).expect("naivepost.json written");
    let reference = tree.voice_ref_wav();
    std::fs::create_dir_all(reference.parent().expect("narrate/ has a parent")).unwrap();
    std::fs::write(
        &reference,
        b"RIFF fake reference, forty-odd bytes long, not empty",
    )
    .unwrap();

    // (1) The failure path first: nothing serves the loopback default, so the refusal names the server.
    let line = to_speak("The chain moved to proof of stake.");
    let mute = naivepost::ui::produce_speak_leg::speak_one(&tree, &line, "narrator1");
    let said = mute.expect_err("with no audio server standing, the leg must report a failure");
    assert!(
        said.contains("narrator") || said.contains("127.0.0.1") || said.contains("http"),
        "{ITEM} S4: a failure names the voice or the server tried, not a generic string: {said}"
    );
    assert!(
        !said.contains("no speech server here"),
        "the leg must not answer with a canned refusal: {said}"
    );

    // (2) THE REAL CALL: a healthy audio.cpp on a loopback port, named by the Settings file.
    let audio = fake_audio(Script::healthy());
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.audio_server = audio.url();
    conf.tts_model = "index-tts2".to_string();
    settings::save(&paths, &conf).expect("the fake address is what the Settings now say");

    let text = "Welcome back: lecture two is all about Ethereum.";
    let line = to_speak(text);
    let spoken = naivepost::ui::produce_speak_leg::speak_one(&tree, &line, "narrator1")
        .expect("a healthy server speaks the line");

    // (a) the request really crossed a socket: health, models, upload and the speech POST.
    let seen = audio.rest();
    let paths_seen: Vec<&str> = seen.iter().map(|ask| ask.path.as_str()).collect();
    assert!(
        paths_seen.iter().any(|p| p.contains("/v1/audio/speech")),
        "{ITEM} S4: the speech endpoint was dialled for real, saw {paths_seen:?}"
    );
    assert!(
        paths_seen.iter().any(|p| p.contains("/v1/ui/upload")),
        "and the voice reference went up for this line, saw {paths_seen:?}"
    );
    let speech = seen
        .iter()
        .find(|ask| ask.path.contains("/v1/audio/speech"))
        .expect("the speech request");
    assert!(
        speech.body.contains(text),
        "and the body carried the line's own words: {}",
        speech.body
    );
    assert!(
        speech.body.contains("\"pl\""),
        "P.policy.ttsLanguage is the PROJECT's language, not a hard-coded \"en\": {}",
        speech.body
    );

    // (b) The take landed where the render looks: `wav_of` is what `render_half` hands the plan.
    let entry = naivepost::narration::Entry {
        s: 0.0,
        e: 0.0,
        at: 0.0,
        text: text.into(),
        emotion: String::new(),
        pos: String::new(),
        roll: 0,
    };
    let expected = naivepost::produce_stamp::wav_of(&tree, &entry, Some("narrator1"), 0)
        .expect("a line with words has a take path");
    assert_eq!(spoken, expected, "the leg reports the file it wrote");
    assert!(
        expected.is_file(),
        "the take is on disk at {}",
        expected.display()
    );
    assert_eq!(
        expected.parent().expect("narrate/tts"),
        tree.tts_wav("x")
            .parent()
            .expect("narrate/tts has a parent"),
        "and it is in narrate/tts, where the next run's cache check looks"
    );
    // Only a reply of at least MIN_WAV_BYTES is filed, so the file's weight proves it came over the socket.
    let take_bytes = std::fs::read(&expected).expect("the take is readable");
    assert!(
        take_bytes.len() > naivepost::narrate_tts::MIN_WAV_BYTES,
        "a reply too small to be audio would never have been filed: {} bytes",
        take_bytes.len()
    );

    // (c) the same line again costs nothing: the plan's own cache check now finds the take.
    let again = naivepost::narration::key_for(&entry, Some("narrator1"));
    assert!(
        tree.tts_wav(&naivepost::narration::tts_file(&again))
            .is_file(),
        "the key the stamp builds names the same take, so no line is spoken twice"
    );
}
