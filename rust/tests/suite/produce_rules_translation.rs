//! §08-produce#5-rules bullets 2 and 4 (translation gaps, own language, the webm note), on the real walk's log.

use std::cell::RefCell;
use std::rc::Rc;

use naivepost::produce_exec as exec;
use naivepost::produce_render as render;
use naivepost::produce_subtitles as subs;
use naivepost::project::{Container, Produce, Publish};

/// The footage words that give every check but the last a cue.
const LOUD: &[&str] = &["the", "lecture"];

use crate::common;
use common::{clip as seg, produce_project as project};

fn no_fx(_: &naivepost::cut::Seg) -> Vec<naivepost::cut::Fx> {
    Vec::new()
}
fn exists_everything(_: &str) -> bool {
    true
}
fn no_wav(_: &naivepost::narration::Entry) -> Option<std::path::PathBuf> {
    None
}
fn any_source(clip: &render::Clip) -> Option<(String, f64)> {
    Some(("project:media/in.mp4".to_string(), clip.seg_s))
}
fn project_sources() -> Vec<naivepost::project::Source> {
    project().sources
}

/// One word per clip: `subs::tidy` folds close words into one cue, so two cues need two clips.
fn words(texts: &[&str], at: f64) -> Vec<subs::Word> {
    texts
        .iter()
        .enumerate()
        .map(|(i, t)| subs::Word {
            text: t.to_string(),
            s: at + 1.0 + i as f64 * 10.0,
            e: at + 1.0 + i as f64 * 10.0 + 0.4,
        })
        .collect()
}

pub fn cut_of(segs: Vec<naivepost::cut::Seg>) -> naivepost::cut::Cut {
    naivepost::cut::Cut {
        segs,
        ..Default::default()
    }
}

/// The materials with a scripted translation leg: `answer` gets the asked line numbers and returns the reply.
struct Mats<'a> {
    settings: Produce,
    session_language: String,
    // The render's `Ask` is `&'static`, so each `drive` leaks its scripted answer.
    ask: &'static naivepost::produce_translate::Ask,
    words: &'a dyn Fn(&render::Clip) -> Vec<subs::Word>,
}

impl<'a> Mats<'a> {
    fn materials(&'a self) -> exec::Materials<'a> {
        exec::Materials {
            exists: &exists_everything,
            fx_for: &no_fx,
            src_shape: (1920, 1080),
            wav_of: &no_wav,
            source_file: &any_source,
            on_recording: true,
            footage_left: &render::unknown_footage,
            filmed_runs: &[],
            base_of: &|_seg| String::new(),
            wav_seconds: &|_entry| None,
            cues: exec::Cues {
                languages: self.settings.translate.clone(),
                session_language: self.session_language.clone(),
                ..Default::default()
            },
            words: self.words,
            translate: self.ask,
            sources: &project_sources,
            probe: &|_file| None,
        }
    }
}

struct Driven {
    root: std::path::PathBuf,
    tree: naivepost::layout::Tree,
    ran: exec::Ran,
    logs: Vec<String>,
}

type ScriptedAnswer = Box<dyn Fn(&[usize]) -> std::collections::BTreeMap<usize, String>>;

fn drive(
    tag: &str,
    settings: Produce,
    segs: Vec<naivepost::cut::Seg>,
    answer: ScriptedAnswer,
    spoken: Vec<subs::Word>,
    session_language: &str,
) -> Driven {
    let (root, tree) = common::tree_in(tag);
    let run = crate::common::produce_run(
        Some(cut_of(segs)),
        &tree,
        Vec::new(),
        settings.clone(),
        &project(),
        Some(Publish::default()),
        "1".to_string(),
    );
    // Each word is a cue of its own (see `words`), so a hole in a reply is exactly one line number.
    let source = spoken;
    let answer: &'static dyn Fn(&[usize]) -> std::collections::BTreeMap<usize, String> =
        Box::leak(answer);
    let ask: &'static naivepost::produce_translate::Ask =
        Box::leak(Box::new(move |message: &str, numbers: &[usize]| {
            let _ = message;
            Ok(answer(numbers))
        }));
    let mats = Mats {
        settings,
        session_language: session_language.to_string(),
        ask,
        // The plan and the walk must see the same cue sheet.
        words: &|_c| source.clone(),
    };
    let logs: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = logs.clone();
    let plan = exec::plan(&run, &tree, &mats.materials());
    let ran = exec::walk(
        &plan,
        &mats.materials(),
        move |line| sink.borrow_mut().push(line.to_string()),
        |_line| Ok(()),
        |_at, _what| true,
        |command| {
            // Stands in for ffmpeg: every `-o` output appears on disk so the walk's "did it land" checks pass.
            if let Some(pos) = command.argv.iter().position(|a| a == "-o") {
                if let Some(out) = command.argv.get(pos + 1) {
                    let path = std::path::Path::new(out);
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(path, b"encoded");
                }
            }
            Ok(())
        },
    );
    let shown = logs.borrow().clone();
    Driven {
        root,
        tree,
        ran,
        logs: shown,
    }
}

fn all_translated(numbers: &[usize]) -> std::collections::BTreeMap<usize, String> {
    numbers
        .iter()
        .map(|n| (*n, format!("uebersetzt {n}")))
        .collect()
}

fn left_line(numbers: &[usize]) -> String {
    // Said by the language's name, not its file code.
    subs::left_in_the_original("German", numbers)
}

fn reask_line(numbers: &[usize]) -> String {
    subs::came_back_missing("German", numbers)
}

#[test]
fn sec_08_produce_5_rules_s2_a_gap_is_re_asked_once_and_then_named_on_the_log() {
    // Round one answers only its first line and the single re-ask fills the rest: a re-ask line, no warning.
    let asks = Rc::new(RefCell::new(0usize));
    let seen = asks.clone();
    let answer = move |numbers: &[usize]| -> std::collections::BTreeMap<usize, String> {
        // Keyed on the numbers asked, not a call count: a cached batch never calls the leg.
        if numbers.len() > 1 {
            *seen.borrow_mut() += 1;
            return numbers[..1]
                .iter()
                .map(|n| (*n, format!("eins {n}")))
                .collect();
        }
        *seen.borrow_mut() += 1;
        all_translated(numbers)
    };
    let got = drive(
        "s5-rules-reask",
        Produce {
            translate: vec!["de".to_string()],
            ..Default::default()
        },
        vec![seg(0.0, 10.0), seg(10.0, 20.0)],
        Box::new(answer),
        words(LOUD, 0.0),
        "en",
    );
    assert_eq!(got.ran.failed, None, "{:?}", got.ran.failed);
    assert_eq!(
        asks.borrow().clone(),
        2,
        "one round plus exactly ONE re-ask"
    );
    let missing = reask_line(&[2]);
    assert!(
        got.logs.contains(&missing),
        "the re-ask is said before it happens: {:?}",
        got.logs
    );
    assert!(
        got.logs
            .iter()
            .any(|l| l.starts_with(">>> subtitles: German came from the cache")),
        "the finished track says where an answer like this can come from: {:?}",
        got.logs
    );
    assert!(
        !got.logs.iter().any(|l| l.contains("left in the original")),
        "nothing stayed behind, so no warning: {:?}",
        got.logs
    );
    let sheet = std::fs::read_to_string(got.tree.final_srt(Some("de"))).expect("the German sheet");
    assert!(
        sheet.contains("uebersetzt 2"),
        "the re-ask's answer is in the file: {sheet}"
    );
    let _ = std::fs::remove_dir_all(&got.root);
}

#[test]
fn sec_08_produce_5_rules_s2_a_gap_the_re_ask_cannot_fill_is_left_and_said() {
    let answer = |numbers: &[usize]| -> std::collections::BTreeMap<usize, String> {
        numbers
            .iter()
            .filter(|n| **n != 2)
            .map(|n| (*n, format!("uebersetzt {n}")))
            .collect()
    };
    let got = drive(
        "s5-rules-left",
        Produce {
            translate: vec!["de".to_string()],
            ..Default::default()
        },
        vec![seg(0.0, 10.0), seg(10.0, 20.0)],
        Box::new(answer),
        words(LOUD, 0.0),
        "en",
    );
    assert_eq!(
        got.ran.failed, None,
        "a hole costs a warning, not the video: {:?}",
        got.ran.failed
    );
    let warn = left_line(&[2]);
    assert_eq!(
        warn,
        "!!! subtitles: German: 1 line(s) left in the original (2) -- the rest of the track is good"
    );
    assert!(
        got.logs.contains(&warn),
        "§6's sentence, on the run's own log: {:?}",
        got.logs
    );
    let sheet = std::fs::read_to_string(got.tree.final_srt(Some("de"))).expect("the German sheet");
    assert!(
        sheet.contains("lecture"),
        "the original line survives: {sheet}"
    );
    assert!(!sheet.contains("uebersetzt 2"), "{sheet}");
    let _ = std::fs::remove_dir_all(&got.root);
}

#[test]
fn sec_08_produce_5_rules_s2_a_tick_named_twice_costs_no_ask() {
    // §1 hides the own language from the ticks; `track_languages` is the second door, for a stored setting.
    assert_eq!(
        naivepost::produce_screen::translate_options("English"),
        ["German", "French"],
        "the page does not even offer the language the viewer hears"
    );
    assert_eq!(
        subs::track_languages("English", &["English".to_string(), "German".to_string()]),
        ["de".to_string()],
        "and a setting that carries it anyway asks for nothing"
    );
    let asks = Rc::new(RefCell::new(0usize));
    let seen = asks.clone();
    let answer = move |numbers: &[usize]| {
        *seen.borrow_mut() = 1;
        all_translated(numbers)
    };
    // A tick naming the cues' own language (an older `naivepost.json` can carry one) or a blank costs no ask.
    let got = drive(
        "s5-rules-own-language",
        Produce {
            // The fixture's language is `en`; German must still be translated.
            translate: vec!["en".to_string(), "German".to_string(), String::new()],
            ..Default::default()
        },
        vec![seg(0.0, 10.0)],
        Box::new(answer),
        words(LOUD, 0.0),
        "en",
    );
    assert_eq!(got.ran.failed, None, "{:?}", got.ran.failed);
    assert_eq!(
        asks.borrow().clone(),
        1,
        "the one real translation was asked for"
    );
    assert!(
        got.tree.final_srt(Some("de")).is_file(),
        "the language that IS a translation gets its sheet"
    );
    assert!(
        !got.tree.final_srt(Some("en")).is_file(),
        "the session's own language gets none: it is the bare stem already"
    );
    // Only German's language sheet is announced, besides the bare stem (§S9).
    let said: Vec<String> = got
        .logs
        .iter()
        .filter(|l| l.starts_with(">>> subtitles: final."))
        .cloned()
        .collect();
    assert_eq!(
        said,
        [
            render::sidecar_log("final", None),
            render::sidecar_log("final", Some("de"))
        ],
        "{:?}",
        got.logs
    );
    let bare = std::fs::read_to_string(got.tree.final_srt(None)).expect("the bare-stem sheet");
    assert!(
        bare.contains("the") && bare.contains("lecture"),
        "the bare track is the original: {bare}"
    );
    let produced_dir = got.tree.final_video("mp4").parent().unwrap().to_path_buf();
    let strays: Vec<String> = std::fs::read_dir(&produced_dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| {
                    n.ends_with(".srt")
                        && *n != "final.srt"
                        && *n != render::sidecar_names("final", Some("de"))[0]
                })
                .collect()
        })
        .unwrap_or_default();
    assert!(strays.is_empty(), "no self-translation file: {strays:?}");
    let _ = std::fs::remove_dir_all(&got.root);
}

#[test]
fn sec_08_produce_5_rules_s2_a_webm_says_where_its_subtitles_are_after_the_mux() {
    // The note goes after the mux: without it an absent webm track reads as a broken render.
    let webm = drive(
        "s5-rules-webm",
        Produce {
            container: Container::Webm,
            ..Default::default()
        },
        vec![seg(0.0, 10.0)],
        Box::new(all_translated),
        words(LOUD, 0.0),
        "en",
    );
    assert_eq!(webm.ran.failed, None, "{:?}", webm.ran.failed);
    assert!(webm.ran.muxed, "the note belongs to a finished video");
    let at = webm
        .logs
        .iter()
        .rposition(|l| l.contains("final.webm") || l.contains("mux"))
        .unwrap_or_else(|| panic!("the mux says what it did: {:?}", webm.logs));
    let note = webm
        .logs
        .iter()
        .position(|l| *l == naivepost::produce_details::WEBM_SRT_LOG)
        .expect("webm cannot carry an srt track — the subtitles are the files beside the video");
    assert!(note > at, "the note comes after the mux: {:?}", webm.logs);
    assert!(
        webm.tree
            .clips_dir()
            .join(render::final_srt_name())
            .is_file(),
        "the files the note names are real"
    );

    let mp4 = drive(
        "s5-rules-mp4",
        Produce::default(),
        vec![seg(0.0, 10.0)],
        Box::new(all_translated),
        words(LOUD, 0.0),
        "en",
    );
    assert_eq!(mp4.ran.failed, None, "{:?}", mp4.ran.failed);
    assert!(
        !mp4.logs.iter().any(|l| l.contains("webm")),
        "a container that carries its track gets no lecture: {:?}",
        mp4.logs
    );
    let _ = std::fs::remove_dir_all(&webm.root);
    let _ = std::fs::remove_dir_all(&mp4.root);
}

#[test]
fn sec_08_produce_5_rules_s2_a_run_with_nothing_to_say_explains_nothing() {
    // No cues anywhere: "!!! nothing to put in a subtitle" is all that is said, no webm note.
    let silent = drive(
        "s5-rules-webm-silent",
        Produce {
            container: Container::Webm,
            ..Default::default()
        },
        vec![seg(0.0, 10.0)],
        // No cue means no batch, so the leg is never asked.
        Box::new(|numbers: &[usize]| {
            let _ = numbers;
            std::collections::BTreeMap::new()
        }),
        Vec::new(),
        "en",
    );
    assert_eq!(silent.ran.failed, None, "{:?}", silent.ran.failed);
    assert!(
        silent
            .logs
            .iter()
            .any(|l| *l == render::no_subtitle_cue_log()),
        "the emptiness is said: {:?}",
        silent.logs
    );
    assert!(
        !silent
            .logs
            .iter()
            .any(|l| *l == naivepost::produce_details::WEBM_SRT_LOG),
        "and nothing else: {:?}",
        silent.logs
    );
    assert!(
        !silent
            .logs
            .iter()
            .any(|l| l.starts_with(">>> subtitles: final.srt")),
        "with no cues there is no sidecar to announce either: {:?}",
        silent.logs
    );
    let _ = std::fs::remove_dir_all(&silent.root);
}
