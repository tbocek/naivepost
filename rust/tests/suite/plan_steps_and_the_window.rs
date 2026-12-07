//! 03-shell Plan: a step that runs keeps out of the person's way, and stays in its own window.
//! - An answer landing leaves the cursor in the box it was in, and the chat is not built again under the reader
//!   while the step runs (first build: the page was redrawn under the person's fingers, and the chat rebuilt
//!   every 200 ms, scrolled to its end).
//! - One model serves Plan and the other tabs: while another tab's run is under way Plan's ▶ waits, and ⏹ on Plan
//!   stops that run (first build: the guard held one way only).
//! - The window closing (File → Open, New, quit) stops its step: the answer never reaches the next project's
//!   profile (first build: it ran on, out of ⏹'s reach, and wrote its script into the next project's field).

use std::time::Duration;

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::plan_proto::{self as plan, Episode, Topic};
use serde_json::json;

use crate::common;
use crate::common::fake::{Fake, Reply};

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Each outline the fake writes is another, so an answer landing late always changes the plan.
static OUTLINES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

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

/// The window's loop run for `ms`, however busy.
fn pump(ms: u64) {
    let context = glib::MainContext::default();
    let until = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < until {
        if !context.iteration(false) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// The loop run until `done`, at most `ms`.
fn pump_until(ms: u64, done: impl Fn() -> bool) {
    let until = std::time::Instant::now() + Duration::from_millis(ms);
    while !done() && std::time::Instant::now() < until {
        pump(50);
    }
}

fn script_field() -> Option<String> {
    naivepost::ui::session_handle()
        .borrow()
        .profile
        .as_ref()
        .and_then(|used| used.values.get("script").cloned())
        .filter(|script| !script.is_empty())
}

#[test]
fn sec_03_shell_plan_s7_a_step_keeps_out_of_the_way_and_in_its_own_window() {
    common::pin_private_cwd();
    let fake = std::sync::Arc::new(Fake::answering(|seen| {
        let body: serde_json::Value = serde_json::from_str(&seen.body).unwrap_or_default();
        let offered = body["tools"].to_string();
        let reply = if offered.contains("set_script") {
            call("set_script", json!({"paragraphs": [format!("Said of the first: {}.", ["more"; 16].join(" "))]}))
        } else {
            let take = OUTLINES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            call("set_outline", json!({"bullets": [{"text": format!("About the first, take {take}")}]}))
        };
        Reply::ok(reply).after(Duration::from_millis(1500))
    }));
    common::point_llm_at(&fake.url());
    let paths = naivepost::settings::from_environment().expect("settings folder");
    let mut conf = naivepost::settings::read(&paths).expect("settings read back");
    conf.model = "planner".to_string();
    naivepost::settings::save(&paths, &conf).expect("model written");
    naivepost::profile::save(
        &paths,
        "News",
        "---\nscript: textarea \"Script\"\n---\nA news segment.\n{{script}}",
    )
    .expect("a profile with a Script field");

    let asked_of = std::sync::Arc::clone(&fake);
    common::one_app_round(move |app| {
        let window = naivepost::ui::build_window(app, &naivepost::project::Project::default(), "");
        window.present();
        common::settle();
        let dir = naivepost::startup::open_dir();
        plan::save(
            &dir,
            &Episode {
                title: "13-news".to_string(),
                topics: vec![Topic {
                    title: "First".to_string(),
                    brief: "Words of the first.".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        )
        .expect("a plan of one topic");
        let find = |name: &str| common::find_named(&window, name);
        naivepost::ui::view_stack(&window)
            .unwrap()
            .set_visible_child_name(naivepost::ui::plan_proto_window::TAB);
        common::settle();
        find("plan-open-0")
            .and_then(|open| open.downcast::<gtk::Button>().ok())
            .expect("the topic's card")
            .emit_clicked();
        common::settle();
        let entry: gtk::Entry = find("plan-chat-entry").unwrap().downcast().unwrap();
        entry.set_text("remember: keep it short");
        entry.emit_activate();
        pump(1000);
        let kept = || plan::load(&dir).unwrap_or_default();

        // ▶: the outline is asked. Typing in the input meanwhile, and a line of the chat being read.
        assert!(naivepost::ui::plan_proto_window::takes_run(), "▶ is Plan's on its tab");
        pump(300);
        let line = find("plan-said-0").expect("the chat's first line");
        let brief: gtk::TextView = find("plan-brief").unwrap().downcast().unwrap();
        brief.buffer().place_cursor(&brief.buffer().iter_at_offset(5));
        brief.grab_focus();
        pump(700);
        assert!(
            find("plan-said-0").as_ref() == Some(&line),
            "the chat is not built again while the step runs"
        );
        pump_until(5000, || !kept().topics[0].outline.is_empty());
        pump(100);
        let focus = gtk::prelude::RootExt::focus(&window).expect("something has the focus after the answer");
        assert_eq!(focus.widget_name(), "plan-brief", "the box typed in keeps the focus");
        let cursor = focus.downcast::<gtk::TextView>().unwrap().buffer().cursor_position();
        assert_eq!(cursor, 5, "and the cursor its place");
        pump_until(5000, || !kept().topics[0].beats.is_empty());
        pump(300);

        // Another tab's run under way: Plan's ▶ waits for it, and ⏹ on Plan is the run's.
        let bar = naivepost::ui::run_bar(&window).expect("the window's run bar");
        let queue = naivepost::ui::run_queue(&window).expect("the window's run queue");
        naivepost::runqueue::start_run(
            &mut bar.borrow_mut(),
            &mut queue.borrow_mut(),
            &mut naivepost::exchanges::RunLog::new(),
            naivepost::run::Step::Prepare,
            naivepost::run::snapshot_sources(&naivepost::project::Project::default()),
        );
        let asked = asked_of.seen().len();
        assert!(naivepost::ui::plan_proto_window::takes_run(), "the press is Plan's");
        assert_eq!(common::status_text(&window), naivepost::add_sources::RUN_REFUSAL);
        assert!(
            !naivepost::ui::plan_proto_window::takes_stop(),
            "with no step of Plan's running, ⏹ goes to the run"
        );
        pump(300);
        assert_eq!(asked_of.seen().len(), asked, "nothing was asked");
        bar.borrow_mut().running = None;

        // A step under way, and the window closed as Open closes it: the next project's Script field is left
        // alone, whatever the step answers.
        entry.set_text("Outline");
        entry.emit_activate();
        pump(300);
        window.close();
        common::settle();
        let project = naivepost::project::Project {
            profile: Some(naivepost::project::ProfileUse {
                name: "News".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let next = naivepost::ui::build_window(app, &project, "");
        next.present();
        common::settle();
        pump(2500);
        assert_eq!(script_field(), None, "the closed window's step reaches nothing of the next project");
        next.close();
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(RAN.load(std::sync::atomic::Ordering::SeqCst), "the round never ran");
}
