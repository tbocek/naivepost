//! §01-project-and-files#5 publish.json — the upload text and thumbnail state as a file: what it holds, that its
//! existence is the whole flag, that deleting the folder starts the step over, and that legacy keys are read once.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::common;
use common::temp_dir;
use naivepost::layout::Tree;
use naivepost::project::{self, Crop, Publish, TextMark, TitleBox};
use naivepost::publish;

/// Holding `text` wherever this project's publish.json lives (`None`: no file).
fn with_file(tag: &str, text: Option<&str>) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    let t = Tree::new(&dir).unwrap();
    if let Some(text) = text {
        std::fs::create_dir_all(t.publish_dir()).unwrap();
        std::fs::write(t.publish_json(), text).unwrap();
    }
    (root, t)
}

fn read(t: &Tree) -> String {
    std::fs::read_to_string(t.publish_json()).unwrap()
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// §5's example, verbatim.
const SPEC_PUBLISH: &str = r#"{"frames": ["project:prepare/inputs/frames/a/2026-09-16_17-25-30.jpg"], "crop": {"x": 0.5, "y": 0.5}, "own": false,
 "title_box": {"cx": 0.5, "cy": 0.25, "wf": 1, "hf": 0.4}, "thumb_title": "…", "title_seeded": true,
 "texts": [{"cx": 0.3, "cy": 0.8, "wf": 0.4, "hf": 0.1, "text": "…"}],
 "title": "…", "prompt": "…", "negative": "…", "description": "…"}"#;

#[test]
fn sec_01_project_and_files_5_producepublishpublishjson_the_specs_example_round_trips() {
    let (_root, t) = with_file("spec-example", Some(SPEC_PUBLISH));
    let p = publish::load(&t).expect("the spec's own file loads");

    assert_eq!(
        p.frames,
        ["project:prepare/inputs/frames/a/2026-09-16_17-25-30.jpg".to_string()]
    );
    assert_eq!(p.crop, Crop { x: 0.5, y: 0.5 });
    assert!(!p.own);
    assert_eq!(
        p.title_box,
        Some(TitleBox {
            cx: 0.5,
            cy: 0.25,
            wf: 1.0,
            hf: 0.4
        })
    );
    assert_eq!(p.thumb_title, "…");
    assert!(p.title_seeded);
    assert_eq!(
        p.texts,
        [TextMark {
            cx: 0.3,
            cy: 0.8,
            wf: 0.4,
            hf: 0.1,
            text: "…".to_string()
        }]
    );
    assert_eq!((p.title.as_str(), p.prompt.as_str()), ("…", "…"));
    assert_eq!((p.negative.as_str(), p.description.as_str()), ("…", "…"));

    publish::save(&p, &t).unwrap();
    assert_eq!(publish::load(&t).unwrap(), p);
}

#[test]
fn sec_01_project_and_files_5_producepublishpublishjson_own_says_the_picture_was_chosen_not_drawn()
{
    let p = Publish {
        frames: vec!["project:prepare/inputs/frames/a/2026-09-16_17-25-30.jpg".to_string()],
        own: true,
        ..Default::default()
    };
    let (_root, t) = with_file("own", None);
    publish::save(&p, &t).unwrap();

    let text = read(&t);
    assert!(text.contains("\"own\": true"), "{text}");
    let back = publish::load(&t).unwrap();
    assert!(back.own);
    assert_eq!(publish::base(&back), publish::base(&p));
    assert!(publish::references(&back).is_empty());

    // Unlike §3 and §4 this record writes every key (§5 shows `"own": false`), so a save agrees with §2's bytes.
    let drawn = Publish {
        frames: p.frames.clone(),
        ..Default::default()
    };
    publish::save(&drawn, &t).unwrap();
    assert!(read(&t).contains("\"own\": false"), "{}", read(&t));
    assert!(!publish::load(&t).unwrap().own);
    let (_root, t) = with_file("own-absent", Some(r#"{"frames":[]}"#));
    assert!(!publish::load(&t).unwrap().own);

    let (_root, t) = with_file("own-read", Some(r#"{"frames":[],"own":true}"#));
    assert!(publish::load(&t).unwrap().own);
}

#[test]
fn sec_01_project_and_files_5_producepublishpublishjson_an_existing_publish_json_means_the_upload_text_is_written(
) {
    let (_root, t) = with_file("flag", None);
    assert!(!publish::is_written(&t));

    // The folder alone is not the text: ▶ would still ask the model.
    std::fs::create_dir_all(t.publish_dir()).unwrap();
    assert!(t.publish_dir().exists());
    assert!(!publish::is_written(&t));

    // A file planted by hand counts: the flag is the file, not any project field.
    std::fs::write(t.publish_json(), "{}").unwrap();
    assert!(publish::is_written(&t));

    let (_root, t) = with_file("flag-save", None);
    assert!(!publish::is_written(&t));
    publish::save(&Publish::default(), &t).unwrap();
    assert!(publish::is_written(&t));
}

#[test]
fn sec_01_project_and_files_5_producepublishpublishjson_the_file_lands_where_publish_dir_says_and_at_0644(
) {
    // A project written by this build keeps it under produce/.
    let (_root, t) = with_file("new-place", None);
    std::fs::create_dir_all(t.dir().join("produce/publish")).unwrap();
    publish::save(
        &Publish {
            title: "new".to_string(),
            ..Default::default()
        },
        &t,
    )
    .unwrap();
    assert_eq!(
        t.publish_json(),
        t.dir().join("produce/publish/publish.json")
    );
    assert!(t.publish_json().exists());
    assert_eq!(mode(&t.publish_json()), 0o644);

    // A project written before the move is read there for ever and never migrated.
    let (_root, old) = with_file("legacy-place", Some(r#"{"title":"old"}"#));
    assert_eq!(old.publish_json(), old.dir().join("publish/publish.json"));
    let p = publish::load(&old).unwrap();
    assert_eq!(p.title, "old");

    publish::save(
        &Publish {
            title: "still old".to_string(),
            ..Default::default()
        },
        &old,
    )
    .unwrap();
    assert!(old.dir().join("publish/publish.json").exists());
    assert!(
        !old.dir().join("produce/publish").exists(),
        "{} was migrated",
        old.publish_json().display()
    );
    assert_eq!(publish::load(&old).unwrap().title, "still old");
}

#[test]
fn sec_01_project_and_files_5_producepublishpublishjson_a_missing_file_is_no_upload_text_and_one_function_writes_it(
) {
    let (_root, t) = with_file("io", None);
    let empty = publish::load(&t).unwrap();
    assert_eq!(empty, Publish::default());
    assert_eq!(empty.crop, Crop { x: 0.5, y: 0.5 });
    assert!(empty.frames.is_empty());
    assert_eq!(empty.title_box, None);

    let p = Publish {
        frames: vec!["f0".to_string()],
        ..Default::default()
    };
    publish::save(&p, &t).unwrap();
    assert_eq!(publish::load(&t).unwrap(), p);
    assert_eq!(mode(&t.publish_json()), 0o644);

    std::fs::write(t.publish_json(), "{ not json").unwrap();
    let err = publish::load(&t).unwrap_err();
    assert!(err.contains("publish.json"), "{err}");

    // Byte-stable, which is what lets §2's autosave skip a write that changed nothing.
    publish::save(&p, &t).unwrap();
    let first = read(&t);
    publish::save(&p, &t).unwrap();
    assert_eq!(read(&t), first);
}

#[test]
fn sec_01_project_and_files_5_producepublishpublishjson_the_legacy_base_index_and_title_off_are_read_and_never_written_again(
) {
    // The old radio's answer: the base frame as an index into the list.
    let (_root, t) = with_file(
        "legacy-base",
        Some(r#"{"frames":["f0","f1","f2"],"base":2,"title":"T"}"#),
    );
    let p = publish::load(&t).unwrap();
    assert_eq!(p.frames, ["f2", "f0", "f1"]);
    publish::save(&p, &t).unwrap();
    let text = read(&t);
    assert!(!text.contains("\"base\":"), "{text}");

    // The old "not printed": a title already decided about, with no words to print.
    let (_root, off) = with_file(
        "legacy-title-off",
        Some(r#"{"frames":[],"title":"the entry's words","title_off":true}"#),
    );
    let p = publish::load(&off).unwrap();
    assert!(p.title_seeded);
    assert_eq!(p.thumb_title, "");

    // A bare title is not the old shape on its own: only `title_off` retires, counting the title as answered.
    let (_root, bare) = with_file("legacy-title", Some(r#"{"frames":[],"title":"T"}"#));
    let p = publish::load(&bare).unwrap();
    assert!(!p.title_seeded);
    assert_eq!(p.thumb_title, "");

    for tree in [&t, &off, &bare] {
        let p = publish::load(tree).unwrap();
        publish::save(&p, tree).unwrap();
        let text = read(tree);
        // `"base":` with its colon: no other key of this record contains that word.
        assert!(!text.contains("\"base\":"), "{text}");
        assert!(!text.contains("\"title_off\""), "{text}");
        assert_eq!(publish::load(tree).unwrap(), p);
    }
}

#[test]
fn sec_01_project_and_files_5_producepublishpublishjson_the_record_written_here_is_the_one_naivepost_json_holds(
) {
    // One struct for §2's embedded record and §5's file, so the two cannot drift.
    let p = Publish {
        frames: vec![
            "project:prepare/inputs/frames/a/f.jpg".to_string(),
            "f1".to_string(),
        ],
        crop: Crop { x: 0.4, y: 0.6 },
        own: true,
        title_box: Some(TitleBox {
            cx: 0.5,
            cy: 0.25,
            wf: 1.0,
            hf: 0.4,
        }),
        thumb_title: "printed".to_string(),
        title_seeded: true,
        texts: vec![TextMark {
            cx: 0.3,
            cy: 0.8,
            wf: 0.4,
            hf: 0.1,
            text: "marked".to_string(),
        }],
        title: "Title".to_string(),
        prompt: "an instruction".to_string(),
        negative: "no words".to_string(),
        description: "the description".to_string(),
        images_cleared: false,
    };

    let (_root, t) = with_file("one-record", None);
    publish::save(&p, &t).unwrap();

    let project_dir = t.dir().join("embedded.naivepost");
    std::fs::create_dir_all(&project_dir).unwrap();
    std::fs::write(
        project_dir.join("naivepost.json"),
        format!("{{\"publish\": {}}}", read(&t)),
    )
    .unwrap();

    let from_project = project::load(&project_dir).unwrap();
    assert_eq!(from_project.publish, Some(p.clone()));
    assert_eq!(publish::load(&t).unwrap(), p);
}
