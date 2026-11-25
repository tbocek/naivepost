//! F5.6 S3/S6/S7 — the media legs behind the image row on real pictures: every source is a JPEG ffmpeg drew,
//! every number is read back off a file ffmpeg or ffprobe wrote, and sd.cpp is a loopback fake the settings name.

use std::path::{Path, PathBuf};
use std::process::Command;

use naivepost::cut::{Cut, Seg};
use naivepost::layout::Tree;
use naivepost::produce_upload as up;
use naivepost::produce_upload_media as media;
use naivepost::project::Publish;
use naivepost::run::Snapshot as SourceSnapshot;
use naivepost::settings::{self, Conf};

use crate::common;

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

/// Settings pointed at `sd_url`, and a project with a two-segment 16:9 cut; cwd is pinned inside it for the page.
fn fixture(tag: &str, sd_url: &str) -> Fixture {
    let scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-f56media-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::fs::create_dir_all(&config).expect("config folder");
    std::fs::create_dir_all(&data).expect("data folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
        // Clear stray tool paths from the developer's shell so the scenario dials the real tools.
        std::env::remove_var("NAIVEPOST_FFMPEG");
    }
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = Conf::default();
    conf.model = "f56-media-model".to_string();
    // No LLM here (the walk is driven directly); an address that cannot answer fails rather than hangs.
    conf.server = "http://127.0.0.1:1".to_string();
    conf.sd_server = sd_url.to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    write_cut(&tree);
    Fixture {
        root,
        tree,
        _scenario: scenario,
    }
}

/// `starts_of` answers `[0, 20]`, and the second clip holds the +1 s moment.
fn write_cut(tree: &Tree) {
    let first = Seg {
        s: 0.0,
        e: 9.5,
        ..Default::default()
    };
    let second = Seg {
        s: 10.0,
        e: 30.0,
        ..Default::default()
    };
    let cut = Cut {
        segs: vec![first, second],
        aspect: "16:9".to_string(),
        ..Default::default()
    };
    let file = tree.cut_json();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, serde_json::to_string_pretty(&cut).unwrap()).unwrap();
    // The page reads Prepare's per-recording marker, not the cut, to find which folders hold frames.
    let marker = tree.frames_dir("room").join(".frames");
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(&marker, "").unwrap();
}

fn run(tree: &Tree) -> naivepost::produce_flow::Run {
    let cut = naivepost::cut::load(tree).unwrap_or_default();
    naivepost::produce_flow::Run {
        cut,
        lines: Vec::new(),
        settings: Default::default(),
        sources: SourceSnapshot {
            footage: vec!["/media/room.mp4".to_string()],
            voice: Vec::new(),
            narrators: Vec::new(),
        },
        publish: None,
        aspect: "16:9".to_string(),
        clips: 2,
        publish_written: false,
        voice: "1".to_string(),
    }
}

/// `testsrc2` is busy enough that a JPEG ladder has something to throw away.
fn make_jpeg(path: &Path, wide: u32, high: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).expect("the frame folder exists");
    let source = format!("testsrc2=size={wide}x{high}:rate=25:duration=1");
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "lavfi", "-i", &source])
        .args(["-frames:v", "1"])
        .arg(path)
        .output()
        .expect("ffmpeg runs in this container");
    assert!(
        out.status.success(),
        "lavfi could not draw a {wide}x{high} frame: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        path.is_file(),
        "ffmpeg wrote no frame at {}",
        path.display()
    );
}

/// Filed the way Prepare files them: `tree.frames_dir(stem)/<clock name>.jpg`.
fn frame_on_disk(tree: &Tree, stem: &str, seconds: f64, wide: u32, high: u32) -> PathBuf {
    let path = tree
        .frames_dir(stem)
        .join(format!("{}.jpg", naivepost::clock::frame_name(seconds)));
    make_jpeg(&path, wide, high);
    path
}

/// Through a scratch file, since ffprobe is the only reader here; the name is per call (shared process).
fn size_of_bytes(bytes: &[u8]) -> Option<(i32, i32)> {
    let scratch = scratch_path(&format!("probe-{}.png", counter::next()));
    std::fs::write(&scratch, bytes).expect("scratch is writable");
    let size = naivepost::produce_probe::size_of(&scratch);
    let _ = std::fs::remove_file(&scratch);
    size
}

/// As `produce_languages::frame_images` builds them: each frame's seconds moved onto the produced clock.
fn frame_files(tree: &Tree, listed: &[(f64, PathBuf)]) -> Vec<(f64, PathBuf)> {
    let run = run(tree);
    let mut out: Vec<(f64, PathBuf)> = Vec::new();
    let mut at = 0.0;
    for seg in &run.cut.segs {
        for (seconds, path) in listed {
            if *seconds >= seg.s && *seconds < seg.e {
                out.push((at + (seconds - seg.s), path.clone()));
            }
        }
        at += seg.e - seg.s;
    }
    out
}

fn decode_data_url(url: &str) -> (String, Vec<u8>) {
    let (_head, payload) = url
        .split_once(";base64,")
        .unwrap_or_else(|| panic!("not a data url: {url}"));
    let mime = url
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(';').map(|(mime, _)| mime))
        .unwrap_or_default()
        .to_string();
    let parsed = serde_json::json!({ "images": [ { "b64_json": payload } ] });
    (mime, naivepost::produce_upload_draw::picture_of(&parsed))
}

fn next_body(sd: &common::Fake) -> serde_json::Value {
    serde_json::from_str(&sd.next_seen().body).expect("the request body is JSON")
}

fn done_reply(png: &[u8]) -> String {
    serde_json::json!({
        "status": "done",
        "result": { "images": [ { "b64_json": naivepost::checks::base64(png) } ] },
    })
    .to_string()
}

/// Every path handed to the program is absolute: cwd sits inside a scenario folder that gets tidied away.
fn drawn_png(wide: u32, high: u32) -> Vec<u8> {
    flat_png(wide, high)
}

/// Written to a name unique to the call, not the size: the checks run as threads of one process.
fn flat_png(wide: u32, high: u32) -> Vec<u8> {
    let scratch = scratch_path(&format!("drawn-{}-{wide}x{high}.png", counter::next()));
    naivepost::produce_upload_print::flat_png_for_test(&scratch, wide, high, 0.3)
        .expect("a flat png");
    let bytes = std::fs::read(&scratch).expect("the flat png is readable");
    let _ = std::fs::remove_file(&scratch);
    bytes
}

mod counter {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    pub fn next() -> u64 {
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    }
}

/// Outside every scenario, so a scenario's tidy-up cannot delete a file another check is still reading.
fn scratch_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("naivepost-f56-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("/tmp is writable");
    dir.join(name)
}

fn silent(_line: &str) {}

/// The request carries pixels, not file names, asserted off the body the fake sd.cpp received.
#[test]
fn f5_6_s6_the_base_goes_cropped_and_the_references_raw() {
    let sd = common::Fake::start(vec![
        serde_json::json!({ "id": "job-1" }).to_string(),
        done_reply(&drawn_png(1280, 720)),
    ]);
    let scene = fixture("base-cropped", &sd.url());
    // A 21:9 source against a 16:9 video, so the crop has something to take away.
    let base = frame_on_disk(&scene.tree, "room", 1.0, 2560, 1080);
    let reference = frame_on_disk(&scene.tree, "room", 25.0, 2560, 1080);
    let listed = vec![(1.0, base.clone()), (25.0, reference.clone())];
    let files = frame_files(&scene.tree, &listed);
    assert_eq!(files.len(), 2, "both frames survive into the video");

    let publish = Publish {
        frames: vec!["frame:1.000".to_string(), "frame:25.000".to_string()],
        prompt: "brighten it".to_string(),
        thumb_title: "a title".to_string(),
        ..Default::default()
    };
    let sent = media::request_images(&scene.tree, &publish, &files, 1280, 720, silent);
    assert_eq!(
        sent.urls.len(),
        2,
        "base plus one reference: {:?}",
        sent.urls
    );
    assert!(
        sent.skipped.is_empty(),
        "nothing was skipped: {:?}",
        sent.skipped
    );

    let (base_mime, base_bytes) = decode_data_url(sent.urls.first().expect("a base"));
    assert_eq!(
        base_mime, "image/png",
        "the crop is written as a PNG: {base_mime}"
    );
    assert!(
        base_bytes != std::fs::read(&base).expect("the source frame"),
        "the base went out as its uncropped bytes"
    );
    assert_eq!(
        size_of_bytes(&base_bytes),
        Some((1280, 720)),
        "the base arrived at the video's shape"
    );
    let (ref_mime, ref_bytes) = decode_data_url(&sent.urls[1]);
    assert_eq!(
        ref_mime, "image/jpeg",
        "a reference is the frame's own type"
    );
    // Compared as base64 text, so a failure does not print megabytes of JPEG.
    let encoded = crate_helper_b64(&ref_bytes);
    let on_disk = crate_helper_b64(&std::fs::read(&reference).expect("the reference frame"));
    assert_eq!(
        encoded, on_disk,
        "S6: references go RAW — the same bytes, not a re-encode"
    );
    // A 4:3 frame cropped to 16:9 keeps 75% of its width, not the 100% a shape-only rule would claim.
    assert_eq!(
        sent.crop_percent, 75,
        "the crop line tells the truth: {}",
        sent.crop_percent
    );
}

/// The walk says so in §S6's sentence and sends no `ref_images` at all.
#[test]
fn f5_6_s6_no_base_says_drawn_from_the_instruction_alone() {
    let sd = common::Fake::start(vec![
        serde_json::json!({ "id": "job-1" }).to_string(),
        done_reply(&drawn_png(1280, 720)),
    ]);
    let scene = fixture("no-base", &sd.url());
    let logs = collected();
    // The row names frames; none of them exists on disk.
    let publish = Publish {
        frames: vec!["frame:5.000".to_string()],
        prompt: "brighten it".to_string(),
        thumb_title: "a title".to_string(),
        description: "a description".to_string(),
        ..Default::default()
    };
    let sent = media::request_images(&scene.tree, &publish, &[], 1280, 720, silent);
    assert!(sent.base.is_none(), "nothing resolved to a picture");
    assert!(
        sent.urls.is_empty(),
        "no phantom reference: {:?}",
        sent.urls
    );

    let answers = up::Answers {
        title: Some("a title".into()),
        instruction: Some("brighten it".into()),
        negative: None,
        description: Some("a description".into()),
        picked_frame: None,
    };
    let outcome = walk_through_page_legs(&scene, &publish, &answers, &logs);
    assert!(outcome.published, "the text still lands ahead of the draw");
    assert_eq!(
        outcome.error, None,
        "the draw was refused, not failed: {:?}",
        outcome.error
    );
    let logs = logs.lock().expect("log lock").clone();
    assert!(
        logs.iter()
            .any(|l| l.contains(naivepost::produce_details::REQUEST_NO_IMAGES_LOG)),
        "S6's own line is missing: {:?}",
        logs.iter()
            .filter(|l| l.contains("publish"))
            .collect::<Vec<_>>()
    );
    let body = next_body(&sd);
    assert!(
        body.get("ref_images").is_none(),
        "an empty row sends no references at all: {body}"
    );
}

/// No model, no GPU: it lands as the plain picture at the video's shape and is printed onto.
#[test]
fn f5_6_s3_a_picked_frame_becomes_the_picture() {
    let sd = common::Fake::start(vec![serde_json::json!({ "id": "job-1" }).to_string()]);
    let scene = fixture("picked", &sd.url());
    // `clip 2 +1` is 1 s into the second clip, where this frame sits.
    let taken = frame_on_disk(&scene.tree, "room", 11.0, 1440, 1080);
    let listed = vec![(11.0, taken.clone())];
    let files = frame_files(&scene.tree, &listed);
    let logs = collected();
    let publish = Publish {
        frames: vec!["frame:1.000".to_string()],
        prompt: "an instruction of my own".to_string(),
        thumb_title: "an old title".to_string(),
        ..Default::default()
    };
    let answers = up::Answers {
        title: Some("a picked-frame title".into()),
        instruction: None,
        negative: None,
        description: Some("a description".into()),
        picked_frame: Some(21.0),
    };
    let outcome = walk_with_frames(&scene, &publish, &answers, &files, true, &logs);
    assert!(
        outcome.own,
        "S3: the answer says the picture is a chosen frame"
    );
    assert_eq!(
        outcome.error, None,
        "the walk finished: {:?}",
        outcome.error
    );
    // Taken this run, so it has no words yet: the title prints onto it even though the row was the person's own.
    assert!(
        outcome.reprinted,
        "a picture taken this run gets its title printed"
    );
    let plain = scene.tree.thumbnail_plain_png();
    assert!(
        plain.is_file(),
        "the chosen frame landed as the plain picture"
    );
    assert_eq!(
        naivepost::produce_probe::size_of(&plain),
        Some((1280, 720)),
        "the plain picture is at the video's shape, not the frame's"
    );
    assert!(
        scene.tree.thumbnail_stamp().is_file(),
        "a picture that exists can carry a stamp"
    );
    let saved = naivepost::publish::load(&scene.tree).expect("publish.json reads back");
    assert!(saved.own, "the record says the picture is one's own");
    assert!(
        saved.frames.len() == 1,
        "the row holds ONE frame: {:?}",
        saved.frames
    );
    // On the produced clock, not the model's `clip n +s` nor the source file's own seconds.
    assert_eq!(
        saved.frames,
        vec![format!("frame:{:.1}", files[0].0)],
        "and it is the frame that was picked"
    );
    let _ = sd;
}

/// S6→S7 through the page's own legs: the drawn bytes land, the words print over them, the stamp is written.
#[test]
fn f5_6_s7_the_words_half_lands_a_real_picture() {
    let drawn = drawn_png(1280, 720);
    let sd = common::Fake::start(vec![
        serde_json::json!({ "id": "job-9" }).to_string(),
        done_reply(&drawn),
    ]);
    let scene = fixture("words-half", &sd.url());
    let frame = frame_on_disk(&scene.tree, "room", 2.0, 1440, 1080);
    let listed = vec![(2.0, frame)];
    let files = frame_files(&scene.tree, &listed);
    let logs = collected();
    let publish = Publish {
        frames: vec!["frame:2.000".to_string()],
        thumb_title: String::new(),
        prompt: String::new(),
        description: String::new(),
        ..Default::default()
    };
    let answers = up::Answers {
        title: Some("The comeback nobody saw coming".into()),
        instruction: Some("brighten the final scoreboard".into()),
        negative: Some("no blur".into()),
        description: Some("It was close until the last round.".into()),
        picked_frame: None,
    };
    let outcome = walk_with_frames(&scene, &publish, &answers, &files, false, &logs);
    assert_eq!(
        outcome.error, None,
        "the words half finished: {:?}",
        outcome.error
    );
    assert!(
        outcome.reprinted,
        "S7 printed the title, so the walk says it did"
    );
    assert!(outcome.published, "publish.json + description.txt landed");
    for (what, path) in [
        ("publish.json", scene.tree.publish_json()),
        ("description.txt", scene.tree.description_txt()),
        ("thumbnail-plain.png", scene.tree.thumbnail_plain_png()),
        ("thumbnail.png", scene.tree.thumbnail_png()),
        ("thumbnail.stamp", scene.tree.thumbnail_stamp()),
    ] {
        assert!(path.is_file(), "{what} is missing at {}", path.display());
    }
    let plain = std::fs::read(scene.tree.thumbnail_plain_png()).expect("the plain picture");
    let printed = std::fs::read(scene.tree.thumbnail_png()).expect("the printed picture");
    assert!(
        plain != printed,
        "the title was not printed: both pictures are {} bytes",
        printed.len()
    );
    assert_eq!(
        size_of_bytes(&plain),
        Some((1280, 720)),
        "the drawn bytes are the job's own picture"
    );
    let stamp =
        std::fs::read_to_string(scene.tree.thumbnail_stamp()).expect("the stamp reads back");
    assert_eq!(stamp.trim().len(), 16, "the stamp is a hash: {stamp}");
    let body = next_body(&sd);
    let refs = body["ref_images"].as_array().expect("references went out");
    assert!(
        !refs.is_empty(),
        "an image row of one frame is a base: {body}"
    );
    let (mime, bytes) = decode_data_url(refs[0].as_str().expect("a url"));
    assert_eq!(
        mime, "image/png",
        "the base is the crop, not the JPEG: {mime}"
    );
    assert_eq!(
        size_of_bytes(&bytes),
        Some((1280, 720)),
        "the base went out at the video's shape"
    );
    let _ = listed;
}

fn crate_helper_b64(bytes: &[u8]) -> String {
    naivepost::checks::base64(bytes)
}

/// `window::log_line` is a thread-local only the window's flows write, so a program-path test keeps its own log.
fn collected() -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    std::sync::Arc::new(std::sync::Mutex::new(Vec::new()))
}

fn walk_with_frames(
    scene: &Fixture,
    publish: &Publish,
    answers: &up::Answers,
    files: &[(f64, PathBuf)],
    own_frame: bool,
    logs: &std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) -> up::Outcome {
    let tree = scene.tree.clone();
    let frames = files.to_vec();
    let (wide, high) = up::frame_size_from_aspect("16:9");
    let draw = draw_leg();
    let poll = poll_leg();
    let print = print_leg();
    let save_picture = save_picture_leg();
    let save_publish = save_publish_leg();
    let write_stamp = stamp_writer();
    let mats = up::Materials {
        aspect: "16:9".to_string(),
        save_publish: &save_publish,
        ask_model: &|_brief: &str| Ok(String::new()),
        model_asked: false,
        ask_draw: &draw,
        poll: &poll,
        save_picture: &save_picture,
        print: &print,
        nearest_frame: &|at| {
            frames.iter().map(|(moment, _)| *moment).min_by(|a, b| {
                (a - at)
                    .abs()
                    .partial_cmp(&(b - at).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        },
        spread_frames: &|| vec!["frame:1.000".to_string()],
        stored_stamp: None,
        write_stamp: &write_stamp,
        edited_by_hand: own_frame,
        request_images: &|record: &Publish| {
            media::request_images(&tree, record, &frames, wide, high, silent)
        },
        own_picture: &|record: &Publish| {
            media::write_own_picture(&tree, record, &frames, wide, high, silent)
        },
    };
    up::walk(
        "THE FINISHED VIDEO: 2 clips, 00:30 long.",
        publish,
        answers,
        &mats,
        |line| {
            logs.lock().expect("log lock").push(line.to_string());
        },
    )
}

fn walk_through_page_legs(
    scene: &Fixture,
    publish: &Publish,
    answers: &up::Answers,
    logs: &std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) -> up::Outcome {
    let tree = scene.tree.clone();
    let legs =
        naivepost::ui::produce_languages::upload_legs(&tree, &publish_run(&scene.tree, publish));
    let mats = up::Materials {
        aspect: "16:9".to_string(),
        save_publish: &legs.save_publish,
        ask_model: &legs.ask_model,
        model_asked: false,
        ask_draw: &legs.ask_draw,
        poll: &legs.poll,
        save_picture: &legs.save_picture,
        print: &legs.print,
        nearest_frame: &legs.nearest_frame,
        spread_frames: &legs.spread_frames,
        stored_stamp: legs.stored_stamp.clone(),
        write_stamp: &legs.write_stamp,
        edited_by_hand: legs.edited_by_hand,
        request_images: &legs.request_images,
        own_picture: &legs.own_picture,
    };
    up::walk(
        "THE FINISHED VIDEO: 2 clips, 00:30 long.",
        publish,
        answers,
        &mats,
        |line| {
            logs.lock().expect("log lock").push(line.to_string());
        },
    )
}

/// The record under test as the page's snapshot hands it to the words half at a press.
fn publish_run(tree: &Tree, publish: &Publish) -> naivepost::produce_flow::Run {
    naivepost::produce_flow::Run {
        publish: Some(publish.clone()),
        ..run(tree)
    }
}

/// Unscripted: the fixture's fake sd.cpp answers the program's own legs.
fn draw_leg() -> Box<up::AskDraw> {
    let tree = naivepost::ui::produce_languages::session_tree();
    Box::new(move |body| naivepost::produce_upload_draw::submit(&tree, body))
}

fn poll_leg() -> Box<up::Poll> {
    let tree = naivepost::ui::produce_languages::session_tree();
    Box::new(move |job| {
        naivepost::produce_upload_draw::wait_until_done(&tree, job, &|| false, silent)
    })
}

fn save_picture_leg() -> Box<up::SavePicture> {
    Box::new(|_job, png| {
        let path = naivepost::ui::produce_languages::session_tree().thumbnail_plain_png();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|why| format!("{why}"))?;
        }
        std::fs::write(&path, png).map_err(|why| format!("{why}"))
    })
}

fn print_leg() -> Box<up::PrintWords> {
    Box::new(|_kind, words| {
        let tree = naivepost::ui::produce_languages::session_tree();
        let plain = tree.thumbnail_plain_png();
        if !plain.is_file() {
            return Err("nothing has been drawn to print onto".to_string());
        }
        let band = naivepost::publish::load(&tree)
            .ok()
            .and_then(|record| record.title_box)
            .unwrap_or_default();
        naivepost::produce_upload_print::print_words(
            &plain,
            &tree.thumbnail_png(),
            &[],
            &words.join(" "),
            &band,
        )
    })
}

/// Title box, marked texts and instruction exist only in the page until a run writes them; the pixels must show them.
#[test]
fn f5_6_s7_the_page_s_band_and_marked_texts_are_what_get_printed() {
    let sd = common::Fake::start(vec![
        serde_json::json!({ "id": "job-band" }).to_string(),
        done_reply(&drawn_png(1280, 720)),
    ]);
    let scene = fixture("page-band", &sd.url());
    // The shape differs from the video's on purpose.
    let frame = frame_on_disk(&scene.tree, "room", 2.0, 1440, 1080);
    let files = frame_files(&scene.tree, &[(2.0, frame)]);
    assert_eq!(
        files.len(),
        1,
        "the scenario's one frame resolves to one entry"
    );
    let logs = collected();
    // A title box over the lower part (the default is upper), one marked text, an instruction; nothing on disk yet.
    let publish = Publish {
        frames: vec!["frame:2.000".to_string()],
        prompt: String::new(),
        title: "a title from the page".to_string(),
        thumb_title: "an older printed line".to_string(),
        description: "a description".to_string(),
        title_box: Some(naivepost::project::TitleBox {
            cx: 0.5,
            cy: 0.8,
            wf: 0.9,
            hf: 0.3,
        }),
        texts: vec![naivepost::project::TextMark {
            cx: 0.5,
            cy: 0.5,
            wf: 0.6,
            hf: 0.2,
            text: "a box typed on the picture".to_string(),
        }],
        ..Default::default()
    };
    assert!(
        !scene.tree.publish_json().exists(),
        "the scenario starts with no record at all: {}",
        scene.tree.publish_json().display()
    );
    let answers = up::Answers {
        title: Some("a title from the page".into()),
        instruction: Some("brighten the final scoreboard".into()),
        negative: None,
        description: Some("a description".into()),
        picked_frame: None,
    };
    // Decision 34: with a hand-written instruction the picture is the person's own, so only a changed title reprints.
    assert!(
        naivepost::produce_upload::reprint_title_on_change(
            &publish.thumb_title,
            "a title from the page",
            false
        ),
        "the scenario does not actually change the printed line"
    );
    let outcome = walk_through_page_legs(&scene, &publish, &answers, &logs);
    assert_eq!(
        outcome.error, None,
        "the words half finished: {:?}",
        outcome.error
    );
    assert!(outcome.published, "the text landed before the draw (S5)");
    assert!(outcome.reprinted, "a new title prints (decision 34)");
    let plain = std::fs::read(scene.tree.thumbnail_plain_png()).expect("the drawn plain picture");
    let printed = std::fs::read(scene.tree.thumbnail_png()).expect("the printed picture");
    assert_ne!(
        plain,
        printed,
        "the words were not printed: both are {} bytes",
        printed.len()
    );
    // A box at cy 0.8 puts ink in the bottom quarter and none in the top one.
    let (top, bottom) = ink_halves(&printed);
    assert!(
        bottom > 0,
        "nothing was printed in the lower band the page asked for: {outcome:?}"
    );
    assert_eq!(
        top, 0,
        "ink landed above the page's box: top={top} bottom={bottom}"
    );
    let body = next_body(&sd);
    let sent_prompt = body["prompt"].as_str().unwrap_or_default().to_string();
    assert!(
        sent_prompt.contains("brighten the final scoreboard"),
        "the page's instruction is not in the request: {sent_prompt}"
    );
    assert!(
        body["ref_images"].as_array().is_some_and(|a| a.len() == 1),
        "the cropped base went out as the one image: {body}"
    );
    let _ = sd;
}

/// Pixels that differ from the flat plate in the top and bottom quarters: which one holds them says the band.
fn ink_halves(png: &[u8]) -> (usize, usize) {
    let mut surface = cairo::ImageSurface::create_from_png(&mut std::io::Cursor::new(png))
        .expect("cairo can read the picture the program wrote");
    let (wide, high) = (surface.width(), surface.height());
    let stride = surface.stride() as usize;
    let data = surface.data().expect("the surface is readable").to_vec();
    // The top-left corner, which no band covers under either box tested here.
    let corner = &data[..4];
    let same = |pixel: &[u8]| pixel[..3] == corner[..3];
    let mut top = 0usize;
    let mut bottom = 0usize;
    for y in 0..high as usize {
        for x in 0..wide as usize {
            let pixel = &data[y * stride + x * 4..][..4];
            if same(pixel) {
                continue;
            }
            if y < high as usize / 4 {
                top += 1;
            } else if y >= 3 * high as usize / 4 {
                bottom += 1;
            }
        }
    }
    (top, bottom)
}

/// Nothing is asked of sd.cpp: the row's first image, cropped and titled, stands as the thumbnail.
#[test]
fn f5_6_s6_no_instruction_takes_the_first_image_as_it_is() {
    let sd = common::Fake::start(Vec::<String>::new());
    let scene = fixture("no-page-instruction", &sd.url());
    let frame = frame_on_disk(&scene.tree, "room", 2.0, 1440, 1080);
    let files = frame_files(&scene.tree, &[(2.0, frame)]);
    let logs = collected();
    let publish = Publish {
        frames: vec!["frame:2.000".to_string()],
        title: "a title with no instruction under it".to_string(),
        description: "a description".to_string(),
        ..Default::default()
    };
    let answers = up::Answers {
        title: None,
        instruction: None,
        negative: None,
        description: Some("a description".into()),
        picked_frame: None,
    };
    let outcome = walk_with_frames(&scene, &publish, &answers, &files, false, &logs);
    assert_eq!(
        outcome.error, None,
        "nothing was refused: {:?}",
        outcome.error
    );
    assert!(outcome.own, "the first image is the picture");
    assert!(
        scene.tree.thumbnail_plain_png().exists(),
        "taken from the frame on disk, as it is"
    );
    assert!(outcome.reprinted, "with the title printed onto it");
    assert!(
        sd.seen_within(std::time::Duration::from_millis(150))
            .is_none(),
        "and nothing was asked of sd.cpp"
    );
    assert!(
        logs.lock()
            .unwrap()
            .iter()
            .any(|l| l == up::FIRST_IMAGE_AS_IS_LOG),
        "said in the log: {:?}",
        logs.lock().unwrap()
    );
}

/// The source frame is 4:3, the video 16:9: the thumbnail takes the video's shape, not the frame's edges.
#[test]
fn f5_6_s3_the_chosen_picture_is_the_videos_shape_not_the_frames() {
    let sd = common::Fake::start(vec![serde_json::json!({ "id": "job-shape" }).to_string()]);
    let scene = fixture("own-shape", &sd.url());
    let frame = frame_on_disk(&scene.tree, "room", 11.0, 1440, 1080);
    let listed = vec![(11.0, frame)];
    let files = frame_files(&scene.tree, &listed);
    let logs = collected();
    let publish = Publish {
        frames: vec!["frame:1.000".to_string()],
        prompt: "an instruction of my own".to_string(),
        thumb_title: "an old title".to_string(),
        ..Default::default()
    };
    let answers = up::Answers {
        title: Some("a picked-frame title".into()),
        instruction: None,
        negative: None,
        description: Some("a description".into()),
        picked_frame: Some(21.0),
    };
    let outcome = walk_with_frames(&scene, &publish, &answers, &files, true, &logs);
    assert_eq!(
        outcome.error, None,
        "the walk finished: {:?}",
        outcome.error
    );
    assert!(outcome.own, "S3: the picture is a chosen frame");
    let plain = scene.tree.thumbnail_plain_png();
    let (wide, high) =
        naivepost::produce_probe::size_of(&plain).expect("ffprobe can size the picture");
    let (want_wide, want_high) = up::frame_size_from_aspect("16:9");
    assert_eq!(
        (wide, high),
        (want_wide as i32, want_high as i32),
        "the chosen picture is the video's shape at the draw tier, not the 1440x1080 frame's"
    );
    let saved = naivepost::publish::load(&scene.tree).expect("publish.json reads back");
    assert!(saved.own, "and the record says so too");
    assert_eq!(
        saved.frames.len(),
        1,
        "the row holds that frame only: {:?}",
        saved.frames
    );
    let _ = sd;
}

fn save_publish_leg() -> Box<up::SavePublish> {
    Box::new(|record| {
        naivepost::publish::save(record, &naivepost::ui::produce_languages::session_tree())
    })
}

type StampWrite = dyn Fn(&str) -> Result<(), String>;

fn stamp_writer() -> Box<StampWrite> {
    Box::new(|hash| {
        let path = naivepost::ui::produce_languages::session_tree().thumbnail_stamp();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|why| format!("{why}"))?;
        }
        std::fs::write(&path, format!("{hash}\n")).map_err(|why| format!("{why}"))
    })
}
