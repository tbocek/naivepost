//! F2.12 Insert a card, still, video or sound (spec/05-cut.md; spec/inventory/cut.md §G) against
//! `naivepost::cut_insert`, one test per step.

use naivepost::cut::{Cut, Seg};
use naivepost::cut_copy::footage_stretches;
use naivepost::cut_insert as ins;
use naivepost::cut_screen::cut_seconds;
use naivepost::cut_select::{Scope, Selection};
use naivepost::layout;
use std::path::Path;

/// The card's file, project-relative the one way §1 stores a path.
const CARD: &str = "assets/tier.svg";
/// A moving picture with sound of its own — the only kind that may have a lane.
const STING: &str = "assets/sting.mp4";
/// Sound alone: no picture, so it is laid over footage and never between it.
const SONG: &str = "assets/song.mp3";

fn footage(spans: &[(f64, f64)]) -> Cut {
    let mut cut = Cut::default();
    for (s, e) in spans {
        cut.segs.push(Seg {
            s: *s,
            e: *e,
            ..Default::default()
        });
    }
    cut
}

fn band(start: f64, end: f64, sound: bool) -> Selection {
    let scope = if sound {
        Scope::Sound {
            recording: "2026-09-16 17-26-20".into(),
        }
    } else {
        Scope::Footage { row: 0 }
    };
    Selection { start, end, scope }
}

#[test]
fn f2_12_s1_with_nothing_placed_insert_refuses() {
    assert_eq!(ins::needs_place(None, None), Err(ins::NO_LINE_YET));
    assert_eq!(
        ins::NO_LINE_YET,
        "click the timeline where the insert goes first"
    );
}

#[test]
fn f2_12_s1_a_line_alone_places_it() {
    assert_eq!(ins::needs_place(Some(42.5), None), Ok(42.5));
}

#[test]
fn f2_12_s1_a_selection_wins_over_the_line() {
    let marked = band(30.0, 40.0, false);
    assert_eq!(ins::needs_place(Some(99.0), Some(&marked)), Ok(30.0));
}

#[test]
fn f2_12_s1_a_band_dragged_backwards_places_at_its_start() {
    assert_eq!(
        ins::needs_place(None, Some(&band(40.0, 30.0, false))),
        Ok(30.0)
    );
}

#[test]
fn f2_12_s2_the_chooser_asks_for_what_the_scope_is() {
    assert_eq!(
        ins::chooser_title(None),
        "Insert a clip, image, animation or sound"
    );
    assert_eq!(
        ins::chooser_title(Some(&band(30.0, 40.0, false))),
        "Insert a clip, image, animation or sound"
    );
    assert_eq!(
        ins::chooser_title(Some(&band(30.0, 40.0, true))),
        "Insert a sound over the selected seconds"
    );
}

#[test]
fn f2_12_s2_the_chooser_opens_in_the_cards_folder() {
    let root = Path::new("/home/dev/lecture");
    assert_eq!(
        layout::assets_dir(root),
        Path::new("/home/dev/lecture/assets")
    );
}

#[test]
fn f2_12_s2_the_cards_are_written_once() {
    let dir = std::env::temp_dir().join(format!("naivepost-cards-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cards = [("tier.svg", "<svg>{{title}}</svg>")];

    let first = ins::seed_cards(&dir, &cards);
    assert_eq!(
        first,
        vec!["tier.svg".to_string(), ins::CARD_GUIDE_FILE.to_string()]
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("tier.svg")).unwrap(),
        "<svg>{{title}}</svg>"
    );

    let second = ins::seed_cards(&dir, &cards);
    assert!(
        second.is_empty(),
        "wrote {second:?} on a folder that already had them"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_12_s2_an_edited_card_is_left_alone() {
    let dir = std::env::temp_dir().join(format!("naivepost-cards-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tier.svg"), "<svg>mine</svg>").unwrap();

    let wrote = ins::seed_cards(&dir, &[("tier.svg", "<svg>{{title}}</svg>")]);
    assert_eq!(
        wrote,
        vec![ins::CARD_GUIDE_FILE.to_string()],
        "the guide is missing and may be added"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("tier.svg")).unwrap(),
        "<svg>mine</svg>",
        "restyled by hand"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_12_s2_the_note_shows_the_declaration_the_form_reads() {
    assert_eq!(ins::CARD_GUIDE_FILE, "CARDS.md");
    assert!(
        ins::CARD_GUIDE.contains("<!-- Input: title | Title |"),
        "the format the form reads"
    );
    assert!(
        ins::CARD_GUIDE.contains("[logo]"),
        "the Logo… picker's flag"
    );
}

/// S2: the kind comes from the extension, not a probe, with the card's `?…` parameters stripped first.
#[test]
fn f2_12_s2_a_file_is_what_its_extension_says() {
    assert_eq!(ins::kind("a.mp4"), ins::Kind::Video);
    assert_eq!(ins::kind("a.MKV"), ins::Kind::Video, "case does not matter");
    for ext in ["mov", "webm", "avi", "m4v", "mpg", "mpeg", "ts"] {
        assert_eq!(ins::kind(&format!("a.{ext}")), ins::Kind::Video, "{ext}");
    }
    assert_eq!(ins::kind("tier.svg"), ins::Kind::Svg);
    for ext in ["mp3", "wav", "ogg", "oga", "flac", "m4a", "aac", "opus"] {
        assert_eq!(ins::kind(&format!("a.{ext}")), ins::Kind::Audio, "{ext}");
    }
    for ext in ["png", "jpg", "jpeg", "webp", "bmp", "gif"] {
        assert_eq!(ins::kind(&format!("a.{ext}")), ins::Kind::Still, "{ext}");
    }
    // A name nothing here knows is a still: it has no seconds of its own, which is the safe reading.
    assert_eq!(ins::kind("diagram.xyz"), ins::Kind::Still);
    assert_eq!(ins::kind("noextension"), ins::Kind::Still);
    assert_eq!(
        ins::kind("assets/tier.svg?S=Dust%20II&A=Nuke"),
        ins::Kind::Svg,
        "parameters are not a name"
    );
}

#[test]
fn f2_12_s3_a_selection_lends_its_length_and_means_over() {
    let (splice, length) = ins::default_modes(Some(&band(30.0, 38.5, false)));
    assert!(!splice, "over the footage");
    assert_eq!(length, Some(8.5));
}

/// S3: no selection splices with no length yet: the file has to be chosen before its length can be read.
#[test]
fn f2_12_s3_no_selection_splices_and_leaves_the_length_to_the_file() {
    let (splice, length) = ins::default_modes(None);
    assert!(splice, "between the footage");
    assert_eq!(length, None, "read once the chooser comes back");
}

#[test]
fn f2_12_s3_a_band_under_the_floor_is_no_selection() {
    let (splice, length) = ins::default_modes(Some(&band(30.0, 30.4, false)));
    assert!(splice);
    assert_eq!(length, None);
}

/// S3: else P.policy.insertDefaultSeconds = 4, for a still and for an SVG whose CSS animation has no @keyframes.
#[test]
fn f2_12_s3_a_file_with_no_length_of_its_own_falls_back_to_four_seconds() {
    assert_eq!(ins::DEFAULT_SECONDS, 4.0);
    assert_eq!(
        ins::default_length(Some(12.75)),
        12.75,
        "a sting of its own length"
    );
    assert_eq!(ins::default_length(None), ins::DEFAULT_SECONDS, "a still");
    assert_eq!(
        ins::default_length(None),
        ins::DEFAULT_SECONDS,
        "an SVG with nothing animating it"
    );
    assert_eq!(
        ins::default_length(Some(0.0)),
        ins::DEFAULT_SECONDS,
        "a probe that found nothing"
    );
}

/// S4: one entry per declared card field, in the file's order, the hint keeping any bar it contains.
#[test]
fn f2_12_s4_the_card_declares_its_own_form() {
    let svg = br#"<svg>
        <!-- Input: title | Title | over the board, empty for none -->
        <text>{{title}}</text>
        <!-- Input: S[keep logo] | Tier S | what is in it, comma separated -->
</svg>"#;
    let fields = ins::card_fields(svg);
    assert_eq!(fields.len(), 2);
    assert_eq!(
        (fields[0].key.as_str(), fields[0].label.as_str()),
        ("title", "Title")
    );
    assert_eq!(fields[0].hint, "over the board, empty for none");
    assert!(
        !fields[0].logo && !fields[0].keep,
        "no flags, so two plain entries"
    );
    assert_eq!(
        (fields[1].key.as_str(), fields[1].label.as_str()),
        ("S", "Tier S")
    );
    // The Logo… picker is a flag on the declaration, not a guess about what the key is called.
    assert!(fields[1].logo, "a mark to pick rather than type");
    assert!(fields[1].keep);
}

/// S4: a repeated key (case-insensitive) is dropped; a declaration with no label says its key back.
#[test]
fn f2_12_s4_one_hole_is_asked_for_once() {
    let svg = b"<!-- Input: Title | First | what is in it --> <!-- Input: title -->";
    let fields = ins::card_fields(svg);
    assert_eq!(fields.len(), 1, "the second declaration is the same hole");
    assert_eq!(
        (fields[0].key.as_str(), fields[0].label.as_str()),
        ("Title", "First"),
        "the first wins"
    );
    let bare = ins::card_fields(b"<!-- Input: caption -->");
    assert_eq!(
        (bare[0].key.as_str(), bare[0].label.as_str()),
        ("caption", "caption")
    );
    assert_eq!(bare[0].hint, "", "and says nothing about it");
}

#[test]
fn f2_12_s4_the_radios_say_what_they_do_in_few_words() {
    assert_eq!(ins::BETWEEN_LABEL, "Between \u{2014} the video gets longer");
    assert_eq!(
        ins::OVER_LABEL,
        "Over the footage \u{2014} replaces those seconds"
    );
    assert_eq!(
        ins::FULL_LABEL,
        "Over the footage \u{2014} fills the frame, sound plays on"
    );
    assert_eq!(ins::OVERLAY_LABEL, "Overlay \u{2014} a box on the picture");
    // A still: over the footage (the frame) or the overlay, nothing else.
    assert!(!ins::between_offered(ins::Kind::Still));
    assert!(ins::between_offered(ins::Kind::Video));
}

/// S4: the sound tick shows only when there is a sound to answer for; a sound insert is the sound.
#[test]
fn f2_12_s4_the_sound_question_opens_only_when_it_has_an_answer() {
    assert!(
        !ins::sound_open(ins::Kind::Audio, ins::Mode::Over, true, true),
        "it is the sound"
    );
    // Spliced: only the file's own sound is in play — there is no footage under a splice.
    assert!(ins::sound_open(
        ins::Kind::Svg,
        ins::Mode::Between,
        true,
        true
    ));
    assert!(
        !ins::sound_open(ins::Kind::Svg, ins::Mode::Between, false, true),
        "and a still brings none"
    );
    // Over: either side opens it.
    assert!(
        ins::sound_open(ins::Kind::Still, ins::Mode::Over, false, true),
        "the session's own carries on"
    );
    assert!(ins::sound_open(
        ins::Kind::Video,
        ins::Mode::Over,
        true,
        false
    ));
    assert!(
        !ins::sound_open(ins::Kind::Still, ins::Mode::Over, false, false),
        "nothing to answer for"
    );
}

#[test]
fn f2_12_s4_the_tick_says_whichever_sentence_the_mode_means() {
    assert_eq!(ins::tick_label(true), "Silent");
    assert_eq!(ins::tick_label(false), "Keep the sound under it");
    assert_eq!(ins::tick_label(true), ins::SILENT_LABEL);
    assert_eq!(ins::tick_label(false), ins::KEEP_LABEL);
}

/// S4: the Seconds entry: what was typed, the last landed length for non-numbers, a refusal under 1.0 s.
#[test]
fn f2_12_s4_seconds_keeps_the_last_length_for_junk_and_refuses_a_flash() {
    assert!(ins::seconds_accepts(1.0), "P.policy.minSceneSeconds");
    assert!(!ins::seconds_accepts(0.5));
    assert_eq!(ins::seconds_answer("3", 4.0), Ok(3.0));
    assert_eq!(
        ins::seconds_answer(" 2,5 ", 4.0),
        Ok(2.5),
        "spaces from an entry, and a decimal comma"
    );
    assert_eq!(
        ins::seconds_answer("", 4.0),
        Ok(4.0),
        "an emptied entry is not a length"
    );
    assert_eq!(
        ins::seconds_answer("four", 4.0),
        Ok(4.0),
        "unparsable keeps the last length"
    );
    assert_eq!(
        ins::seconds_answer("0.5", 4.0),
        Err(ins::too_short(0.5)),
        "under a second there is nothing to grab, and the form says so"
    );
}

/// S5: spliced is `s == e` with `dur`: no session second is given up, and the video grows by the card's seconds.
#[test]
fn f2_12_s5_a_spliced_card_costs_no_session_time() {
    let mut cut = footage(&[(0.0, 30.0), (40.0, 60.0)]);
    let was = cut_seconds(&cut);
    let placed = ins::place(&mut cut, CARD, 35.0, ins::Mode::Between, 4.0, false).unwrap();

    let card = cut.segs.iter().find(|seg| !seg.ins.is_empty()).unwrap();
    assert_eq!(
        (card.s, card.e),
        (35.0, 35.0),
        "s == e is what makes it spliced"
    );
    assert_eq!(card.dur, 4.0);
    assert_eq!(card.ins, CARD);
    assert!(card.is_insert() && !card.is_overwrite_insert());
    assert_eq!(
        footage_stretches(&cut, 0.0, 60.0),
        vec![(0.0, 30.0), (40.0, 60.0)]
    );
    assert_eq!(
        cut_seconds(&cut) - was,
        4.0,
        "the video is longer by the card"
    );
    assert_eq!(placed.segs.len(), 1);
}

#[test]
fn f2_12_s5_over_takes_exactly_those_seconds() {
    let cut = footage(&[(0.0, 30.0), (40.0, 60.0)]);
    let before = cut.segs.clone();
    let mut after = cut.clone();
    ins::place(
        &mut after,
        "assets/logo.png",
        10.0,
        ins::Mode::Over,
        5.0,
        false,
    )
    .unwrap();

    let card = after
        .segs
        .iter()
        .find(|seg| !seg.ins.is_empty())
        .expect("the card is in the cut");
    assert_eq!((card.s, card.e), (10.0, 15.0));
    assert_eq!(
        card.dur, 0.0,
        "an overwriting insert runs for the footage it replaced"
    );
    assert!(card.is_overwrite_insert() && !card.is_insert());
    // The clip it landed in came back either side of it; the other clip was never touched.
    let untouched: Vec<&Seg> = after.segs.iter().filter(|seg| seg.ins.is_empty()).collect();
    assert_eq!(untouched.len(), 3, "0–10, 15–30 and the second clip");
    assert!(
        untouched.contains(&&before[1]),
        "the clip at 40–60 is byte-identical to itself"
    );
    assert_eq!(
        cut_seconds(&after),
        cut_seconds(&cut),
        "over costs nothing the cut was not already"
    );
}

/// S5: a card over a hole covers only the footage there; with none under it the press is refused in words.
#[test]
fn f2_12_s5_over_a_hole_covers_no_footage() {
    let mut cut = footage(&[(0.0, 30.0)]);
    let before = cut.clone();
    let refused = ins::place(&mut cut, CARD, 40.0, ins::Mode::Over, 4.0, false);
    assert_eq!(refused, Err(ins::nothing_under(CARD, 40.0)));
    assert_eq!(cut, before, "there was no picture to put it over");
}

#[test]
fn f2_12_s5_a_sound_is_laid_over_every_kept_stretch() {
    let mut cut = footage(&[(0.0, 30.0), (40.0, 60.0)]);
    let before = cut.segs.clone();
    let placed = ins::place(&mut cut, SONG, 20.0, ins::Mode::Between, 30.0, false).unwrap();

    assert_eq!(placed.segs.len(), 2, "one piece per stretch of footage");
    assert_eq!((placed.segs[0].s, placed.segs[0].e), (20.0, 30.0));
    assert_eq!((placed.segs[1].s, placed.segs[1].e), (40.0, 50.0));
    // The second piece resumes ten seconds in: two parts of one song, not its opening twice.
    assert_eq!(placed.segs[1].ss, 20.0);
    let kept: Vec<(f64, f64)> = cut
        .segs
        .iter()
        .filter(|seg| seg.ins.is_empty())
        .map(|s| (s.s, s.e))
        .collect();
    assert_eq!(
        kept,
        vec![(0.0, 20.0), (50.0, 60.0)],
        "the picture is as it was outside the span"
    );
    assert_eq!(
        cut_seconds(&cut),
        cut_seconds(&footage(
            &before.iter().map(|s| (s.s, s.e)).collect::<Vec<_>>()
        ))
    );
}

#[test]
fn f2_12_s5_a_sound_with_no_picture_under_it_refuses() {
    let mut cut = footage(&[(0.0, 30.0)]);
    let before = cut.clone();
    let err = ins::place(&mut cut, SONG, 45.0, ins::Mode::Over, 6.0, false).unwrap_err();
    assert_eq!(
        err,
        "the cut keeps no footage at 00:45 — song.mp3 is a sound, and one needs a picture under it"
    );
    assert_eq!(cut, before, "a refusal edits nothing");
}

/// S5: the status line whole, in §G's order, with the video's new length and the ↶; one decimal for `X s`.
#[test]
fn f2_12_s5_the_status_names_the_card_and_both_lengths() {
    let mut cut = footage(&[(0.0, 30.0)]);
    let placed = ins::place(
        &mut cut,
        "assets/tier.svg?S=Dust%20II",
        12.0,
        ins::Mode::Between,
        4.0,
        false,
    )
    .unwrap();
    assert_eq!(
        placed.status,
        "tier.svg inserted at 00:12 for 4.0 s, between the footage, which is cut open for it \u{2014} \
         the cut is now 00:34 (was 00:30) \u{2014} \u{21b6} Undo takes it back"
    );
    assert_eq!(placed.how, "between the footage, which is cut open for it");

    // Silent says why the sound is not there; over says what to do with its edges.
    let mut other = footage(&[(0.0, 30.0)]);
    let silent = ins::place(&mut other, STING, 5.0, ins::Mode::Between, 4.0, true).unwrap();
    assert_eq!(silent.how, ins::BETWEEN_SILENT_LABEL);
    assert!(silent.status.contains(ins::BETWEEN_SILENT_LABEL));
    let mut third = footage(&[(0.0, 30.0)]);
    let over = ins::place(&mut third, CARD, 5.0, ins::Mode::Over, 4.0, false).unwrap();
    assert_eq!(
        over.how,
        "over the footage \u{2014} drag its edges to retime it"
    );
}

/// S6: a held card turns Insert into Edit; footage is not held for an edit, having no answers to re-open.
#[test]
fn f2_12_s6_a_held_card_turns_the_button_into_edit() {
    let card = Seg {
        s: 12.0,
        e: 12.0,
        ins: CARD.into(),
        dur: 4.0,
        ..Default::default()
    };
    assert!(ins::hold(Some(&card)));
    assert!(
        !ins::hold(Some(&Seg {
            s: 0.0,
            e: 30.0,
            ..Default::default()
        })),
        "footage has no form"
    );
    assert!(!ins::hold(None));
    assert_eq!(ins::edit_verb(true), "Edit");
    assert_eq!(ins::edit_verb(false), "Insert");
}

/// S6: the card is found again by what it is (file and parameters), not by an index a renumbering moves.
#[test]
fn f2_12_s6_the_card_is_re_found_by_identity() {
    let mut cut = Cut::default();
    cut.segs.push(Seg {
        s: 12.0,
        e: 12.0,
        ins: CARD.into(),
        dur: 4.0,
        ..Default::default()
    });
    cut.segs.push(Seg {
        s: 20.0,
        e: 20.0,
        ins: "assets/tier.svg?S=Dust%20II".into(),
        dur: 4.0,
        ..Default::default()
    });

    assert_eq!(ins::find_card(&cut, CARD, 12.0), Some(0));
    assert_eq!(
        ins::find_card(&cut, "assets/tier.svg?S=Dust%20II", 20.0),
        Some(1)
    );
    // Gone (⌦ took it): §G's sentence rather than an edit of nothing.
    assert_eq!(ins::find_card(&cut, CARD, 99.0), None);
    assert_eq!(ins::GONE, "that card is no longer in the cut");
}

/// S7: cards render at 8 fps, one frame for a still (and an SVG whose CSS animation has no @keyframes).
#[test]
fn f2_12_s7_moving_pictures_render_at_eight_frames_a_second() {
    assert_eq!(ins::PREVIEW_FPS, 8.0);
    assert_eq!(ins::preview_fps(ins::Kind::Video, false), Some(8.0));
    assert_eq!(ins::preview_fps(ins::Kind::Svg, true), Some(8.0));
    assert_eq!(
        ins::preview_fps(ins::Kind::Svg, false),
        None,
        "a still card"
    );
    assert_eq!(ins::preview_fps(ins::Kind::Still, false), None);
    assert_eq!(
        ins::preview_fps(ins::Kind::Audio, false),
        None,
        "sound has no frames to show"
    );
}

#[test]
fn f2_12_s7_the_frames_are_counted_from_the_first() {
    assert_eq!(ins::frame_times(2.0, 8.0).len(), 16);
    let times = ins::frame_times(0.5, 8.0);
    assert_eq!((times.first(), times.last()), (Some(&0.0), Some(&0.375)));
    assert_eq!(ins::frame_times(0.0, 8.0).len(), 0);
    assert_eq!(ins::frame_times(4.0, 0.0).len(), 0, "no rate, no frames");
}

#[test]
fn f2_12_s7_the_nearest_rendered_frame_is_shown() {
    let times = ins::frame_times(1.0, 8.0);
    assert_eq!(
        ins::nearest_rendered(&times, 0.34),
        Some(0.375),
        "the closest texture that has arrived"
    );
    assert_eq!(
        ins::nearest_rendered(&times, 0.30),
        Some(0.25),
        "and the other way round"
    );
    assert_eq!(ins::nearest_rendered(&times, 0.0), Some(0.0));
    assert_eq!(ins::nearest_rendered(&[], 1.0), None);
}

/// S7: a 48-texture cap, rendered at ≤960 px: the preview is a film strip, not the exported picture.
#[test]
fn f2_12_s7_the_strip_is_capped_in_frames_and_pixels() {
    assert_eq!(ins::TEXTURE_CAP, 48);
    assert_eq!(ins::preview_width(1920), 960);
    assert_eq!(ins::preview_width(640), 640, "never widened");
}

/// S7: the ffmpeg arguments for the frames; `-an`, as a card's own audio is its own pipeline.
#[test]
fn f2_12_s7_the_render_asks_for_frames_and_no_sound() {
    let args = ins::ffmpeg_frames(
        "ffmpeg",
        "assets/tier.svg?S=Dust%20II",
        8.0,
        1920,
        "/tmp/strip/%03d.png",
    );
    assert_eq!(args[0], "ffmpeg");
    assert!(
        args.windows(2)
            .any(|w| w[0] == "-i" && w[1] == "assets/tier.svg?S=Dust%20II"),
        "the card as named"
    );
    assert!(
        args.contains(&"-an".to_string()),
        "no audio in a film strip"
    );
    let vf = args
        .iter()
        .find(|a| a.starts_with("fps="))
        .expect("the frame rate and width are the -vf filter");
    assert!(vf.starts_with("fps=8.000000"), "{vf}");
    // `preview_width` caps 1920 at 960 and widens nothing, spelled as ffmpeg's `if(gte(iw,CAP),CAP,iw)`.
    assert!(
        vf.contains(r#"scale=if(gte(iw\,960)\,960\,iw):-2"#),
        "capped at 960 px: {vf}"
    );
    let narrow = ins::ffmpeg_frames(
        "ffmpeg",
        "assets/small.png",
        8.0,
        640,
        "/tmp/strip/%03d.png",
    );
    let narrow_vf = narrow
        .iter()
        .find(|a| a.starts_with("fps="))
        .expect("the same shape for a narrow card");
    assert!(
        narrow_vf.contains(r#"if(gte(iw\,640)\,640\,iw)"#),
        "a 640 px card is decoded at its own width, not widened: {narrow_vf}"
    );
    assert_eq!(args.last().unwrap(), "/tmp/strip/%03d.png");
}

#[test]
fn f2_12_s7_a_spliced_card_holds_the_footage() {
    assert_eq!(
        ins::held_status("assets/tier.svg?S=Dust%20II"),
        "tier.svg \u{2014} the footage is held while it plays"
    );
    assert_eq!(
        ins::playhead_advance(true, 3.5, 1.0),
        0.0,
        "held: the footage waits"
    );
    assert_eq!(ins::playhead_advance(false, 3.5, 1.0), 3.5);
    // Released and at half speed, seconds are still seconds — the card just holds them for longer.
    assert_eq!(ins::playhead_advance(false, 3.5, 0.5), 1.75);
}
