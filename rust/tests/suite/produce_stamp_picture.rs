//! F5.3's other half over the wire: `thumbnail.stamp` (§F5.6 S6→S7) is read and written only once the drawn
//! picture's bytes land. The drawing server is a loopback fake named by the settings file (§02-services#1).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use naivepost::layout::Tree;
use naivepost::produce_stamp::hash_text;
use naivepost::produce_upload as up;
use naivepost::produce_upload_draw as draw;
use naivepost::settings::{self, Conf};

use crate::common;

/// Any bytes will do for the walk; a PNG header keeps a bad decode visible.
const PNG_BYTES: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, b'r', b'g', b'b',
];

struct Fixture {
    root: PathBuf,
    tree: Tree,
    _scenario: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A scenario folder whose settings name this fake as the drawing server.
fn fixture(tag: &str, sd_url: &str) -> Fixture {
    let scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-f53pic-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
        // A leftover SD_SERVER would sit between the settings and the fake.
        std::env::set_var("SD_SERVER", "");
    }
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = Conf::default();
    conf.sd_server = sd_url.to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture {
        root,
        tree,
        _scenario: scenario,
    }
}

/// `POST /sdcpp/v1/img_gen` answer: a job id, no picture yet.
fn submitted(id: &str) -> String {
    serde_json::json!({ "id": id, "status": "queued" }).to_string()
}

/// `GET /sdcpp/v1/jobs/<id>` answer: done, carrying the picture exactly where sd.cpp puts it.
fn finished(id: &str, png: &[u8]) -> String {
    serde_json::json!({
        "id": id,
        "status": "completed",
        "result": { "images": [ { "b64_json": naivepost::checks::base64(png) } ] },
    })
    .to_string()
}

/// The program's own HTTP legs against the fake plus a recording print leg; `stored_stamp` seeds S6's skip.
struct Run {
    tree: Tree,
    calls: Vec<String>,
    outcome: up::Outcome,
}

fn walk_once(tree: &Tree, instruction: &str, images: &[String], own: bool) -> Run {
    // The legs are `&'a dyn Fn` in `Materials`, so they may not borrow the caller's arguments.
    let tree = tree.clone();
    let recorded = Arc::new(Mutex::new(Vec::<String>::new()));
    let mark_draw = recorded.clone();
    let mark_poll = recorded.clone();
    let mark_picture = recorded.clone();
    let mark_print = recorded.clone();
    let mark_stamp = recorded.clone();
    // A title and one marked text: S7's two print passes, so `print` runs twice.
    let publish = naivepost::project::Publish {
        prompt: instruction.to_string(),
        negative: "no words".to_string(),
        frames: images.to_vec(),
        own,
        title: "a title".to_string(),
        texts: vec![naivepost::project::TextMark {
            cx: 0.5,
            cy: 0.25,
            wf: 1.0,
            hf: 0.4,
            text: "one lecture at a time".to_string(),
        }],
        ..Default::default()
    };
    let answers = up::Answers::default();
    let ask_model = |_brief: &str| Ok(String::new());
    let ask_draw = {
        let tree = tree.clone();
        move |_body: &serde_json::Value| {
            mark_draw
                .lock()
                .expect("call lock")
                .push("draw".to_string());
            draw::submit(&tree, _body)
        }
    };
    let poll = {
        let tree = tree.clone();
        move |job: &up::DrawnJob| {
            mark_poll
                .lock()
                .expect("call lock")
                .push("poll".to_string());
            draw::poll(&tree, job)
        }
    };
    let save_picture = {
        let tree = tree.clone();
        move |job: &up::DrawnJob, png: &[u8]| {
            mark_picture
                .lock()
                .expect("call lock")
                .push("picture".to_string());
            save_plain(&tree, job, png)
        }
    };
    let print = move |_kind: &str, _words: &[String]| {
        mark_print
            .lock()
            .expect("call lock")
            .push("print".to_string());
        Ok(())
    };
    let nearest = |_at: f64| Some(1.0f64);
    let spread = || vec!["frame:5.0".to_string()];
    let stored = read_picture_stamp(&tree);
    let write_stamp = {
        let tree = tree.clone();
        move |hash: &str| {
            mark_stamp
                .lock()
                .expect("call lock")
                .push("stamp".to_string());
            write_picture_stamp(&tree, hash)
        }
    };
    let save_publish = {
        let tree = tree.clone();
        move |next: &naivepost::project::Publish| naivepost::publish::save(next, &tree)
    };
    let mats = up::Materials {
        aspect: "16:9".to_string(),
        save_publish: &save_publish,
        ask_model: &ask_model,
        model_asked: false,
        ask_draw: &ask_draw,
        poll: &poll,
        save_picture: &save_picture,
        print: &print,
        nearest_frame: &nearest,
        spread_frames: &spread,
        stored_stamp: stored,
        write_stamp: &write_stamp,
        edited_by_hand: false,
        // S3/S6 media legs without ffmpeg: the row's entries arrive as URLs of their own bytes.
        request_images: &|publish: &naivepost::project::Publish| {
            naivepost::produce_upload_media::Sent {
                base: (!publish.frames.is_empty()).then(|| "data:image/png;base64,".to_string()),
                urls: if !publish.frames.is_empty() {
                    vec!["data:image/png;base64,".to_string()]
                } else {
                    Default::default()
                },
                base_name: publish.frames.first().cloned().unwrap_or_default(),
                crop_percent: 100,
                centre: (0.5, 0.5),
                skipped: Vec::new(),
            }
        },
        own_picture: &|_publish: &naivepost::project::Publish| Ok(()),
    };
    let outcome = up::walk(
        "THE BRIEF",
        // `finish` refuses a run with no title (S8 keeps the previous one).
        &publish,
        &up::Answers {
            title: Some("a title".to_string()),
            ..Default::default()
        },
        &mats,
        |_| {},
    );
    let _ = answers;
    Run {
        tree,
        calls: match Arc::try_unwrap(recorded) {
            Ok(owned) => owned
                .into_inner()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            Err(shared) => shared.lock().expect("call lock").clone(),
        },
        outcome,
    }
}

/// Read the way the page's door reads it (`src`'s helper is private).
fn read_picture_stamp(tree: &Tree) -> Option<String> {
    std::fs::read_to_string(tree.thumbnail_stamp())
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|hash| !hash.is_empty())
}

fn write_picture_stamp(tree: &Tree, hash: &str) -> Result<(), String> {
    let path = tree.thumbnail_stamp();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|why| format!("{why}"))?;
    }
    std::fs::write(&path, format!("{hash}\n")).map_err(|why| format!("{why}"))
}

/// Same shape as `ui::produce_languages::save_drawn`: bytes to the publish folder, created if missing.
fn save_plain(tree: &Tree, _job: &up::DrawnJob, png: &[u8]) -> Result<(), String> {
    let path = tree.thumbnail_plain_png();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|why| format!("{why}"))?;
    }
    std::fs::write(&path, png).map_err(|why| format!("{why}"))
}

fn expected_stamp(images: &[String], instruction: &str) -> String {
    hash_text(&up::thumbnail_stamp_text(
        images,
        instruction,
        "no words",
        up::DEFAULT_ASPECT,
        false,
    ))
}

fn silent(_line: &str) {}

#[test]
fn f5_3_s15_the_drawn_picture_lands_and_its_stamp_is_written() {
    let sd = common::Fake::start(vec![submitted("job-9"), finished("job-9", PNG_BYTES)]);
    let scene = fixture("draw-and-stamp", &sd.url());
    let images = vec!["project:produce/publish/frame-1.jpg".to_string()];
    let run = walk_once(&scene.tree, "brighten the room", &images, false);

    assert_eq!(
        run.outcome.error, None,
        "the half failed: {:?}",
        run.outcome.error
    );
    assert_eq!(
        run.calls.iter().filter(|call| **call == "draw").count(),
        1,
        "one submit, got {:?}",
        run.calls
    );
    let submit = sd.next_seen();
    assert_eq!(submit.method, "POST");
    assert_eq!(submit.path, "/sdcpp/v1/img_gen", "§3.5's submit path");
    let asked = sd.next_seen();
    assert_eq!(
        asked.path, "/sdcpp/v1/jobs/job-9",
        "the poll asks about the job it was given"
    );

    let plain = std::fs::read(run.tree.thumbnail_plain_png())
        .expect("the drawn picture landed where every re-print starts from");
    assert_eq!(
        plain, PNG_BYTES,
        "the file holds the server's bytes, not a re-encoding"
    );

    let stamp = read_picture_stamp(&run.tree).expect("thumbnail.stamp was written");
    assert_eq!(
        stamp,
        expected_stamp(&images, "brighten the room"),
        "the stamp names this draw"
    );

    // S7's order: submit → poll → picture → texts → title → stamp.
    let order: Vec<&str> = run.calls.iter().map(String::as_str).collect();
    assert_eq!(
        order,
        vec!["draw", "poll", "picture", "print", "print", "stamp"],
        "S6→S7's order: {order:?}"
    );
    assert!(
        run.outcome.calls.contains(&"picture".to_string()),
        "{:?}",
        run.outcome.calls
    );
    assert!(
        run.outcome.calls.contains(&"stamp".to_string()),
        "{:?}",
        run.outcome.calls
    );
}

/// §F5.6 S6: a second walk asks the server nothing, reachable only because the first wrote picture and stamp.
#[test]
fn f5_3_s16_the_picture_stamp_makes_the_second_walk_skip_the_draw() {
    let sd = common::Fake::start(vec![submitted("job-9"), finished("job-9", PNG_BYTES)]);
    let scene = fixture("stamp-skips", &sd.url());
    let images = vec!["project:produce/publish/frame-1.jpg".to_string()];
    let first = walk_once(&scene.tree, "brighten the room", &images, false);
    assert_eq!(first.outcome.error, None, "{:?}", first.outcome.error);
    sd.next_seen();
    sd.next_seen();

    let second = walk_once(&scene.tree, "brighten the room", &images, false);
    assert_eq!(second.outcome.error, None, "{:?}", second.outcome.error);
    assert!(
        second.outcome.already_drawn,
        "the stamp says it was drawn, so the walk says it was"
    );
    assert!(
        !second.calls.contains(&"draw".to_string()) && !second.calls.contains(&"poll".to_string()),
        "a skipped draw dials the server NOTHING: {:?}",
        second.calls
    );
    assert!(
        !second.calls.contains(&"picture".to_string()),
        "and writes no new picture: {:?}",
        second.calls
    );
    // Instead it reprints onto the standing picture and writes the same stamp.
    assert_eq!(
        second.calls,
        vec!["print", "print", "stamp"],
        "{:?}",
        second.calls
    );
    assert!(
        sd.seen_within(std::time::Duration::from_millis(400))
            .is_none(),
        "the drawing server was dialled when nothing should have been"
    );
    assert_eq!(
        read_picture_stamp(&scene.tree).unwrap(),
        expected_stamp(&images, "brighten the room")
    );
}

#[test]
fn f5_3_s17_a_stamp_that_no_longer_matches_draws_again() {
    let sd = common::Fake::start(vec![
        submitted("job-9"),
        finished("job-9", PNG_BYTES),
        submitted("job-10"),
        finished("job-10", b"second picture bytes"),
    ]);
    let scene = fixture("stamp-redraws", &sd.url());
    let images = vec!["project:produce/publish/frame-1.jpg".to_string()];
    walk_once(&scene.tree, "brighten the room", &images, false);
    sd.next_seen();
    sd.next_seen();

    let again = walk_once(&scene.tree, "and put the ship behind them", &images, false);
    assert_eq!(again.outcome.error, None, "{:?}", again.outcome.error);
    assert!(
        !again.outcome.already_drawn,
        "a different instruction is a different picture"
    );
    assert_eq!(
        again.calls,
        vec!["draw", "poll", "picture", "print", "print", "stamp"],
        "and the whole hand-off runs again: {:?}",
        again.calls
    );
    assert_eq!(
        sd.next_seen().path,
        "/sdcpp/v1/img_gen",
        "the server was asked again"
    );
    assert_eq!(
        read_picture_stamp(&again.tree).unwrap(),
        expected_stamp(&images, "and put the ship behind them")
    );
    let plain =
        std::fs::read(again.tree.thumbnail_plain_png()).expect("the new picture is on disk");
    assert_eq!(
        plain,
        b"second picture bytes".to_vec(),
        "the newer draw's bytes stand"
    );
}

/// A proxy in front of sd.cpp may wrap base64 at 76 columns.
#[test]
fn f5_3_s15_a_wrapped_base64_blob_decodes_to_the_same_picture() {
    let wrapped = naivepost::checks::base64(PNG_BYTES)
        .as_bytes()
        .chunks(6)
        .map(|chunk| String::from_utf8_lossy(chunk).to_string())
        .collect::<Vec<String>>()
        .join("\n");
    let parsed: serde_json::Value = serde_json::from_str(
        &serde_json::json!({ "status": "completed", "result": { "images": [ { "b64_json": wrapped } ] } })
            .to_string(),
    )
    .expect("the fake's own JSON");
    let state = draw::state_of(&parsed);
    assert!(
        state.done,
        "a job that already handed back its image is done"
    );
    assert_eq!(
        state.png,
        PNG_BYTES.to_vec(),
        "line breaks are not bytes of the picture"
    );
}

#[test]
fn f5_3_s15_a_finished_job_with_no_picture_is_named() {
    let sd = common::Fake::start(vec![
        submitted("job-11"),
        serde_json::json!({ "id": "job-11", "status": "completed", "result": { "images": [] } })
            .to_string(),
    ]);
    let scene = fixture("no-picture", &sd.url());
    let run = walk_once(
        &scene.tree,
        "brighten the room",
        &["project:produce/publish/frame-1.jpg".to_string()],
        false,
    );
    let why = run.outcome.error.unwrap_or_default();
    assert!(
        why.contains("no image"),
        "the reason names what is missing: {why}"
    );
    assert!(
        !run.calls.contains(&"picture".to_string()),
        "{:?}",
        run.calls
    );
    assert!(
        !scene.tree.thumbnail_plain_png().exists(),
        "nothing was written as the plain picture"
    );
    assert!(
        read_picture_stamp(&scene.tree).is_none(),
        "and no stamp claims a draw that never landed"
    );
    silent("");
}

/// The endpoint is read from the settings file per request (§02-services#1).
#[test]
fn f5_3_s15_the_settings_file_names_the_server_the_program_dials() {
    let sd = common::Fake::start(vec![submitted("job-12"), finished("job-12", PNG_BYTES)]);
    let scene = fixture("settings-seam", &sd.url());
    let paths = settings::from_environment().expect("settings folder");
    let conf = settings::read(&paths).expect("settings read back");
    assert_eq!(
        conf.sd_server,
        sd.url(),
        "the fake is the address the settings hold"
    );
    let (_conf, endpoint) = endpoint_of(&conf);
    assert_eq!(endpoint.url, sd.url());
    let job = draw::submit(&scene.tree, &serde_json::json!({ "prompt": "x" }))
        .expect("the fake answered");
    assert_eq!(job.id, "job-12");
    let state = draw::poll(&scene.tree, &job).expect("the poll answered");
    assert!(state.done && state.png == PNG_BYTES, "{state:?}");
}

/// The draw module's own resolution, so a check can say which address got dialled.
fn endpoint_of(conf: &Conf) -> (Conf, naivepost::services::Endpoint) {
    let endpoint = naivepost::services::image_endpoint(conf, |key| std::env::var(key).ok());
    (conf.clone(), endpoint)
}

#[test]
fn f5_3_s15_the_picture_and_its_stamp_sit_beside_the_upload_text() {
    let root = std::env::temp_dir().join(format!("np-f53pic-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("session.naivepost")).unwrap();
    let tree = Tree::new(root.join("session.naivepost")).expect("a project");
    let dir = tree.thumbnail_png().parent().unwrap().to_path_buf();
    assert_eq!(
        dir,
        tree.publish_dir(),
        "the picture lives with publish.json"
    );
    assert_eq!(tree.thumbnail_stamp().parent().unwrap(), dir);
    let plain_parent = tree.thumbnail_plain_png().parent().unwrap().to_path_buf();
    assert_eq!(plain_parent, dir);
    std::fs::remove_dir_all(&root).ok();
}
