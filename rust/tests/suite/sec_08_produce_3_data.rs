//! §08-produce#3 Data: what `produce/` holds — the catalogue's groups, the shared join name, and the files a run
//! and a press on the real ▶ write, with no ffmpeg (the program's own injected spawner and poster seams).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;

use adw::prelude::*;
use naivepost::shell::Page;
use naivepost::ui;

type SpawnedArgv = std::sync::Arc<std::sync::Mutex<Vec<Vec<String>>>>;

type SpawnedSteps = Rc<RefCell<Vec<(String, Vec<String>)>>>;

use crate::common;
use common::produce_project as project;
use common::session_tree_of as session;
use naivepost::cut::Seg;
use naivepost::layout::Tree;
use naivepost::narration::Entry;
use naivepost::produce_data as data;
use naivepost::produce_details as details;
use naivepost::produce_exec as exec;
use naivepost::produce_flow as flow;
use naivepost::produce_render as render;
use naivepost::produce_subtitles as subs;
use naivepost::project::{Codec, Container, Produce, Publish, Source, Subtitles};

/// The widget round's failure, carried out of the activate (the press and its checks share one thread).
static WIDGET_FAIL: Mutex<Option<String>> = Mutex::new(None);

thread_local! {
    static CURRENT_APP: std::cell::RefCell<Option<adw::Application>> = const { std::cell::RefCell::new(None) };
}

fn app_in_round() -> adw::Application {
    CURRENT_APP
        .with(|held| held.borrow().clone())
        .expect("run_round published the application")
}

fn two_segs() -> Vec<Seg> {
    vec![
        Seg {
            s: 0.0,
            e: 9.5,
            cam: 0,
            ..Default::default()
        },
        Seg {
            s: 10.0,
            e: 30.0,
            cam: 0,
            ..Default::default()
        },
    ]
}

fn produce_window(app: &adw::Application) -> adw::ApplicationWindow {
    common::release_last_window();
    let model = naivepost::project::load(&common::fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, Page::Produce.label());
    common::hold_last_window(window.clone());
    window.present();
    common::settle();
    window
}

/// Seed the page's rows so the press hashes real settings rather than an empty state.
fn seed_page(_window: &adw::ApplicationWindow) {
    let row = naivepost::produce_screen::defaults();
    let mut page = ui::produce_page::read_state();
    page.container = row[0].1.to_string();
    page.codec = row[1].1.to_string();
    page.preset = row[2].1.to_string();
    page.resolution = row[3].1.to_string();
    page.frame_rate = row[4].1.to_string();
    page.audio = row[5].1.to_string();
    page.subtitles = row[6].1.to_string();
    page.game_volume = row[8].1.parse().expect("game audio parses");
    page.crf = row[9].1.parse().expect("crf parses");
    page.mono = row[10].1 == "on";
    page.blurred_edges = row[11].1 == "on";
    page.voice = "1".to_string();
    ui::produce_page::set_state(page);
}

/// The scripted spawner, remembering the argv it was handed (no ffmpeg here).
fn scripted_spawn(seen: SpawnedArgv) -> naivepost::produce_translate::SpawnSlot {
    std::sync::Arc::new(move |command: &naivepost::produce_exec::Command| {
        seen.lock().unwrap().push(command.argv.clone());
        if let Some(out) = command.argv.last() {
            let path = Path::new(out);
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, b"a rendered file of some length");
        }
        Ok(())
    })
}

fn check_press_writes_what_the_catalogue_lists(root: &Path) {
    let tree = session(root);
    // A cut on disk, because §08 reads the cut the Cut page saved when no live review cut stands.
    let cut = naivepost::cut::Cut {
        segs: two_segs(),
        aspect: "16:9".to_string(),
        ..Default::default()
    };
    std::fs::create_dir_all(tree.cut_json().parent().unwrap()).unwrap();
    std::fs::write(tree.cut_json(), serde_json::to_string_pretty(&cut).unwrap()).unwrap();
    // Narration the render can speak without a server or ffprobe.
    naivepost::narration::save(
        &naivepost::narration::Narration {
            entries: vec![
                Entry {
                    s: 0.0,
                    e: 4.0,
                    at: 0.5,
                    text: "one spoken line".into(),
                    ..Default::default()
                },
                Entry {
                    s: 5.0,
                    e: 9.0,
                    at: 5.5,
                    text: "a second spoken line".into(),
                    ..Default::default()
                },
            ],
            silent: vec![],
        },
        &tree,
    )
    .expect("two lines for the run to speak");
    // A fake take wav per line at the path `produce_stamp::wav_of` names, for the sizing leg to weigh.
    for (index, entry) in ["one spoken line", "a second spoken line"]
        .iter()
        .enumerate()
    {
        let line = Entry {
            s: index as f64 * 5.0,
            e: index as f64 * 5.0 + 4.0,
            at: 0.5,
            text: (*entry).into(),
            ..Default::default()
        };
        let take = naivepost::produce_stamp::wav_of(&tree, &line, Some("1"), 0)
            .expect("a line has a take path");
        std::fs::create_dir_all(take.parent().unwrap()).unwrap();
        std::fs::write(&take, b"RIFF fake wav bytes, long enough to weigh").unwrap();
    }
    // A stale leftover: it can only be gone if the press really cleared the folder first (§6).
    let stale = tree.clips_dir().join("joined.mkv");
    std::fs::create_dir_all(tree.clips_dir()).unwrap();
    std::fs::write(&stale, b"an older render's join").unwrap();
    let seen: SpawnedArgv = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    naivepost::produce_translate::set_spawn_for_test(scripted_spawn(seen.clone()));

    let window = produce_window(&app_in_round());
    ui::seed_review_cut(&cut);
    seed_page(&window);
    let button =
        ui::line_step_button(&window, "play-button").expect("the run bar drew a play-button");
    button.emit_by_name::<()>("clicked", &[]);
    // The press walks on a worker (§03-shell §1): its answer lands before anything is read.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    common::settle();

    let logs = ui::window::window_logs();
    assert!(
        logs.iter()
            .any(|l| l.starts_with(">>> transcoding ") || l.starts_with(">>> producing ")),
        "the press reached the encode: {:?}",
        logs.iter()
            .filter(|l| l.contains("produce"))
            .collect::<Vec<&String>>()
    );

    let video = tree.final_video("mp4");
    assert!(
        video.is_file(),
        "the run wrote the video at {}",
        video.display()
    );
    assert!(tree.final_stamp().is_file(), "and the stamp beside it");
    assert!(
        tree.final_srt(None).is_file(),
        "§3's `final.srt` for the cues it spoke"
    );
    assert!(
        tree.final_vtt(None).is_file(),
        "and the webvtt the <video> tag reads"
    );
    assert!(tree.final_html().is_file(), "and the tag page");
    assert!(
        tree.clips_dir()
            .join(naivepost::produce_render::final_srt_name())
            .is_file(),
        "{} is §3's scratch sheet",
        tree.clips_dir()
            .join(naivepost::produce_render::final_srt_name())
            .display()
    );
    let join = tree.clips_dir().join(naivepost::produce_details::joined(
        naivepost::produce_render::CLIP_EXT,
    ));
    assert_eq!(
        stale, join,
        "the planted leftover is exactly the file this container's run writes"
    );
    assert!(
        join.is_file(),
        "the stream-copy join §6 names: {}",
        join.display()
    );
    assert_ne!(
        std::fs::read(&join).unwrap(),
        b"an older render's join",
        "§6's sweep cleared the leftover before the run wrote its own join"
    );
    let commands = seen.lock().unwrap();
    assert!(
        commands
            .iter()
            .any(|argv| argv.last().is_some_and(|out| out == join.to_str().unwrap())),
        "and it is a command's own output, not a hopeful path: {:#?}",
        *commands
    );
    let groups = data::scratch_groups();
    assert!(
        logs.iter()
            .any(|l| l.contains("cleared") && l.contains(&format!("{groups} kinds"))),
        "the S1 sweep ran before the encodes: {:?}",
        logs.iter()
            .filter(|l| l.contains("clips"))
            .collect::<Vec<&String>>()
    );
    // `publish.json` was never written by this run, so §5's flag is honest.
    assert!(
        !naivepost::publish::is_written(&tree),
        "a render does not write the upload record"
    );
    window.close();
    common::settle();
}

#[test]
fn sec_08_produce_3_data_s1_a_press_fills_the_folder_the_catalogue_lists() {
    let root = std::env::temp_dir().join(format!("np-sec083-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(run_widget_round);
        app.run_with_args(&["naivepost"]);
    });

    let failure = WIDGET_FAIL.lock().unwrap().take();
    std::fs::remove_dir_all(&root).ok();
    assert!(failure.is_none(), "{}", failure.unwrap_or_default());
}

/// Pins cwd (the page resolves the session from it); a panic comes back as a message, not an abort through C.
fn run_widget_round(app: &adw::Application) {
    CURRENT_APP.with(|held| *held.borrow_mut() = Some(app.clone()));
    let base = std::env::current_dir().expect("cwd pinned before the run");
    let folder = base.join("press");
    std::fs::create_dir_all(&folder).unwrap();
    std::env::set_current_dir(&folder).unwrap();
    let owned = folder.clone();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        check_press_writes_what_the_catalogue_lists(&owned);
    }));
    if outcome.is_err() {
        *WIDGET_FAIL.lock().unwrap() =
            Some("press-fills-the-folder: the press's folder did not match §3".into());
    }
    let app = app.clone();
    glib::idle_add_local(move || {
        app.quit();
        glib::ControlFlow::Break
    });
}

/// §3's groups say what happens to the file on the next ▶.
#[test]
fn sec_08_produce_3_data_s2_kind_sorts_every_entry_into_its_group() {
    let list = data::catalogue();
    for entry in list.iter().filter(|e| e.starts_with("clips/")) {
        assert_eq!(
            data::kind(entry),
            data::Kind::Scratch,
            "{entry} is cleared by every run"
        );
    }
    for entry in list.iter().filter(|e| e.starts_with("final.")) {
        assert_eq!(
            data::Kind::Output,
            data::kind(entry),
            "{entry} stands beside the video"
        );
    }
    assert_eq!(
        data::kind("publish/publish.json"),
        data::Kind::State,
        "the upload record survives ▶ entirely"
    );
    let groups = [data::Kind::Scratch, data::Kind::Output, data::Kind::State];
    for entry in list.iter() {
        assert!(groups.contains(&data::kind(entry)), "{entry} has no group");
    }
}

#[test]
fn sec_08_produce_3_data_s4_the_join_is_matroska_whatever_the_container_and_shared_by_both_commands(
) {
    for (container, code) in [
        (Container::Mp4, "mp4"),
        (Container::Webm, "webm"),
        (Container::Mkv, "mkv"),
    ] {
        let (_root, tree) = common::tree_in(&format!("join-{code}"));
        let settings = Produce {
            container,
            ..Default::default()
        };
        let (tree2, run) = run_over(
            &tree,
            vec![common::seg(0.0, 10.0)],
            Vec::new(),
            settings.clone(),
        );
        let plan = exec::plan(&run, &tree2, &mats(exec::Cues::default()));
        // Frame-exact clips (§5): Matroska whatever the container, so the sound stays uncompressed until the mux.
        let want = tree.clips_dir().join("joined.mkv");
        assert_eq!(
            want,
            tree.clips_dir()
                .join(details::joined(naivepost::produce_render::CLIP_EXT))
        );
        let join = plan
            .join
            .clone()
            .unwrap_or_else(|| panic!("{code}: a run with a clip joins"));
        assert_eq!(
            Some(want.display().to_string()),
            join.argv.last().map(|s| s.to_string()),
            "the {code} run's join is the Matroska stream copy: {:?}",
            join.argv
        );
        assert!(
            plan.mux
                .argv
                .iter()
                .any(|a| *a == want.display().to_string()),
            "the mux's input is the join it just wrote: {:?}",
            plan.mux.argv
        );
    }
}

#[test]
fn sec_08_produce_3_data_s5_no_run_leaves_a_bin_named_join_behind() {
    let (_root, tree) = common::tree_in("join-no-bin");
    let (tree2, run) = run_over(
        &tree,
        vec![common::seg(0.0, 10.0)],
        Vec::new(),
        Produce {
            container: Container::Mkv,
            ..Default::default()
        },
    );
    let spy = Spy::new();
    spy.run(&run, &tree2, &mats(exec::Cues::default()));
    let all = spy.joined();
    assert!(
        !all.contains("joined.bin"),
        "no run writes a `.bin` join:\n{all}"
    );
    assert!(
        all.contains("joined.mkv"),
        "it writes the mkv-named join:\n{all}"
    );
}

#[test]
fn sec_08_produce_3_data_s6_the_cue_sheet_lands_beside_the_video_when_there_are_cues() {
    let line = Entry {
        s: 0.0,
        e: 5.0,
        at: 0.0,
        text: "a spoken line".into(),
        ..Default::default()
    };
    let (tree, run) = run_over(
        &common::tree_in("sheet-yes").1,
        vec![common::seg(0.0, 10.0)],
        vec![line.clone()],
        Produce {
            subtitles: Subtitles::TrackInFile,
            ..Default::default()
        },
    );
    let spy = Spy::new();
    let rendered = spy.run(
        &run,
        &tree,
        &mats(exec::Cues {
            languages: vec![],
            ..Default::default()
        }),
    );
    assert!(
        rendered.ok,
        "the render half reported failure: {rendered:?}"
    );
    assert!(
        tree.final_srt(None).is_file(),
        "{} should exist after a run with cues",
        tree.final_srt(None).display()
    );
    assert!(
        tree.clips_dir()
            .join(naivepost::produce_render::final_srt_name())
            .is_file(),
        "and the scratch sheet §3 lists is there too"
    );

    // No cues at all: nothing beside the video, and the reason is said.
    let (_root2, tree2) = common::tree_in("sheet-no");
    let (tree3, run2) = run_over(
        &tree2,
        vec![common::seg(0.0, 10.0)],
        Vec::new(),
        Produce {
            subtitles: Subtitles::TrackInFile,
            ..Default::default()
        },
    );
    let quiet = Spy::new();
    quiet.run(&run2, &tree3, &mats(exec::Cues::default()));
    assert!(
        !tree3.final_srt(None).is_file(),
        "with no cue there is no track to write: {}",
        tree3.final_srt(None).display()
    );
    assert!(
        quiet
            .logs_vec()
            .iter()
            .any(|l| l.contains(render::no_subtitle_cue_log())),
        "and the absence is logged: {:?}",
        quiet.logs_vec()
    );
}

/// The poster comes off `thumbnail.png`, else `thumbnail-plain.png` (§F5.6 S6); the tag page goes out either way.
#[test]
fn sec_08_produce_3_data_s7_the_poster_is_made_from_the_thumbnail_that_exists() {
    let (_root, tree) = common::tree_in("poster");
    std::fs::create_dir_all(tree.final_jpg().parent().unwrap()).unwrap();
    std::fs::write(tree.final_video("mp4"), b"a video").unwrap();
    let calls: Rc<RefCell<Vec<Vec<String>>>> = Rc::new(RefCell::new(Vec::new()));
    let leg_calls = calls.clone();
    let leg: Box<naivepost::produce_tag_page::MakePoster> = Box::new(move |argv: &[String]| {
        leg_calls.borrow_mut().push(argv.to_vec());
        if let Some(out) = argv.last() {
            let _ = std::fs::write(Path::new(out), b"a jpeg poster");
        }
        Ok(())
    });
    let logs = Rc::new(RefCell::new(Vec::new()));
    let log_store = logs.clone();

    // Nothing drawn yet: no poster, the reason said, the page still written.
    let page = naivepost::produce_tag_page::build_and_write(
        &tree,
        Container::Mp4,
        Codec::H264,
        "en",
        &[],
        &*leg,
        |line| log_store.borrow_mut().push(line.to_string()),
    );
    assert!(
        page.written,
        "the tag page is written even with no poster: {page:?}"
    );
    assert!(
        calls.borrow().is_empty(),
        "no poster was asked for: {:?}",
        calls.borrow()
    );
    assert!(
        logs.borrow()
            .iter()
            .any(|l| l.contains("no thumbnail has been drawn yet")),
        "and that is said: {:?}",
        logs.borrow()
    );
    assert!(
        !tree.final_jpg().is_file(),
        "so §3's final.jpg is simply absent"
    );

    // Now draw one (the printed picture) and run again: the poster is JPEG 90 off it, at §3's path.
    std::fs::create_dir_all(tree.publish_dir()).unwrap();
    std::fs::write(tree.thumbnail_png(), b"the printed thumbnail").unwrap();
    // A plain frame standing too does not win: the printed picture is the one §F5.5 names.
    std::fs::write(tree.thumbnail_plain_png(), b"the same frame, unlettered").unwrap();
    let page = naivepost::produce_tag_page::build_and_write(
        &tree,
        Container::Mp4,
        Codec::H264,
        "en",
        &[],
        &*leg,
        |line| log_store.borrow_mut().push(line.to_string()),
    );
    assert!(page.written);
    let argv = calls.borrow().last().cloned().unwrap_or_default();
    assert!(
        argv.iter().any(|a| a.ends_with("thumbnail.png")),
        "the source is the drawn thumbnail: {argv:?}"
    );
    assert_eq!(
        Some(&tree.final_jpg().display().to_string()),
        argv.last(),
        "and the output is §3's jpg"
    );
    assert!(tree.final_jpg().is_file(), "which is really on disk now");
    assert!(
        argv.windows(2)
            .any(|w| w[0] == "-q:v" && w[1] == naivepost::produce_embed::POSTER_QSCALE),
        "the ladder rung §F5.5 asks for: {argv:?}"
    );

    // Only the plain frame: still a poster, photographed off the unlettered frame.
    std::fs::remove_file(tree.thumbnail_png()).unwrap();
    let page = naivepost::produce_tag_page::build_and_write(
        &tree,
        Container::Mp4,
        Codec::H264,
        "en",
        &[],
        &*leg,
        |line| log_store.borrow_mut().push(line.to_string()),
    );
    assert!(
        page.poster,
        "the plain frame is a legitimate poster: {page:?}"
    );
    let argv = calls.borrow().last().cloned().unwrap_or_default();
    assert!(
        argv.iter().any(|a| a.ends_with("thumbnail-plain.png")),
        "photographed off the unlettered frame: {argv:?}"
    );

    // Neither file: no poster, the reason said, and §3's jpg is simply absent.
    std::fs::remove_file(tree.thumbnail_plain_png()).unwrap();
    std::fs::remove_file(tree.final_jpg()).unwrap();
    let page = naivepost::produce_tag_page::build_and_write(
        &tree,
        Container::Mp4,
        Codec::H264,
        "en",
        &[],
        &*leg,
        |line| log_store.borrow_mut().push(line.to_string()),
    );
    assert!(
        !page.poster && page.written,
        "the page survives its picture's absence: {page:?}"
    );
    assert!(!tree.final_jpg().is_file(), "and nothing invented one");
}

/// §5's rule that makes `publish/publish.json` §3's odd one out: ▶ never touches it.
#[test]
fn sec_08_produce_3_data_s8_publish_json_survives_a_render() {
    let (_root, tree) = common::tree_in("publish-survives");
    let record = Publish {
        title: "kept by the person".into(),
        own: true,
        ..Default::default()
    };
    naivepost::publish::save(&record, &tree).expect("the record is written");
    let before = std::fs::read(tree.publish_json()).unwrap();
    assert!(
        naivepost::publish::is_written(&tree),
        "and it counts as written"
    );

    let (tree2, run) = run_over(
        &tree,
        vec![common::seg(0.0, 10.0)],
        vec![Entry {
            s: 0.0,
            e: 4.0,
            at: 0.0,
            text: "a line".into(),
            ..Default::default()
        }],
        Produce::default(),
    );
    let spy = Spy::new();
    spy.run(&run, &tree2, &mats(exec::Cues::default()));
    assert_eq!(
        std::fs::read(tree.publish_json()).unwrap(),
        before,
        "the render rewrote the upload record"
    );
    assert_eq!(
        naivepost::publish::load(&tree).unwrap().title,
        "kept by the person"
    );
}

/// §6: everything in `clips/` goes, the folder stays, and the log says how many kinds the sweep covers.
#[test]
fn sec_08_produce_3_data_s9_the_scratch_sweep_clears_every_clips_kind() {
    let (_root, tree) = common::tree_in("sweep");
    let scratch = tree.clips_dir();
    std::fs::create_dir_all(scratch.join("leftover.frames")).unwrap();
    for name in [
        "c000_ab12.mp4",
        "c000_ab12.srt",
        "c000_t01.svg",
        "ranks-filled.svg",
        "joined.mp4",
    ] {
        std::fs::write(scratch.join(name), b"an older render's leftovers").unwrap();
    }
    let (tree2, run) = run_over(
        &tree,
        vec![common::seg(0.0, 10.0)],
        Vec::new(),
        Produce::default(),
    );
    let spy = Spy::new();
    spy.run(&run, &tree2, &mats(exec::Cues::default()));
    // The sweep is S1, so leftovers are judged as the run saw them.
    let left: Vec<String> = std::fs::read_dir(&scratch)
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .map(|p| p.display().to_string())
                .collect()
        })
        .unwrap_or_default();
    for stale in ["c000_ab12.srt", "c000_t01.svg", "ranks-filled.svg"] {
        let path = scratch.join(stale);
        assert!(
            !left.contains(&path.display().to_string()),
            "{stale} survived the sweep: {left:?}"
        );
    }
    // A `joined.mp4` is a leftover (the join is `joined.mkv`, §5): swept, and this run writes its own.
    assert!(
        !scratch.join("joined.mp4").exists(),
        "the older join was swept: {left:?}"
    );
    assert_eq!(
        std::fs::read(scratch.join("joined.mkv")).ok(),
        Some(b"a rendered file of some length".to_vec()),
        "this run wrote its own join"
    );
    assert!(
        scratch.is_dir(),
        "the folder itself stays: the run writes into it seconds later"
    );
    let groups = data::scratch_groups();
    assert_eq!(
        groups,
        data::catalogue()
            .iter()
            .filter(|e| data::kind(e) == data::Kind::Scratch)
            .count(),
        "the count the log quotes is the catalogue's own"
    );
    assert!(
        spy.logs_vec()
            .iter()
            .any(|l| l.contains("cleared") && l.contains(&format!("{groups} kinds"))),
        "the S1 line names the sweep it made: {:?}",
        spy.logs_vec()
    );
    // The sweep is `render::clear_scratch`'s own contract: files go, folder stays.
    let (_root2, tree2) = common::tree_in("sweep-direct");
    let bare = tree2.clips_dir();
    std::fs::create_dir_all(&bare).unwrap();
    std::fs::write(bare.join("stray.txt"), b"left by a run that was cancelled").unwrap();
    assert_eq!(
        1,
        naivepost::produce_render::clear_scratch(&tree2.clips_dir()).expect("the sweep reports"),
        "one file went"
    );
    assert!(bare.is_dir(), "the folder itself stays");
    assert_eq!(
        0,
        std::fs::read_dir(&bare).unwrap().count(),
        "and nothing is inside it"
    );
}

fn run_over(
    tree: &Tree,
    segs: Vec<Seg>,
    lines: Vec<Entry>,
    settings: Produce,
) -> (Tree, flow::Run) {
    let run = crate::common::produce_run(
        Some(naivepost::cut::Cut {
            segs,
            aspect: "16:9".into(),
            ..Default::default()
        }),
        tree,
        lines,
        settings,
        &project(),
        Some(Publish::default()),
        "1".to_string(),
    );
    (tree.clone(), run)
}

fn no_fx(_: &Seg) -> Vec<naivepost::cut::Fx> {
    Vec::new()
}
fn any_source(clip: &render::Clip) -> Option<(String, f64)> {
    Some(("/media/take.mp4".to_string(), clip.seg_s))
}
fn no_wav(_: &Entry) -> Option<PathBuf> {
    None
}
fn seconds_2_5(_: &Entry) -> Option<f64> {
    Some(2.5)
}
fn no_words(_: &render::Clip) -> Vec<subs::Word> {
    Vec::new()
}
fn sources() -> Vec<Source> {
    project().sources
}
fn missing_is_gone(_: &str) -> bool {
    true
}
fn no_translate(
    _m: &str,
    n: &[usize],
) -> Result<std::collections::BTreeMap<usize, String>, String> {
    Ok(n.iter().map(|i| (*i, format!("translated {i}"))).collect())
}

fn mats<'a>(cues: exec::Cues) -> exec::Materials<'a> {
    exec::Materials {
        exists: &missing_is_gone,
        fx_for: &no_fx,
        src_shape: (1920, 1080),
        wav_of: &no_wav,
        source_file: &any_source,
        on_recording: true,
        footage_left: &render::unknown_footage,
        filmed_runs: &[],
        base_of: &|_seg| String::new(),
        wav_seconds: &seconds_2_5,
        cues,
        words: &no_words,
        translate: &no_translate,
        sources: &sources,
        probe: &|_file| None,
    }
}

/// One walk's record: every argv spawned and line logged; the spawner writes the file each command names last.
#[derive(Clone, Default)]
struct Spy {
    argv: SpawnedSteps,
    logs: Rc<RefCell<Vec<String>>>,
}

impl Spy {
    fn new() -> Spy {
        Spy::default()
    }

    fn run(&self, run: &flow::Run, tree: &Tree, materials: &exec::Materials) -> flow::Rendered {
        let argv = self.argv.clone();
        let logs = self.logs.clone();
        exec::run_render(
            run,
            tree,
            materials,
            |line| logs.borrow_mut().push(line.to_string()),
            |_line| Ok(()),
            |_at, _which| true,
            |command: &exec::Command| {
                argv.borrow_mut()
                    .push((command.step.to_string(), command.argv.clone()));
                if let Some(out) = command.argv.last() {
                    let path = Path::new(out);
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(path, b"a rendered file of some length");
                }
                Ok(())
            },
        )
    }

    fn joined(&self) -> String {
        self.argv
            .borrow()
            .iter()
            .map(|(_, args)| args.join(" "))
            .collect::<Vec<String>>()
            .join("\n")
    }

    fn logs_vec(&self) -> Vec<String> {
        self.logs.borrow().clone()
    }
}
