//! §09-llm-and-tools#10-every-request-timed-new — the timing columns of `requests.tsv` and the per-service line a
//! run ends with. Timestamps are literal epoch ms; column indices come from `requests::HEADER`.

use std::path::PathBuf;

use naivepost::layout::Tree;
use naivepost::request_timing as rt;
use naivepost::requests::{self, Outcome, Request, Service};

use crate::common;

fn project(tag: &str) -> (PathBuf, Tree) {
    let root = std::env::temp_dir().join(format!(
        "naivepost-request-timing-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    (root, Tree::new(&dir).unwrap())
}

fn column(name: &str) -> usize {
    requests::HEADER
        .split('\t')
        .position(|field| field == name)
        .unwrap_or_else(|| panic!("no {name} column in {}", requests::HEADER))
}

/// A row with no time on the wire, so cache rows can tell "never went out" from "instant".
fn base(service: Service, step: &str, kind: &str) -> Request {
    Request {
        started: "2026-09-24 10:00:00.000".to_string(),
        run: "0924-100000-prepare.html".to_string(),
        step: step.to_string(),
        job: kind.to_string(),
        service,
        model: "qwen-vl".to_string(),
        kind: kind.to_string(),
        sent_bytes: Some(4096),
        images: Some(2),
        received_bytes: Some(512),
        tokens_in: Some(900),
        tokens_out: Some(40),
        ..Default::default()
    }
}

fn worked(service: Service, step: &str, kind: &str, on_wire_s: f64) -> Request {
    Request {
        on_wire_s: Some(on_wire_s),
        first_byte_s: Some((on_wire_s / 2.0).min(on_wire_s)),
        ..base(service, step, kind)
    }
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s0_the_item_under_test_is_named() {}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s1_the_four_timings_are_captured() {
    assert_eq!(
        requests::HEADER.split('\t').count(),
        18,
        "{}",
        requests::HEADER
    );
    for name in ["wait_s", "first_byte_s", "on_wire_s", "thinking_s"] {
        assert!(column(name) < 18, "{name} is not a column");
    }

    // Queued 4 s behind the gate (§4), out at t=100000, first byte 1.5 s later, done 20 s after
    // going out, of which 3 s was thinking.
    let mut timer = rt::Timer::queued(4000, 100_000);
    timer.first_byte(101_500);
    timer.finished(120_000);
    timer.thought(3000);

    let row = rt::finish_row(&base(Service::Llm, "cut", "chat"), &timer, Outcome::Ok, 1);
    assert_eq!(row.wait_s, Some(4.0));
    assert_eq!(row.first_byte_s, Some(1.5));
    assert_eq!(row.on_wire_s, Some(20.0));
    assert_eq!(row.thinking_s, Some(3.0));
    assert_eq!(row.step, "cut");
    assert_eq!(row.service, Service::Llm);

    let written = requests::write_line(&row);
    let fields: Vec<&str> = written.trim_end().split('\t').collect();
    assert_eq!(fields[column("wait_s")], "4.00");
    assert_eq!(fields[column("first_byte_s")], "1.50");
    assert_eq!(fields[column("on_wire_s")], "20.00");
    assert_eq!(fields[column("thinking_s")], "3.00");
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s2_every_outcome_leaves_a_row_behind() {
    let cases: Vec<(Outcome, &str)> = vec![
        (Outcome::Ok, "ok"),
        (Outcome::Error("500".into()), "error 500"),
        (
            Outcome::Error("connection refused".into()),
            "error connection refused",
        ),
        (Outcome::Stalled, "stalled"),
        (Outcome::Cancelled, "cancelled"),
    ];
    let mut timer = rt::Timer::sent(100_000);
    timer.finished(103_000);

    for (outcome, spelling) in cases {
        let row = rt::finish_row(
            &base(Service::Audio, "transcribe", "asr"),
            &timer,
            outcome.clone(),
            1,
        );
        let line = requests::write_line(&row);
        let fields: Vec<&str> = line.trim_end().split('\t').collect();
        assert_eq!(fields.len(), 18, "{line}");
        assert_eq!(fields[column("outcome")], spelling, "{line}");
        let back = requests::parse_line(&line).expect("parses back");
        assert_eq!(back.outcome, outcome, "{line}");
        assert_eq!(back.attempt, 1);
    }
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s3_a_retry_is_a_line_of_its_own() {
    assert_eq!(rt::next_attempt(None), 1, "attempts start at 1, not 0");
    let first = rt::finish_row(
        &base(Service::Llm, "narrate", "chat"),
        &{
            let mut t = rt::Timer::queued(1000, 200_000);
            t.finished(260_000);
            t
        },
        Outcome::Error("timeout".into()),
        rt::next_attempt(None),
    );
    let second = rt::finish_row(
        &first,
        &{
            let mut t = rt::Timer::queued(500, 300_000);
            t.first_byte(301_000);
            t.finished(340_000);
            t
        },
        Outcome::Ok,
        rt::next_attempt(Some(&first)),
    );
    assert_eq!(first.attempt, 1);
    assert_eq!(second.attempt, 2);

    let (_root, tree) = project("retry");
    requests::record(&tree, &first).unwrap();
    requests::record(&tree, &second).unwrap();
    let rows = requests::read(&tree).unwrap();
    assert_eq!(rows.len(), 2, "one row per attempt");
    assert_eq!(
        rows.iter().map(|r| r.attempt).collect::<Vec<_>>(),
        vec![1, 2]
    );
    for field in [
        |r: &Request| r.step.clone(),
        |r: &Request| r.job.clone(),
        |r: &Request| r.model.clone(),
        |r: &Request| r.kind.clone(),
    ] {
        assert_eq!(field(&rows[0]), field(&rows[1]));
    }
    assert_eq!(rows[0].outcome, Outcome::Error("timeout".into()));
    assert_eq!(rows[1].outcome, Outcome::Ok);
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s4_a_cache_hit_has_no_time_on_the_wire() {
    let row = rt::cached_row(&base(Service::Llm, "describe", "chat"), 1);
    assert_eq!(row.outcome, Outcome::Cache);
    // Empty, not zero: "0.00" would say it went out and came back instantly.
    assert_eq!(row.on_wire_s, None);
    assert_eq!(row.first_byte_s, None);
    assert_eq!(
        row.wait_s, None,
        "a hit is answered before the gate, so it never queued"
    );
    assert_eq!(row.thinking_s, None);
    // Sizes and tokens describe the answer, not the trip, so they stay.
    assert_eq!(row.received_bytes, Some(512));
    assert_eq!(row.tokens_out, Some(40));

    let written = requests::write_line(&row);
    let fields: Vec<&str> = written.trim_end().split('\t').collect();
    for name in ["wait_s", "first_byte_s", "on_wire_s", "thinking_s"] {
        assert_eq!(
            fields[column(name)],
            "",
            "{name} must be empty on a cache row, not 0.00"
        );
    }
    assert_eq!(fields[column("outcome")], "cache");

    let tallies = rt::tally(std::slice::from_ref(&row));
    assert_eq!(tallies.len(), 1);
    assert_eq!(tallies[0].count, 1);
    assert_eq!(tallies[0].cached, 1);
    assert_eq!(tallies[0].on_wire_s, 0.0);
    assert_eq!(tallies[0].wait_s, 0.0);
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s4b_a_cache_hit_records_its_own_row_on_disk() {
    // `record_cached` is what every ask calls on an `llm_cache::read` hit, so the hit reaches the file.
    let (_root, tree) = project("cached-door");
    let mut base = base(Service::Llm, "captions", "chat");
    // An ask's own row leaves `started` empty: the door stamps it.
    base.started = String::new();
    rt::record_cached(&tree, base);

    let rows = requests::read(&tree).expect("requests.tsv reads back");
    assert_eq!(rows.len(), 1, "the hit wrote exactly one row");
    let row = &rows[0];
    assert_eq!(row.outcome, Outcome::Cache);
    assert!(
        !row.started.is_empty(),
        "the door stamped the moment the answer was read"
    );
    assert_eq!(row.attempt, 1, "a hit is not a retry");
    assert_eq!(row.on_wire_s, None);
    assert_eq!(row.first_byte_s, None);
    assert_eq!(row.wait_s, None);
    assert_eq!(row.thinking_s, None);
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s5_rows_are_appended_and_never_rewritten() {
    let (_root, tree) = project("append");
    let path = tree.requests_tsv();
    let mut timer = rt::Timer::sent(400_000);
    timer.finished(401_000);

    let three: Vec<Request> = (0..3)
        .map(|i| {
            rt::finish_row(
                &base(Service::Llm, &format!("step{i}"), "chat"),
                &timer,
                Outcome::Ok,
                1,
            )
        })
        .collect();
    for row in &three {
        requests::record(&tree, row).unwrap();
    }
    let before = std::fs::read_to_string(&path).unwrap();
    let before_lines: Vec<&str> = before.lines().collect();
    assert_eq!(before_lines.len(), 4, "header + 3 rows");

    // A failed call still leaves its row.
    let mut stalled = rt::Timer::sent(500_000);
    stalled.finished(800_000);
    requests::record(
        &tree,
        &rt::finish_row(
            &base(Service::Web, "youtube", "read"),
            &stalled,
            Outcome::Stalled,
            3,
        ),
    )
    .unwrap();

    let after = std::fs::read_to_string(&path).unwrap();
    let after_lines: Vec<&str> = after.lines().collect();
    assert_eq!(after_lines.len(), 5, "header + 4 rows");
    for i in 0..4 {
        assert_eq!(after_lines[i], before_lines[i], "line {i} changed");
    }
    assert!(
        after.starts_with(&before),
        "the old content is a prefix of the new"
    );
    assert!(after_lines[4].contains("stalled"));
    assert_eq!(requests::read(&tree).unwrap().len(), 4);
}

/// §10's example: 57 llm calls (2h13m on the wire, 4m waiting), 38 audio (6m10s), 3 web (12s).
fn spec_example_rows() -> Vec<Request> {
    let mut rows: Vec<Request> = Vec::new();
    for i in 0..57 {
        let wait = if i == 0 { Some(240.0) } else { None };
        rows.push(Request {
            wait_s: wait,
            ..worked(Service::Llm, "cut", "chat", 140.0)
        });
    }
    for i in 0..38 {
        let wire = if i < 10 { 30.0 } else { 70.0 / 28.0 };
        rows.push(worked(Service::Audio, "transcribe", "asr", wire));
    }
    for _ in 0..3 {
        rows.push(worked(Service::Web, "youtube", "read", 4.0));
    }
    rows
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s6_rows_are_tallied_per_service() {
    let tallies = rt::tally(&spec_example_rows());
    // Only the services used, in OUTSIDE_SERVICES' fixed order.
    assert_eq!(
        tallies.iter().map(|t| t.service).collect::<Vec<_>>(),
        vec![Service::Llm, Service::Audio, Service::Web]
    );
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert_eq!(tallies[0].count, 57);
    assert!(
        near(tallies[0].on_wire_s, 7980.0),
        "2h13m: {}",
        tallies[0].on_wire_s
    );
    assert!(near(tallies[0].wait_s, 240.0), "4m: {}", tallies[0].wait_s);
    assert_eq!(tallies[1].count, 38);
    assert!(
        near(tallies[1].on_wire_s, 370.0),
        "6m10s: {}",
        tallies[1].on_wire_s
    );
    assert!(near(tallies[1].wait_s, 0.0));
    assert_eq!(tallies[2].count, 3);
    assert!(near(tallies[2].on_wire_s, 12.0));

    let mixed = vec![
        worked(Service::Image, "thumbnail", "image", 30.0),
        rt::cached_row(&base(Service::Image, "thumbnail", "image"), 1),
    ];
    let mixed_tallies = rt::tally(&mixed);
    assert_eq!(mixed_tallies.len(), 1);
    assert_eq!(mixed_tallies[0].count, 2, "the cached row is counted");
    assert_eq!(mixed_tallies[0].cached, 1);
    assert!(
        mixed_tallies[0].on_wire_s > 0.0,
        "only the real row adds time"
    );

    assert!(rt::tally(&[]).is_empty());
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s7_the_run_ends_with_one_line_per_service() {
    let expected = ">>> requests: llm 57 in 2h 13m on the wire, 4m waiting its turn; \
                   audio 38 in 6m 10s; web 3 in 12s";
    let line = rt::summary_line(&rt::tally(&spec_example_rows()));
    assert_eq!(line, expected, "\ngot:      {line}\nexpected: {expected}");

    // Zero wait gets no clause.
    let no_wait = rt::tally(&[Request {
        on_wire_s: Some(12.0),
        ..base(Service::Web, "youtube", "read")
    }]);
    let said = rt::summary_line(&no_wait);
    assert_eq!(said, ">>> requests: web 1 in 12s on the wire");
    assert!(!said.contains("waiting"), "{said}");

    let spelled = |wire: f64| {
        let t = rt::tally(&[Request {
            on_wire_s: Some(wire),
            ..base(Service::Audio, "align", "align")
        }]);
        rt::summary_line(&t)
    };
    assert!(
        spelled(360.0).contains("in 6m on the wire"),
        "{}",
        spelled(360.0)
    );
    assert!(
        spelled(12.0).ends_with("in 12s on the wire"),
        "{}",
        spelled(12.0)
    );
    assert!(
        spelled(7200.0).contains("2h on the wire"),
        "{}",
        spelled(7200.0)
    );
    assert!(spelled(7260.0).contains("2h 1m"), "{}", spelled(7260.0));
    assert!(spelled(0.0).contains("0s on the wire"), "{}", spelled(0.0));

    assert_eq!(rt::summary_line(&[]), ">>> requests: none");
}

fn rows_of(tree: &Tree) -> Vec<Request> {
    requests::read(tree).expect("requests.tsv reads back")
}

/// `request_run` resolves the project from `cwd`, so the scenario pins `cwd` to its own root under a lock (`cwd`
/// belongs to the process, and a binary's tests run on parallel threads).
struct RunScenario {
    tree: Tree,
    _scenario: std::sync::MutexGuard<'static, ()>,
    _root: PathBuf,
}

fn run_scenario(tag: &str) -> RunScenario {
    let guard = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-reqrun-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    RunScenario {
        tree: Tree::new(&session).expect("a .naivepost folder is a project"),
        _scenario: guard,
        _root: root,
    }
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s9_the_run_ends_with_one_line_per_service_it_used(
) {
    // The run's own rows are tallied, llm first, its slot wait carried into the clause.
    let scene = run_scenario("closing-two");
    naivepost::request_run::note_run_begins();
    let mut llm = worked(Service::Llm, "cut", "chat", 20.0);
    llm.wait_s = Some(4.0);
    requests::record(&scene.tree, &llm).unwrap();
    requests::record(
        &scene.tree,
        &worked(Service::Audio, "transcribe", "asr", 6.5),
    )
    .unwrap();

    let line = naivepost::request_run::closing_line().expect("the open project has a log to tally");
    assert!(line.starts_with(">>> requests: llm 1 in "), "{line}");
    assert!(line.contains("on the wire"), "{line}");
    assert!(line.contains("waiting its turn"), "{line}");
    assert!(line.contains("; audio 1 in "), "{line}");
    assert!(
        !line.contains("image"),
        "a service the run never touched says nothing: {line}"
    );
    assert!(line.contains("llm 1 in 20s"), "{line}");
    assert!(line.contains("4s waiting its turn"), "{line}");
    assert!(line.contains("audio 1 in 7s"), "{line}");
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s10_a_run_that_sent_nothing_still_says_so() {
    let scene = run_scenario("closing-none");
    naivepost::request_run::note_run_begins();
    assert_eq!(
        rows_of(&scene.tree).len(),
        0,
        "a new project starts an empty log"
    );
    assert_eq!(
        naivepost::request_run::closing_line().as_deref(),
        Some(">>> requests: none")
    );
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s11_only_this_runs_rows_are_counted() {
    // The mark, not the `run` column, bounds the sentence: rows before ▶ belong to the previous run.
    let scene = run_scenario("closing-mark");
    requests::record(&scene.tree, &worked(Service::Llm, "cut", "chat", 5.0)).unwrap();
    naivepost::request_run::note_run_begins();
    assert_eq!(
        naivepost::request_run::closing_line().as_deref(),
        Some(">>> requests: none"),
        "the earlier run's row is not this run's"
    );

    requests::record(&scene.tree, &worked(Service::Web, "youtube", "read", 3.0)).unwrap();
    let line = naivepost::request_run::closing_line().expect("the log reads back");
    assert_eq!(line, ">>> requests: web 1 in 3s on the wire", "{line}");

    naivepost::request_run::note_run_begins();
    assert_eq!(
        naivepost::request_run::closing_line().as_deref(),
        Some(">>> requests: none")
    );
}
