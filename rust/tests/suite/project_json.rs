//! §01-project-and-files#2-naivepostjson — the project file's current keys, their
//! defaults, and the prototype-only keys that are read and ignored, never written.

use std::path::PathBuf;

use crate::common;
use common::{read_tree as read, temp_dir};
use naivepost::layout::Tree;
use naivepost::project::{self, Crop, Publish, Source, TextMark};

fn with_file(tag: &str, text: &str) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(project::PROJECT_FILE), text).unwrap();
    (root, Tree::new(&dir).unwrap())
}

#[test]
fn sec_01_project_and_files_2_naivepostjson_empty_file_holds_the_table_defaults() {
    let (_root, t) = with_file("defaults", "{}");
    let p = project::load(t.dir()).expect("loads");

    assert!(p.sources.is_empty());
    assert_eq!(p.policy.language.value, "en");
    // Inverted on purpose: absent = copy sources in.
    assert!(!p.reference_sources);
    assert_eq!(p.context, "");

    // Both with origin default, so the User Context can still override them.
    assert_eq!(p.policy.marking_pass.value, project::MarkingPass::Retakes);
    assert_eq!(p.policy.marking_pass.origin, project::Origin::Default);
    assert_eq!(p.policy.cut_mode.value, project::CutMode::Model);
    assert_eq!(p.policy.cut_mode.origin, project::Origin::Default);

    let want = project::Produce::default();
    assert_eq!(p.produce.container, want.container);
    assert_eq!(p.produce.codec, want.codec);
    // The preset defaults to slow, not veryslow.
    assert_eq!(p.produce.preset, project::Preset::Slow);
    assert_eq!(p.produce.resolution, project::Resolution::P1080);
    assert_eq!(p.produce.frame_rate, project::FrameRate::F30);
    assert_eq!(p.produce.audio_kbps, 128);
    assert_eq!(p.produce.subtitles, project::Subtitles::None);
    assert!(p.produce.translate.is_empty());
    assert_eq!(p.produce.game_volume, 0.22);
    assert_eq!(p.produce.crf, 24);
    // §A's ticks: mono starts off, frame edges start blurred.
    assert!(!p.produce.mono);
    assert!(p.produce.blurred_edges);

    assert_eq!(p.publish, None);
}

#[test]
fn sec_01_project_and_files_2_naivepostjson_round_trip_keeps_every_written_key() {
    let (_root, t) = with_file("round-trip", "{}");
    let p = project::Project {
        sources: vec![Source {
            path: "project:sources/a.mkv".to_string(),
            footage: true,
            narrator: 1,
            sepvoice: true,
            tracks: vec![0, 1],
            groups: Vec::new(),
            clip: false,
        }],
        reference_sources: true,
        context: "The weekly blockchain lecture".to_string(),
        policy: project::Policy {
            language: project::Field {
                value: "de".to_string(),
                origin: project::Origin::User,
                because: None,
            },
            marking_pass: project::Field {
                value: project::MarkingPass::Joins,
                origin: project::Origin::User,
                because: None,
            },
            // F0.7 S3: a derived field carries the model's reason, round-tripped here too.
            cut_mode: project::Field {
                value: project::CutMode::Words,
                origin: project::Origin::Model,
                because: Some(
                    "the lecture reads from slides, so the marked words carry the cut".into(),
                ),
            },
            ..project::Policy::default()
        },
        produce: project::Produce {
            container: project::Container::Mkv,
            codec: project::Codec::Vp9,
            preset: project::Preset::Veryfast,
            resolution: project::Resolution::P720,
            frame_rate: project::FrameRate::F24,
            audio_kbps: 320,
            subtitles: project::Subtitles::TrackInFile,
            translate: vec!["de".to_string()],
            game_volume: 0.5,
            crf: 18,
            // Both away from their defaults, so a round trip proves they are stored.
            mono: true,
            blurred_edges: false,
        },
        publish: Some(Publish {
            frames: vec!["project:prepare/inputs/frames/a/f.jpg".to_string()],
            crop: Crop { x: 0.4, y: 0.6 },
            own: true,
            title_box: None,
            thumb_title: "a title".to_string(),
            title_seeded: true,
            texts: vec![TextMark {
                cx: 0.3,
                cy: 0.8,
                wf: 0.4,
                hf: 0.1,
                text: "printed".to_string(),
            }],
            title: "Title".to_string(),
            prompt: "an instruction".to_string(),
            negative: "no words".to_string(),
            description: "the description".to_string(),
            images_cleared: false,
        }),
        // F0.14: the profile the context is filled in from.
        profile: Some(project::ProfileUse {
            name: "News show".to_string(),
            values: [("title".to_string(), "In the News HS26#6".to_string())]
                .into_iter()
                .collect(),
            ..Default::default()
        }),
        folded_groups: Vec::new(),
        // 03 §4 "Starts at": a group's time, and where its second take with no time in its name begins.
        group_starts: [("cam A".to_string(), "2026-11-27 14:10:00".to_string())]
            .into_iter()
            .collect(),
        group_after: [("project:sources/take2.mkv".to_string(), 81)]
            .into_iter()
            .collect(),
        tab: "Plan".to_string(),
    };

    project::save(&p, t.dir()).unwrap();
    let text = read(&t);
    for key in [
        "\"sources\"",
        "\"language\"",
        "\"reference_sources\"",
        "\"context\"",
        "\"policy\"",
        "\"produce\"",
        "\"publish\"",
        "\"markingPass\"",
        "\"cutMode\"",
        "\"source\": \"user\"",
    ] {
        assert!(text.contains(key), "{key} missing from\n{text}");
    }

    let got = project::load(t.dir()).unwrap();
    assert_eq!(p, got);
}

#[test]
fn sec_01_project_and_files_2_naivepostjson_prototype_only_keys_are_ignored_and_never_written() {
    let (_root, t) = with_file(
        "prototype-only",
        r#"{"frame_scale": 2, "run_steps": ["cut"], "out_file": "/tmp/x.mp4"}"#,
    );

    // Read and ignored: the file still describes an empty project.
    let p = project::load(t.dir()).expect("loads");
    assert_eq!(p, project::Project::default());

    project::save(&p, t.dir()).unwrap();
    let text = read(&t);
    for gone in ["frame_scale", "run_steps", "out_file"] {
        assert!(!text.contains(gone), "{gone} was written back\n{text}");
    }
}

#[test]
fn sec_01_project_and_files_2_naivepostjson_policy_default_field_origin_is_default_and_survives_a_user_value(
) {
    let (_root, t) = with_file("policy", "{}");
    let p = project::load(t.dir()).unwrap();
    assert_eq!(p.policy.marking_pass.value, project::MarkingPass::Retakes);
    assert_eq!(p.policy.marking_pass.origin, project::Origin::Default);

    let (_root, t) = with_file(
        "policy-user",
        r#"{"policy":{"markingPass":{"value":"joins","source":"user"}}}"#,
    );
    let p = project::load(t.dir()).unwrap();
    assert_eq!(p.policy.marking_pass.value, project::MarkingPass::Joins);
    assert_eq!(p.policy.marking_pass.origin, project::Origin::User);
    assert_eq!(p.policy.cut_mode.value, project::CutMode::Model);
    assert_eq!(p.policy.cut_mode.origin, project::Origin::Default);

    // The form shows each value's origin, so a save carries it.
    project::save(&p, t.dir()).unwrap();
    let text = read(&t);
    assert!(text.contains("\"source\": \"user\""), "{text}");
    assert!(text.contains("\"joins\""), "{text}");
    assert_eq!(project::load(t.dir()).unwrap(), p);
}

#[test]
fn sec_01_project_and_files_2_naivepostjson_publish_absent_by_default_and_present_when_written() {
    let (_root, t) = with_file("publish-absent", "{}");
    let p = project::load(t.dir()).unwrap();
    assert_eq!(p.publish, None);

    project::save(&p, t.dir()).unwrap();
    assert!(!read(&t).contains("\"publish\""), "{}", read(&t));

    let mut p = p;
    p.publish = Some(Publish {
        frames: vec!["project:prepare/inputs/frames/a/f.jpg".to_string()],
        title: "Title".to_string(),
        ..Publish::default()
    });
    project::save(&p, t.dir()).unwrap();
    assert!(read(&t).contains("\"publish\""));

    let got = project::load(t.dir()).unwrap();
    assert_eq!(got, p);
    let publish = got.publish.expect("present once written");
    assert_eq!(publish.frames.len(), 1);
    assert_eq!(publish.title, "Title");
    // §5: the first frame is the base, so its position is the whole answer.
    assert_eq!(publish.crop.x, 0.5);
    assert!(!publish.own);
}

/// Said in the load report and never written back at the top level; a policy that already holds one keeps it.
#[test]
fn sec_01_project_and_files_2_naivepostjson_an_old_top_level_language_moves_into_the_policy() {
    let (_root, t) = with_file("language-moves", r#"{"language": "de"}"#);
    let (p, report) = project::load_report(t.dir()).expect("loads");
    assert_eq!(p.policy.language.value, "de", "the old box's code is kept");
    assert!(
        report.iter().any(|line| line.contains("language de moved")),
        "and the move is said once: {report:?}"
    );
    project::save(&p, t.dir()).unwrap();
    let written: serde_json::Value = serde_json::from_str(&read(&t)).unwrap();
    assert!(
        written.get("language").is_none(),
        "no top-level language is written any more: {written}"
    );
    assert_eq!(written["policy"]["language"]["value"], "de");

    let (_root, t) = with_file(
        "language-kept",
        r#"{"language": "de", "policy": {"language": {"value": "fr", "source": "model"}}}"#,
    );
    let (p, report) = project::load_report(t.dir()).expect("loads");
    assert_eq!(
        p.policy.language.value, "fr",
        "the policy's own language wins over the old key"
    );
    assert!(
        !report.iter().any(|line| line.contains("moved")),
        "{report:?}"
    );
}

/// There is no narration switch (§07 §1).
#[test]
fn sec_01_project_and_files_2_naivepostjson_an_older_no_narration_is_ignored_and_never_written() {
    let (root, t) = with_file(
        "older-no-narration",
        r#"{"no_narration": true, "context": "kept"}"#,
    );
    let p = project::load(t.dir()).expect("an older file still loads");
    assert_eq!(p.context, "kept", "the rest of the file is read as before");
    project::save(&p, t.dir()).unwrap();
    let text = read(&t);
    assert!(
        !text.contains("no_narration"),
        "the key is never written back: {text}"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// Dropped in §08 §1: it loads without a word about it and keeps every row beside it.
#[test]
fn sec_01_project_and_files_2_naivepostjson_an_older_vfr_is_ignored_and_never_written() {
    for stored in ["true", "false"] {
        let (root, t) = with_file(
            "older-vfr",
            &format!(
                r#"{{"context": "kept", "produce": {{"frame_rate": "24", "crf": 20, "vfr": {stored}, "mono": true}}}}"#
            ),
        );
        let (p, report) = project::load_report(t.dir()).expect("an older file still loads");
        assert_eq!(p.context, "kept", "the rest of the file is read as before");
        assert_eq!(
            p.produce.frame_rate,
            project::FrameRate::F24,
            "vfr={stored}"
        );
        assert_eq!(p.produce.crf, 20, "vfr={stored}");
        assert!(p.produce.mono, "the tick beside it survives: vfr={stored}");
        assert!(
            report.iter().all(|line| !line.contains("vfr")),
            "nothing to say about a dropped key: {report:?}"
        );
        project::save(&p, t.dir()).unwrap();
        let text = read(&t);
        assert!(
            !text.contains("vfr"),
            "the key is never written back: {text}"
        );
        let again = project::load(t.dir()).expect("the saved file loads");
        assert_eq!(again.produce, p.produce, "and reads back the same settings");
        std::fs::remove_dir_all(&root).ok();
    }
}

/// §08 §A's `original` is written as §A spells it; a file with the old spelling `Original` keeps its choice.
#[test]
fn sec_01_project_and_files_2_naivepostjson_resolution_original_survives_a_save_and_the_old_spelling(
) {
    let (_root, t) = with_file(
        "resolution-old",
        r#"{"sources":[],"produce":{"resolution":"Original"}}"#,
    );
    let old = project::load(t.dir()).expect("the old spelling loads");
    assert_eq!(
        old.produce.resolution,
        project::Resolution::Original,
        "a project saved with `Original` keeps its choice"
    );
    project::save(&old, t.dir()).expect("it saves");
    let text = read(&t);
    assert!(
        text.contains(r#""resolution": "original""#),
        "written as §A spells it: {text}"
    );
    assert_eq!(
        project::load(t.dir())
            .expect("it loads back")
            .produce
            .resolution,
        project::Resolution::Original,
        "and read back as itself"
    );
}
