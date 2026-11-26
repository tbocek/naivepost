//! §08-produce#1-screen (options and tooltips: inventory/produce.md §A), one test per clause of §1.

use naivepost::produce_screen as ps;
use naivepost::project::{self, Codec, Container, Publish, Subtitles, TextMark};

#[test]
fn sec_08_produce_1_screen_s1_settings_rows_and_options() {
    assert_eq!(
        ps::SETTINGS_ROWS,
        [
            "Container",
            "Codec",
            "Preset",
            "Resolution",
            "Frame rate",
            "Audio",
            "Subtitles",
            "Translate",
            "Original audio",
            "Quality (CRF)",
            "Channels",
            "Frame edges"
        ]
    );
    assert!(!ps::SETTINGS_ROWS.contains(&"Frame timing"));
    assert!(
        ps::defaults().iter().all(|(row, _)| *row != "Frame timing"),
        "{:?}",
        ps::defaults()
    );

    // tool:ffmpeg.encode: these lists are ffmpeg's, not measurements this app makes.
    assert_eq!(ps::options("Container").unwrap(), &["mp4", "mkv", "webm"]);
    assert_eq!(ps::options("Codec").unwrap(), &["h264", "h265", "vp9"]);
    assert_eq!(
        ps::options("Preset").unwrap(),
        &[
            "ultrafast",
            "veryfast",
            "fast",
            "medium",
            "slow",
            "veryslow"
        ]
    );
    assert_eq!(
        ps::options("Resolution").unwrap(),
        &["720p", "1080p", "original"]
    );
    assert_eq!(
        ps::options("Frame rate").unwrap(),
        &["source", "60", "30", "24"]
    );
    assert_eq!(ps::options("Audio").unwrap(), &["128", "192", "256", "320"]);
    assert_eq!(
        ps::options("Subtitles").unwrap(),
        &["burned in", "track in file", "none in the video"]
    );
    assert_eq!(
        ps::options("Translate").unwrap(),
        &["English", "German", "French"]
    );

    assert_eq!((ps::CRF_MIN, ps::CRF_MAX, ps::CRF_MARK), (14, 34, 24));
    assert!((ps::CRF_MIN..=ps::CRF_MAX).contains(&ps::CRF_MARK));

    assert_eq!(ps::MONO_TICK, "mono");
    assert_eq!(ps::EDGES_TICK, "blurred");

    for row in ["Original audio", "Quality (CRF)", "Channels", "Frame edges"] {
        assert_eq!(ps::options(row), None, "{row} has no option list");
    }
    assert_eq!(ps::options("Whatever"), None);
}

#[test]
fn sec_08_produce_1_screen_s2_defaults() {
    // §A's Default column.
    let defaults = ps::defaults();
    let of = |row: &str| {
        defaults
            .iter()
            .find(|(name, _)| *name == row)
            .map(|(_, value)| *value)
    };
    assert_eq!(of("Container"), Some("mp4"));
    assert_eq!(of("Codec"), Some("h264"));
    assert_eq!(of("Preset"), Some("slow"));
    assert_eq!(of("Resolution"), Some("1080p"));
    assert_eq!(of("Frame rate"), Some("30"));
    assert_eq!(of("Audio"), Some("128"));
    assert_eq!(of("Subtitles"), Some("none in the video"));
    assert_eq!(of("Translate"), Some(""));
    assert_eq!(of("Original audio"), Some("0.22"));
    assert_eq!(of("Quality (CRF)"), Some("24"));
    assert_eq!(of("Frame timing"), None);
    assert_eq!(of("Channels"), Some("off"));
    assert_eq!(of("Frame edges"), Some("on"));

    // One source of truth: the stored record's default agrees.
    let settings = project::Produce::default();
    assert_eq!(settings.container, Container::Mp4);
    assert_eq!(settings.codec, Codec::H264);
    assert_eq!(settings.preset, project::Preset::Slow);
    assert_eq!(settings.resolution, project::Resolution::P1080);
    assert_eq!(settings.frame_rate, project::FrameRate::F30);
    assert_eq!(settings.audio_kbps, 128);
    assert_eq!(settings.subtitles, Subtitles::None);
    assert!(settings.translate.is_empty());
    assert_eq!(settings.crf, 24);
    assert!(!settings.mono);
    assert!(settings.blurred_edges);

    // P.policy.gameVolume: the Original audio row's default is §10's number, read from the project record.
    assert_eq!(settings.game_volume, 0.22);
    assert_eq!(of("Original audio"), Some("0.22"));
}

#[test]
fn sec_08_produce_1_screen_s3_tooltips_name_the_rule() {
    for row in ps::SETTINGS_ROWS {
        assert!(!ps::tooltip(row).is_empty(), "{row} has no tooltip");
        assert!(
            !ps::tooltip(row).eq_ignore_ascii_case(row),
            "{row}'s tooltip only repeats its label"
        );
    }

    // §A's wording, spot-checked where the sentence carries a rule.
    assert!(
        ps::tooltip("Container").contains("webm forces VP9 + Opus"),
        "{}",
        ps::tooltip("Container")
    );
    assert!(ps::tooltip("Resolution").contains("the short side of the frame"));
    assert_eq!(ps::tooltip("Frame rate"), "output frame rate");
    assert!(ps::tooltip("Quality (CRF)").contains("lower is better and bigger"));
    assert!(ps::tooltip("Frame edges").contains("blurred copy of the picture itself"));
    assert!(ps::tooltip("Original audio")
        .contains("the recording's own sound sits under the narration"));
    assert!(ps::tooltip("Subtitles").contains(".srt is written beside the video either way"));
    assert!(ps::tooltip("Channels").contains("single channel"));

    // The two Transcode buttons (§A's heading row) and the thumbnail's two (§1 item 6).
    assert_eq!(
        ps::TRANSCODE_TIP,
        "Encode the video again from the cut and these settings — no model call, and the thumbnail and the upload text are left alone"
    );
    assert_eq!(
        ps::SAVE_VIDEO_TIP,
        "Save the finished video somewhere else — a copy; produce/final stays where it is"
    );
    assert!(
        ps::EXPORT_TIP.contains("JPEG") && ps::EXPORT_TIP.contains("2 MB"),
        "{}",
        ps::EXPORT_TIP
    );
    assert!(
        ps::REDRAW_TIP.contains("Make the thumbnail again") && ps::REDRAW_TIP.contains("frame"),
        "{}",
        ps::REDRAW_TIP
    );

    assert_eq!(ps::tooltip("Whatever"), "");
}

#[test]
fn sec_08_produce_1_screen_s5_translate_never_offers_own_language() {
    assert_eq!(ps::translate_options("English"), ["German", "French"]);
    assert_eq!(ps::translate_options("German"), ["English", "French"]);
    assert_eq!(ps::translate_options("French"), ["English", "German"]);
    assert_eq!(
        ps::translate_options("Klingonian"),
        ["English", "German", "French"]
    );
    assert_eq!(ps::translate_options(""), ["English", "German", "French"]);
    // Not case-sensitive: the session's language arrives from a settings field.
    assert_eq!(ps::translate_options("english"), ["German", "French"]);

    assert!(project::Produce::default().translate.is_empty());
    assert_eq!(ps::TRANSLATE_LANGUAGES, ["English", "German", "French"]);
}

/// §1 items 2/3: the page asks this rule for every shape it holds.
#[test]
fn sec_08_produce_1_screen_s12b_the_shapes_a_slot_draws_its_crop_box_from() {
    assert!(ps::shows_crop_box(Some((1080, 1920)), (1920, 1080)));
    assert!(ps::shows_crop_box(Some((1280, 720)), (1920, 1080)));
    assert!(!ps::shows_crop_box(Some((1920, 1080)), (1920, 1080)));
    assert!(!ps::shows_crop_box(None, (1920, 1080)));
    assert!(!ps::shows_crop_box(None, (0, 0)));
    // The page holds (0, 0) until the finished file is read: an unknown video shape is not "differs".
    assert!(!ps::shows_crop_box(Some((1080, 1920)), (0, 0)));
}

/// §1 items 4, 5, 8, 9: the spec gives no trimming, case or length rule, so every typed byte is kept.
#[test]
fn sec_08_produce_1_screen_s11b_the_four_fields_are_stored_verbatim() {
    let store = |field: &str, text: &str| -> naivepost::ui::produce_page::ProduceState {
        naivepost::ui::produce_page::set_text_field(field, text);
        naivepost::ui::produce_page::read_state()
    };
    assert_eq!(
        store("edit-instruction", "  lead with the ship  ").instruction,
        "  lead with the ship  "
    );
    assert_eq!(
        store("negative-prompt", "\u{0a}no logos\tand no lettering").negative,
        "\u{0a}no logos\tand no lettering"
    );
    assert_eq!(
        store("description-box", "MiXeD CaSe kept").description,
        "MiXeD CaSe kept"
    );
    assert_eq!(store("title-entry", "Pipes: a talk").title, "Pipes: a talk");
    // An all-blank instruction is a deliberate state, not an empty one.
    assert_eq!(store("edit-instruction", "   ").instruction, "   ");
    let before = naivepost::ui::produce_page::read_state();
    naivepost::ui::produce_page::set_text_field("setting-codec", "vp9");
    let after = naivepost::ui::produce_page::read_state();
    assert_eq!(
        after.codec, before.codec,
        "a settings row's name is not a text field"
    );
    assert_eq!(
        after.title, before.title,
        "and it does not touch the title either"
    );
}

#[test]
fn sec_08_produce_1_screen_s7_thumbnail_text_overlay_editor() {
    // §A: with none stored, the title band defaults across the top of the picture.
    let publish = Publish::default();
    assert_eq!(publish.title_box, None);
    let box_ = publish.title_box.unwrap_or_default();
    assert_eq!((box_.cx, box_.cy, box_.wf, box_.hf), (0.5, 0.25, 1.0, 0.4));

    assert_eq!((ps::OVERLAY_MIN_PX, ps::OVERLAY_SNAP_PX), (28.0, 10.0));
    assert!(ps::box_is_too_small(27.0, 100.0));
    assert!(ps::box_is_too_small(100.0, 27.0));
    assert!(!ps::box_is_too_small(28.0, 28.0));

    let targets = [0.0, 100.0, 200.0];
    assert_eq!(ps::snap(6.0, &targets), 0.0);
    assert_eq!(ps::snap(194.0, &targets), 200.0);
    assert_eq!(ps::snap(105.0, &targets), 100.0);
    assert_eq!(ps::snap(50.0, &targets), 50.0);
    assert_eq!(ps::snap(30.0, &[]), 30.0);

    // The geometry is fractions of the picture (project::TextMark).
    let mut mark = TextMark::default();
    ps::place_words(&mut mark, 0.5, 0.8, 0.6, 0.12, "  ninety percent  ");
    assert_eq!((mark.cx, mark.cy, mark.wf, mark.hf), (0.5, 0.8, 0.6, 0.12));
    assert_eq!(mark.text, "ninety percent");
    let text = serde_json::to_string(&mark).unwrap();
    assert_eq!(serde_json::from_str::<TextMark>(&text).unwrap(), mark);

    let mut marks = vec![mark.clone()];
    let mut other = TextMark::default();
    ps::place_words(&mut other, 0.2, 0.2, 0.3, 0.1, "second box");
    marks.push(other);
    ps::set_words(&mut marks[0], "new words");
    assert_eq!(marks[0].text, "new words");
    assert_eq!((marks[0].cx, marks[0].wf), (0.5, 0.6));
    assert!(ps::remove_words(&mut marks, 0));
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].text, "second box");
    assert!(!ps::remove_words(&mut marks, 3));
}

#[test]
fn sec_08_produce_1_screen_s9_inputs_readout() {
    // §1: "N clip(s) · mm:ss[ · no narration | · N to speak][ · no upload text]".
    assert_eq!(
        ps::inputs_line(4, 95.0, false, 3, true),
        "4 clip(s) \u{b7} 01:35 \u{b7} 3 to speak"
    );
    assert_eq!(
        ps::inputs_line(4, 95.0, true, 3, true),
        "4 clip(s) \u{b7} 01:35 \u{b7} no narration"
    );
    assert_eq!(
        ps::inputs_line(4, 95.0, false, 0, true),
        "4 clip(s) \u{b7} 01:35"
    );
    assert_eq!(
        ps::inputs_line(4, 95.0, false, 3, false),
        "4 clip(s) \u{b7} 01:35 \u{b7} 3 to speak \u{b7} no upload text"
    );
    assert_eq!(ps::inputs_line(0, 0.0, false, 0, false), ps::NO_CUT_LINE);
    assert_eq!(
        ps::NO_CUT_LINE,
        "no cut yet \u{2014} build one on the Cut step"
    );

    let mixed = vec!["rec-a.mp4".to_string(), "rec-b.mp4".to_string()];
    let tip = ps::inputs_tooltip(
        "cut/cut.json \u{2014} 4 clips",
        Some("the first line"),
        &mixed,
        Some("Mira"),
        true,
    );
    let rows: Vec<&str> = tip.split("\n\n").collect();
    assert_eq!(rows[0], "cut/cut.json \u{2014} 4 clips");
    assert_eq!(rows[1], "Spoken first: \u{201c}the first line\u{201d}");
    assert_eq!(rows[2], "Mixed recordings: rec-a.mp4, rec-b.mp4");
    assert_eq!(rows[3], "Voice: Mira");
    assert!(
        rows[4].contains("publish.json is written \u{2014} ▶ keeps it"),
        "▶ keeps a written publish.json (F5.6): {tip}"
    );

    let bare = ps::inputs_tooltip("", None, &[], None, false);
    assert_eq!(bare.split("\n\n").count(), 2, "{bare}");
    assert!(bare.contains("nothing will be spoken"), "{bare}");
    assert!(bare.contains("no publish.json yet"), "{bare}");

    // The shell's own Produce row is the same readout (§1) for the shapes they share.
    assert_eq!(
        format!("{} clip(s) \u{b7} {}", 4, naivepost::tools::mm_ss(95.0)),
        "4 clip(s) \u{b7} 01:35"
    );
    let shell_shape = ps::inputs_line(4, 95.0, true, 0, false);
    assert!(
        shell_shape.starts_with("4 clip(s) \u{b7} 01:35 \u{b7} no narration"),
        "{shell_shape}"
    );
    assert!(shell_shape.ends_with("no upload text"), "{shell_shape}");
}

#[test]
fn sec_08_produce_1_screen_s10_outputs_count_only() {
    let summary = ps::outputs_summary(61, 220 * 1024 * 1024);
    assert_eq!(summary, "61 files, 220 MB");
    assert!(summary.contains("61 files") && summary.contains("220 MB"));

    assert_eq!(ps::outputs_summary(0, 0), "0 files");
    assert_eq!(ps::outputs_summary(1, 512 * 1024), "1 files, 512 KB");
    assert_eq!(ps::outputs_summary(3, 1024 * 1024), "3 files, 1 MB");

    assert_eq!(
        ps::FOLDER_TIP,
        "produce/ \u{2014} the finished video, the per-clip encodes, the thumbnail and the upload text"
    );
}

#[test]
fn no_snap_lines_leave_a_dragged_box_where_the_hand_has_it() {
    assert_eq!(ps::snap(101.5, &[]), 101.5);
    assert_eq!(ps::snap_slide(101.5, 40.0, &[]), 101.5);
    assert_eq!(
        ps::snap_slide(101.5, 40.0, &[100.0]),
        100.0,
        "without Shift it lands"
    );
}
