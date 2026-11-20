// F2.12 S3/S5 (2026-11-19) — a still picture picked in Insert is placed by what its pixels are: see-through → an ▨ Image
// overlay (an effect with a start and a stop, its box in the top-right corner); opaque → the SAME ▨ Image effect
// filling the frame, black around it (second rewrite, same day: it was a scene laid OVER the footage, a violet block
// and a section of its own that the band's trim could shrink only by dropping footage), the selection or 4 s from the
// line, the camera's sound playing on. BETWEEN stays a choice; only the default changed. The user's first case: a
// logo inserted at the line became a 4 s splice the band drew as marker lines.
use naivepost::cut::{Cut, Seg};
use naivepost::cut_insert as ins;
use naivepost::cut_select::{Scope, Selection};
use naivepost::still_image;

fn footage(spans: &[(f64, f64, i32)]) -> Cut {
    Cut {
        segs: spans
            .iter()
            .map(|(s, e, cam)| Seg {
                s: *s,
                e: *e,
                cam: *cam,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A PNG written through cairo: `see_through` leaves its left half fully transparent, else every pixel is opaque —
/// an RGBA file whose alpha says nothing, like the user's screenshot.
fn png(dir: &std::path::Path, name: &str, see_through: bool) -> std::path::PathBuf {
    let surface =
        gtk4::cairo::ImageSurface::create(gtk4::cairo::Format::ARgb32, 64, 32).expect("surface");
    {
        let cr = gtk4::cairo::Context::new(&surface).expect("context");
        cr.set_source_rgba(0.9, 0.3, 0.2, 1.0);
        if see_through {
            cr.rectangle(32.0, 0.0, 32.0, 32.0);
        } else {
            cr.rectangle(0.0, 0.0, 64.0, 32.0);
        }
        cr.fill().expect("fill");
    }
    let path = dir.join(name);
    let mut file = std::fs::File::create(&path).expect("png file");
    surface.write_to_png(&mut file).expect("png written");
    path
}

fn temp(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("np-still-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn transparency_is_read_off_the_pixels_not_the_format() {
    // Four RGBA pixels: one at 254 is enough; all at 255 is opaque; three channels have no alpha at all.
    let opaque = [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 1, 1, 1, 255];
    assert!(!still_image::any_see_through(&opaque, 2, 2, 8, 4));
    let mut one = opaque;
    one[15] = 254;
    assert!(still_image::any_see_through(&one, 2, 2, 8, 4));
    // Row padding past the pixels is not a pixel: a stride of 12 with a 0 in the padding stays opaque.
    let padded = [
        1, 2, 3, 255, 4, 5, 6, 255, 0, 0, 0, 0, 7, 8, 9, 255, 1, 1, 1, 255, 0, 0, 0, 0,
    ];
    assert!(!still_image::any_see_through(&padded, 2, 2, 12, 4));
    assert!(!still_image::any_see_through(&[0u8; 12], 2, 2, 6, 3));

    let dir = temp("pixels");
    let clear = still_image::read(&png(&dir, "logo.png", true)).expect("decodes");
    assert!(clear.transparent, "half the logo is see-through");
    assert_eq!((clear.width, clear.height), (64, 32));
    assert_eq!(clear.aspect(), 2.0);
    let solid = still_image::read(&png(&dir, "shot.png", false)).expect("decodes");
    assert!(
        !solid.transparent,
        "an RGBA file whose every pixel is opaque is opaque"
    );
    assert_eq!(
        still_image::size_of(&dir.join("logo.png")),
        Some((64, 32)),
        "the header alone gives the size"
    );
    assert_eq!(still_image::read(&dir.join("missing.png")), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_raster_kinds_are_stills_and_an_svg_keeps_its_own_path() {
    for ext in ["png", "jpg", "jpeg", "webp", "gif", "bmp", "PNG"] {
        assert!(still_image::is_raster(&format!("a/logo.{ext}")), "{ext}");
        assert_eq!(ins::kind(&format!("a/logo.{ext}")), ins::Kind::Still);
    }
    assert!(!still_image::is_raster("card.svg"));
    assert_eq!(ins::kind("card.svg"), ins::Kind::Svg);
    assert!(ins::overlay_offered(ins::Kind::Still) && ins::overlay_offered(ins::Kind::Svg));
    assert!(!ins::overlay_offered(ins::Kind::Video) && !ins::overlay_offered(ins::Kind::Audio));
}

#[test]
fn a_still_opens_on_overlay_when_see_through_and_full_frame_when_not() {
    let selection = Selection {
        start: 12.0,
        end: 18.0,
        scope: Scope::Footage { row: 0 },
    };
    // No selection: overlay or over, 4 s, never the splice it used to be.
    let clear = ins::form_plan_with("logo.png", None, None, false, false, Some(true));
    assert_eq!(
        (clear.mode, clear.seconds, clear.overlay_shown),
        (ins::Mode::Overlay, ins::DEFAULT_SECONDS, true)
    );
    assert!(!clear.sound_shown, "an overlay replaces no sound");
    let solid = ins::form_plan_with("shot.png", None, None, false, false, Some(false));
    assert_eq!((solid.mode, solid.seconds), (ins::Mode::Full, 4.0));
    assert!(!solid.sound_shown, "a full frame replaces no sound");
    // A still's choices: BETWEEN, the full frame, the box — OVER is not offered to it any more.
    assert_eq!(
        (
            solid.full_shown,
            solid.overlay_shown,
            solid.over_shown,
            solid.lane_shown
        ),
        (true, true, false, false)
    );
    // A drawing keeps OVER and the box, and has no full frame; a video keeps OVER and its lane.
    let card = ins::form_plan_with("card.svg", None, None, false, false, None);
    assert_eq!(
        (card.full_shown, card.over_shown, card.overlay_shown),
        (false, true, true)
    );
    let clip = ins::form_plan_with("clip.mp4", None, None, true, false, None);
    assert_eq!(
        (clip.full_shown, clip.over_shown, clip.lane_shown),
        (false, true, true)
    );
    // A still that would not decode is read as opaque.
    let unknown = ins::form_plan_with("shot.webp", None, None, false, false, None);
    assert_eq!(unknown.mode, ins::Mode::Full);
    // A selection gives its seconds, whatever the mode.
    let marked = ins::form_plan_with("logo.png", Some(&selection), None, false, false, Some(true));
    assert_eq!((marked.mode, marked.seconds), (ins::Mode::Overlay, 6.0));
    // Everything else keeps S3: nothing marked splices, a selection overwrites.
    assert_eq!(
        ins::default_mode(ins::Kind::Svg, None, None),
        ins::Mode::Between
    );
    assert_eq!(
        ins::default_mode(ins::Kind::Video, None, Some(&selection)),
        ins::Mode::Over
    );
}

/// The user's screenshot, 13:39–13:49 over two cameras' scenes (2026-11-19): an opaque still FILLS the frame as an
/// ▨ Image effect — no scene is written, the scenes stay exactly as they were, its box is the whole picture with black
/// behind the still, its ends are hard cuts. An answer of OVER for a still lands the same full frame.
#[test]
fn an_opaque_still_fills_the_frame_as_an_image_effect_and_cuts_no_scene() {
    let before = footage(&[(800.0, 822.2, 1), (822.2, 884.57, 1)]);
    let shot = "/mnt/rec/Screenshot From 2026-11-19 20-41-21.png";
    for mode in [ins::Mode::Full, ins::Mode::Over] {
        let mut cut = before.clone();
        let answer = ins::Answer {
            path: shot.to_string(),
            at: 819.05,
            mode,
            length: 9.92,
            silent: false,
            aspect: 16.0 / 9.0,
            frame_aspect: 16.0 / 9.0,
            transparent: false,
        };
        let (placed, said) = ins::place_answer(&mut cut, &answer, None).expect("footage under it");
        assert_eq!(
            cut.segs, before.segs,
            "{mode:?}: no scene written, none cut"
        );
        assert_eq!(cut.fx.len(), 1, "{mode:?}: one ▨ Image effect");
        let fx = &cut.fx[0];
        assert_eq!((fx.kind.as_str(), fx.src.as_str()), ("svg", shot));
        assert_eq!((fx.t, fx.dur, fx.trans, fx.tout), (819.05, 9.92, 0.0, 0.0));
        assert_eq!(
            (fx.cx, fx.cy, fx.wf, fx.hf, fx.fill),
            (Some(0.5), Some(0.5), Some(1.0), Some(1.0), true),
            "the whole frame, black behind the still"
        );
        assert_eq!(placed, ins::Placement::Overlay(Box::new(fx.clone())));
        assert_eq!(
            said,
            "Screenshot From 2026-11-19 20-41-21.png \u{2014} fills the frame 13:39\u{2013}13:48, black around it, \
             the camera's sound plays on \u{2014} \u{21b6} Undo takes it back"
        );
        // It spans the scene boundary at 13:42.2: the effect does not care where a scene ends.
        assert!(fx.t < 822.2 && fx.t + fx.dur > 822.2);
        // The camera's sound plays on under it: an effect mutes nothing.
        assert!(
            !naivepost::cut_hear::mix_at(&cut.segs, &cut.lanes, &cut.fx, 825.0, 1.0).footage_muted
        );
    }
    // Where the cut keeps no footage, the frame it would fill is never seen: refused, nothing written.
    let mut bare = footage(&[(0.0, 5.0, 0)]);
    let was = bare.clone();
    let lost = ins::Answer {
        path: "shot.png".into(),
        at: 10.0,
        mode: ins::Mode::Full,
        length: 4.0,
        silent: false,
        aspect: 2.0,
        frame_aspect: 16.0 / 9.0,
        transparent: false,
    };
    assert_eq!(
        ins::place_answer(&mut bare, &lost, None),
        Err(ins::nothing_under("shot.png", 10.0))
    );
    assert_eq!(bare, was);
    // `place` writes scenes only: the full frame is an effect, as the corner box is.
    let mut untouched = footage(&[(0.0, 30.0, 0)]);
    assert_eq!(
        ins::place(
            &mut untouched,
            "shot.png",
            13.0,
            ins::Mode::Full,
            4.0,
            false
        ),
        Err(ins::OVERLAY_IS_AN_EFFECT.to_string())
    );
    // BETWEEN is still a choice: picked, the same still splices.
    let mut spliced = footage(&[(0.0, 30.0, 0)]);
    ins::place(
        &mut spliced,
        "shot.png",
        13.0,
        ins::Mode::Between,
        4.0,
        false,
    )
    .unwrap();
    assert!(spliced.segs.iter().any(|seg| seg.is_insert()));
    // An overlay is an effect, not a segment.
    let mut untouched = footage(&[(0.0, 30.0, 0)]);
    assert_eq!(
        ins::place(
            &mut untouched,
            "logo.png",
            13.0,
            ins::Mode::Overlay,
            4.0,
            false
        ),
        Err(ins::OVERLAY_IS_AN_EFFECT.to_string())
    );
}

#[test]
fn a_see_through_still_becomes_an_image_overlay_in_the_top_right_corner() {
    let fx = ins::overlay_effect("/x/logo.png", 13.0, 4.0, 2.0, 16.0 / 9.0).expect("an effect");
    assert_eq!(fx.kind, "svg", "the ▨ Image record keeps its kind on disk");
    assert_eq!(fx.src, "/x/logo.png");
    assert_eq!((fx.t, fx.dur, fx.trans, fx.tout), (13.0, 4.0, 0.3, 0.3));
    let (cx, cy, wf, hf) = (
        fx.cx.unwrap(),
        fx.cy.unwrap(),
        fx.wf.unwrap(),
        fx.hf.unwrap(),
    );
    assert!((wf - 0.2).abs() < 1e-9, "a fifth of the width: {wf}");
    // The picture's shape on a 16:9 frame: 0.2 × 16/9 / 2.
    assert!((hf - 0.2 * 16.0 / 9.0 / 2.0).abs() < 1e-9, "{hf}");
    assert!(
        (cx + wf / 2.0 - 0.97).abs() < 1e-9,
        "right edge 3 % in: {cx}"
    );
    assert!(
        (cy - hf / 2.0 - 0.03 * 16.0 / 9.0).abs() < 1e-9,
        "top edge as many pixels in: {cy}"
    );
    assert_eq!(
        ins::overlay_status("/x/logo.png", 13.0, 17.0),
        "logo.png \u{2014} transparent, placed as an overlay 00:13\u{2013}00:17 \u{2014} \u{21b6} Undo takes it back"
    );
    // A picture too tall for the corner is narrowed so it still fits the frame.
    let tall = naivepost::fx_svg::corner_box(0.1, 16.0 / 9.0);
    assert!(tall.cy + tall.hf / 2.0 <= 1.0 && tall.wf < 0.2, "{tall:?}");
}

#[test]
fn taking_an_insert_out_gives_its_footage_back() {
    let before = footage(&[(0.0, 30.0, 1), (40.0, 60.0, 0)]);
    let mut over = before.clone();
    ins::place(&mut over, "clip.mp4", 10.0, ins::Mode::Over, 4.0, false).unwrap();
    let index = over
        .segs
        .iter()
        .position(|seg| !seg.ins.is_empty())
        .unwrap();
    let taken = ins::take_out(&mut over, index).expect("an insert");
    assert_eq!(taken.ins, "clip.mp4");
    assert_eq!(over, before, "the camera's footage is back, in one piece");
    assert_eq!(
        ins::taken_out_status(&taken),
        "removed clip.mp4 \u{2014} the footage under it is back \u{2014} \u{21b6} Undo takes it back"
    );

    let mut spliced = before.clone();
    ins::place(
        &mut spliced,
        "card.svg",
        12.0,
        ins::Mode::Between,
        3.0,
        false,
    )
    .unwrap();
    let index = spliced.segs.iter().position(Seg::is_insert).unwrap();
    let taken = ins::take_out(&mut spliced, index).expect("an insert");
    assert_eq!(spliced, before, "the footage closes up again");
    assert_eq!(
        ins::taken_out_status(&taken),
        "removed card.svg \u{2014} \u{21b6} Undo takes it back"
    );
    // Footage is not an insert.
    assert_eq!(ins::take_out(&mut spliced, 0), None);
}

/// F2.12 S5 (2026-11-19, the form is live): every answer takes the insert out and puts the next in its place — each
/// mode leaving its own shape, the footage given back whole, an overlay keeping the box it was moved to.
#[test]
fn a_live_answer_takes_the_insert_out_and_lands_in_its_place() {
    let base = footage(&[(0.0, 30.0, 1)]);
    let answer = |mode: ins::Mode, length: f64| ins::Answer {
        path: "/mnt/rec/clip.mp4".to_string(),
        at: 10.0,
        mode,
        length,
        silent: false,
        aspect: 2.0,
        frame_aspect: 16.0 / 9.0,
        transparent: false,
    };
    // OVER, then out again: camera 1's footage whole.
    let mut over = base.clone();
    let (placed, said) = ins::place_answer(&mut over, &answer(ins::Mode::Over, 4.0), None)
        .expect("footage under it");
    assert!(
        said.starts_with("clip.mp4 inserted at 00:10 for 4.0 s, over the footage"),
        "{said}"
    );
    assert_eq!(
        placed,
        ins::Placement::Segs {
            ins: "/mnt/rec/clip.mp4".into(),
            from: 10.0,
            to: 14.0
        }
    );
    let mut back = over.clone();
    assert_eq!(
        ins::take_placement(&mut back, &placed),
        Some(ins::Taken::Segs)
    );
    assert_eq!(
        back.segs, base.segs,
        "the footage it took is back, one scene"
    );
    // BETWEEN in its place: one spliced card, the footage untouched.
    let (spliced, _) = ins::place_answer(&mut back, &answer(ins::Mode::Between, 4.0), None)
        .expect("a splice needs no footage");
    let cards: Vec<_> = back.segs.iter().filter(|seg| seg.is_insert()).collect();
    assert_eq!(cards.len(), 1);
    assert_eq!((cards[0].s, cards[0].e, cards[0].dur), (10.0, 10.0, 4.0));
    let mut empty = back.clone();
    assert!(ins::take_placement(&mut empty, &spliced).is_some());
    assert_eq!(empty.segs, base.segs);
    // An overlay moved by hand keeps its box when its length is answered again.
    let still = |mode: ins::Mode, length: f64| ins::Answer {
        path: "/mnt/rec/shot.png".to_string(),
        ..answer(mode, length)
    };
    let mut laid = base.clone();
    let (overlay, said) =
        ins::place_answer(&mut laid, &still(ins::Mode::Overlay, 4.0), None).expect("an overlay");
    assert_eq!(
        said,
        "shot.png \u{2014} placed as an overlay 00:10\u{2013}00:14 \u{2014} \u{21b6} Undo takes it back"
    );
    assert_eq!(laid.segs, base.segs, "an overlay cuts nothing");
    laid.fx[0].cx = Some(0.3);
    let mut next = laid.clone();
    let taken = ins::take_placement(&mut next, &overlay).expect("found by its file and start");
    assert!(next.fx.is_empty());
    ins::place_answer(&mut next, &still(ins::Mode::Overlay, 6.0), Some(&taken)).expect("again");
    assert_eq!(next.fx.len(), 1, "in its place, not beside it");
    assert_eq!((next.fx[0].dur, next.fx[0].cx), (6.0, Some(0.3)));
    // The box switched to the full frame: the same record's place, the whole picture now, black behind it — and back
    // to the corner box; a bar moved on the band keeps the second it was moved to.
    next.fx[0].t = 12.0;
    let boxed = ins::Placement::Overlay(Box::new(next.fx[0].clone()));
    let taken = ins::take_placement(&mut next, &boxed).expect("the box");
    let (full, _) =
        ins::place_answer(&mut next, &still(ins::Mode::Full, 6.0), Some(&taken)).expect("full");
    assert_eq!(next.fx.len(), 1);
    assert_eq!(
        (
            next.fx[0].t,
            next.fx[0].wf,
            next.fx[0].hf,
            next.fx[0].fill,
            next.fx[0].trans
        ),
        (12.0, Some(1.0), Some(1.0), true, 0.0)
    );
    let taken = ins::take_placement(&mut next, &full).expect("the frame");
    ins::place_answer(&mut next, &still(ins::Mode::Overlay, 6.0), Some(&taken)).expect("box");
    assert_eq!(
        (
            next.fx[0].t,
            next.fx[0].wf,
            next.fx[0].fill,
            next.fx[0].trans
        ),
        (12.0, Some(0.2), false, 0.3),
        "the corner box again"
    );
    assert_eq!(next.segs, base.segs, "neither cut a scene");
    // Nothing under an OVER: refused, nothing written.
    let mut bare = footage(&[(0.0, 5.0, 0)]);
    let was = bare.clone();
    assert_eq!(
        ins::place_answer(&mut bare, &answer(ins::Mode::Over, 4.0), None),
        Err(ins::nothing_under("/mnt/rec/clip.mp4", 10.0))
    );
    assert_eq!(bare, was);
    // Seconds: under the floor refused and named, not a number keeps the last length.
    assert_eq!(ins::seconds_answer("6", 4.0), Ok(6.0));
    assert_eq!(ins::seconds_answer("2,5", 4.0), Ok(2.5));
    assert_eq!(ins::seconds_answer("", 4.0), Ok(4.0));
    assert_eq!(ins::seconds_answer("0.5", 4.0), Err(ins::too_short(0.5)));
    assert_eq!(
        ins::too_short(0.5),
        "an insert of 0.50 s is shorter than the shortest one this form takes (1.0 s)"
    );
}
