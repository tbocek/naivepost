//! F1.6 S6, the text gate (spec/04-prepare.md): scene changes judged by the decision model, same-text ones
//! dropped, unseen text changes found by halving; the live half's fake judges by comparing the two pictures.

use std::sync::Arc;

use naivepost::clock::frame_name;
use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::settings::{self, Conf, Paths};
use naivepost::text_gate::{self, Found};

use crate::common;

/// The screen's text at each second: A until 12, B until 47.3, C after; a scroll from 70 to 71 (D, E, F).
fn text_at(at: f64) -> &'static str {
    match at {
        t if t < 12.0 => "A",
        t if t < 47.3 => "B",
        t if t < 70.0 => "C",
        t if t < 70.5 => "D",
        t if t < 71.0 => "E",
        _ => "F",
    }
}

/// Unscored changes with the back-off off (longest wait = [`text_gate::PROBE_GAP_S`]).
fn unscored(rough: &[f64]) -> Vec<(f64, f64)> {
    rough.iter().map(|at| (*at, 0.0)).collect()
}

#[test]
fn f1_6_s6_the_gate_keeps_real_changes_drops_false_ones_and_finds_quiet_ones() {
    // The pixel pass saw 12 and the scroll's start, missed the quiet 47.3, and called a webcam move at 30 a change.
    let rough = [12.0, 30.0, 70.0];
    let mut asked = 0;
    let mut judge = |a: f64, b: f64| -> Result<bool, String> {
        asked += 1;
        Ok(text_at(a) != text_at(b))
    };
    let gate = text_gate::run_backed(
        &unscored(&rough),
        90.0,
        0.25,
        text_gate::PROBE_GAP_S,
        &mut judge,
        &mut |_| {},
    )
    .expect("the gate runs");
    let at: Vec<f64> = gate.changes.iter().map(|(at, _)| *at).collect();
    assert_eq!(
        (gate.kept, gate.dropped),
        (2, 1),
        "12 and 70 kept, the webcam's 30 dropped: {gate:?}"
    );
    assert!(
        at.iter().all(|t| (*t - 30.0).abs() > 1.0),
        "nothing at the webcam move: {at:?}"
    );
    assert!(
        at.iter().any(|t| (12.0..=12.25).contains(t)),
        "the slide switch: {at:?}"
    );
    let quiet = gate
        .changes
        .iter()
        .find(|(t, found)| *found == Found::Text && (47.3..=48.3).contains(t));
    assert!(
        quiet.is_some(),
        "the quiet change at 47.3 found within a second: {gate:?}"
    );
    let scroll: Vec<f64> = at
        .iter()
        .copied()
        .filter(|t| (69.0..73.0).contains(t))
        .collect();
    assert_eq!(
        scroll.len(),
        1,
        "the scroll is one change, not three: {at:?}"
    );
    assert!(scroll[0] >= 71.0, "kept as its settled end: {scroll:?}");
    assert_eq!(gate.calls, asked);
    assert!(
        asked < 40,
        "a handful of judges for 90 s, not one per frame: {asked}"
    );
}

#[test]
fn f1_6_s6_the_gate_says_how_far_it_has_got_after_every_judge() {
    let mut asked = 0;
    let mut judge = |a: f64, b: f64| -> Result<bool, String> {
        asked += 1;
        Ok(text_at(a) != text_at(b))
    };
    let mut reports: Vec<text_gate::Reached> = Vec::new();
    let gate = text_gate::run_backed(
        &unscored(&[12.0, 30.0, 70.0]),
        90.0,
        0.25,
        text_gate::PROBE_GAP_S,
        &mut judge,
        &mut |at| reports.push(at),
    )
    .expect("the gate runs");
    let fractions: Vec<f64> = reports.iter().map(|at| at.fraction()).collect();
    assert!(
        reports.len() >= 3 + 4,
        "one report per pixel change and per probed pair: {reports:?}"
    );
    assert!(
        fractions.windows(2).all(|pair| pair[1] >= pair[0]),
        "the bar only moves forward: {fractions:?}"
    );
    assert!(
        reports
            .iter()
            .filter(|at| at.pass == 1)
            .all(|at| at.fraction() <= 0.5),
        "the first pass fills the first half: {reports:?}"
    );
    let last = reports.last().unwrap();
    assert!(
        last.fraction() > 0.95,
        "the last probe ends the bar: {last:?}"
    );
    assert_eq!(last.judges, gate.calls);
    assert_eq!(
        last.words(),
        format!("pass 2 of 2, 1:30 of 1:30, {} judge(s)", gate.calls)
    );
}

#[test]
fn f1_6_s6_a_judge_that_never_answers_leaves_the_pixel_pass() {
    let mut judge = |_: f64, _: f64| -> Result<bool, String> { Err("connection refused".into()) };
    let gave_up = text_gate::run_backed(
        &unscored(&[12.0, 30.0]),
        90.0,
        0.25,
        text_gate::PROBE_GAP_S,
        &mut judge,
        &mut |_| {},
    );
    assert_eq!(
        gave_up,
        Err("connection refused".to_string()),
        "three dead calls and it stops"
    );
}

/// A fake LLM calling `judge_text` with whether the two pictures' bytes differ, keeping each ask's model.
fn fake_judge() -> (String, common::Fake) {
    let fake = common::Fake::answering(|seen| {
        let body: serde_json::Value = serde_json::from_str(&seen.body).unwrap_or_default();
        let images: Vec<String> = body["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|m| m["content"].as_array().cloned().unwrap_or_default())
            .filter_map(|part| part["image_url"]["url"].as_str().map(str::to_string))
            .collect();
        let changed = images.len() == 2 && images[0] != images[1];
        let args = format!("{{\\\"changed\\\":{changed},\\\"what\\\":\\\"compared\\\"}}");
        format!(
            "{{\"choices\":[{{\"message\":{{\"content\":\"\",\"tool_calls\":[{{\"function\":{{\"name\":\"judge_text\",\"arguments\":\"{args}\"}}}}]}}}}]}}"
        )
        .into()
    });
    (fake.url(), fake)
}

fn models(fake: &common::Fake) -> Vec<String> {
    fake.seen()
        .iter()
        .map(|seen| {
            let body: serde_json::Value = serde_json::from_str(&seen.body).unwrap_or_default();
            body["model"].as_str().unwrap_or_default().to_string()
        })
        .collect()
}

/// One 60 s lecture: frames on the 250 ms grid (each picture's bytes its text), a pixel pass that saw 12 and 30.
fn lecture_scene(
    url: String,
) -> (
    std::path::PathBuf,
    std::path::PathBuf,
    Paths,
    Conf,
    Project,
    Tree,
) {
    let root = common::temp_dir_tagged("text-gate");
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(session.join("sources")).unwrap();
    std::fs::write(session.join("sources/lecture.mkv"), b"mkv").unwrap();
    let paths = Paths {
        config_dir: root.join("cfg/naivepost"),
        data_dir: root.join("data/naivepost"),
    };
    let mut conf = Conf::default();
    conf.server = url;
    conf.model = "qwen".into();
    let project = Project {
        sources: vec![Source {
            path: "project:sources/lecture.mkv".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    naivepost::project::save(&project, &session).unwrap();
    let tree = Tree::new(&session).unwrap();
    let (frames, scaled) = (tree.frames_dir("lecture"), tree.llm_frames_dir("lecture"));
    std::fs::create_dir_all(&frames).unwrap();
    std::fs::create_dir_all(&scaled).unwrap();
    for step in 0..240 {
        let at = step as f64 * 0.25;
        std::fs::write(frames.join(format!("{}.jpg", frame_name(at))), text_at(at)).unwrap();
        std::fs::write(
            scaled.join(naivepost::describe::scaled_name(0.0, at)),
            text_at(at),
        )
        .unwrap();
    }
    std::fs::write(tree.scenes_tsv("lecture"), "12.000\t9.1\n30.000\t1.2\n").unwrap();
    settings::save(&paths, &conf).unwrap();
    (root, session, paths, conf, project, tree)
}

#[test]
fn f1_6_s6_the_walk_moves_the_bar_while_the_gate_judges() {
    let _scene = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (url, _asks) = fake_judge();
    let (root, session, _paths, _conf, project, _tree) = lecture_scene(url);
    std::env::set_var("XDG_CONFIG_HOME", root.join("cfg"));
    std::env::set_var("XDG_DATA_HOME", root.join("data"));
    naivepost::startup::set_open_dir(&session);

    let mut queue = naivepost::runqueue::Queue::new();
    let mut seen: Vec<(f64, String)> = Vec::new();
    let drive = naivepost::run_stages::drive_walk_watched_for_test(
        &[text_gate::stage(&project)],
        &mut queue,
        |_| {},
        &[],
        &mut |queue, _| seen.push((queue.fraction(), queue.text_and_tip().0)),
    );
    crate::common::park_env("XDG_CONFIG_HOME");
    crate::common::park_env("XDG_DATA_HOME");

    assert!(
        matches!(drive, naivepost::run_stages::Drive::Done { ran: 1, .. }),
        "{drive:?}"
    );
    // The row names itself the moment it starts, before its first judge.
    let first = seen
        .iter()
        .find(|(_, line)| line.contains("lecture"))
        .expect("the status named the recording");
    assert!(
        first.1.ends_with("reading the text of lecture"),
        "the first status for the row is its own label: {seen:?}"
    );
    let inside: Vec<&(f64, String)> = seen
        .iter()
        .filter(|(fraction, _)| *fraction > 0.0 && *fraction < 1.0)
        .collect();
    assert!(
        inside.len() >= 5,
        "the bar moved inside the one row, once per judge: {seen:?}"
    );
    assert!(
        inside.windows(2).all(|pair| pair[1].0 >= pair[0].0),
        "and only forward: {seen:?}"
    );
    assert!(
        inside.iter().any(|(_, line)| line
            .contains("reading the text of lecture \u{b7} pass 2/2 \u{b7} ")
            && line.contains("/1:00 \u{b7} ")),
        "the status line says where the gate is: {seen:?}"
    );
}

#[test]
fn f1_6_s6_the_live_gate_writes_textscenes_and_describe_reads_them() {
    let (url, asks) = fake_judge();
    let (_root, _session, paths, mut conf, _project, tree) = lecture_scene(url);

    // No decision model: the gate still runs, judged by the main model.
    let mut said = Vec::new();
    let main = text_gate::gate_source(
        &tree,
        &paths,
        &conf,
        "lecture",
        0,
        &mut |l| said.push(l.to_string()),
        &mut |_| {},
    )
    .expect("the gate runs without a decision model");
    let before = models(&asks).len();
    assert!(before > 0, "the main model was asked");
    assert_eq!(before, main.calls, "every judge went over the wire");
    assert!(
        models(&asks).iter().all(|model| model == "qwen"),
        "no decision model, so the main model judged: {:?}",
        models(&asks)
    );
    said.clear();

    conf.decision_model = "clef".into();
    settings::save(&paths, &conf).unwrap();
    let mut reports = Vec::new();
    let gate = text_gate::gate_source(
        &tree,
        &paths,
        &conf,
        "lecture",
        0,
        &mut |l| said.push(l.to_string()),
        &mut |at| reports.push(at),
    )
    .expect("the gate ran");
    let at: Vec<f64> = gate.changes.iter().map(|(at, _)| *at).collect();
    assert_eq!(
        gate.dropped, 1,
        "the webcam's 30 was the same text: {said:?}"
    );
    assert!(
        at.iter().any(|t| (47.3..=48.3).contains(t)),
        "the quiet change found: {at:?}"
    );
    assert!(
        said.iter()
            .any(|l| l.contains("text gate:") && l.contains("1 dropped")),
        "said: {said:?}"
    );
    let asked = models(&asks).len();
    assert_eq!(
        asked - before,
        gate.calls,
        "the decision model is a different cache key, so it was asked anew"
    );
    let last = reports.last().expect("the gate said how far it had got");
    assert_eq!(
        last.judges, gate.calls,
        "the last report counts every judge: {last:?}"
    );
    assert_eq!(last.pass, 2, "it ended in the probing pass: {last:?}");
    assert!(
        models(&asks)[before..].iter().all(|model| model == "clef"),
        "every judge went to the decision model"
    );

    let described = naivepost::describe::read_changes(&tree, "lecture");
    assert_eq!(
        described,
        at.iter()
            .map(|t| (t * 1000.0).round() / 1000.0)
            .collect::<Vec<_>>()
    );
    assert!(std::fs::read_to_string(text_gate::path(&tree, "lecture"))
        .unwrap()
        .contains("\ttext\n"));

    // A rerun asks nothing: every answer is in the cache, keyed on the two pictures.
    text_gate::gate_source(&tree, &paths, &conf, "lecture", 0, &mut |_| {}, &mut |_| {})
        .expect("the gate ran again");
    assert_eq!(
        models(&asks).len(),
        asked,
        "the rerun was answered from the cache"
    );

    // A newer pixel pass makes the gate's file stale: describe goes back to it until the gate runs again.
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(tree.scenes_tsv("lecture"), "12.000\t9.1\n").unwrap();
    assert_eq!(
        naivepost::describe::read_changes(&tree, "lecture"),
        vec![12.0]
    );
}

/// A fake LLM of `slots` slots, one thread per connection, keeping the most asks it held at once.
fn fake_slots(slots: u32) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let seen = most.clone();
    let fake = common::Fake::answering(move |asked| {
        if asked.path.contains("/health") {
            return format!("{{\"status\":\"ok\",\"slots\":{slots}}}").into();
        }
        most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(30));
        now.fetch_sub(1, Ordering::SeqCst);
        "{\"choices\":[{\"message\":{\"content\":\"ok\",\"tool_calls\":[{\"function\":{\"name\":\"judge_text\",\"arguments\":\"{\\\"changed\\\":false,\\\"what\\\":\\\"same\\\"}\"}}]}}]}".into()
    });
    (fake.url(), seen)
}

fn three_recordings(slots: u32) -> (naivepost::run_stages::Drive, usize, usize, Vec<String>) {
    let (url, most) = fake_slots(slots);
    let (root, session, paths, conf, mut project, tree) = lecture_scene(url);
    project.sources.clear();
    for lane in ["one", "two", "three"] {
        std::fs::write(session.join(format!("sources/{lane}.mkv")), b"mkv").unwrap();
        project.sources.push(Source {
            path: format!("project:sources/{lane}.mkv"),
            footage: true,
            ..Default::default()
        });
        let (frames, scaled) = (tree.frames_dir(lane), tree.llm_frames_dir(lane));
        std::fs::create_dir_all(&frames).unwrap();
        std::fs::create_dir_all(&scaled).unwrap();
        for step in 0..240 {
            let at = step as f64 * 0.25;
            std::fs::write(frames.join(format!("{}.jpg", frame_name(at))), "A").unwrap();
            std::fs::write(scaled.join(naivepost::describe::scaled_name(0.0, at)), "A").unwrap();
        }
    }
    naivepost::project::save(&project, &session).unwrap();
    settings::save(&paths, &conf).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", root.join("cfg"));
    std::env::set_var("XDG_DATA_HOME", root.join("data"));
    naivepost::startup::set_open_dir(&session);
    let mut lines = Vec::new();
    let drive = naivepost::run_stages::drive_walk_watched_for_test(
        &[text_gate::stage(&project)],
        &mut naivepost::runqueue::Queue::new(),
        |_| {},
        &[],
        &mut |queue, _| lines.push(queue.text_and_tip().0),
    );
    crate::common::park_env("XDG_CONFIG_HOME");
    crate::common::park_env("XDG_DATA_HOME");
    let written = ["one", "two", "three"]
        .iter()
        .filter(|lane| text_gate::path(&tree, lane).exists())
        .count();
    (
        drive,
        most.load(std::sync::atomic::Ordering::SeqCst),
        written,
        lines,
    )
}

#[test]
fn f1_6_s6_recordings_are_judged_side_by_side_up_to_the_servers_slots() {
    let _scene = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (drive, most, written, lines) = three_recordings(2);
    assert!(
        matches!(drive, naivepost::run_stages::Drive::Done { ran: 3, .. }),
        "{drive:?}"
    );
    assert_eq!(most, 2, "two slots, two asks on the wire");
    assert_eq!(written, 3, "every recording got its answer");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("2 at once \u{b7} 3/3 recordings, ")
                && line.contains(" judge(s)")),
        "the status line counts the whole stage, not one row: {lines:?}"
    );

    let (drive, most, written, _) = three_recordings(1);
    assert!(
        matches!(drive, naivepost::run_stages::Drive::Done { ran: 3, .. }),
        "{drive:?}"
    );
    assert_eq!(most, 1, "one slot, one ask at a time");
    assert_eq!(written, 3);
}

fn three_transcripts(url: String) -> (std::path::PathBuf, Project, Tree) {
    let (root, session, paths, conf, mut project, tree) = lecture_scene(url);
    project.sources.clear();
    for lane in ["one", "two", "three"] {
        project.sources.push(Source {
            path: format!("project:sources/{lane}.mkv"),
            footage: true,
            ..Default::default()
        });
        let rows = tree.transcript_tsv(lane);
        std::fs::create_dir_all(rows.parent().unwrap()).unwrap();
        std::fs::write(
            rows,
            format!("1.00\t5.00\tSPEAKER_00\twas in der aufnahme {lane} gesagt worden ist\n"),
        )
        .unwrap();
    }
    naivepost::project::save(&project, &session).unwrap();
    settings::save(&paths, &conf).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", root.join("cfg"));
    std::env::set_var("XDG_DATA_HOME", root.join("data"));
    naivepost::startup::set_open_dir(&session);
    (root, project, tree)
}

/// Fix's rows run side by side up to the slots; the placement before them and the merge after stay in place.
#[test]
fn f1_8_recordings_are_fixed_side_by_side_up_to_the_servers_slots() {
    let _scene = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (url, most) = fake_slots(2);
    let (_root, project, tree) = three_transcripts(url);
    let mut queue = naivepost::runqueue::Queue::new();
    let stage = naivepost::fix_call::stage(&project);
    let first_text = stage
        .tasks
        .iter()
        .position(|task| task.program == naivepost::run_stages::TEXT_TASK)
        .expect("a fix row");
    let drive = naivepost::run_stages::drive_walk_watched_for_test(
        &[naivepost::run_stages::Stage {
            tasks: stage.tasks[first_text..first_text + 3].to_vec(),
            ..stage
        }],
        &mut queue,
        |_| {},
        &[],
        &mut |_, _| {},
    );
    crate::common::park_env("XDG_CONFIG_HOME");
    crate::common::park_env("XDG_DATA_HOME");
    assert!(
        matches!(drive, naivepost::run_stages::Drive::Done { ran: 3, .. }),
        "{drive:?}"
    );
    assert_eq!(most.load(std::sync::atomic::Ordering::SeqCst), 2);
    for lane in ["one", "two", "three"] {
        assert!(
            tree.transcript_fixed_tsv(lane).exists(),
            "{lane} got its file"
        );
    }
}

#[test]
fn f5_4_translation_batches_go_side_by_side_up_to_the_servers_slots() {
    let _scene = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for (slots, expected) in [(2, 2), (1, 0)] {
        let (url, most) = fake_slots(slots);
        let (_root, _project, tree) = three_transcripts(url);
        let asks: Vec<(String, Vec<usize>)> = (1..=4)
            .map(|n| (format!("TRANSLATE {n}"), vec![n]))
            .collect();
        naivepost::produce_translate_ask::warm(&tree, &asks, &mut |_| {});
        crate::common::park_env("XDG_CONFIG_HOME");
        crate::common::park_env("XDG_DATA_HOME");
        assert_eq!(
            most.load(std::sync::atomic::Ordering::SeqCst),
            expected,
            "{slots} slot(s)"
        );
    }
}

#[test]
fn sec_03_shell_5_the_llm_row_says_the_servers_slots() {
    let _scene = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (url, _) = fake_slots(4);
    let (_root, _project, _tree) = three_transcripts(url);
    let said = naivepost::settings_probe::probe("llm", "").expect("the row answers");
    crate::common::park_env("XDG_CONFIG_HOME");
    crate::common::park_env("XDG_DATA_HOME");
    assert!(said.contains("4 slot(s)"), "{said}");
}

/// After three SAME in a row one change per wait is judged, the wait doubling to the longest a change may go unseen.
#[test]
fn f1_6_s6_a_recording_where_nothing_changes_is_judged_less_and_less_often() {
    let rough: Vec<(f64, f64)> = (1..=299).map(|i| (i as f64 * 12.0, 1.5)).collect();
    let duration = 3600.0;
    let mut even = 0;
    text_gate::run_backed(
        &rough,
        duration,
        0.25,
        text_gate::PROBE_GAP_S,
        &mut |_, _| {
            even += 1;
            Ok(false)
        },
        &mut |_| {},
    )
    .expect("the gate runs");
    let mut backed = 0;
    let gate = text_gate::run_backed(
        &rough,
        duration,
        0.25,
        text_gate::UNSEEN_S,
        &mut |_, _| {
            backed += 1;
            Ok(false)
        },
        &mut |_| {},
    )
    .expect("the gate runs");
    assert!(
        even >= 299 + 170,
        "without the back-off every change and every 20 s is judged: {even}"
    );
    assert!(
        backed * 5 < even,
        "the back-off asks a fraction of that: {backed} against {even}"
    );
    assert!(gate.changes.is_empty(), "nothing changed: {gate:?}");
    assert_eq!(
        gate.dropped + gate.skipped,
        299,
        "every pixel change is judged SAME or skipped: {gate:?}"
    );
    assert!(gate.skipped > 200, "most were not judged: {gate:?}");
    assert!(
        text_gate::done_log("cam", &gate).contains("not judged"),
        "the log says so"
    );
}

/// The strongest pixel change of a wait is the one judged, and the probes go back to 20 s.
#[test]
fn f1_6_s6_the_first_change_puts_the_back_off_back() {
    // A until 900, then B, C, D a few seconds apart; the pixel pass saw the switches (score 30) among movements (1.5).
    let text = |at: f64| match at {
        t if t < 900.0 => "A",
        t if t < 905.0 => "B",
        t if t < 912.0 => "C",
        _ => "D",
    };
    let mut rough: Vec<(f64, f64)> = (1..=74).map(|i| (i as f64 * 12.0, 1.5)).collect();
    rough.extend([(900.0, 30.0), (905.0, 30.0), (912.0, 30.0)]);
    rough.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let gate = text_gate::run_backed(
        &rough,
        1200.0,
        0.25,
        text_gate::UNSEEN_S,
        &mut |a, b| Ok(text(a) != text(b)),
        &mut |_| {},
    )
    .expect("the gate runs");
    let at: Vec<f64> = gate.changes.iter().map(|(at, _)| *at).collect();
    for slide in [900.0, 905.0, 912.0] {
        assert!(
            at.iter().any(|t| (*t - slide).abs() <= 1.0),
            "the slide at {slide}: {at:?}"
        );
    }
    assert_eq!(at.len(), 3, "and nothing else: {at:?}");
}

#[test]
fn f1_6_s6_a_quiet_change_inside_a_long_wait_is_found_by_halving() {
    let gate = text_gate::run_backed(
        &[],
        1800.0,
        0.25,
        text_gate::UNSEEN_S,
        &mut |a, b| Ok((a < 1234.5) != (b < 1234.5)),
        &mut |_| {},
    )
    .expect("the gate runs");
    let at: Vec<f64> = gate.changes.iter().map(|(at, _)| *at).collect();
    assert!(
        at.len() == 1 && (1234.5..=1235.5).contains(&at[0]),
        "{at:?}"
    );
    assert!(gate.calls < 60, "found with few judges: {}", gate.calls);
}

/// §04 F1.6 S6 / §09 §2 S8: three failed judges in a row end the gate, even after some answered.
#[test]
fn f1_6_s6_a_server_that_goes_away_part_way_is_given_up_on() {
    // A long recording with many pixel-pass changes: dozens of judges if nothing stops them.
    let rough: Vec<(f64, f64)> = (1..60).map(|n| (f64::from(n) * 10.0, 50.0)).collect();
    let mut asked = 0usize;
    let outcome = text_gate::run_backed(
        &rough,
        600.0,
        0.25,
        text_gate::UNSEEN_S,
        &mut |_a, _b| {
            asked += 1;
            if asked <= 2 {
                Ok(false)
            } else {
                Err("llm (http://127.0.0.1:9) is not answering".to_string())
            }
        },
        &mut |_| {},
    );
    assert!(outcome.is_err(), "the gate gave up: {outcome:?}");
    assert_eq!(
        asked, 5,
        "two answers, then three failures in a row, and no more"
    );
}
