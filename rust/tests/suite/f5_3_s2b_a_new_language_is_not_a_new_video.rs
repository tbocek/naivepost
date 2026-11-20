// 08 F5.3 S2b (2026-11-20, the person: "I just want a German translation, why did it ask me to overwrite?"). The stamp
// weighs Translate, so a tick alone made the finished video stale and ▶ offered a full encode. When the stored stamp
// is these settings' with Translate as the video carries it, only the languages changed: the new ones are translated
// off `final.srt`, the dropped ones taken out, and the tracks set again with picture and sound copied.

use naivepost::produce_subtitles::{parse_srt, srt_text, Cue};
use naivepost::produce_subtitles_only::{carried, languages_only, run};
use naivepost::project::{Container, Produce, Subtitles};
use std::collections::BTreeMap;

fn cue(s: f64, e: f64, text: &str, pos: &str) -> Cue {
    Cue {
        s,
        e,
        text: text.into(),
        pos: pos.into(),
    }
}

#[test]
fn f5_3_s2b_the_video_s_own_sheet_reads_back() {
    let cues = vec![
        cue(
            0.487,
            6.087,
            "Hello, and welcome to today's lecture.\nToday I have Michael here.",
            "",
        ),
        cue(6.087, 12.007, "is co-founder", "top"),
        cue(3600.5, 3602.25, "Thanks.", "center"),
    ];
    let back = parse_srt(&srt_text(&cues));
    assert_eq!(back.len(), 3);
    for (read, wrote) in back.iter().zip(&cues) {
        assert!(
            (read.s - wrote.s).abs() < 0.0015 && (read.e - wrote.e).abs() < 0.0015,
            "{read:?}"
        );
        assert_eq!(
            (read.text.as_str(), read.pos.as_str()),
            (wrote.text.as_str(), wrote.pos.as_str())
        );
    }
    assert!(parse_srt("not a sheet").is_empty());
}

#[test]
fn f5_3_s2b_only_the_languages_changed_is_told_apart() {
    // A stand-in stamp: the settings' Translate as written, the rest of the hash fixed.
    let stamp_of =
        |with: &Produce| format!("crf={} translate={}", with.crf, with.translate.join(","));
    let german = Produce {
        translate: vec!["German".into()],
        ..Default::default()
    };
    let before = Produce {
        translate: vec![],
        ..german.clone()
    };
    assert!(
        languages_only(Some(&stamp_of(&before)), &german, &[], &stamp_of),
        "German ticked on a video with none"
    );
    assert!(
        languages_only(
            Some(&stamp_of(&german)),
            &before,
            &["de".to_string()],
            &stamp_of
        ),
        "German unticked on a video that carries it (the tick stored by name)"
    );
    let re_encoded = Produce {
        crf: 30,
        ..german.clone()
    };
    assert!(
        !languages_only(Some(&stamp_of(&before)), &re_encoded, &[], &stamp_of),
        "the quality changed too: an encode"
    );
    assert!(
        !languages_only(None, &german, &[], &stamp_of),
        "never rendered"
    );
}

#[test]
fn f5_3_s2b_german_is_added_without_an_encode() {
    let dir = std::env::temp_dir().join(format!("np-subs-only-{}", std::process::id()));
    let project = dir.join("demo.naivepost");
    std::fs::create_dir_all(project.join("produce")).unwrap();
    let tree = naivepost::layout::Tree::new(&project).unwrap();
    let video = tree.final_video("mp4");
    // A finished video of three seconds with its English track, and its sheet beside it.
    let own = cue(0.2, 2.5, "Hello and welcome.", "");
    std::fs::write(tree.final_srt(None), srt_text(std::slice::from_ref(&own))).unwrap();
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=160x90:r=30:d=3",
            "-f",
            "lavfi",
            "-i",
            "sine=d=3",
            "-i",
        ])
        .arg(tree.final_srt(None))
        .args([
            "-map",
            "0",
            "-map",
            "1",
            "-map",
            "2",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
            "-c:s",
            "mov_text",
            "-shortest",
        ])
        .arg(&video)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success());
    let picture_before = probe(&video, "v");
    let settings = Produce {
        container: Container::Mp4,
        subtitles: Subtitles::TrackInFile,
        translate: vec!["German".into()],
        ..Default::default()
    };
    let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let noted = asked.clone();
    let ask = move |code: &str, lines: &[usize]| -> Result<BTreeMap<usize, String>, String> {
        noted.borrow_mut().push(code.to_string());
        Ok(lines
            .iter()
            .map(|at| (*at, "Hallo und willkommen.".to_string()))
            .collect())
    };
    let languages = naivepost::roles::languages_or_built_in("");
    let mut logged = Vec::new();
    let spawn = |command: &naivepost::produce_exec::Command| -> Result<(), String> {
        assert!(
            command.argv.iter().any(|a| a == "copy"),
            "picture and sound copied: {:?}",
            command.argv
        );
        let ok = std::process::Command::new(&command.argv[0])
            .args(&command.argv[1..])
            .status()
            .map_err(|e| e.to_string())?;
        ok.success()
            .then_some(())
            .ok_or_else(|| "ffmpeg failed".to_string())
    };
    let said = run(
        &tree,
        &settings,
        "en",
        &[],
        &languages,
        &ask,
        &mut |line| logged.push(line.to_string()),
        &spawn,
    )
    .expect("done");
    assert_eq!(asked.borrow().len(), 1, "one request: {:?}", asked.borrow());
    assert!(
        asked.borrow()[0].contains("INTO German"),
        "only German is asked for: {:?}",
        asked.borrow()
    );
    let german = std::fs::read_to_string(tree.final_srt(Some("de"))).expect("final.de.srt");
    assert!(german.contains("Hallo und willkommen."));
    assert!(tree.final_vtt(Some("de")).is_file());
    assert_eq!(
        probe(&video, "s"),
        "mov_text\nmov_text",
        "two tracks in the file now"
    );
    assert_eq!(
        probe(&video, "v"),
        picture_before,
        "the picture is the one it was"
    );
    assert!(
        said.contains("German added") && said.contains("nothing was encoded"),
        "{said}"
    );
    assert_eq!(carried(&tree, &languages), vec!["de".to_string()]);
    // Unticked again: taken out of the file and beside it.
    let none = Produce {
        translate: vec![],
        ..settings
    };
    let said = run(
        &tree,
        &none,
        "en",
        &["de".to_string()],
        &languages,
        &ask,
        &mut |_| {},
        &spawn,
    )
    .expect("done");
    assert!(!tree.final_srt(Some("de")).is_file() && !tree.final_vtt(Some("de")).is_file());
    assert_eq!(probe(&video, "s"), "mov_text", "one track again");
    assert!(said.contains("German taken out"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The codec of each stream of one kind, and for the picture also its frame count, as ffprobe reads them.
fn probe(video: &std::path::Path, kind: &str) -> String {
    let entries = if kind == "v" {
        "stream=codec_name,nb_frames,bit_rate"
    } else {
        "stream=codec_name"
    };
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            kind,
            "-show_entries",
            entries,
            "-of",
            "csv=p=0",
        ])
        .arg(video)
        .output()
        .expect("ffprobe runs");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}
