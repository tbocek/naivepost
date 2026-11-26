//! §01-project-and-files#3 — cut.json's record and the exact shape it writes: which keys a plain scene leaves out,
//! and the four lane keys that never do.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use naivepost::cut::{self, Cut, EffectKind, Fx, Seg};
use naivepost::layout::Tree;

use crate::common;
use common::{seg, temp_dir};

fn with_file(tag: &str, text: Option<&str>) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    if let Some(text) = text {
        std::fs::write(dir.join("cut/cut.json"), text).unwrap();
    }
    (root, Tree::new(&dir).unwrap())
}

fn read(t: &Tree) -> String {
    std::fs::read_to_string(t.cut_json()).unwrap()
}

const SPEC_CUT: &str = r#"{
  "segs": [{"s": 1.5, "e": 34.7, "cam": 0},
           {"s": 40.0, "e": 40.0, "ins": "assets/tier.svg?S=Dust II", "dur": 4.0, "mute": true},
           {"s": 60.0, "e": 65.0, "ins": "project:assets/sting.wav", "ss": 2.0, "lane": "mic"}],
  "aspect": "9:16",
  "fx": [{"kind": "zoom", "t": 12.0, "dur": 3.0, "trans": 1, "tout": 1, "cx": 0.5, "cy": 0.5, "hf": 0.6}],
  "shift": {"cam2": -1.25},
  "rows": {"cam2": 1},
  "nrows": 2,
  "folds": [[34.7, 40.0]]
}"#;

#[test]
fn sec_01_project_and_files_3_cutcutjson_the_specs_example_round_trips() {
    let (_root, t) = with_file("spec-example", Some(SPEC_CUT));
    let c = cut::load(&t).expect("the spec's own file loads");

    assert_eq!(c.segs.len(), 3);
    assert_eq!((c.segs[0].s, c.segs[0].e), (1.5, 34.7));
    assert_eq!(c.segs[0].cam, 0);
    // s == e with a length: the spliced card.
    assert!(c.segs[1].is_insert());
    assert_eq!(c.segs[1].dur, 4.0);
    assert!(c.segs[1].mute);
    // An insert over footage: it carries no length of its own.
    assert!(!c.segs[2].is_insert());
    assert!(c.segs[2].is_overwrite_insert());
    assert_eq!(c.segs[2].ss, 2.0);
    assert_eq!(c.segs[2].lane, "mic");

    assert_eq!(c.aspect, "9:16");
    assert_eq!(c.fx.len(), 1);
    let zoom = &c.fx[0];
    assert_eq!((zoom.kind.as_str(), zoom.t, zoom.dur), ("zoom", 12.0, 3.0));
    assert_eq!((zoom.trans, zoom.tout), (1.0, 1.0));
    assert_eq!(zoom.cx, Some(0.5));
    assert_eq!(zoom.cy, Some(0.5));
    assert_eq!(zoom.hf, Some(0.6));

    assert_eq!(c.shift.get("cam2"), Some(&-1.25));
    assert_eq!(c.rows.get("cam2"), Some(&1));
    assert_eq!(c.nrows, 2);
    assert_eq!(c.folds, [[34.7, 40.0]]);

    cut::save(&c, &t).unwrap();
    assert_eq!(cut::load(&t).unwrap(), c);
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_an_ordinary_segment_writes_only_what_it_sets() {
    let (_root, t) = with_file("plain-seg", None);

    cut::save(&Cut::default(), &t).unwrap();
    assert!(read(&t).contains("\"segs\": []"), "{}", read(&t));

    let c = Cut {
        segs: vec![seg(1.5, 34.7)],
        ..Default::default()
    };
    cut::save(&c, &t).unwrap();
    let text = read(&t);
    assert!(
        text.contains("\"s\": 1.5") && text.contains("\"e\": 34.7"),
        "{text}"
    );
    for key in [
        "\"ins\"",
        "\"dur\"",
        "\"rate\"",
        "\"ss\"",
        "\"mute\"",
        "\"cam\"",
        "\"lane\"",
        "\"quiet\"",
        "\"split\"",
    ] {
        assert!(
            !text.contains(key),
            "{key} written by a plain scene\n{text}"
        );
    }
    for key in [
        "\"aspect\"",
        "\"fx\"",
        "\"shift\"",
        "\"rows\"",
        "\"lanes\"",
        "\"nrows\"",
        "\"folds\"",
    ] {
        assert!(!text.contains(key), "{key} written by an empty cut\n{text}");
    }
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_a_spliced_insert_is_s_eq_e_with_a_length_and_an_overwrite_is_not(
) {
    let spliced = Seg {
        ins: "assets/tier.svg".to_string(),
        dur: 4.0,
        ..seg(40.0, 40.0)
    };
    assert!(spliced.is_insert());
    assert!(!spliced.is_overwrite_insert());

    // s == e with no length is an empty scene, not a card.
    let empty = seg(40.0, 40.0);
    assert!(!empty.is_insert());

    let over = Seg {
        ins: "project:sources/sting.wav".to_string(),
        ..seg(60.0, 65.0)
    };
    assert!(!over.is_insert());
    assert!(over.is_overwrite_insert());

    assert!(!seg(1.5, 34.7).is_overwrite_insert());
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_ins_follows_the_one_path_rule() {
    let root = Path::new("/data/naivepost");
    let project = Path::new("/data/naivepost/lecture.naivepost");

    let inside = Seg {
        ins: "project:sources/sting.wav".to_string(),
        ..seg(0.0, 1.0)
    };
    assert_eq!(
        inside.insert_asset(root, project),
        Some(project.join("sources/sting.wav"))
    );

    // A card under <root>/assets: its declared inputs are stripped from the path and kept as the pair.
    let card = Seg {
        ins: "assets/tier.svg?S=Dust II".to_string(),
        dur: 4.0,
        ..seg(0.0, 0.0)
    };
    assert_eq!(
        card.insert_asset(root, project),
        Some(root.join("assets/tier.svg"))
    );
    assert_eq!(
        naivepost::cut_cards::split_path(&card.ins).args,
        vec![("S".to_string(), "Dust II".to_string())]
    );

    let absolute = Seg {
        ins: "/abs/x.wav".to_string(),
        ..seg(0.0, 1.0)
    };
    assert_eq!(
        absolute.insert_asset(root, project),
        Some(PathBuf::from("/abs/x.wav"))
    );

    let pasted = Seg {
        ins: "copy:12.5".to_string(),
        ..seg(0.0, 1.0)
    };
    assert_eq!(pasted.insert_asset(root, project), None);
    assert_eq!(pasted.copy_seconds(), Some(12.5));

    let footage = seg(0.0, 1.0);
    assert_eq!(footage.insert_asset(root, project), None);
    assert_eq!(footage.copy_seconds(), None);
    assert!(naivepost::cut_cards::split_path(&footage.ins)
        .args
        .is_empty());
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_folds_are_saved_and_are_view_only() {
    let mut c = Cut {
        segs: vec![seg(1.5, 34.7), seg(40.0, 65.0)],
        ..Default::default()
    };
    let (_root, t) = with_file("folds", None);

    cut::save(&c, &t).unwrap();
    assert!(!read(&t).contains("folds"), "{}", read(&t));

    c.folds.push([34.7, 40.0]);
    cut::save(&c, &t).unwrap();
    let text = read(&t);
    assert!(text.contains("34.7") && text.contains("40.0"), "{text}");
    assert_eq!(cut::load(&t).unwrap(), c);

    // Folding changes what the page shows and nothing else.
    let mut unfolded = c.clone();
    unfolded.folds.clear();
    assert_eq!(unfolded.segs, c.segs);
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_nrows_is_a_floor_under_the_row_count() {
    let c = Cut {
        nrows: 2,
        ..Default::default()
    };
    assert_eq!(c.row_count(1), 2);
    assert_eq!(c.row_count(3), 3);
    assert_eq!(Cut::default().row_count(2), 2);
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_one_function_writes_the_file_and_a_missing_one_is_no_cut()
{
    let (_root, t) = with_file("io", None);
    // No file yet: nothing was cut, which is not an error.
    assert_eq!(cut::load(&t).unwrap(), Cut::default());

    let c = Cut {
        segs: vec![seg(1.5, 34.7)],
        ..Default::default()
    };
    cut::save(&c, &t).unwrap();
    assert_eq!(cut::load(&t).unwrap(), c);
    let mode = std::fs::metadata(t.cut_json())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o644);

    std::fs::write(t.cut_json(), "{ not json").unwrap();
    let err = cut::load(&t).unwrap_err();
    assert!(err.contains("cut.json"), "{err}");
}

/// The maps are BTreeMap so a save is byte-stable: §2's autosave compares bytes.
#[test]
fn sec_01_project_and_files_3_cutcutjson_shift_and_rows_save_in_key_order() {
    let mut c = Cut {
        segs: vec![seg(0.0, 1.0)],
        ..Default::default()
    };
    for (name, value) in [("cam3", -3.0), ("cam2", -1.25), ("cam1", 0.5)] {
        c.shift.insert(name.to_string(), value);
        c.rows.insert(name.to_string(), 1);
    }
    let (_root, t) = with_file("order", None);
    cut::save(&c, &t).unwrap();
    let text = read(&t);
    let at = |key: &str| text.find(key).unwrap_or(usize::MAX);
    assert!(at("\"cam1\"") < at("\"cam2\""), "{text}");
    assert!(at("\"cam2\"") < at("\"cam3\""), "{text}");

    let first = text.clone();
    cut::save(&c, &t).unwrap();
    assert_eq!(read(&t), first);
}

fn fx(kind: &str, t: f64) -> Fx {
    Fx {
        kind: kind.to_string(),
        t,
        ..Default::default()
    }
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_an_effect_record_carries_its_kinds_fields() {
    let zoom = Fx {
        dur: 3.0,
        trans: 1.0,
        tout: 1.0,
        cx: Some(0.5),
        cy: Some(0.5),
        hf: Some(0.6),
        ..fx("zoom", 12.0)
    };
    assert_eq!(zoom.effect_kind(), Some(EffectKind::Zoom));
    // dur already counts the fades (06 §1).
    assert_eq!(zoom.spans(), (12.0, 15.0));

    let stop = Fx {
        rate: 0.0,
        snd: "mute".to_string(),
        ..fx("stop", 30.0)
    };
    assert_eq!(stop.effect_kind(), Some(EffectKind::Speed));
    let speed = Fx {
        rate: 2.0,
        snd: "pitch".to_string(),
        ..fx("speed", 30.0)
    };
    assert_eq!((speed.rate, speed.snd.as_str()), (2.0, "pitch"));

    let text = Fx {
        text: "the words".to_string(),
        cx: Some(0.5),
        cy: Some(0.78),
        wf: Some(0.8),
        hf: Some(0.16),
        ..fx("text", 4.0)
    };
    let svg = Fx {
        src: "assets/mark.svg".to_string(),
        ..fx("svg", 6.0)
    };
    assert_eq!(svg.src, "assets/mark.svg");
    let volume = Fx {
        gain: 0.5,
        ..fx("volume", 8.0)
    };
    assert_eq!(volume.gain, 0.5);
    let label = Fx {
        text: "Q&A".to_string(),
        ..fx("label", 9.0)
    };
    assert_eq!(label.effect_kind(), Some(EffectKind::Label));

    let c = Cut {
        segs: vec![seg(0.0, 1.0)],
        fx: vec![zoom, stop, speed, text, svg, volume, label],
        ..Default::default()
    };
    let (_root, t) = with_file("fx-kinds", None);
    cut::save(&c, &t).unwrap();
    assert_eq!(cut::load(&t).unwrap(), c);

    let odd = fx("hologram", 1.0);
    assert_eq!(odd.effect_kind(), None);
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_ease_stores_empty_for_linear_and_is_never_filled_in() {
    // "" is linear and stays "" (§1, old files byte-identical); an unknown name survives uncorrected.
    let linear = fx("text", 1.0);
    assert_eq!(linear.ease, "");
    let (_root, t) = with_file("ease-linear", None);
    cut::save(
        &Cut {
            segs: vec![seg(0.0, 1.0)],
            fx: vec![linear.clone()],
            ..Default::default()
        },
        &t,
    )
    .unwrap();
    assert!(!read(&t).contains("\"ease\""), "{}", read(&t));
    assert_eq!(cut::load(&t).unwrap().fx[0], linear);

    let named = Fx {
        ease: "glide".to_string(),
        ..linear
    };
    cut::save(
        &Cut {
            segs: vec![seg(0.0, 1.0)],
            fx: vec![named.clone()],
            ..Default::default()
        },
        &t,
    )
    .unwrap();
    assert!(read(&t).contains("\"ease\": \"glide\""), "{}", read(&t));
    assert_eq!(cut::load(&t).unwrap().fx[0], named);
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_a_missing_box_falls_back_to_its_kinds_default() {
    // A caption with no box goes in the lower third (06 §1 and §F3.7).
    let caption = fx("text", 1.0);
    assert_eq!(caption.centre(), (0.5, 0.78));

    let placed = Fx {
        cx: Some(0.2),
        ..caption.clone()
    };
    assert_eq!(placed.centre(), (0.2, 0.78));

    // §1: "svg: middle"; its band's size is 06 §F3.8's to decide.
    assert_eq!(fx("svg", 1.0).centre(), (0.5, 0.5));

    // A zoom's cx/cy are fractions of the source frame, so it has no output-frame default.
    assert_eq!(fx("zoom", 1.0).centre(), (0.5, 0.5));
}

#[test]
fn sec_01_project_and_files_3_cutcutjson_legacy_view_becomes_a_zoom_and_legacy_mute_becomes_snd_mute(
) {
    // A "view" is a zoom under an older name: its preset name is gone, the region lives in the box.
    let (_root, t) = with_file(
        "legacy-fx",
        Some(
            r#"{"segs":[{"s":0,"e":1}],"fx":[
            {"kind":"view","t":30,"trans":2,"dur":5,"tout":1,"cx":0.3,"cy":0.5,"hf":0.6},
            {"kind":"speed","t":40,"dur":2,"rate":0,"mute":true}]}"#,
        ),
    );
    let c = cut::load(&t).unwrap();

    assert_eq!(c.fx[0].kind, "zoom");
    assert_eq!(c.fx[0].effect_kind(), Some(EffectKind::Zoom));
    assert_eq!((c.fx[0].cx, c.fx[0].hf), (Some(0.3), Some(0.6)));

    assert_eq!(c.fx[1].snd, "mute");

    // Neither spelling is written again; `snd: "mute"` contains the letters, so match the key.
    cut::save(&c, &t).unwrap();
    let text = read(&t);
    assert!(!text.contains("\"view\""), "{text}");
    assert!(!text.contains("\"mute\":"), "{text}");
    assert!(text.contains("\"snd\": \"mute\""), "{text}");
    assert_eq!(cut::load(&t).unwrap(), c);
}

/// Cut lanes, a scene's `quiet` list, a volume's `lane` and the whole-cut `sound` still load and are not written.
#[test]
fn sec_01_project_and_files_3_cutcutjson_an_older_file_with_lanes_still_loads() {
    let old = r#"{
  "segs": [{"s": 1.0, "e": 9.0, "quiet": ["mic"]}],
  "fx": [{"kind": "volume", "t": 2.0, "dur": 3.0, "gain": 0.5, "lane": "mic"}],
  "lanes": [{"name": "mic", "src": "project:sources/mic.wav", "at": 0.0, "dur": 60.0}],
  "sound": "mic"
}"#;
    let (_root, t) = with_file("older-lanes", Some(old));
    let c = cut::load(&t).expect("an older file loads");
    assert_eq!((c.segs[0].s, c.segs[0].e), (1.0, 9.0));
    assert_eq!((c.fx[0].kind.as_str(), c.fx[0].gain), ("volume", 0.5));
    cut::save(&c, &t).expect("it saves");
    let written = read(&t);
    for gone in ["lanes", "quiet", "\"lane\"", "\"sound\""] {
        assert!(
            !written.contains(gone),
            "{gone} is not written again: {written}"
        );
    }
}
