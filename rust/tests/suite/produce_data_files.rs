//! §08-produce §3 data — one test per path on §3's line, each reached through the accessor that writes it and
//! held to its group's lifetime (`clips/` cleared, the video's neighbours by exact name, `publish/` kept).

use std::path::PathBuf;

use crate::common;
use common::temp_dir;
use naivepost::layout::{self, Tree};
use naivepost::produce_data as data;
use naivepost::produce_embed as embed;
use naivepost::produce_render as render;
use naivepost::produce_stamp as stamp;
use naivepost::project::{self, Container};
use naivepost::publish;

/// A project folder in a throwaway root; nothing is created under `produce/`.
fn tree_in(tag: &str) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    (root, Tree::new(&dir).unwrap())
}

#[test]
fn sec_08_produce_3_data_s2_the_working_cue_sheet_is_not_the_sidecar() {
    let (_root, tree) = tree_in("s2");
    // Not the sidecar beside the video: this cue sheet is on the produced clock while the clips are still separate.
    let working = tree
        .clips_dir()
        .join(naivepost::produce_render::final_srt_name());
    assert_eq!(working, tree.clips_dir().join("final.srt"));
    assert_ne!(
        working,
        tree.final_srt(None),
        "§3 would not list both if they were one file"
    );

    // Same stem both sides, spelled by the module that owns the name.
    let stem = render::final_srt_name();
    assert_eq!(stem, "final.srt");
    assert!(working.to_string_lossy().ends_with(stem));
    assert!(tree.final_srt(None).to_string_lossy().ends_with(stem));
}

#[test]
fn sec_08_produce_3_data_s5_the_video_is_named_by_its_container() {
    let (_root, tree) = tree_in("s5");
    // §3's `<ext>` is the container ticked on the row.
    for (container, ext) in [
        (Container::Mp4, "mp4"),
        (Container::Mkv, "mkv"),
        (Container::Webm, "webm"),
    ] {
        let video = tree.final_video(ext);
        assert_eq!(video, tree.dir().join(format!("produce/final.{ext}")));
        assert_eq!(embed::paths(&tree, container).0, video);
        assert_eq!(video.parent(), tree.final_jpg().parent());
    }
}

#[test]
fn sec_08_produce_3_data_s6_the_stamp_sits_beside_the_video_and_decides_the_encode() {
    let (_root, tree) = tree_in("s6");
    assert_eq!(tree.final_stamp(), tree.dir().join("produce/final.stamp"));
    assert_ne!(tree.final_stamp(), tree.final_video("mp4"));

    assert!(stamp::skip_encode(Some("abc"), "abc"));
    assert!(!stamp::skip_encode(Some("abc"), "abd"));
    // Missing or unreadable reads as None, which means encode: a stamp may only let a run skip proven work.
    assert_eq!(stamp::read_stamp(&tree), None);
    assert!(!stamp::skip_encode(
        stamp::read_stamp(&tree).as_deref(),
        "abc"
    ));
    assert!(!stamp::skip_encode(None, ""));

    stamp::write_stamp(&tree, "abc").unwrap();
    assert_eq!(stamp::read_stamp(&tree).as_deref(), Some("abc"));
    assert!(stamp::skip_encode(
        stamp::read_stamp(&tree).as_deref(),
        "abc"
    ));
    assert_ne!(tree.final_stamp(), tree.thumbnail_stamp());
}

#[test]
fn sec_08_produce_3_data_s7_stale_sidecars_are_deleted_by_exact_name() {
    // Deleted by name, never by pattern: `*.de.srt` would take another video's translation.
    let stale = render::stale_sidecars("final", &["de"]);
    assert_eq!(
        stale,
        [
            "final.srt".to_string(),
            "final.vtt".to_string(),
            "final.de.srt".to_string(),
            "final.de.vtt".to_string()
        ]
    );
    for name in &stale {
        assert!(!name.contains('*'), "{name} is a pattern, not a name");
        assert!(
            name.starts_with("final."),
            "{name} belongs to another video"
        );
    }
    // The poster and tag are written by ▶'s other half and must outlive a run that skipped the encode.
    assert!(!stale.contains(&"final.jpg".to_string()));
    assert!(!stale.contains(&"final.html".to_string()));
}

#[test]
fn sec_08_produce_3_data_s8_the_poster_and_the_tag_are_beside_the_video() {
    let (_root, tree) = tree_in("s8");
    let (video, jpg, html) = embed::paths(&tree, Container::Mp4);
    assert_eq!(jpg, tree.final_jpg());
    assert_eq!(html, tree.final_html());
    assert_eq!(jpg.parent(), video.parent());
    assert_eq!(html.parent(), video.parent());
    assert_eq!(jpg.file_name().unwrap(), "final.jpg");
    assert_eq!(html.file_name().unwrap(), "final.html");
}

#[test]
fn sec_08_produce_3_data_s9_the_specs_file_round_trips_and_paths_stay_relative() {
    let (_root, tree) = tree_in("s9-spec");
    // §5's example, verbatim.
    let spec = r#"{"frames": ["project:prepare/inputs/frames/a/2026-09-16_17-25-30.jpg"], "crop": {"x": 0.5, "y": 0.5}, "own": false,
 "title_box": {"cx": 0.5, "cy": 0.25, "wf": 1, "hf": 0.4}, "thumb_title": "…", "title_seeded": true,
 "texts": [{"cx": 0.3, "cy": 0.8, "wf": 0.4, "hf": 0.1, "text": "…"}],
 "title": "…", "prompt": "…", "negative": "…", "description": "…"}"#;
    std::fs::create_dir_all(tree.publish_dir()).unwrap();
    std::fs::write(tree.publish_json(), spec).unwrap();

    let read = publish::load(&tree).expect("§5's own file loads");
    assert_eq!(read.frames.len(), 1);
    // P.eng.titleBand: the default band is §5's example.
    assert_eq!(read.title_box, Some(project::TitleBox::default()));
    assert_eq!(read.texts.len(), 1);
    assert!(read.title_seeded);

    // Stored root-relative with the `project:` prefix, read back as a real path (§1).
    let stored = &read.frames[0];
    assert!(stored.starts_with("project:"), "{stored}");
    let resolved = layout::resolve(tree.dir(), tree.dir(), stored);
    assert_eq!(
        resolved,
        tree.dir()
            .join("prepare/inputs/frames/a/2026-09-16_17-25-30.jpg")
    );
    assert_eq!(
        layout::write_path(tree.dir(), tree.dir(), &resolved),
        *stored
    );

    publish::save(&read, &tree).unwrap();
    assert_eq!(publish::load(&tree).unwrap(), read);
}

#[test]
fn sec_08_produce_3_data_s10_the_spec_line_is_every_file_in_three_groups() {
    assert_eq!(
        data::DATA_FILES,
        [
            "clips/<encode>",
            "clips/final.srt",
            "clips/final.<code>.srt",
            "clips/concat.txt",
            "final.<ext>",
            "final.stamp",
            "final[.<code>].srt",
            "final[.<code>].vtt",
            "final.jpg",
            "final.html",
            "publish/publish.json",
        ]
    );
    for entry in data::DATA_FILES {
        assert!(!entry.is_empty(), "an empty entry would name nothing");
        assert!(
            !entry.starts_with("produce/"),
            "{entry} repeats the folder §3 is about"
        );
        assert!(!entry.contains(".."), "{entry} leaves the project");
    }
}

#[test]
fn sec_08_produce_3_data_s10_each_group_has_the_lifetime_the_spec_gives_it() {
    use data::Kind;
    for entry in &data::DATA_FILES[..4] {
        assert_eq!(data::kind(entry), Kind::Scratch, "{entry} is inside clips/");
    }
    for entry in &data::DATA_FILES[4..10] {
        assert_eq!(
            data::kind(entry),
            Kind::Output,
            "{entry} sits beside the video"
        );
    }
    assert_eq!(data::kind(data::DATA_FILES[10]), Kind::State);

    let kinds: Vec<Kind> = data::DATA_FILES.iter().map(|e| data::kind(e)).collect();
    assert_eq!(kinds.iter().filter(|k| **k == Kind::Scratch).count(), 4);
    assert_eq!(kinds.iter().filter(|k| **k == Kind::Output).count(), 6);
    assert_eq!(kinds.iter().filter(|k| **k == Kind::State).count(), 1);

    // An unknown name is output: leaving a file alone beats deleting it as scratch, the irreversible direction.
    assert_eq!(data::kind("something-else.txt"), Kind::Output);
}
