// F2.12 S5 (2026-11-19, second rewrite) — the rules under the user's four asks ("only the box around the text, not the
// whole violet; the borders able to resize; the box able to go over sections; the violet part has a green marking,
// but this is not a section"):
//
// - an opaque still is a full-frame ▨ Image effect (`fill`: black around it), so it cuts no scene; an older cut that
//   holds one as a scene laid OVER the footage is read that way, its footage given back and joined up again — the
//   user's own cut.json neighbourhood is the case;
// - the `fill` key is written only when set, so older files load and save unchanged;
// - an insert that stays a scene laid over (a video, a card) is ONE span however many scenes it covers, and resizing
//   it gives the footage it uncovers back instead of dropping it (the user's 45 s, lost to the clip trim).
use naivepost::cut::{self, Cut, Fx, Seg};
use naivepost::cut_insert as ins;
use naivepost::cut_over_span as span;
use naivepost::cut_still_frame as frame;

fn seg(s: f64, e: f64, cam: i32) -> Seg {
    Seg {
        s,
        e,
        cam,
        ..Default::default()
    }
}

fn split(s: f64, e: f64, cam: i32) -> Seg {
    Seg {
        split: true,
        ..seg(s, e, cam)
    }
}

fn laid(s: f64, e: f64, path: &str, cam: i32) -> Seg {
    Seg {
        ins: path.into(),
        ..seg(s, e, cam)
    }
}

/// The seconds the cut keeps, inserts laid over included: what a resize must never change.
fn kept(cut: &Cut) -> f64 {
    cut.segs.iter().map(|seg| seg.e - seg.s).sum()
}

fn footage_only(cut: &Cut) -> Vec<(f64, f64, i32)> {
    cut.segs
        .iter()
        .filter(|seg| seg.ins.is_empty())
        .map(|seg| (seg.s, seg.e, seg.cam))
        .collect()
}

/// A project tree of our own holding `text` as its cut.json, read back through the loader every page uses.
fn loaded(tag: &str, text: &str) -> (Cut, Option<String>, naivepost::layout::Tree) {
    let dir = std::env::temp_dir().join(format!(
        "np-full-frame-{tag}-{}.naivepost",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    std::fs::write(dir.join("naivepost.json"), r#"{"sources": []}"#).unwrap();
    std::fs::write(dir.join("cut/cut.json"), text).unwrap();
    let tree = naivepost::layout::Tree::new(&dir).expect("a project tree");
    let (cut, note) = cut::load_noted(&tree).expect("the cut parses");
    (cut, note, tree)
}

#[test]
fn the_fill_flag_is_written_only_when_set() {
    let plain = Fx {
        kind: "svg".into(),
        t: 1.0,
        dur: 2.0,
        src: "logo.png".into(),
        ..Default::default()
    };
    let text = serde_json::to_string(&plain).unwrap();
    assert!(
        !text.contains("fill"),
        "an older record saves as it was: {text}"
    );
    let read: Fx =
        serde_json::from_str(r#"{"kind": "svg", "t": 1, "dur": 2, "src": "logo.png"}"#).unwrap();
    assert!(!read.fill, "and an older file reads without it");
    let full = frame::full_frame_effect("shot.png", 3.0, 4.0).expect("a record");
    let text = serde_json::to_string(&full).unwrap();
    assert!(text.contains(r#""fill":true"#), "{text}");
    let back: Fx = serde_json::from_str(&text).unwrap();
    assert_eq!(back, full, "round trip");
    assert_eq!(
        (full.cx, full.cy, full.wf, full.hf, full.trans, full.tout),
        (Some(0.5), Some(0.5), Some(1.0), Some(1.0), 0.0, 0.0)
    );
    // The render pads the still to the whole box with black and lays it on black where it is see-through.
    let filled = naivepost::render_fx::overlay_filled((0.0, 4.0), (0.0, 0.0), (0, 0, 1920, 1080));
    let chain = filled.prep.join(",");
    assert!(
        chain.contains("scale=1920:1080:force_original_aspect_ratio=decrease")
            && chain.contains("pad=1920:1080:(ow-iw)/2:(oh-ih)/2:color=black")
            && chain.contains("premultiply=inplace=1"),
        "{chain}"
    );
    assert!(filled.place.starts_with("overlay=0:0:"), "{}", filled.place);
}

/// The user's cut.json around 13:31–14:44 (2026-11-19, read from their project, not written): a screenshot laid OVER
/// the footage as a scene, the footage around it already lost. Read now, it is a full-frame image over the same
/// seconds and camera 1's footage is back under it; nothing else moves.
#[test]
fn the_users_still_scene_reads_as_a_full_frame_image_over_its_own_seconds() {
    let shot = "/mnt/rec/Screenshot From 2026-11-19 20-41-21.png";
    let text = format!(
        r#"{{"segs": [
            {{"s": 771.47, "e": 795.5, "cam": 1, "split": true}},
            {{"s": 795.5, "e": 811.34, "split": true}},
            {{"s": 811.34, "e": 814.6628853600604, "cam": 1, "split": true}},
            {{"s": 819.0527442355148, "e": 828.9724403167143, "ins": "{shot}", "cam": 1}},
            {{"s": 870.3260771929325, "e": 884.57, "cam": 1, "split": true}},
            {{"s": 884.57, "e": 938.57, "split": true}}
        ], "fx": [{{"kind": "audioshift", "t": 0.0, "dur": 1.0, "delay": 1.0, "reach": "on"}}]}}"#
    );
    let (cut, note, tree) = loaded("user", &text);
    assert!(
        cut.segs.iter().all(|seg| seg.ins.is_empty()),
        "no scene is a still any more: {:?}",
        cut.segs
    );
    assert_eq!(
        footage_only(&cut),
        vec![
            (771.47, 795.5, 1),
            (795.5, 811.34, 0),
            (811.34, 814.6628853600604, 1),
            (819.0527442355148, 828.9724403167143, 1),
            (870.3260771929325, 884.57, 1),
            (884.57, 938.57, 0),
        ],
        "camera 1's footage back in the still's place; the rest as it was"
    );
    assert_eq!(
        cut.fx.len(),
        2,
        "the audio shift and the image: {:?}",
        cut.fx
    );
    assert_eq!(cut.fx[0].kind, "audioshift");
    let image = &cut.fx[1];
    assert_eq!((image.kind.as_str(), image.src.as_str()), ("svg", shot));
    assert_eq!(image.t, 819.0527442355148);
    assert!(
        (image.t + image.dur - 828.9724403167143).abs() < 1e-9,
        "[s, e)"
    );
    assert!(image.fill && image.wf == Some(1.0) && image.hf == Some(1.0));
    assert_eq!(
        note.as_deref(),
        Some(
            "a still laid over the footage as a scene is now a full-frame \u{25a8} Image effect (Screenshot From \
             2026-11-19 20-41-21.png, from 13:39) \u{2014} the footage under it is the camera's again, and the image \
             spans scenes on the effects lane"
        )
    );
    // Saved, it reads back as it is, with nothing left to convert.
    cut::save(&cut, &tree).expect("saved");
    let (again, note) = cut::load_noted(&tree).expect("read again");
    assert_eq!((again, note), (cut.clone(), None));
    // `load` (every other reader: Narrate, Produce) sees the same cut.
    assert_eq!(cut::load(&tree).unwrap(), cut);
}

/// Where the still's scene touched footage of its camera, the footage joins up: no section boundary is left where it
/// began or ended. Pieces of one still across a scene boundary are ONE effect; a silenced still keeps the camera
/// silent; a spliced still and a video laid over are left alone.
#[test]
fn a_converted_still_leaves_no_section_boundary_behind() {
    let mut touching = Cut {
        segs: vec![
            seg(0.0, 10.0, 1),
            laid(10.0, 14.0, "x.png", 1),
            split(14.0, 30.0, 1),
            seg(30.0, 40.0, 0),
        ],
        ..Default::default()
    };
    let converted = frame::stills_to_frames(&mut touching, &|seg| seg.ins.clone());
    assert_eq!(converted.len(), 1);
    assert_eq!(touching.segs, vec![seg(0.0, 30.0, 1), seg(30.0, 40.0, 0)]);
    assert_eq!((touching.fx[0].t, touching.fx[0].dur), (10.0, 4.0));

    let mut pieces = Cut {
        segs: vec![
            seg(0.0, 10.0, 1),
            laid(10.0, 20.0, "x.png", 1),
            laid(20.0, 25.0, "x.png", 0),
            split(25.0, 40.0, 0),
        ],
        ..Default::default()
    };
    frame::stills_to_frames(&mut pieces, &|seg| seg.ins.clone());
    assert_eq!(pieces.segs, vec![seg(0.0, 20.0, 1), seg(20.0, 40.0, 0)]);
    assert_eq!(pieces.fx.len(), 1, "one effect for the whole still");
    assert_eq!((pieces.fx[0].t, pieces.fx[0].dur), (10.0, 15.0));

    let mut muted = Cut {
        segs: vec![
            seg(0.0, 10.0, 0),
            Seg {
                mute: true,
                ..laid(10.0, 14.0, "x.jpg", 0)
            },
            seg(14.0, 20.0, 0),
        ],
        ..Default::default()
    };
    frame::stills_to_frames(&mut muted, &|seg| seg.ins.clone());
    assert_eq!(
        muted.segs,
        vec![
            seg(0.0, 10.0, 0),
            Seg {
                mute: true,
                ..seg(10.0, 14.0, 0)
            },
            seg(14.0, 20.0, 0)
        ],
        "silenced, the camera stays silent there"
    );

    let mut others = Cut {
        segs: vec![
            seg(0.0, 10.0, 0),
            Seg {
                dur: 3.0,
                ..laid(10.0, 10.0, "x.png", 0)
            },
            laid(10.0, 14.0, "clip.mp4", 0),
            seg(14.0, 20.0, 0),
        ],
        ..Default::default()
    };
    let before = others.clone();
    assert!(frame::stills_to_frames(&mut others, &|seg| seg.ins.clone()).is_empty());
    assert_eq!(
        others, before,
        "a splice and a video laid over stay what they are"
    );
    assert_eq!(frame::converted_note(&[]), None);
}

/// One insert laid over two scenes and a gap is ONE span; dragging its edges lays it over the new seconds and gives
/// back the footage it uncovers — the cut keeps exactly as many seconds as before, every time.
#[test]
fn an_over_insert_is_one_span_and_a_resize_gives_its_footage_back() {
    let base = Cut {
        segs: vec![seg(2.0, 20.0, 0), split(20.0, 30.0, 1), seg(35.0, 50.0, 0)],
        ..Default::default()
    };
    let total = kept(&base);
    let mut cut = base.clone();
    ins::place(&mut cut, "sting.mp4", 5.0, ins::Mode::Over, 20.0, false).expect("over the footage");
    let spans = span::spans(&cut.segs);
    assert_eq!(spans.len(), 1, "one insert, one span: {:?}", cut.segs);
    let first = spans[0].clone();
    assert_eq!((first.from, first.to, first.pieces.len()), (5.0, 25.0, 2));
    assert_eq!(
        span::span_of(&cut.segs, first.pieces[1]),
        Some(first.clone())
    );
    assert!(span::resizable(&cut.segs, &first));

    // Its right edge out across the scene boundary and the gap: it covers 25–30 and 35–40 now, the gap stays dropped.
    let wide = span::relay(&mut cut, &first, 5.0, 40.0).expect("footage under it");
    assert_eq!((wide.from, wide.to, wide.pieces.len()), (5.0, 40.0, 3));
    assert_eq!(kept(&cut), total, "nothing kept was lost or gained");
    assert_eq!(footage_only(&cut), vec![(2.0, 5.0, 0), (40.0, 50.0, 0)]);

    // Both edges in: the footage it uncovers is the cameras' again, joined to their neighbours.
    let narrow = span::relay(&mut cut, &wide, 8.0, 22.0).expect("footage under it");
    assert_eq!((narrow.from, narrow.to), (8.0, 22.0));
    assert_eq!(kept(&cut), total, "the user's 45 s: nothing dropped");
    assert_eq!(
        footage_only(&cut),
        vec![(2.0, 8.0, 0), (22.0, 30.0, 1), (35.0, 50.0, 0)],
        "camera 1 from 22 s, camera 0 after the gap"
    );

    // Refused, untouched: shorter than a scene, or over nothing the cut keeps.
    let held = cut.clone();
    assert_eq!(
        span::relay(&mut cut, &narrow, 8.0, 8.5),
        Err(span::too_short("sting.mp4"))
    );
    assert_eq!(
        span::relay(&mut cut, &narrow, 30.5, 34.5),
        Err(ins::nothing_under("sting.mp4", 30.5))
    );
    assert_eq!(cut, held);

    // And out again: the insert taken out whole gives every second back.
    let last = span::spans(&cut.segs)[0].clone();
    let whole = last.placement(&cut.segs);
    ins::take_placement(&mut cut, &whole).expect("taken out");
    assert_eq!(kept(&cut), total);
    assert_eq!(
        footage_only(&cut),
        vec![(2.0, 20.0, 0), (20.0, 30.0, 1), (35.0, 50.0, 0)],
        "each camera's footage back in one piece"
    );
    assert!(cut.segs.iter().all(|seg| seg.ins.is_empty()));

    // A sound's pieces read their own parts of the file: no edges to drag.
    let mut heard = base.clone();
    ins::place(&mut heard, "music.wav", 5.0, ins::Mode::Over, 20.0, false).expect("a sound");
    let sound = span::spans(&heard.segs)[0].clone();
    assert!(!span::resizable(&heard.segs, &sound));
}

/// A still written by the one path rule (`project:…`, inside the project) is named by its file once it is an image,
/// as the ▨ Image chooser names one: the render and the preview open `src` as it stands.
#[test]
fn a_converted_still_inside_the_project_is_named_by_its_file() {
    let (cut, note, tree) = loaded(
        "project-path",
        r#"{"segs": [{"s": 0.0, "e": 4.0}, {"s": 4.0, "e": 6.0, "ins": "project:assets/slide.png"}, {"s": 6.0, "e": 9.0}]}"#,
    );
    assert!(note.is_some());
    assert_eq!(footage_only(&cut), vec![(0.0, 9.0, 0)], "one scene again");
    assert_eq!(
        std::path::PathBuf::from(&cut.fx[0].src),
        tree.dir().join("assets/slide.png")
    );
}
