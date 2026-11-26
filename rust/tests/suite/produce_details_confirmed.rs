//! §08-produce §6 details confirmed — one test per §6 bullet (read as S1..S10), calling the owning module's code
//! through [`naivepost::produce_details`] so the sentence and the shipped function agree.

use std::collections::BTreeMap;
use std::path::Path;

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::produce_details as details;
use naivepost::produce_render as render;
use naivepost::produce_screen as screen;
use naivepost::produce_stamp as stamp;
use naivepost::produce_subtitles as subs;
use naivepost::project::{self, Codec, Container, Produce, Subtitles};
use naivepost::roles::Language;

const ITEM: &str = "§08-produce#6-details-confirmed-against-the-code-verification-pass";

fn language(code: &str, tag: &str, name: &str) -> Language {
    Language {
        code: code.to_string(),
        tag: tag.to_string(),
        name: name.to_string(),
    }
}

fn cue(text: &str, s: f64, e: f64) -> subs::Cue {
    subs::Cue {
        text: text.to_string(),
        s,
        e,
        pos: String::new(),
    }
}

#[test]
fn sec_08_produce_6_details_confirmed_against_the_code_verification_pass_s4_mux_and_stored_defaults(
) {
    assert_eq!(
        ITEM,
        "§08-produce#6-details-confirmed-against-the-code-verification-pass"
    );
    let list = [
        language("de", "deu", "Deutsch"),
        language("fr", "fra", "Français"),
    ];
    assert_eq!(
        details::language_tag("de", &list),
        ("deu".to_string(), "Deutsch".to_string())
    );
    assert_eq!(
        details::language_tag("nl", &list),
        ("und".to_string(), "NL".to_string())
    );
    assert_eq!(details::UNDETERMINED_TAG, "und");

    let dir = temp_dir("mux");
    let (video, audio, out) = (dir.join("v.mp4"), dir.join("a.m4a"), dir.join("final.mp4"));
    let tracks = [
        ("de", Path::new("produce/clips/final.de.srt")),
        ("nl", Path::new("produce/clips/final.nl.srt")),
    ];
    let settings = Produce {
        subtitles: Subtitles::TrackInFile,
        ..Default::default()
    };
    let argv = render::mux_command(&video, &audio, &tracks, &settings, &out, &list);
    let line = argv.join(" ");
    // Two streams plus one input per track, append-only, so a later filter's [N:a] still points at its own file.
    assert_eq!(
        argv.iter().filter(|a| a.as_str() == "-i").count(),
        4,
        "{line}"
    );
    // `-metadata:s:s:<n>` names the subtitle stream; its value follows.
    let tagged: Vec<String> = argv
        .windows(2)
        .filter(|w| w[0].starts_with("-metadata:s:s:") && w[1].starts_with("language="))
        .map(|w| format!("{}:{}", w[0].trim_start_matches("-metadata:"), w[1]))
        .collect();
    assert_eq!(
        tagged,
        ["s:s:0:language=deu", "s:s:1:language=und"],
        "{argv:?}"
    );
    let named: Vec<String> = argv
        .windows(2)
        .filter(|w| w[0].starts_with("-metadata:s:s:") && w[1].starts_with("title="))
        .map(|w| format!("{}:{}", w[0].trim_start_matches("-metadata:"), w[1]))
        .collect();
    assert_eq!(named, ["s:s:0:title=Deutsch", "s:s:1:title=NL"], "{argv:?}");
    // Burned-in asks for nothing in the container, whatever tracks the caller handed.
    let burned =
        render::mux_command(&video, &audio, &tracks, &Produce::default(), &out, &list).join(" ");
    assert!(
        !burned.contains("-c:s"),
        "burned-in muxes no track: {burned}"
    );

    // webm carries no subtitle stream whatever the tick says, and §6 wants that said.
    let webm = Produce {
        container: Container::Webm,
        subtitles: Subtitles::TrackInFile,
        ..Default::default()
    };
    let argv = render::mux_command(
        &video,
        &audio,
        &tracks,
        &webm,
        &dir.join("final.webm"),
        &list,
    );
    assert!(
        !argv.join(" ").contains("-c:s"),
        "no track survives a webm mux: {}",
        argv.join(" ")
    );
    assert!(
        !argv.join(" ").contains("-c:s"),
        "and no subtitle codec is even asked for"
    );
    assert_eq!(
        details::WEBM_SRT_LOG,
        "webm cannot carry an srt track — the subtitles are the files beside the video"
    );
    // Webm never reaches the codec question; mp4 takes mov_text, mkv takes srt.
    let (_, webm_tracks) =
        screen::apply_container_rules(Container::Webm, Codec::Vp9, Subtitles::TrackInFile);
    assert_eq!(webm_tracks, Subtitles::None);
    assert_eq!(render::subtitle_codec(Container::Mp4), "mov_text");
    assert_eq!(render::subtitle_codec(Container::Mkv), "srt");

    // An unknown stored mode reads as none, not burned-in; an unoffered resolution falls back to the default.
    assert_eq!(details::stored_subtitle_mode(false), Subtitles::None);
    assert_eq!(details::stored_subtitle_mode(true), Subtitles::TrackInFile);
    assert_eq!(
        details::stored_resolution(false),
        Produce::default().resolution
    );
    assert_eq!(details::stored_resolution(true), project::Resolution::P1080);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sec_08_produce_6_details_confirmed_against_the_code_verification_pass_s6_translation() {
    assert_eq!(
        ITEM,
        "§08-produce#6-details-confirmed-against-the-code-verification-pass"
    );
    // A cue's line breaks go out as " / " so one cue is one numbered entry, and come back as breaks.
    let two_lines = cue("first row\nsecond row", 0.0, 2.0);
    assert_eq!(subs::sent_text(&two_lines), "first row / second row");
    assert_eq!(
        subs::keep_breaks("erste zeile\nzweite zeile"),
        "erste zeile\nzweite zeile"
    );

    // A cue with no words is never sent, so never counted missing nor re-asked.
    let empty = cue("", 0.0, 2.0);
    assert!(subs::sent_text(&empty).is_empty());
    let original = vec![(1usize, "one".to_string()), (2, "two".to_string())];
    let mut batch = subs::Batch::new((0, 2));
    batch.translate_line(1, "eins").unwrap();
    assert_eq!(
        batch.missing(),
        vec![2],
        "only the line that was asked for and not answered"
    );

    // Read back by number (number, optional dot, tab or space); bad lines are skipped, the last answer wins.
    let answers = naivepost::produce_translate_ask::parse_numbered(
        "1\teins\n2 zwei\n3. drei\nthis line has no number\n9 not asked\n2 zwei later",
        &[1, 2, 3],
    );
    assert_eq!(answers.get(&1).map(String::as_str), Some("eins"));
    assert_eq!(answers.get(&2).map(String::as_str), Some("zwei later"));
    assert_eq!(answers.get(&3).map(String::as_str), Some("drei"));
    assert_eq!(
        answers.len(),
        3,
        "skipped, never shifted, and nothing unasked: {answers:?}"
    );

    let mut got = BTreeMap::new();
    got.insert(1, "eins".to_string());
    let merged = subs::merge("de", &original, &got);
    assert_eq!(merged.still_missing, vec![2]);
    assert_eq!(merged.lines.len(), 2);
    let warning = merged
        .warning
        .expect("the log names what stayed untranslated");
    assert!(warning.contains("subtitles: de"), "{warning}");
    assert!(warning.contains('2'), "the line number is named: {warning}");

    // Only a complete track is cached: a partial answer cached is a partial answer forever.
    assert!(subs::cached(true));
    assert!(!subs::cached(false));

    // P.policy.subtitleRowChars = 42: rebalanced at the middle, no word dropped.
    let long = "the quick brown fox jumps over the lazy dog and then keeps running for a while";
    let wrapped = subs::wrap(long);
    assert_eq!(wrapped.lines().count(), 2, "{wrapped}");
    let mut kept: Vec<&str> = Vec::new();
    for row in wrapped.lines() {
        kept.extend(row.split_whitespace());
        assert!(
            row.chars().count() <= subs::ROW_CHARS,
            "row over the width: {row}"
        );
    }
    assert_eq!(
        kept,
        long.split_whitespace().collect::<Vec<&str>>(),
        "no word lost"
    );
    assert_eq!(subs::wrap("one\n two"), "one\n two");

    // The last cue extends to P.policy.subtitleMinSeconds (0.8); gaps close to P.policy.subtitleHoldSeconds (1.2).
    let tail = subs::tidy(&[cue("the last line", 30.0, 30.2)]);
    assert_eq!(tail.len(), 1);
    assert!(
        (tail[0].e - tail[0].s - subs::MIN_SECONDS).abs() < 1e-9,
        "{:?}",
        tail[0]
    );
    let near = subs::tidy(&[cue("one", 0.0, 1.0), cue("two", 2.0, 3.0)]);
    assert_eq!(near[0].e, 2.0, "a gap under the hold is not a blank screen");
    let far = subs::tidy(&[cue("one", 0.0, 1.0), cue("two", 5.0, 6.0)]);
    assert_eq!(far[0].e, 1.0, "4 s of gap is a breath and stays one");
}

/// A `Materials` with nothing behind it, leaked because a local cannot outlive the borrow `Materials` holds.
fn bare_materials(
    cues: naivepost::produce_exec::Cues,
) -> naivepost::produce_exec::Materials<'static> {
    let exists: &'static dyn Fn(&str) -> bool = Box::leak(Box::new(|_file: &str| true));
    let fx_for: &'static dyn Fn(&naivepost::cut::Seg) -> Vec<naivepost::cut::Fx> =
        Box::leak(Box::new(|_seg: &naivepost::cut::Seg| Vec::new()));
    let wav_of: &'static dyn Fn(&naivepost::narration::Entry) -> Option<std::path::PathBuf> =
        Box::leak(Box::new(|_line: &naivepost::narration::Entry| None));
    let wav_seconds: &'static dyn Fn(&naivepost::narration::Entry) -> Option<f64> =
        Box::leak(Box::new(|_line: &naivepost::narration::Entry| Some(2.5)));
    let source_file: &'static dyn Fn(&naivepost::produce_render::Clip) -> Option<(String, f64)> =
        Box::leak(Box::new(|clip: &naivepost::produce_render::Clip| {
            Some(("/media/take.mp4".to_string(), clip.seg_s))
        }));
    let base_of: &'static dyn Fn(&naivepost::cut::Seg) -> String =
        Box::leak(Box::new(|_seg: &naivepost::cut::Seg| String::new()));
    let words: &'static dyn Fn(&naivepost::produce_render::Clip) -> Vec<subs::Word> =
        Box::leak(Box::new(|_clip: &naivepost::produce_render::Clip| {
            Vec::new()
        }));
    let translate: &'static naivepost::produce_translate::Ask = Box::leak(Box::new(
        |_lang: &str, wanted: &[usize]| -> Result<BTreeMap<usize, String>, String> {
            Ok(wanted
                .iter()
                .map(|number| (*number, format!("translated {number}")))
                .collect())
        },
    ));
    let sources: &'static dyn Fn() -> Vec<project::Source> = Box::leak(Box::new(Vec::new));
    let probe: &'static dyn Fn(&std::path::Path) -> Option<(i32, i32)> =
        Box::leak(Box::new(|_file: &std::path::Path| None));
    naivepost::produce_exec::Materials {
        exists,
        fx_for,
        src_shape: (1920, 1080),
        wav_of,
        source_file,
        on_recording: true,
        footage_left: &naivepost::produce_render::unknown_footage,
        filmed_runs: &[],
        base_of,
        wav_seconds,
        cues,
        words,
        translate,
        sources,
        probe,
    }
}

/// One 10-second clip on a real tree with the caller's narration lines (`plan` builds its cues from those).
fn plan_run(
    tree: &naivepost::layout::Tree,
    settings: Produce,
    lines: Vec<naivepost::narration::Entry>,
) -> naivepost::produce_flow::Run {
    crate::common::produce_run(
        Some(naivepost::cut::Cut {
            segs: vec![naivepost::cut::Seg {
                s: 0.0,
                e: 10.0,
                ..Default::default()
            }],
            aspect: "16:9".into(),
            ..Default::default()
        }),
        tree,
        lines,
        settings,
        &project::Project::default(),
        None,
        naivepost::narrate_screen::CAPTIONS.to_string(),
    )
}

#[test]
fn sec_08_produce_6_details_confirmed_against_the_code_verification_pass_s_mux_tags_each_track_by_code_and_name(
) {
    assert_eq!(
        ITEM,
        "§08-produce#6-details-confirmed-against-the-code-verification-pass"
    );
    let list = [
        language("de", "deu", "Deutsch"),
        language("fr", "fra", "Français"),
    ];
    let dir = temp_dir("mux-tags");
    let (video, audio, out) = (dir.join("v.mp4"), dir.join("a.m4a"), dir.join("final.mp4"));
    let tracks = [
        ("de", Path::new("produce/clips/final.de.srt")),
        ("nl", Path::new("produce/clips/final.nl.srt")),
    ];
    let settings = Produce {
        subtitles: Subtitles::TrackInFile,
        ..Default::default()
    };
    let argv = render::mux_command(&video, &audio, &tracks, &settings, &out, &list);
    // `-metadata:s:s:<n>` names the subtitle stream; its value follows.
    let tagged: Vec<String> = argv
        .windows(2)
        .filter(|w| w[0].starts_with("-metadata:s:s:") && w[1].starts_with("language="))
        .map(|w| format!("{}:{}", w[0].trim_start_matches("-metadata:"), w[1]))
        .collect();
    let named: Vec<String> = argv
        .windows(2)
        .filter(|w| w[0].starts_with("-metadata:s:s:") && w[1].starts_with("title="))
        .map(|w| format!("{}:{}", w[0].trim_start_matches("-metadata:"), w[1]))
        .collect();
    // Checked against `language_tag`'s own answers, so the mux and the rule cannot drift apart.
    let (de_tag, de_name) = details::language_tag("de", &list);
    let (nl_tag, nl_name) = details::language_tag("nl", &list);
    // A language spelled by its name is the same language: the page ticks names, the policy holds codes.
    assert_eq!(
        details::language_tag("German", &list),
        details::language_tag("de", &list),
        "a name and its code tag alike"
    );
    assert_eq!(de_tag, "deu");
    assert_eq!(de_name, "Deutsch");
    assert_eq!(nl_tag, details::UNDETERMINED_TAG);
    assert_eq!(nl_name, "NL");
    assert_eq!(
        tagged,
        [
            format!("s:s:0:language={de_tag}"),
            format!("s:s:1:language={nl_tag}")
        ],
        "{argv:?}"
    );
    assert_eq!(
        named,
        [
            format!("s:s:0:title={de_name}"),
            format!("s:s:1:title={nl_name}")
        ],
        "{argv:?}"
    );
    // Never the stream's own index as its language.
    for index in 0..tracks.len() {
        assert!(
            !argv
                .iter()
                .any(|a| *a == format!("s:{index}:language={index}")),
            "a track tagged with its index names no language: {argv:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// §6 "each subtitle track is its own input", asked of the live planner: own language first, then translations.
#[test]
fn sec_08_produce_6_details_confirmed_against_the_code_verification_pass_s_mux_one_input_per_subtitle_track(
) {
    assert_eq!(
        ITEM,
        "§08-produce#6-details-confirmed-against-the-code-verification-pass"
    );
    let (root, tree) = common::tree_in("mux-tracks");
    let settings = Produce {
        subtitles: Subtitles::TrackInFile,
        ..Default::default()
    };
    // One narration line in the single clip, so `plan` puts one cue on the sheet.
    let run = plan_run(
        &tree,
        settings.clone(),
        vec![naivepost::narration::Entry {
            s: 1.0,
            e: 3.0,
            text: "a thing said".to_string(),
            ..Default::default()
        }],
    );
    let cues = naivepost::produce_exec::Cues {
        all: vec![cue("a thing said", 1.0, 3.0)],
        languages: vec!["de".to_string(), "fr".to_string()],
        session_language: "en".to_string(),
        ..Default::default()
    };
    let plan = naivepost::produce_exec::plan(&run, &tree, &bare_materials(cues));
    assert!(
        !plan.cues.all.is_empty(),
        "the run's own line reached the sheet, or there is nothing to mux"
    );
    let argv = plan.mux.argv.join(" ");
    assert_eq!(
        plan.mux.argv.iter().filter(|a| a.as_str() == "-i").count(),
        4,
        "the joined file plus own language plus two translations: {argv}"
    );
    // Each track mapped from its own input, after the joined file's: input 1 + its index.
    for index in 0..3 {
        assert!(
            plan.mux
                .argv
                .windows(2)
                .any(|w| w == ["-map".to_string(), format!("{}:0", index + 1)]),
            "track {index} mapped: {argv}"
        );
    }
    // Own language first (bare-stem sheet in scratch), then `.de`, then `.fr`: the order of the sidecars.
    let positions: Vec<usize> = ["final.srt", "final.de.srt", "final.fr.srt"]
        .iter()
        .map(|name| {
            plan.mux
                .argv
                .iter()
                .position(|a| a.ends_with(name))
                .unwrap_or_else(|| panic!("{name} is not an input of the mux: {argv}"))
        })
        .collect();
    assert_eq!(
        positions,
        {
            let mut sorted = positions.clone();
            sorted.sort();
            sorted
        },
        "the session's own track comes first: {argv}"
    );
    assert_eq!(
        plan.mux
            .argv
            .iter()
            .filter(|a| a.starts_with("language="))
            .count(),
        3,
        "every track carries a language tag: {argv}"
    );
    assert_eq!(
        plan.mux
            .argv
            .iter()
            .filter(|a| a.starts_with("title="))
            .count(),
        3,
        "and every track carries a name: {argv}"
    );
    // With no `SUBTITLE_LANGUAGES` written the app's own three answer, so translations carry their tag and name.
    assert!(
        plan.mux
            .argv
            .windows(2)
            .any(|w| w == ["-metadata:s:s:1", "language=deu"]),
        "{argv}"
    );
    assert!(
        plan.mux
            .argv
            .windows(2)
            .any(|w| w == ["-metadata:s:s:1", "title=German"]),
        "{argv}"
    );
    assert!(
        plan.mux
            .argv
            .windows(2)
            .any(|w| w == ["-metadata:s:s:2", "title=French"]),
        "{argv}"
    );
    assert_eq!(
        plan.sidecars.len(),
        3,
        "{:?}",
        plan.sidecars
            .iter()
            .map(|s| &s.language)
            .collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// §6's webm half on the live plan: the run says where the subtitles are instead.
#[test]
fn sec_08_produce_6_details_confirmed_against_the_code_verification_pass_s_webm_never_gets_a_text_track(
) {
    assert_eq!(
        ITEM,
        "§08-produce#6-details-confirmed-against-the-code-verification-pass"
    );
    let (root, tree) = common::tree_in("mux-webm");
    let settings = Produce {
        container: Container::Webm,
        subtitles: Subtitles::TrackInFile,
        ..Default::default()
    };
    let run = plan_run(
        &tree,
        settings.clone(),
        vec![naivepost::narration::Entry {
            s: 1.0,
            e: 3.0,
            text: "a thing said".to_string(),
            ..Default::default()
        }],
    );
    let cues = naivepost::produce_exec::Cues {
        all: vec![cue("a thing said", 1.0, 3.0)],
        languages: vec!["de".to_string()],
        session_language: "en".to_string(),
        ..Default::default()
    };
    let plan = naivepost::produce_exec::plan(&run, &tree, &bare_materials(cues));
    assert!(
        !plan.cues.all.is_empty(),
        "the run has something to say, which is what makes the note owed"
    );
    let argv = plan.mux.argv.join(" ");
    assert!(
        !argv.contains("-c:s"),
        "no track survives a webm mux: {argv}"
    );
    assert!(
        !argv.contains("-c:s"),
        "and no subtitle codec is even asked for: {argv}"
    );
    assert!(!argv.contains("final.de.srt"), "{argv}");
    assert!(
        plan.webm_without_track,
        "and the run knows to say why afterwards"
    );
    assert_eq!(
        details::WEBM_SRT_LOG,
        "webm cannot carry an srt track — the subtitles are the files beside the video"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// §6's stamp half; a writable stamp still says the hash it wrote.
#[test]
fn sec_08_produce_6_details_confirmed_against_the_code_verification_pass_s_unwritable_stamp_says_so_and_never_fails_the_run(
) {
    assert_eq!(
        ITEM,
        "§08-produce#6-details-confirmed-against-the-code-verification-pass"
    );
    let clean_ran = naivepost::produce_exec::Ran {
        muxed: true,
        encoded: vec!["c000_x".into()],
        ..Default::default()
    };
    assert!(
        clean_ran.clean(),
        "a run that muxed and failed nothing may write its stamp"
    );

    // The writable case first, so the failure below cannot be confused with a broken argument.
    let (root, tree) = common::tree_in("stamp-ok");
    let plan = naivepost::produce_exec::Plan {
        stamp: "abc123".to_string(),
        ..plan_materials_plan(&tree)
    };
    let mut lines: Vec<String> = Vec::new();
    let wrote = naivepost::produce_exec::write_stamp(&plan, &tree, &clean_ran, |line| {
        lines.push(line.to_string())
    });
    assert!(wrote, "a writable stamp is written");
    assert!(
        lines.iter().any(|l| *l == stamp::wrote_stamp_log("abc123")),
        "the success line names the hash: {lines:?}"
    );
    assert_eq!(stamp::read_stamp(&tree).as_deref(), Some("abc123"));

    // A directory takes the stamp path: unwritable for any user, unlike a chmod that root ignores.
    std::fs::remove_file(tree.final_stamp()).unwrap();
    std::fs::create_dir_all(tree.final_stamp()).unwrap();
    let mut said: Vec<String> = Vec::new();
    let ok = naivepost::produce_exec::write_stamp(&plan, &tree, &clean_ran, |line| {
        said.push(line.to_string())
    });
    assert!(!ok, "an unwritable stamp is not a written stamp");
    assert!(
        said.iter().any(
            |l| l.starts_with("    produce: could not write the render stamp (")
                && l.ends_with("\u{2014} the next \u{25b6} will encode again")
        ),
        "the failure is said in §6's words: {said:?}"
    );
    assert!(
        said.iter()
            .any(|l| *l == details::stamp_unwritable_log(&path_error(&tree))),
        "and the sentence is the one §6 quotes, carrying the write's own error: {said:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// The message `fs::write` gives when the stamp path is a directory.
fn path_error(tree: &naivepost::layout::Tree) -> String {
    match std::fs::write(tree.final_stamp(), b"x") {
        Ok(()) => panic!("the stamp path was supposed to be occupied by a directory"),
        Err(why) => format!("{}: {why}", tree.final_stamp().display()),
    }
}

/// A `Plan` with only what `write_stamp` reads.
fn plan_materials_plan(tree: &naivepost::layout::Tree) -> naivepost::produce_exec::Plan {
    naivepost::produce_exec::Plan {
        scratch_files: Vec::new(),
        speaking: false,
        captions_warning: None,
        speech: Vec::new(),
        clips: Vec::new(),
        plan_logs: Vec::new(),
        cues: naivepost::produce_exec::Cues::default(),
        burns: Vec::new(),
        encodes: Vec::new(),
        join: None,
        mux: naivepost::produce_exec::Command {
            step: "muxing",
            log: String::new(),
            argv: Vec::new(),
        },
        translated: Vec::new(),
        sidecars: Vec::new(),
        webm_without_track: false,
        stamp: String::new(),
        video: tree.final_video("mp4"),
        scratch: tree.clips_dir(),
        commands: Vec::new(),
    }
}

#[test]
fn sec_08_produce_6_details_confirmed_against_the_code_verification_pass_s_stored_subtitle_mode_and_resolution_fall_back_one_row_at_a_time(
) {
    assert_eq!(
        ITEM,
        "§08-produce#6-details-confirmed-against-the-code-verification-pass"
    );
    let (root, _tree) = common::tree_in("stored-words");

    // A misspelt subtitle mode, with the rest of the block stated.
    std::fs::write(
        root.join("naivepost.json"),
        r#"{"produce": {"container": "mkv", "codec": "h265", "subtitles": "sidcar", "crf": 19, "game_volume": 0.4}}"#,
    )
    .unwrap();
    let (loaded, report) =
        project::load_report(&root).expect("a stale word does not stop the load");
    assert_eq!(
        loaded.produce.subtitles,
        Subtitles::None,
        "§6: an unknown mode reads as none in the video"
    );
    assert_eq!(
        loaded.produce.container,
        Container::Mkv,
        "the container row kept its value"
    );
    assert_eq!(loaded.produce.codec, Codec::H265, "and the codec's");
    assert_eq!(loaded.produce.crf, 19, "and the crf's");
    assert!(
        (loaded.produce.game_volume - 0.4).abs() < 1e-9,
        "and the bed's: {}",
        loaded.produce.game_volume
    );
    assert_eq!(
        loaded.produce.resolution,
        project::Resolution::P1080,
        "a row the file never named keeps the default"
    );
    assert!(
        report
            .iter()
            .any(|l| l.contains("\"sidcar\"") && l.contains("none in the video")),
        "the report names the stale word and what it became: {report:?}"
    );

    // An unoffered resolution, with a KNOWN subtitle mode beside it: only the resolution falls back.
    std::fs::write(
        root.join("naivepost.json"),
        r#"{"produce": {"container": "mkv", "subtitles": "trackinfile", "resolution": "4k", "crf": 19, "translate": ["de", "fr"], "mono": true, "vfr": true}}"#,
    )
    .unwrap();
    let (loaded, report) =
        project::load_report(&root).expect("a stale resolution does not stop the load");
    assert_eq!(
        loaded.produce.resolution,
        project::Resolution::P1080,
        "the row's default"
    );
    assert_eq!(
        loaded.produce.subtitles,
        Subtitles::TrackInFile,
        "and the good row is untouched"
    );
    assert_eq!(loaded.produce.crf, 19);
    assert_eq!(
        loaded.produce.translate,
        vec!["de".to_string(), "fr".to_string()]
    );
    assert!(
        loaded.produce.mono,
        "the ticks survive a stale neighbour too (and the dropped `vfr` key beside them costs nothing)"
    );
    assert!(
        report
            .iter()
            .any(|l| l.contains("\"4k\"") && l.contains("1080p")),
        "{report:?}"
    );

    // A current file: nothing fell back, so nothing is said.
    std::fs::write(
        root.join("naivepost.json"),
        r#"{"produce": {"container": "mkv", "subtitles": "trackinfile", "resolution": "720p", "crf": 21}}"#,
    )
    .unwrap();
    let (loaded, report) = project::load_report(&root).expect("a current project loads");
    assert_eq!(
        loaded.produce,
        Produce {
            container: Container::Mkv,
            subtitles: Subtitles::TrackInFile,
            resolution: project::Resolution::P720,
            crf: 21,
            ..Default::default()
        },
        "read exactly as written"
    );
    assert!(
        report.is_empty(),
        "a project that says nothing stale gets no notes: {report:?}"
    );

    // §6's legacy keys.
    std::fs::write(
        root.join("naivepost.json"),
        r#"{"produce": {"subs": "sidecar", "subs_from": "transcript", "bare": true, "game_vol": 0.0, "container": "webm"}}"#,
    )
    .unwrap();
    let (loaded, report) = project::load_report(&root).expect("a legacy project loads");
    assert_eq!(
        loaded.produce.subtitles,
        Subtitles::None,
        "subs: \"sidecar\" is none in the video"
    );
    assert!(
        (loaded.produce.game_volume - 0.0).abs() < 1e-9,
        "a stored 0 is silence"
    );
    assert!(
        !loaded.produce.blurred_edges,
        "bare is the negation of the blurred tick"
    );
    assert_eq!(loaded.produce.container, Container::Webm);
    assert!(
        report.iter().any(|l| l.contains("subs_from")),
        "subs_from is reported as dropped: {report:?}"
    );
    assert!(
        !report.iter().any(|l| l.contains("read row by row")),
        "no fallback was needed here: {report:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// What §6's two fallback functions answer is what the loader applied.
#[test]
fn sec_08_produce_6_details_confirmed_against_the_code_verification_pass_s_stored_mode_is_asked_on_a_live_read(
) {
    assert_eq!(
        ITEM,
        "§08-produce#6-details-confirmed-against-the-code-verification-pass"
    );
    assert_eq!(details::stored_subtitle_mode(false), Subtitles::None);
    assert_eq!(details::stored_subtitle_mode(true), Subtitles::TrackInFile);
    assert_eq!(
        details::stored_resolution(false),
        project::Produce::default().resolution
    );
    let (root, _tree) = common::tree_in("stored-seam");
    std::fs::write(
        root.join("naivepost.json"),
        r#"{"produce": {"subtitles": "burnedin-but-spelt-wrong"}}"#,
    )
    .unwrap();
    let (loaded, _) = project::load_report(&root).expect("loads");
    assert_eq!(
        loaded.produce.subtitles,
        details::stored_subtitle_mode(false),
        "the loader applied the same door this test calls"
    );
    std::fs::write(
        root.join("naivepost.json"),
        r#"{"produce": {"resolution": "8k"}}"#,
    )
    .unwrap();
    let (loaded, _) = project::load_report(&root).expect("loads");
    assert_eq!(
        loaded.produce.resolution,
        details::stored_resolution(false),
        "and so for the resolution"
    );
    let _ = std::fs::remove_dir_all(&root);
}
