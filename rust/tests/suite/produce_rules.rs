//! §08-produce#5-rules: one test per §5 bullet (two where a bullet holds rules that break apart on their own).

use std::collections::BTreeMap;

use naivepost::cut::{Fx, Seg};
use naivepost::layout::Tree;
use naivepost::narration::Entry;
use naivepost::produce_render as render;
use naivepost::produce_screen as screen;

use crate::common::seg;
use naivepost::produce_stamp as stamp;
use naivepost::produce_subtitles as subs;
use naivepost::project::{self, Codec, Container, Produce, Subtitles};

fn no_fx(_: &Seg) -> Vec<Fx> {
    Vec::new()
}

fn settings() -> Produce {
    Produce::default()
}

/// A clip with one spoken line, which is what puts `adelay` and the bed's `volume=` in the chain.
fn clip_with_line(at: f64) -> render::Clip {
    render::Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 8.0,
        rate: 1.0,
        frame: (1920, 1080),
        lines: vec![render::Placed {
            entry_index: 0,
            at,
            tempo: 1.0,
            extend: 0.0,
            text: String::new(),
            speech: 2.0,
        }],
        ..Default::default()
    }
}

#[test]
fn sec_08_produce_5_rules_s1_every_clip_comes_out_at_one_size_and_layout() {
    // The join is `-c copy`, so nothing may differ between clips: frame size, sample rate, layout, limiter.
    let clip = render::Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 8.0,
        rate: 1.0,
        ..Default::default()
    };
    for frame in [(1920, 1080), (1080, 1920)] {
        let boxed = render::Clip {
            frame,
            ..clip.clone()
        };
        let video = render::video_chain(&boxed, &settings(), None).join(",");
        assert!(video.contains("scale="), "{video}");
        assert!(video.contains("pad=") || video.contains("crop="), "{video}");
        assert!(
            video.contains(&format!("{}:{}", frame.0, frame.1)),
            "{video}"
        );
    }

    for (mono, layout) in [(false, "stereo"), (true, "mono")] {
        let sound = crate::common::audio_graph(&clip, &Produce { mono, ..settings() });
        assert!(
            sound.contains(&format!(
                "aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts={layout}"
            )),
            "{sound}"
        );
        assert!(sound.contains(render::LIMITER), "{sound}");
    }
}

#[test]
fn sec_08_produce_5_rules_s1_seek_on_input_and_length_on_output() {
    let out = std::path::Path::new("produce/clips/c001_ab.mp4");
    let inputs = [
        ("picture", Some("media/talk.mkv")),
        ("sound", Some("media/talk.m4a")),
    ];

    // -ss before -i: seek on input, so a clip 40 minutes in does not decode 40 minutes first.
    let seeked = render::Clip {
        no: 1,
        seg_s: 2400.5,
        on_screen: 8.0,
        rate: 1.0,
        ..Default::default()
    };
    let argv = render::encode_command_with(
        &seeked,
        &settings(),
        &inputs,
        None,
        out,
        false,
        (seeked).seg_s,
    );
    let ss = argv.iter().position(|a| a == "-ss").expect("-ss");
    let first_input = argv.iter().position(|a| a == "-i").expect("-i");
    assert!(ss < first_input, "{argv:?}");
    assert_eq!(
        argv[ss + 1],
        "2400.500",
        "the same three decimals as every other time"
    );
    // Footage is read for as long as the clip takes of it, else a 1x clip runs on to the end of its recording.
    let length = argv
        .iter()
        .position(|a| a == "-t")
        .expect("-t on the input");
    assert!(length < first_input, "{argv:?}");
    assert_eq!(argv[length + 1], "8.000", "{argv:?}");

    // -t on the output: after every input and filter argument, immediately before the file's name.
    let rated = render::Clip {
        no: 1,
        seg_s: 4.0,
        on_screen: 6.5,
        rate: 2.0,
        ..Default::default()
    };
    let argv = render::encode_command_with(
        &rated,
        &settings(),
        &inputs,
        None,
        out,
        false,
        (rated).seg_s,
    );
    let last_input = argv.iter().rposition(|a| a == "-i").expect("the last -i");
    let t = argv
        .iter()
        .rposition(|a| a == "-t")
        .expect("-t on a rated clip");
    assert!(t > last_input, "{argv:?}");
    assert_eq!(argv[t + 1], "6.500");
    assert_eq!(argv.last().unwrap(), &out.display().to_string(), "{argv:?}");

    // An insert too: its asset's own length is not the cut's answer.
    let inserted = render::Clip {
        no: 2,
        seg_s: 0.0,
        on_screen: 3.25,
        rate: 1.0,
        source: "media/card.mp4".to_string(),
        ..Default::default()
    };
    let argv = render::encode_command_with(
        &inserted,
        &settings(),
        &inputs,
        None,
        out,
        false,
        (inserted).seg_s,
    );
    assert!(argv.contains(&"-t".to_string()), "{argv:?}");
}

#[test]
fn sec_08_produce_5_rules_s1_which_clips_are_trimmed() {
    // §5's four kinds: inserts and sounds carry an asset in `source`, a freeze has rate 0, a rated clip not 1.
    let base = render::Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 4.0,
        rate: 1.0,
        ..Default::default()
    };
    assert_eq!(
        render::output_limit(&base),
        None,
        "footage at 1× runs to the recording's end"
    );

    let insert = render::Clip {
        source: "media/card.mp4".to_string(),
        ..base.clone()
    };
    assert_eq!(render::output_limit(&insert).as_deref(), Some("4.000"));
    let copy = render::Clip {
        source: "copy:12".to_string(),
        ..base.clone()
    };
    assert_eq!(render::output_limit(&copy).as_deref(), Some("4.000"));
    let freeze = render::Clip {
        rate: 0.0,
        ..base.clone()
    };
    assert_eq!(
        render::output_limit(&freeze).as_deref(),
        Some("4.000"),
        "a stop is a still of on_screen s"
    );
    let rated = render::Clip {
        rate: 2.0,
        ..base.clone()
    };
    assert_eq!(render::output_limit(&rated).as_deref(), Some("4.000"));

    // Footage starting partway in is not trimmed: -ss already answers that.
    let seeked = render::Clip {
        seg_s: 90.0,
        ..base
    };
    assert_eq!(render::output_limit(&seeked), None);
}

#[test]
fn sec_08_produce_5_rules_s1_delays_in_whole_milliseconds_and_inputs_append_only() {
    // A fractional millisecond in `adelay` would make ffmpeg parse it as an expression.
    let clip = clip_with_line(0.3456);
    let chain = render::voice_chain(&clip.lines[0], &settings()).join(",");
    let delay = chain
        .split(',')
        .find(|filter| filter.starts_with("adelay="))
        .unwrap_or_else(|| panic!("no adelay in {chain}"));
    let value = delay.trim_start_matches("adelay=");
    for part in value.split('|') {
        let number = part
            .strip_suffix("ms")
            .unwrap_or_else(|| panic!("{delay} has no ms unit"));
        assert!(!number.contains('.'), "{delay} is not whole milliseconds");
        assert!(number.parse::<i64>().is_ok(), "{delay} is not an integer");
    }
    assert_eq!(value, "346ms|346ms", "rounded, not truncated: {delay}");
    let voiced = render::Clip {
        voice_files: vec!["narrate/line1.wav".into()],
        ..clip.clone()
    };
    let bed = crate::common::audio_graph(&voiced, &settings());
    assert!(bed.contains("volume=0.22"), "{bed}");

    // `anullsrc` takes an input slot like any other, else a later `[N:a]` points at its neighbour's audio.
    let clip = render::Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 8.0,
        rate: 1.0,
        ..Default::default()
    };
    let inputs = [
        ("picture", Some("media/talk.mkv")),
        ("sound", None),
        ("voice", Some("narrate/line1.wav")),
        ("mix", Some("lane.wav")),
    ];
    let argv = render::encode_command_with(
        &clip,
        &settings(),
        &inputs,
        None,
        std::path::Path::new("produce/clips/c.mp4"),
        false,
        (clip).seg_s,
    );
    assert_eq!(argv.iter().filter(|a| **a == "-i").count(), 4, "{argv:?}");
    let paths: Vec<&str> = argv
        .windows(2)
        .filter(|w| w[0] == "-i")
        .map(|w| w[1].as_str())
        .collect();
    assert_eq!(paths[0], "media/talk.mkv", "{paths:?}");
    assert!(
        paths[1].starts_with("anullsrc"),
        "the silent bed still takes a slot: {paths:?}"
    );
    assert_eq!(paths[2], "narrate/line1.wav", "{paths:?}");
    assert_eq!(paths[3], "lane.wav", "{paths:?}");
}

#[test]
fn sec_08_produce_5_rules_s1_the_clip_floor_and_the_log_it_owes() {
    // P.eng.minClipSeconds: 0.5 s is the single clip floor, and a dropped clip is always logged.
    let mut short = seg(0.0, 0.4);
    short.rate = 1.0;
    let mut gone = seg(1.0, 11.0);
    gone.ins = "media/gone.mp4".to_string();
    // An insert's length is its asset's own `dur`, not the segment's span.
    gone.dur = 10.0;
    let fine = seg(20.0, 30.0);

    let (clips, logs) = render::plan_clips(
        &[short, gone, fine],
        no_fx,
        "16:9",
        |_| false,
        &[],
        (1920, 1080),
        true,
        render::unknown_footage,
    );
    assert_eq!(
        clips.iter().map(|clip| clip.no).collect::<Vec<usize>>(),
        [3],
        "{clips:?}"
    );
    assert_eq!(logs.len(), 2, "{logs:?}");
    assert!(logs[0].contains("clip 1"), "{}", logs[0]);
    assert!(logs[1].contains("clip 2"), "{}", logs[1]);
    assert_eq!(logs[0], render::too_short_log(1, 0.0, 0.4, 0));
    assert!(
        logs[0].contains("too short to render, dropped"),
        "{}",
        logs[0]
    );
    assert_eq!(logs[1], render::missing_insert_log(2, "media/gone.mp4"));
    assert!(
        logs[1].contains("is not there any more — skipped"),
        "{}",
        logs[1]
    );

    // The floor is inclusive: exactly 0.5 s renders.
    let edge = seg(0.0, 0.5);
    let (clips, logs) = render::plan_clips(
        &[edge],
        no_fx,
        "16:9",
        |_| true,
        &[],
        (1920, 1080),
        true,
        render::unknown_footage,
    );
    assert_eq!(clips.len(), 1, "{logs:?}");
    assert!(logs.is_empty(), "{logs:?}");
}

fn line(text: &str) -> Entry {
    Entry {
        s: 1.0,
        e: 3.0,
        text: text.to_string(),
        ..Default::default()
    }
}

fn word(text: &str, s: f64, e: f64) -> subs::Word {
    subs::Word {
        text: text.to_string(),
        s,
        e,
    }
}

#[test]
fn sec_08_produce_5_rules_s2_cues_are_built_whatever_the_subtitle_mode_is() {
    // `subs::cues` takes no mode: the cue list is built once and the mode only decides where it goes.
    for mode in [Subtitles::BurnedIn, Subtitles::TrackInFile, Subtitles::None] {
        let lines = vec![line("what was said")];
        let built = subs::cues(subs::Source::Footage, &lines, &[], 1.0);
        assert_eq!(built.len(), 1, "{mode:?}");
        assert_eq!(built[0].text, "what was said", "{mode:?}");
    }

    let blank = vec![line("   ")];
    assert!(subs::cues(subs::Source::Footage, &blank, &[], 1.0).is_empty());
    let spoken = subs::cues(subs::Source::Footage, &[], &[word("hello", 0.2, 0.9)], 1.0);
    assert_eq!(spoken.len(), 1);
    assert!(subs::cues(subs::Source::Insert, &[], &[word("ding", 0.2, 0.9)], 1.0).is_empty());
    assert_eq!(
        render::no_subtitle_cue_log(),
        "!!! nothing to put in a subtitle: no narration, and no speech in the clips"
    );
}

#[test]
fn sec_08_produce_5_rules_s2_sidecars_are_deleted_by_name_and_gaps_stay_in_the_original() {
    // Stale sidecars go by exact name, never a pattern that would take another video's file.
    let stale = render::stale_sidecars("final", &["de"]);
    assert_eq!(
        stale,
        ["final.srt", "final.vtt", "final.de.srt", "final.de.vtt"].map(String::from)
    );
    for name in &stale {
        assert!(!name.contains('*'), "{name} is a pattern");
    }
    assert_eq!(
        render::sidecar_names("final", None),
        ["final.srt".to_string(), "final.vtt".to_string()]
    );

    // One missing translated line is left in the original; the track still ships.
    let original = vec![(1usize, "one".to_string()), (2, "two".to_string())];
    let mut got = BTreeMap::new();
    got.insert(1, "eins".to_string());
    let merged = subs::merge("de", &original, &got);
    assert_eq!(merged.lines[0], "eins");
    assert_eq!(merged.still_missing, vec![2]);
    assert!(
        merged.warning.is_some(),
        "the log has to name what stayed untranslated"
    );
    assert_eq!(
        merged.lines.len(),
        2,
        "a track is never dropped for one bad line"
    );

    assert_eq!(
        subs::track_languages("en", &["en".to_string(), "de".to_string()]),
        ["de".to_string()]
    );

    // webm carries no subtitle track whatever the tick says.
    let (_, webm) =
        screen::apply_container_rules(Container::Webm, Codec::Vp9, Subtitles::TrackInFile);
    assert_eq!(webm, Subtitles::None);
    for container in [Container::Mp4, Container::Mkv] {
        let (codec, kept) =
            screen::apply_container_rules(container, Codec::H264, Subtitles::TrackInFile);
        assert_eq!(kept, Subtitles::TrackInFile, "{container:?}");
        assert_eq!(codec, Codec::H264, "{container:?} keeps its codec");
    }
}

/// A project folder on disk, so `publish.json` and `final.stamp` can be real files.
fn tree_in(dir: &std::path::Path) -> Tree {
    std::fs::create_dir_all(dir).expect("project folder");
    Tree::new(dir).expect("tree")
}

#[test]
fn sec_08_produce_5_rules_s3_a_run_leaves_an_up_to_date_video_alone() {
    let dir = std::env::temp_dir().join(format!("np-rules-encode-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let tree = tree_in(&dir.join("p.naivepost"));

    // F5.3's hash decides it: nothing changed means ▶ encodes nothing.
    let settings = Produce::default();
    let input = stamp::Input {
        settings: &settings,
        segs: &[],
        lines: &[],
        sources: &[],
        aspect: "16:9",
        voice: "1",
        fx: &[],
        shape: (1920, 1080),
        rows: &crate::common::NO_ROWS,
        shift: &crate::common::NO_SHIFT,
        placed: &crate::common::NO_SHIFT,
    };
    let current = (input).stamp_of(|_| None, |_| (0, 0));
    assert!(
        !stamp::skip_encode(stamp::read_stamp(&tree).as_deref(), &current),
        "never produced"
    );

    stamp::write_stamp(&tree, &current).expect("stamp");
    assert!(stamp::skip_encode(Some(&current), &current), "{current}");

    let retuned = Produce {
        codec: project::Codec::Vp9,
        ..Produce::default()
    };
    let retuned = stamp::Input {
        settings: &retuned,
        segs: &[],
        lines: &[],
        sources: &[],
        ..input
    };
    let next = (retuned).stamp_of(|_| None, |_| (0, 0));
    assert_ne!(next, current);
    assert!(!stamp::skip_encode(Some(&current), &next));

    // A stamp only after an encode that ran and did not fail, else the next ▶ skips work never done.
    assert!(render::stamp_written(true, false));
    assert!(
        !render::stamp_written(false, false),
        "a skipped encode writes no stamp of its own"
    );
    assert!(
        !render::stamp_written(true, true),
        "a failed encode leaves the old verdict standing"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sec_08_produce_5_rules_s3_the_thumbnail_keeps_its_own_stamp() {
    let dir = std::env::temp_dir().join(format!("np-rules-order-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let tree = tree_in(&dir.join("p.naivepost"));
    let video_stamp = tree.final_stamp();
    assert_eq!(video_stamp.file_name().unwrap(), "final.stamp");
    assert_ne!(
        video_stamp,
        tree.thumbnail_stamp(),
        "two stamps, two questions"
    );
    assert_eq!(tree.thumbnail_stamp().parent().unwrap(), tree.publish_dir());
    let _ = std::fs::remove_dir_all(&dir);
}
