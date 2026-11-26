//! §08-produce §4 parameters used — every id §4 names has a row built from its rule's constant, exercised
//! through that rule, or is asserted absent; checked against `params::produce()` and each value's owner.

use crate::common;
use crate::common::params;
use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::Seg;
use naivepost::produce_embed as embed;
use naivepost::produce_render as render;
use naivepost::produce_runs as runs;
use naivepost::produce_screen as screen;
use naivepost::produce_stamp as stamp;
use naivepost::produce_subtitles as subs;
use naivepost::project::{self, Container, Produce, Resolution, TitleBox};
use naivepost::shell::Page;
use naivepost::ui;

/// One row of this section's own list.
fn row(id: &str) -> params::Param {
    params::produce()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| {
            let ids: Vec<&str> = params::produce().iter().map(|param| param.id).collect();
            panic!("{id} is in §08's §4 list and so must be catalogued; this section holds {ids:?}")
        })
}

/// Any page's row by id (`params::find` answers Prepare's list only).
fn anywhere(id: &str) -> Option<params::Param> {
    params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .chain(crate::common::params_narrate::rows())
        .chain(params::produce())
        .find(|param| param.id == id)
}

/// Compared as a number: `params::num` trims a trailing zero, so a string would pin a spelling.
fn number(id: &str) -> f64 {
    row(id)
        .spelled
        .parse()
        .unwrap_or_else(|_| panic!("{id} spells a number"))
}

fn settings() -> Produce {
    Produce::default()
}

#[test]
fn sec_08_produce_4_parameters_used_s1_the_shortest_clip_and_the_bed_under_the_narration() {
    // P.eng.minClipSeconds — 0.5, filed under §6 because the speed clamp reads the same number.
    let floor = anywhere("P.eng.minClipSeconds").expect("minClipSeconds is catalogued");
    assert_eq!(floor.spelled, "0.5");
    assert_eq!(naivepost::tools::cutpass::MIN_CLIP_SECONDS, 0.5);

    let short = Seg {
        s: 10.0,
        e: 10.4,
        ..Default::default()
    };
    let (clips, logs) = render::plan_clips(
        &[short],
        |_| Vec::new(),
        "16:9",
        |_| true,
        &[],
        (1920, 1080),
        true,
        render::unknown_footage,
    );
    assert!(clips.is_empty(), "{clips:?}");
    assert_eq!(logs.len(), 1, "{logs:?}");
    assert!(
        logs[0].contains("too short to render, dropped"),
        "{}",
        logs[0]
    );

    assert_eq!(number("P.policy.gameVolume"), 0.22);
    assert_eq!(settings().game_volume, 0.22);
    let clip = render::Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 5.0,
        rate: 1.0,
        lines: vec![render::Placed {
            entry_index: 0,
            at: 0.3,
            tempo: 1.0,
            extend: 0.0,
            text: String::new(),
            speech: 2.0,
        }],
        voice_files: vec!["narrate/line1.wav".into()],
        ..Default::default()
    };
    let chain = crate::common::audio_graph(&clip, &settings());
    assert!(chain.contains("volume=0.22"), "{chain}");
}

#[test]
fn sec_08_produce_4_parameters_used_s2_the_cue_bounds_and_the_translation_batch() {
    // Each row must read as its module's constant, so a change on one side fails here.
    assert_eq!(number("P.policy.subtitleBreakSeconds"), 0.6);
    assert_eq!(
        row("P.policy.subtitleBreakSeconds").spelled,
        subs::SUBBREAK_SECONDS.to_string()
    );
    assert_eq!(
        row("P.policy.subtitleRowChars").spelled,
        subs::ROW_CHARS.to_string()
    );
    assert_eq!(row("P.policy.subtitleRowChars").spelled, "42");
    assert_eq!(number("P.policy.subtitleMaxSeconds"), 6.0);
    assert_eq!(
        row("P.policy.subtitleMaxSeconds").spelled,
        subs::MAX_SECONDS.to_string()
    );
    assert_eq!(number("P.policy.subtitleHoldSeconds"), 1.2);
    assert_eq!(
        row("P.policy.subtitleHoldSeconds").spelled,
        subs::HOLD_SECONDS.to_string()
    );
    assert_eq!(number("P.policy.subtitleMinSeconds"), 0.8);
    assert_eq!(
        row("P.policy.subtitleMinSeconds").spelled,
        subs::MIN_SECONDS.to_string()
    );
    assert_eq!(
        row("P.machine.translateBatch").spelled,
        subs::BATCH.to_string()
    );
    assert_eq!(row("P.machine.translateBatch").spelled, "150");
}

#[test]
fn sec_08_produce_4_parameters_used_s3_fitting_a_line_to_its_clip() {
    // The three fitting numbers resolve exactly once, whichever section (§7 or §07) carries them.
    assert_eq!(anywhere("P.eng.narrationMaxTempo").unwrap().spelled, "1.25");
    assert_eq!(render::MAX_TEMPO, 1.25);
    assert_eq!(
        anywhere("P.eng.narrationMaxExtendSeconds").unwrap().spelled,
        "4"
    );
    assert_eq!(render::MAX_EXTEND_SECONDS, 4.0);
    assert_eq!(
        anywhere("P.eng.narrationTailSeconds").unwrap().spelled,
        "0.2"
    );
    assert_eq!(render::TAIL_SECONDS, 0.2);

    let (placed, logs) = render::fit(&[(0, 0.3, 5.5)], 2.0);
    assert!(logs.is_empty(), "{logs:?}");
    assert_eq!(placed[0].extend, 4.0, "grown to the ceiling and no further");

    let (placed, logs) = render::fit(&[(0, 0.3, 60.0)], 2.0);
    assert!(placed[0].extend <= 4.0);
    assert!(
        placed[0].tempo <= 1.25 + f64::EPSILON,
        "tempo {}",
        placed[0].tempo
    );
    let joined = logs.join("\n");
    assert!(joined.contains("does not fit"), "{joined}");
    assert!(joined.contains("sped up 1.25x"), "{joined}");
}

#[test]
fn sec_08_produce_4_parameters_used_s4_the_loudness_target_and_the_ceiling() {
    // tool:ffmpeg.encode; rows are read out of the filter strings, so a change to what ffmpeg is sent moves them.
    assert!(
        render::LOUDNORM.contains("loudnorm=I=-14:TP=-1.5:LRA=11"),
        "{}",
        render::LOUDNORM
    );
    assert_eq!(row("P.eng.loudness").spelled, "I -14, TP -1.5, LRA 11");
    assert_eq!(render::LIMITER, "alimiter=limit=0.891:level=disabled");
    assert_eq!(row("P.eng.clipLimiter").spelled, "-1 dBFS (0.891)");

    // The limiter sits last, after the narration's bed: a ceiling before the mix would let the mix clip.
    let clip = render::Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 5.0,
        rate: 1.0,
        lines: vec![render::Placed {
            entry_index: 0,
            at: 0.3,
            tempo: 1.0,
            extend: 0.0,
            text: String::new(),
            speech: 2.0,
        }],
        voice_files: vec!["narrate/line1.wav".into()],
        ..Default::default()
    };
    let chain = crate::common::audio_graph(&clip, &settings());
    let bed = chain.find("volume=0.22").expect("the bed");
    let limiter = chain.find(render::LIMITER).expect("the limiter");
    let format = chain
        .find("aformat=sample_fmts=fltp:sample_rates=48000")
        .expect("the format");
    assert!(bed < limiter && limiter < format, "{chain}");
}

#[test]
fn sec_08_produce_4_parameters_used_s5_the_thumbnails_size_and_band() {
    // 1280 on the LONG edge, so a tall picture is not 1280 turned sideways.
    assert_eq!(number("P.machine.thumbnailLongSide"), 1280.0);
    assert_eq!(screen::THUMB_LONG_SIDE, 1280);
    // No aspect → the footage's own shape; §2's default when even that is unknown is 16:9.
    assert_eq!(screen::thumb_box("", 0, 0), (1280, 720));
    assert_eq!(screen::thumb_box("source", 0, 0), (1280, 720));
    assert_eq!(screen::thumb_box("9:16", 1080, 1920), (720, 1280));
    assert_eq!(screen::thumb_box("", 4000, 3000), (1280, 960));
    for box_ in [
        screen::thumb_box("", 0, 0),
        screen::thumb_box("9:16", 1080, 1920),
        screen::thumb_box("", 4000, 3000),
        screen::thumb_box("1:1", 500, 500),
    ] {
        assert_eq!(box_.0 % 2, 0, "{box_:?} has an odd edge");
        assert_eq!(box_.1 % 2, 0, "{box_:?} has an odd edge");
        assert!(
            box_.0.max(box_.1) <= screen::THUMB_LONG_SIDE,
            "{box_:?} leaves the tier"
        );
    }

    assert_eq!(row("P.eng.titleBand").spelled, "{0.5, 0.25, 1, 0.4}");
    assert_eq!(
        TitleBox::default(),
        TitleBox {
            cx: 0.5,
            cy: 0.25,
            wf: 1.0,
            hf: 0.4
        }
    );
}

#[test]
fn sec_08_produce_4_parameters_used_s5_three_frames_to_start_and_eight_at_most() {
    assert_eq!(row("P.policy.publishFrames").spelled, "3");
    assert_eq!(naivepost::produce_upload_frames::SPREAD_COUNT, 3);
    let seeded: Vec<String> = (0..3).map(|n| format!("project:frame{n}.jpg")).collect();
    // The first of the frames is the base the image model edits.
    let record = project::Publish {
        frames: seeded,
        ..Default::default()
    };
    assert_eq!(
        naivepost::publish::base(&record),
        Some("project:frame0.jpg")
    );

    // The ninth frame is refused rather than dropped silently.
    assert_eq!(row("P.eng.publishMaxFrames").spelled, "8");
    assert_eq!(screen::MAX_IMAGES, 8);
    let mut frames: Vec<String> = (0..8).map(|n| format!("f{n}")).collect();
    assert!(!screen::add_image(&mut frames, "f8"));
    assert_eq!(frames.len(), 8);
    // One rule, not two numbers: seeding never overfills the row.
    const { assert!(naivepost::produce_upload_frames::SPREAD_COUNT <= screen::MAX_IMAGES) };
}

#[test]
fn sec_08_produce_4_parameters_used_s6_the_encoder_settings_are_stored_state() {
    // Stored per project (§A), so no `P.*` id: the defaults are what the page shows and what the encoder gets.
    let settings = settings();
    assert_eq!(settings.container, Container::Mp4);
    assert_eq!(settings.codec, project::Codec::H264);
    assert_eq!(settings.crf, 24);
    assert_eq!(render::preset_name(settings.preset), "slow");
    assert_eq!(settings.resolution, Resolution::P1080);
    assert_eq!(render::frame_rate_name(settings.frame_rate), "30");
    assert_eq!(settings.audio_kbps, 128);
    // The same twelve on the page and in the settings (08 §1).
    assert_eq!(screen::SETTINGS_ROWS.len(), 12);

    let argv = render::codec_args(&settings).join(" ");
    assert!(argv.contains("libx264"), "{argv}");
    assert!(argv.contains("-crf 24"), "{argv}");
    assert!(argv.contains("-preset slow"), "{argv}");

    // A flipped setting makes the video stale: settings are one of the stamp's seven groups, hashed in full.
    let segs = vec![Seg::default()];
    let sources = vec![project::Source::default()];
    let aspect = String::new();
    let voice = String::new();
    let first = stamp::Input {
        settings: &settings,
        segs: &segs,
        lines: &[],
        sources: &sources,
        aspect: &aspect,
        voice: &voice,
        fx: &[],
        shape: (1920, 1080),
        rows: &crate::common::NO_ROWS,
        shift: &crate::common::NO_SHIFT,
        placed: &crate::common::NO_SHIFT,
    };
    let mut slower = settings.clone();
    slower.crf = 23;
    let second = stamp::Input {
        settings: &slower,
        segs: &segs,
        lines: &[],
        sources: &sources,
        aspect: &aspect,
        voice: &voice,
        fx: &[],
        shape: (1920, 1080),
        rows: &crate::common::NO_ROWS,
        shift: &crate::common::NO_SHIFT,
        placed: &crate::common::NO_SHIFT,
    };
    fn facts(_: &std::path::Path) -> (u64, u64) {
        (10, 20)
    }
    fn wav(_: &naivepost::narration::Entry) -> Option<std::path::PathBuf> {
        None
    }
    let facts_fn = facts;
    let wav_fn = wav;
    assert_ne!(
        first.stamp_of(wav_fn, facts_fn),
        second.stamp_of(wav_fn, facts_fn)
    );
    let named = (first)
        .parts_named(wav_fn, facts_fn)
        .into_iter()
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    assert!(named.contains(&"settings"), "{named:?}");
}

#[test]
fn sec_08_produce_4_parameters_used_s7_input_order_and_the_faststart_flags() {
    // tool:ffmpeg.encode: the seek goes before -i, so a clip at 40 minutes does not decode 40 minutes first.
    let clip = render::Clip {
        no: 1,
        seg_s: 12.5,
        on_screen: 5.0,
        rate: 1.0,
        ..Default::default()
    };
    let argv = render::encode_command_with(
        &clip,
        &settings(),
        &[("picture", Some("media/talk.mkv"))],
        None,
        std::path::Path::new("produce/final.mp4"),
        false,
        (clip).seg_s,
    );
    let ss = argv.iter().position(|a| a == "-ss").expect("-ss");
    let input = argv.iter().position(|a| a == "-i").expect("-i");
    assert!(ss < input, "{argv:?}");

    // The faststart flags are mp4's only: they exist to stop that container writing a negative-CTS start.
    let video = std::path::Path::new("produce/video.mp4");
    let audio = std::path::Path::new("produce/audio.m4a");
    let out = std::path::Path::new("produce/final.mp4");
    let mp4 = render::mux_command(video, audio, &[], &settings(), out, &[]).join(" ");
    // Both are MOVFLAGS: `-negative_cts_offsets on` as an option of its own is refused by ffmpeg.
    assert!(!mp4.contains("-negative_cts_offsets"), "{mp4}");
    for flag in [
        "-movflags +faststart+negative_cts_offsets",
        "-use_editlist 0",
    ] {
        assert!(mp4.contains(flag), "{flag} missing from {mp4}");
    }
    for container in [Container::Mkv, Container::Webm] {
        let mut other = settings();
        other.container = container;
        let line = render::mux_command(video, audio, &[], &other, out, &[]).join(" ");
        assert!(
            !line.contains("faststart"),
            "{container:?} should carry none: {line}"
        );
        assert!(!line.contains("use_editlist"), "{line}");
    }
}

#[test]
fn sec_08_produce_4_parameters_used_s7_the_servers_deadlines_the_poster_and_the_ladder() {
    // sd.cpp's timeouts are §10 prose with no `P.` row, so nothing is catalogued under an sd id.
    for section in [
        params::prepare(),
        params::cut(),
        params::effects(),
        crate::common::params_narrate::rows(),
        params::produce(),
    ] {
        for param in section {
            assert!(
                !(param.id.starts_with("P.eng.sd") || param.id.starts_with("P.machine.sd")),
                "{} is a row nothing reads",
                param.id
            );
        }
    }
    // The app's own server deadline, audio.cpp's unload (20 s), is §10 prose (`P.eng.audiocppUnloadSeconds`).
    assert_eq!(naivepost::services::UNLOAD_TIMEOUT.as_secs(), 20);
    assert_eq!(naivepost::services::SD_PORT, 1234);

    // Poster quality: the ffmpeg rung for §F5.5's "JPEG 90".
    assert_eq!(embed::POSTER_QSCALE, "2");
    let argv = embed::poster_command(
        std::path::Path::new("publish/thumbnail.png"),
        std::path::Path::new("produce/final.jpg"),
    )
    .join(" ");
    assert!(argv.contains("-q:v 2"), "{argv}");

    assert_eq!(number("P.eng.thumbnailJPEGMax"), 2_097_152.0);
    assert_eq!(runs::JPEG_MAX_BYTES, 2 * 1024 * 1024);
    assert_eq!(runs::JPEG_QUALITIES, [92, 85, 75, 60, 40]);
    assert!(
        runs::JPEG_QUALITIES
            .windows(2)
            .all(|pair| pair[0] > pair[1]),
        "best first"
    );
    let over = runs::jpeg_target(runs::JPEG_MAX_BYTES + 1).unwrap_err();
    assert_eq!(
        over,
        "JPEG exceeds 2 MiB after 92/85/75 — check the sd.cpp encoder"
    );
}

#[test]
fn sec_08_produce_4_parameters_used_s8_the_brief_bound_and_the_one_row_per_parameter() {
    assert_eq!(number("P.machine.briefMaxChars"), 120_000.0);
    let rows = params::produce()
        .into_iter()
        .filter(|p| p.id == "P.machine.briefMaxChars")
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 1, "exactly one row for the brief bound");
    assert_eq!(rows[0].from, "produce_upload::BRIEF_MAX_CHARS");

    // One row per parameter: the two fitting numbers §4 borrows from F4.3 live in §7.
    let in_produce = params::produce()
        .into_iter()
        .filter(|p| p.id == "P.eng.narrationTailSeconds")
        .count();
    assert_eq!(in_produce, 0, "its home is narrate()");
    assert_eq!(
        crate::common::params_narrate::rows()
            .into_iter()
            .filter(|p| p.id == "P.eng.narrationTailSeconds")
            .count(),
        1
    );
    let in_produce = params::produce()
        .into_iter()
        .filter(|p| p.id == "P.eng.narrationMaxExtendSeconds")
        .count();
    assert_eq!(in_produce, 0);
    assert_eq!(
        crate::common::params_narrate::rows()
            .into_iter()
            .filter(|p| p.id == "P.eng.narrationMaxExtendSeconds")
            .count(),
        1
    );
}

#[test]
fn sec_08_produce_4_parameters_used_s9_the_sections_rows_are_exactly_these() {
    let ids: Vec<&str> = params::produce().iter().map(|param| param.id).collect();
    assert_eq!(
        ids,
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
            // §4's prose values: the bare `produce.` prefix, each spelled from its rule's own constant.
            "produce.exportLadder",
            "produce.posterJPEGQuality",
            "produce.sdWaitSeconds",
            "produce.seekBeforeInput",
            "produce.mp4StreamFlags",
        ]
    );
    // §10's spelling only, no invented second id.
    assert!(!ids.contains(&"P.eng.jpegMaxBytes"), "{ids:?}");
    let unique: std::collections::HashSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "one row per parameter");
}

/// A stamp input over `settings` with everything else empty, so only the settings group can differ.
fn stamp_input<'a>(
    settings: &'a Produce,
    segs: &'a [Seg],
    sources: &'a [project::Source],
) -> stamp::Input<'a> {
    stamp::Input {
        settings,
        segs,
        lines: &[],
        sources,
        aspect: "",
        voice: "",
        fx: &[],
        shape: (1920, 1080),
        rows: &crate::common::NO_ROWS,
        shift: &crate::common::NO_SHIFT,
        placed: &crate::common::NO_SHIFT,
    }
}

fn no_facts(_: &std::path::Path) -> (u64, u64) {
    (10, 20)
}
fn no_wav(_: &naivepost::narration::Entry) -> Option<std::path::PathBuf> {
    None
}

#[test]
fn sec_08_produce_4_parameters_used_s10_the_export_ladder_and_the_poster_quality_have_rows() {
    let ladder = row("produce.exportLadder");
    // Every rung appears, best first, and the reported ones are those `jpeg_target` names.
    for rung in runs::JPEG_QUALITIES {
        assert!(
            ladder.spelled.contains(&rung.to_string()),
            "{} omits {rung}",
            ladder.spelled
        );
    }
    let order = runs::JPEG_QUALITIES;
    let mut at = 0usize;
    for rung in &order {
        let found = ladder
            .spelled
            .find(&rung.to_string())
            .unwrap_or_else(|| panic!("{} lacks {rung}", ladder.spelled));
        assert!(
            found >= at,
            "the ladder must read best first: {}",
            ladder.spelled
        );
        at = found;
    }
    assert_eq!(
        ladder.from,
        "produce_runs::JPEG_QUALITIES + JPEG_RETRY_LIMIT"
    );
    let poster = row("produce.posterJPEGQuality");
    assert_eq!(poster.spelled, format!("-q:v {}", embed::POSTER_QSCALE));
    assert_eq!(poster.from, "produce_embed::POSTER_QSCALE");
    // Exactly one row each: a second spelling would be a second opinion about one number.
    for id in ["produce.exportLadder", "produce.posterJPEGQuality"] {
        assert_eq!(
            params::produce().into_iter().filter(|p| p.id == id).count(),
            1,
            "{id} twice"
        );
    }
}

#[test]
fn sec_08_produce_4_parameters_used_s11_the_sd_wait_and_the_command_rules_have_rows() {
    use naivepost::bodies::sd_waits;
    use naivepost::services::Kind;
    // Read from the function the drawing legs call, so the row cannot quote a deadline the code stopped setting.
    let waits = row("produce.sdWaitSeconds");
    assert_eq!(waits.from, "bodies::sd_waits");
    for kind in [
        Kind::Capabilities,
        Kind::SubmitImage,
        Kind::PollImage,
        Kind::CancelImage,
    ] {
        let wait = sd_waits(kind).unwrap_or_else(|| panic!("{kind:?} has no sd.cpp wait"));
        assert!(
            waits
                .spelled
                .contains(&format!("{}s", wait.timeout.as_secs())),
            "{} omits {kind:?}'s {}s timeout",
            waits.spelled,
            wait.timeout.as_secs()
        );
        if let Some(gap) = wait.interval {
            assert!(
                waits.spelled.contains(&format!("every {}s", gap.as_secs())),
                "{}",
                waits.spelled
            );
        }
    }
    let seek = row("produce.seekBeforeInput");
    assert_eq!(seek.spelled, "-ss before -i");
    let clip = render::Clip {
        no: 2,
        seg_s: 40.5,
        on_screen: 5.0,
        rate: 1.0,
        ..Default::default()
    };
    let argv = render::encode_command_with(
        &clip,
        &settings(),
        &[("picture", Some("media/take.mkv"))],
        None,
        std::path::Path::new("produce/final.mp4"),
        false,
        (clip).seg_s,
    );
    let ss = argv
        .iter()
        .position(|a| a == "-ss")
        .expect("a clip starting at 40.5 s carries -ss");
    let input = argv.iter().position(|a| a == "-i").expect("and an input");
    assert!(ss < input, "{argv:?}");
    let flags = row("produce.mp4StreamFlags");
    assert_eq!(
        flags.from,
        "produce_render::MP4_STREAM_FLAGS + MP4_START_FLAGS"
    );
    let (video, audio, out) = (
        std::path::Path::new("produce/video.mp4"),
        std::path::Path::new("produce/audio.m4a"),
        std::path::Path::new("produce/final.mp4"),
    );
    let mp4 = render::mux_command(video, audio, &[], &settings(), out, &[]).join(" ");
    for flag in flags.spelled.split(' ') {
        assert!(
            mp4.contains(flag),
            "{flag} from the row is missing from {mp4}"
        );
    }
    for container in [Container::Mkv, Container::Webm] {
        let mut other = settings();
        other.container = container;
        let line = render::mux_command(video, audio, &[], &other, out, &[]).join(" ");
        assert!(
            !line.contains("faststart"),
            "{container:?} carries none: {line}"
        );
        assert!(!line.contains("use_editlist"), "{line}");
    }
}

/// Writes a project whose `produce` block is `block` and loads it through the program's door.
fn load_with(dir: &std::path::Path, block: &str) -> (project::Project, Vec<String>) {
    std::fs::create_dir_all(dir).expect("the project folder can be made");
    std::fs::write(
        dir.join(project::PROJECT_FILE),
        format!(r#"{{"sources": [], "produce": {block}}}"#),
    )
    .expect("the project file is written");
    project::load_report(dir).expect("a legacy key must never fail a load")
}

#[test]
fn sec_08_produce_4_parameters_used_s12_the_project_encoder_settings_survive_a_legacy_load() {
    let root = std::env::temp_dir().join(format!("np-sec084-legacy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);

    // All four legacy keys at once (§08 §6): sidecar subs, `subs_from`, a stored 0 (silence), and `bare` (no blur).
    let (loaded, notes) = load_with(
        &root,
        r#"{"subs": "sidecar", "subs_from": "narration", "game_vol": 0.0, "bare": true}"#,
    );
    assert_eq!(
        loaded.produce.subtitles,
        project::Subtitles::None,
        "\"sidecar\" is \"none in the video\""
    );
    assert_eq!(
        loaded.produce.game_volume, 0.0,
        "a stored 0 is silence, not the 0.22 default"
    );
    assert!(
        !loaded.produce.blurred_edges,
        "`bare: true` means the edges are left bare"
    );
    for said in ["sidecar", "subs_from", "game_vol", "bare"] {
        assert!(
            notes.iter().any(|note| note.contains(said)),
            "{said} folded without a note: {notes:?}"
        );
    }

    // Absent `game_vol` keeps §4's default while a stored 0 is silence: the distinction serde alone cannot make.
    let (plain, plain_notes) = load_with(&root, r#"{"crf": 20}"#);
    let default_volume = number("P.policy.gameVolume");
    assert_eq!(
        plain.produce.game_volume, default_volume,
        "absent means the default {default_volume}"
    );
    assert_eq!(plain.produce.crf, 20, "and the current keys still arrive");
    assert!(
        plain_notes.is_empty(),
        "a project with no legacy key says nothing: {plain_notes:?}"
    );

    let (stored, stored_notes) = load_with(&root, r#"{"game_vol": 0.4}"#);
    assert_eq!(stored.produce.game_volume, 0.4);
    assert!(
        stored_notes.iter().any(|note| note.contains("game_vol")),
        "{stored_notes:?}"
    );

    // An unknown `subs` spelling is refused in words, not guessed, and the load still succeeds.
    let (_, odd_notes) = load_with(&root, r#"{"subs": "burned"}"#);
    assert!(
        odd_notes.iter().any(|note| note.contains("ignored")),
        "{odd_notes:?}"
    );

    // Stable: re-saved and reloaded, silence stays silence rather than drifting back to the default.
    let saved = root.join("again.naivepost");
    project::save(&loaded, &saved).expect("the loaded project saves");
    let (again, again_notes) = project::load_report(&saved).expect("and reloads");
    assert_eq!(
        again.produce, loaded.produce,
        "a round trip is byte-for-byte the same settings"
    );
    assert_eq!(again.produce.game_volume, 0.0, "silence survived the save");
    assert!(
        again_notes.is_empty(),
        "the second load had nothing left to fold: {again_notes:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

thread_local! {
    static WIDGET_APP: std::cell::RefCell<Option<adw::Application>> = const { std::cell::RefCell::new(None) };
}
static WIDGET_FAIL: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn produce_page(app: &adw::Application) -> adw::ApplicationWindow {
    common::release_last_window();
    let model = project::load(&common::fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, Page::Produce.label());
    common::hold_last_window(window.clone());
    window.present();
    common::settle();
    window
}

/// Moves the CRF scale and the Channels tick as the toolkit does, then checks the page state and the stamp.
fn check_settings_wire(root: &std::path::Path) {
    std::env::set_current_dir(root).expect("cwd pinned for the session lookup");
    let app = WIDGET_APP
        .with(|held| held.borrow().clone())
        .expect("the round published the application");
    let window = produce_page(&app);
    let mut state = ui::produce_page::read_state();
    for (name, value) in screen::defaults() {
        match name {
            "Quality (CRF)" => state.crf = value.parse().expect("crf parses"),
            "Original audio" => state.game_volume = value.parse().expect("volume parses"),
            _ => (),
        }
    }
    state.mono = false;
    ui::produce_page::set_state(state);
    ui::produce_page::refresh(&window);
    common::settle();

    let before = ui::produce_page::read_state();
    assert_eq!(before.crf, 24.0, "the row starts at §A's default");
    assert!(!before.mono, "and mono starts unticked");

    // Set the value and fire the signal a drag fires.
    let scale = common::widget_in(&window, &ui::produce_page::row_widget("Quality (CRF)"))
        .expect("the page drew the CRF scale")
        .downcast::<gtk::Scale>()
        .expect("the CRF row is a scale");
    scale.set_value(19.0);
    scale.emit_by_name::<()>("value-changed", &[]);
    common::settle();
    // A drag fires this many times over, so the scale under the pointer has to outlive each one.
    assert_eq!(
        common::widget_in(&window, &ui::produce_page::row_widget("Quality (CRF)")).as_ref(),
        Some(scale.upcast_ref::<gtk::Widget>()),
        "moving the scale did not replace it mid-drag"
    );

    // The Channels tick: toggled, not poked.
    let tick = common::widget_in(&window, "tick-mono")
        .expect("the page drew the mono tick")
        .downcast::<gtk::CheckButton>()
        .expect("Channels is a tick");
    tick.set_active(true);
    tick.emit_by_name::<()>("toggled", &[]);
    common::settle();

    let after = ui::produce_page::read_state();
    assert_eq!(
        after.crf, 19.0,
        "the scale's value reached the page's state"
    );
    assert!(after.mono, "and so did the tick");
    assert_eq!(
        after.game_volume, before.game_volume,
        "untouched rows keep their value"
    );

    let segs = vec![Seg::default()];
    let sources = vec![project::Source::default()];
    let held = |state: &ui::produce_page::ProduceState| Produce {
        crf: state.crf as u32,
        mono: state.mono,
        game_volume: state.game_volume,
        ..Produce::default()
    };
    let facts = no_facts;
    let wav = no_wav;
    let held_before = held(&before);
    let held_after = held(&after);
    let old = stamp_input(&held_before, &segs, &sources);
    let new = stamp_input(&held_after, &segs, &sources);
    assert_ne!(
        old.stamp_of(wav, facts),
        new.stamp_of(wav, facts),
        "a CRF and a tick changed, yet the render would still call the video up to date"
    );
    let named = old
        .parts_named(wav, facts)
        .into_iter()
        .map(|(part, _)| part)
        .collect::<Vec<_>>();
    assert!(named.contains(&"settings"), "{named:?}");
    window.close();
    common::settle();
}

fn widget_round(app: &adw::Application) {
    WIDGET_APP.with(|held| *held.borrow_mut() = Some(app.clone()));
    let root = std::env::current_dir()
        .expect("cwd pinned before the run")
        .join("wire");
    std::fs::create_dir_all(&root).unwrap();
    let outcome =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check_settings_wire(&root)));
    if outcome.is_err() {
        *WIDGET_FAIL.lock().unwrap() = Some(
            "the settings controls did not reach the page's state and the render's stamp"
                .to_string(),
        );
    }
    let app = app.clone();
    glib::idle_add_local(move || {
        app.quit();
        glib::ControlFlow::Break
    });
}

#[test]
fn sec_08_produce_4_parameters_used_s13_the_page_holds_the_settings_the_catalogue_spells() {
    let root = std::env::temp_dir().join(format!("np-sec084-wire-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(widget_round);
        app.run_with_args(&["naivepost"]);
    });

    let failure = WIDGET_FAIL.lock().unwrap().take();
    std::fs::remove_dir_all(&root).ok();
    assert!(failure.is_none(), "{}", failure.unwrap_or_default());
}
