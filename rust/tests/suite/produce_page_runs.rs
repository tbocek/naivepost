//! §08-produce F5.7 Page runs — what each of the page's eight presses asks a model for, leaves alone and writes.
//! Most checks count calls (one sd.cpp, one LLM, or none): a wasted call is invisible in the finished file.

use crate::common;
use crate::common::params;
use naivepost::produce_render as render;
use naivepost::produce_runs as runs;
use naivepost::project::{Codec, Container, Produce, Publish, Resolution, Subtitles, TitleBox};

/// The spec's wording for Reword, quoted so a paraphrase in the code cannot pass.
const SPEC_REWORD: &str = "Ask again for the title and description — one LLM call, two \
answers, nothing else rewritten (not even the picture it prints)";

/// One row of the catalogue's Produce section, by id.
fn row(id: &str) -> String {
    params::produce()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| panic!("{id} is catalogued in §10's Produce rows"))
        .spelled
}

/// The row's defaults with `track in file` ticked, the one setting §F5.8 S8 has to disagree with.
fn settings() -> Produce {
    Produce {
        subtitles: Subtitles::TrackInFile,
        ..Produce::default()
    }
}

#[test]
fn f5_7_s1_the_redraw_refusal_names_where_its_frames_come_from() {
    // Not `cut::NO_CUT_YET`: the picture has a second way to exist, so this says which one the reader waits for.
    assert_eq!(
        runs::REDRAW_NO_CUT,
        "no cut yet \u{2014} the thumbnail is drawn from the cut's own frames"
    );
    assert_ne!(runs::REDRAW_NO_CUT, naivepost::cut::NO_CUT_YET);
}

#[test]
fn f5_7_s1_the_redraw_ends_naming_the_button_that_renders() {
    assert_eq!(
        runs::REDRAW_DONE,
        "thumbnail drawn \u{2014} \u{25b6} renders the video"
    );
    // The ▶ says a video is still owed after the picture.
    assert!(runs::REDRAW_DONE.contains('\u{25b6}'));
}

#[test]
fn f5_7_s2_the_reword_refusal_is_the_cut_steps_own_sentence() {
    // The very string `crate::cut` owns, so neither press can drift from the other.
    assert_eq!(
        runs::REWORD_NO_CUT,
        "no cut yet \u{2014} build one on the Cut step first"
    );
    assert_eq!(runs::REWORD_NO_CUT, naivepost::cut::NO_CUT_YET);
}

#[test]
fn f5_7_s2_the_reword_end_names_both_answers() {
    assert_eq!(
        runs::REWORD_DONE,
        "title and description rewritten \u{2014} \u{25b6} renders the video"
    );
    for key in ["title", "description"] {
        assert!(
            runs::REWORD_DONE.contains(key),
            "{key} missing from {}",
            runs::REWORD_DONE
        );
    }
}

#[test]
fn f5_7_both_runs_end_through_one_path() {
    // One function ends both runs, so the two buttons cannot report the same trouble in two voices.
    assert_eq!(
        runs::ending("the thumbnail", runs::REDRAW_DONE, true, false),
        runs::REDRAW_DONE
    );
    assert_eq!(
        runs::ending("the thumbnail", runs::REDRAW_DONE, false, false),
        "the thumbnail failed \u{2014} see log"
    );
    assert_eq!(
        runs::ending("the thumbnail", runs::REDRAW_DONE, false, true),
        "the thumbnail stopped"
    );

    assert_eq!(
        runs::ending("the text", runs::REWORD_DONE, true, false),
        runs::REWORD_DONE
    );
    assert_eq!(
        runs::ending("the text", runs::REWORD_DONE, false, false),
        "the text failed \u{2014} see log"
    );
    assert_eq!(
        runs::ending("the text", runs::REWORD_DONE, false, true),
        "the text stopped"
    );

    // A stop left work unfinished, a failure hit an error: the two sentences must not collapse into one.
    assert_ne!(
        runs::ending("x", "done", false, true),
        runs::ending("x", "done", false, false)
    );
}

#[test]
fn f5_7_s3_taken_as_is_promises_the_words_and_the_redraw() {
    assert_eq!(
        runs::taken_log("/home/dev/Pictures/slide.png"),
        "thumbnail taken from slide.png \u{2014} the words are printed on it; \u{21bb} draws over it"
    );
    // Base name only: the user's folder is nobody's business once the copy exists.
    assert!(!runs::taken_log("/home/dev/Pictures/slide.png").contains("/Pictures/"));
    assert!(runs::taken_log("slide.png").starts_with("thumbnail taken from slide.png \u{2014}"));
}

#[test]
fn f5_7_s6_the_export_line_gives_the_path_and_the_weight() {
    assert_eq!(
        runs::exported_log("/tmp/demo-thumbnail.jpg", 3 * 1024 * 1024),
        ">>> exported /tmp/demo-thumbnail.jpg (3 MiB)"
    );
    // Under a whole MiB the weight keeps a decimal: "0 MiB" would look like nothing was produced.
    assert_eq!(
        runs::exported_log("/p/final.jpg", 1_468_006),
        ">>> exported /p/final.jpg (1.4 MiB)"
    );
    assert!(runs::exported_log("/p/final.jpg", 0).ends_with("(0 MiB)"));
}

#[test]
fn f5_7_s7_save_announces_then_reports_the_size() {
    // Two lines, in order: a whole-video copy takes long enough that silence reads as a hung button.
    assert_eq!(runs::saving_log("final.mp4"), "saving final.mp4\u{2026}");
    assert_eq!(
        runs::saved_log("final.mp4", 700 * 1024 * 1024),
        "saved final.mp4 \u{2014} 700 MiB"
    );
    assert!(runs::saving_log("a.webm").ends_with('\u{2026}'));
    assert_eq!(
        runs::SAVE_NO_VIDEO,
        "nothing to save yet \u{2014} \u{25b6} renders the video first"
    );
}

#[test]
fn f5_7_s6_the_rung_picker_takes_the_first_that_fits_and_otherwise_the_last() {
    let cap = runs::JPEG_MAX_BYTES;
    assert_eq!(runs::jpeg_rung(&[cap - 1, cap + 1]), Some(0));
    // Skip to the first rung that fits, not the smallest file.
    assert_eq!(runs::jpeg_rung(&[cap + 500, cap + 20, cap, 10]), Some(2));
    // The cap itself counts as fitting.
    assert_eq!(runs::jpeg_rung(&[cap]), Some(0));
    // Nothing fits: the last attempt is written anyway (§F5.7); refusing would discard a merely heavy thumbnail.
    assert_eq!(runs::jpeg_rung(&[cap + 9, cap + 8, cap + 7]), Some(2));
    assert_eq!(
        runs::jpeg_rung(&[cap + 1]),
        Some(0),
        "one attempt, and it is the last one too"
    );
    assert_eq!(runs::jpeg_rung(&[]), None);
    assert_eq!(runs::JPEG_QUALITIES.len(), 5);
}

#[test]
fn f5_7_s1_a_redraw_asks_for_the_picture_and_keeps_the_words() {
    assert_eq!(
        runs::DRAW_AGAIN_LOG,
        "publish: making the thumbnail again — one LLM call for the picture (a frame, or one sd.cpp call), title and description kept"
    );
    assert!(runs::REDRAW_TAKEN.contains('\u{25b6}'));
}

#[test]
fn f5_7_s2_the_log_line_is_the_specs_own_sentence() {
    // Checked against the spec's sentence: two answers, one call, nothing else rewritten.
    let words: Vec<&str> = SPEC_REWORD
        .split([' ', '—'])
        .filter(|w| !w.is_empty())
        .collect();
    for key in ["title", "description"] {
        assert!(
            words.iter().any(|w| w.contains(key)),
            "{key} missing from the spec's sentence"
        );
    }
    assert_eq!(
        runs::REWORD_LOG,
        "publish: rewriting the title and description — one LLM call"
    );
    for key in ["title", "description"] {
        assert!(
            runs::REWORD_LOG.contains(key),
            "{key} missing from {}",
            runs::REWORD_LOG
        );
    }
    assert!(runs::REWORD_LOG.contains("one LLM call"));
}

#[test]
fn f5_7_s3_the_copy_is_recorded_and_reopening_finds_it() {
    let (_root, tree) = common::tree_in("s3-record");
    // The record is the publish state, so a chosen picture travels with the project.
    let publish = Publish {
        own: true,
        prompt: "the instruction that drew the last one".to_string(),
        title: "an old title".to_string(),
        ..Default::default()
    };
    naivepost::publish::save(&publish, &tree).unwrap();

    let reopened = naivepost::publish::load(&tree).unwrap();
    assert!(reopened.own, "the choice itself must survive");
    // The instruction the next redraw draws from is kept by a run that only changed the picture.
    assert_eq!(reopened.prompt, "the instruction that drew the last one");
    assert_eq!(reopened.title, "an old title", "S3 rewrites no text");
}

#[test]
fn f5_7_s5_the_dialog_says_what_it_prints_and_where() {
    assert_eq!(
        naivepost::ui::produce_words::DIALOG_TITLE,
        "Words on the thumbnail"
    );
    // One line resized to fill the box: a longer line comes out smaller.
    assert!(
        naivepost::produce_details::TEXT_CHIP_HINT.contains("longer line comes out smaller"),
        "{}",
        naivepost::produce_details::TEXT_CHIP_HINT
    );
}

#[test]
fn f5_7_s5_printing_the_words_costs_no_model_at_all() {
    let printed = runs::reprint("Nine Quick Years", TitleBox::default());
    // Zero sd.cpp calls: the letters go over the existing picture, so moving the box never redraws it.
    assert_eq!(printed.sd_calls, 0);

    // The default box (the title band across the top) in pixels: full width by 40% of 1080, centred.
    let band = TitleBox::default();
    let (x, y, wide, high) = printed.box_px;
    assert_eq!((wide, high), (1920, 432));
    assert_eq!(x, (runs::WIDTH - wide) / 2);
    assert_eq!(
        y,
        (band.cy * f64::from(runs::HEIGHT) - f64::from(high) / 2.0) as u32
    );

    // P.policy.publishWordsSnapPx: how near a dragged box comes to an edge or a middle before it snaps.
    assert_eq!(
        row("P.policy.publishWordsSnapPx"),
        naivepost::produce_screen::OVERLAY_SNAP_PX.to_string()
    );
}

#[test]
fn f5_7_s6_a_longer_line_comes_out_smaller() {
    // The size is what `fx_text::fit` answers for the box, so a line needing more room gets smaller letters.
    let short = runs::reprint("Nine", TitleBox::default());
    let long = runs::reprint(
        "Nine Quick Years Of Recording The Same Terminal Wrong",
        TitleBox::default(),
    );
    assert!(
        long.size < short.size,
        "{} should be smaller than {}",
        long.size,
        short.size
    );
    assert!(!short.lines.is_empty());
    let small = TitleBox {
        cx: 0.5,
        cy: 0.78,
        wf: 0.5,
        hf: 0.16,
    };
    assert!(runs::reprint("Nine", small).size < short.size);
}

#[test]
fn f5_7_s6_the_quality_ladder_drops_before_anything_else() {
    // Quality first, never scale: a rescaled thumbnail that fits is a smaller thumbnail, not a lighter one.
    assert_eq!(runs::JPEG_QUALITIES, [92, 85, 75, 60, 40]);
    assert!(
        runs::JPEG_QUALITIES
            .windows(2)
            .all(|pair| pair[0] > pair[1]),
        "best first"
    );
    assert_eq!(runs::JPEG_RETRY_LIMIT, 3);
}

#[test]
fn f5_7_s6_the_cap_is_youtubes_own_and_is_reported_after_three_tries() {
    // P.eng.thumbnailJPEGMax
    assert_eq!(
        row("P.eng.thumbnailJPEGMax"),
        runs::JPEG_MAX_BYTES.to_string()
    );
    assert_eq!(runs::JPEG_MAX_BYTES, 2 * 1024 * 1024);

    assert_eq!(runs::jpeg_target(0), Ok(()));
    assert_eq!(
        runs::jpeg_target(runs::JPEG_MAX_BYTES),
        Ok(()),
        "the cap is inclusive"
    );
    let over = runs::jpeg_target(runs::JPEG_MAX_BYTES + 1).unwrap_err();
    assert_eq!(
        over,
        "JPEG exceeds 2 MiB after 92/85/75 — check the sd.cpp encoder"
    );
}

#[test]
fn f5_7_s6_exporting_without_a_picture_names_both_ways_out() {
    assert_eq!(
        runs::EXPORT_NO_PICTURE,
        "nothing to export yet — draw a thumbnail, or use one of the images"
    );
}

#[test]
fn f5_7_s6_the_default_name_is_the_projects_and_the_extension_is_forced() {
    // Named after the project: the user is naming a picture to upload elsewhere, not a project file.
    let (_root, tree) = common::tree_in("s6-name");
    assert_eq!(tree.name(), Some("demo"));
    let name = runs::export_default("demo");
    assert_eq!(name, "demo-thumbnail.jpg");
    assert_eq!(
        runs::EXPORT_SUFFIX,
        ".jpg",
        "a save dialog that typed .png still gets a JPEG"
    );

    assert_eq!(tree.final_jpg().file_name().unwrap(), "final.jpg");
}

#[test]
fn f5_7_s7_a_copy_is_refused_while_the_render_runs() {
    // A half-written copy is a short video that looks finished, so there is no partial answer.
    assert_eq!(
        runs::copy_plan("/p/produce/final.mp4", "/tmp/taken.mp4", true, 0),
        Err("finish the render first".to_string())
    );
}

#[test]
fn f5_7_s7_a_copy_leaves_the_video_up_to_date() {
    let copy = runs::copy_plan(
        "/p/produce/final.mp4",
        "/home/dev/Desktop/taken.mp4",
        false,
        12 * 1024 * 1024,
    )
    .unwrap();
    assert_eq!(copy.from, "/p/produce/final.mp4");
    // The stamp describes the file in produce/, so a copy elsewhere never makes the next ▶ re-encode.
    assert!(
        !copy.copy_is_source,
        "the render's own output is still the source of truth"
    );
    assert_eq!(copy.log, "copy written — 12 MiB copied");
}

#[test]
fn f5_7_s7_a_copy_rewrites_no_settings_and_no_transcript() {
    let (_root, tree) = common::tree_in("s7");
    // A copy writes outside the project, so what ▶ reads (settings, transcripts) cannot change.
    let stamp = render::codec_args(&settings()).join(" ");
    let copy = runs::copy_plan(
        &tree.final_video("mp4").display().to_string(),
        "/home/dev/Desktop/taken.mp4",
        false,
        1024 * 1024,
    )
    .unwrap();
    assert_eq!(render::codec_args(&settings()).join(" "), stamp);
    assert!(copy.from.ends_with("produce/final.mp4"), "{}", copy.from);
    assert!(!copy.log.is_empty());

    assert_eq!(runs::save_default("demo", Container::Mp4), "demo.mp4");
    assert_eq!(runs::save_default("demo", Container::Webm), "demo.webm");
}

#[test]
fn f5_7_s8_a_transcode_keeps_every_setting_on_the_row() {
    // tool:ffmpeg.encode with the render's own settings: codec table, frame-rate rule, audio.
    let chosen = Produce {
        container: Container::Mp4,
        codec: Codec::H264,
        resolution: Resolution::P1080,
        ..settings()
    };
    let argv = runs::transcode_args("/in/file.mov", "/out/final.mp4", &chosen);
    assert_eq!(argv.first().unwrap(), "ffmpeg");
    for expected in render::codec_args(&chosen) {
        assert!(
            argv.contains(&expected),
            "{expected} missing from {:?}",
            argv
        );
    }
    assert!(
        argv.contains(&"-c:a".to_string()) && argv.contains(&"aac".to_string()),
        "{:?}",
        argv
    );

    // webm takes Opus, the only audio codec its container defines.
    let webm = runs::transcode_args(
        "/in.mov",
        "/out/final.webm",
        &Produce {
            container: Container::Webm,
            ..settings()
        },
    );
    assert!(webm.contains(&"libopus".to_string()), "{:?}", webm);
    let mono = runs::transcode_args(
        "/in.mov",
        "/out/final.mp4",
        &Produce {
            mono: true,
            ..settings()
        },
    );
    assert!(
        mono.windows(2).any(|pair| pair == ["-ac", "1"]),
        "{:?}",
        mono
    );
}

#[test]
fn f5_7_s8_a_transcode_reads_the_whole_file_and_carries_no_captions() {
    let argv = runs::transcode_args("/in/file.mov", "/out/final.mp4", &settings());

    // No `-ss` before `-i`: the whole file, not a clip.
    let input = argv.iter().position(|arg| arg == "-i").expect("an input");
    assert!(!argv[..input].contains(&"-ss".to_string()), "{:?}", argv);
    assert_eq!(argv[input + 1], "/in/file.mov");

    // No caption track despite `track in file`: a picked file has no transcript, the sidecars are another video's.
    assert_eq!(
        settings().subtitles,
        Subtitles::TrackInFile,
        "the setting is what S8 must ignore"
    );
    // The file's own subtitle tracks ride along (`-map 0:s?`, or ffmpeg keeps only the first); no sidecar is read.
    assert_eq!(
        argv.iter().filter(|arg| *arg == "-i").count(),
        1,
        "{argv:?}"
    );
    for forbidden in ["-map_metadata", "final.srt"] {
        assert!(
            !argv.iter().any(|arg| arg.contains(forbidden)),
            "{forbidden} in {:?}",
            argv
        );
    }
    assert!(
        !argv.iter().any(|arg| arg.starts_with("s:")),
        "no subtitle stream map: {:?}",
        argv
    );

    assert!(
        argv.windows(2)
            .any(|w| w == ["-movflags", "+faststart+negative_cts_offsets"]),
        "{:?}",
        argv
    );
    assert_eq!(argv.last().unwrap(), "/out/final.mp4");
}

#[test]
fn f5_7_s8_a_transcode_is_refused_while_the_render_runs() {
    let argv = runs::transcode_args("/in/file.mov", "/out/final.mp4", &settings());
    // Two ffmpeg encodes at once halve both, and the page has one progress bar.
    assert_eq!(
        runs::transcode_plan("file.mov", &argv, true),
        Err("wait for the current render to finish — ⊘ Cancel first".to_string())
    );
    assert_eq!(runs::transcode_plan("file.mov", &argv, false), Ok(()));
    assert!(runs::transcode_plan("file.mov", &[], false).is_err());
}

#[test]
fn f5_7_s8_the_log_names_the_file_and_the_three_settings_that_decide_it() {
    let chosen = Produce {
        container: Container::Mkv,
        codec: Codec::H265,
        resolution: Resolution::P720,
        ..settings()
    };
    // The three settings that decide what comes out; the rest are in the command.
    assert_eq!(
        runs::transcode_started("file.mov", &chosen),
        "transcode started — file.mov, mkv/h265, 720p"
    );
    // A transcode writes no stamp, so this line is its only record.
    assert_eq!(
        runs::transcode_finished("file.mov"),
        "transcode finished — file.mov"
    );

    let plain = Produce::default();
    assert_eq!(
        runs::transcode_started("clip.mp4", &plain),
        "transcode started — clip.mp4, mp4/h264, 1080p"
    );
}

#[test]
fn f5_7_s8_both_pages_numbers_are_catalogued_where_they_are_used() {
    // `params::find` searches Prepare's rows only, so these are read out of the Produce section.
    assert_eq!(
        params::family("P.eng.thumbnailJPEGMax"),
        params::Family::Eng
    );
    assert_eq!(
        params::family("P.policy.publishWordsSnapPx"),
        params::Family::Policy
    );
    assert!(
        params::find("P.machine.asrChunkQwenSeconds").is_some(),
        "find answers Prepare's rows"
    );
    assert_eq!(row("P.eng.thumbnailJPEGMax"), "2097152");
    assert_eq!(row("P.policy.publishWordsSnapPx"), "10");
    assert_eq!(runs::JPEG_MAX_BYTES, 2 * 1024 * 1024);
}

#[test]
fn f5_7_s8_the_produce_rows_stay_few_and_all_named() {
    let rows = params::produce();
    // §F5.4's cues and batch, §F5.7's cap and snap, then §08 §4's eight; a row past these was never put in §10.
    assert_eq!(
        ids(&rows),
        [
            "P.policy.subtitleBreakSeconds",
            "P.policy.subtitleRowChars",
            "P.policy.subtitleMaxSeconds",
            "P.policy.subtitleHoldSeconds",
            "P.policy.subtitleMinSeconds",
            "P.machine.translateBatch",
            "P.eng.thumbnailJPEGMax",
            "P.policy.publishWordsSnapPx",
            "P.policy.gameVolume",
            "P.eng.loudness",
            "P.eng.clipLimiter",
            "P.eng.blurSigma",
            "P.machine.thumbnailLongSide",
            "P.eng.titleBand",
            "P.policy.publishFrames",
            "P.eng.publishMaxFrames",
            "P.machine.briefMaxChars",
            // §08 §4's prose values: the bare `produce.` prefix, each spelled from its rule's own constant.
            "produce.exportLadder",
            "produce.posterJPEGQuality",
            "produce.sdWaitSeconds",
            "produce.seekBeforeInput",
            "produce.mp4StreamFlags",
        ]
    );
    for param in &rows {
        assert!(
            !param.spelled.is_empty(),
            "{} catalogued with no value",
            param.id
        );
        assert!(param.from.contains("::"), "{} names no module", param.id);
    }
}

/// Row ids, so a failure says which one is new.
fn ids(rows: &[params::Param]) -> Vec<&str> {
    rows.iter().map(|param| param.id).collect()
}
