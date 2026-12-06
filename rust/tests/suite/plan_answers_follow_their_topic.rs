//! 03-shell Plan, "One page a topic, one ▶": a step's answer lands on the topic it was asked of, wherever that
//! topic is by then. ▶ on the overview queues every topic's outline and script; a topic moved while the first
//! answer is on its way leaves each answer, and each step still waiting, with its own topic (first build: the
//! steps waiting went by place, so a topic moved meanwhile had the other topic's steps run on it, and an answer
//! whose topic had moved was thrown away).

use std::time::Duration;

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::plan_proto::{self as plan, Episode, Topic};
use serde_json::json;

use crate::common;
use crate::common::fake::{Fake, Reply};

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A topic's script as the fake model writes it: twenty words, so the other topic's is no shorter than a fifth.
fn said(which: &str) -> String {
    format!("Said of the {which}: {}.", ["more"; 16].join(" "))
}

/// The window's loop run for `ms`, however busy: `real_input::drain` waits for a quiet stretch, which a running
/// step's poll never leaves.
fn pump(ms: u64) {
    let context = glib::MainContext::default();
    let until = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < until {
        if !context.iteration(false) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// A tool call as a server answers one.
fn call(name: &str, args: serde_json::Value) -> String {
    json!({
        "choices": [{"message": {"content": null, "tool_calls": [{
            "id": "call_1",
            "type": "function",
            "function": {"name": name, "arguments": args.to_string()}
        }]}, "finish_reason": "tool_calls"}]
    })
    .to_string()
}

#[test]
fn sec_03_shell_plan_s6_an_answer_follows_its_topic_when_topics_move() {
    common::pin_private_cwd();
    // The model answers about the topic it was asked of (its input says which), a moment later: the outline for an
    // outline, the script for a script, as the tools offered say.
    let fake = Fake::answering(|seen| {
        let body: serde_json::Value = serde_json::from_str(&seen.body).unwrap_or_default();
        let offered: Vec<String> = body["tools"]
            .as_array()
            .map(|tools| {
                tools
                    .iter()
                    .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let which = if seen.body.contains("Words of the first.") {
            "first"
        } else {
            "second"
        };
        let reply = if offered.iter().any(|name| name == "set_script") {
            call("set_script", json!({"paragraphs": [said(which)]}))
        } else {
            call("set_outline", json!({"bullets": [{"text": format!("About the {which}")}]}))
        };
        Reply::ok(reply).after(Duration::from_millis(1200))
    });
    common::point_llm_at(&fake.url());
    let paths = naivepost::settings::from_environment().expect("settings folder");
    let mut conf = naivepost::settings::read(&paths).expect("settings read back");
    conf.model = "planner".to_string();
    naivepost::settings::save(&paths, &conf).expect("model written");

    common::one_app_round(|app| {
        let window = naivepost::ui::build_window(app, &naivepost::project::Project::default(), "");
        window.present();
        common::settle();
        let dir = naivepost::startup::open_dir();
        let topic = |title: &str, brief: &str| Topic {
            title: title.to_string(),
            brief: brief.to_string(),
            ..Default::default()
        };
        plan::save(
            &dir,
            &Episode {
                title: "13-news".to_string(),
                topics: vec![
                    topic("First", "Words of the first."),
                    topic("Second", "Words of the second."),
                ],
                ..Default::default()
            },
        )
        .expect("a plan of two topics");
        naivepost::ui::view_stack(&window)
            .unwrap()
            .set_visible_child_name(naivepost::ui::plan_proto_window::TAB);
        common::settle();

        // ▶ on the overview: both topics' outlines and scripts queue. The second topic is moved up while the
        // first topic's outline is being asked.
        assert!(naivepost::ui::plan_proto_window::takes_run(), "▶ is Plan's on its tab");
        pump(300);
        common::find_named(&window, "plan-up-1")
            .and_then(|up| up.downcast::<gtk::Button>().ok())
            .expect("the second topic's Move up")
            .emit_clicked();
        common::settle();

        let done = || {
            plan::load(&dir).is_some_and(|kept| {
                kept.topics.len() == 2 && kept.topics.iter().all(|topic| !topic.beats.is_empty())
            })
        };
        for _ in 0..40 {
            if done() {
                break;
            }
            pump(500);
        }
        let kept = plan::load(&dir).expect("the plan is kept");
        assert_eq!(kept.topics[0].title, "Second", "the move stands");
        for (title, which) in [("First", "first"), ("Second", "second")] {
            let held = kept
                .topics
                .iter()
                .find(|topic| topic.title == title)
                .expect("both topics are there");
            assert_eq!(
                plan::outline_text(&held.outline),
                format!("- About the {which}\n"),
                "{title} has its own outline"
            );
            assert_eq!(
                held.beats.iter().map(|beat| beat.say.as_str()).collect::<Vec<_>>(),
                [said(which)],
                "{title} has its own script"
            );
        }
        window.close();
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(RAN.load(std::sync::atomic::Ordering::SeqCst), "the round never ran");
    let seen = fake.seen();
    let asked = seen.iter().filter(|seen| seen.path.ends_with("/chat/completions")).count();
    assert_eq!(
        asked,
        4,
        "each topic asked its outline and its script once: {:?}",
        seen.iter().map(|seen| seen.line()).collect::<Vec<_>>()
    );
}
