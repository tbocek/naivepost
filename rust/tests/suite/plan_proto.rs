//! Plan (prototype): the episode read off a script, what its cards say, the chat's stand-in for a model, which
//! changes nothing outside what is selected, and the window with its two panes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::common;
use naivepost::plan_proto::{self as plan, Scope, Show};

const SCRIPT: &str = "This is a weekly segment. Today: two stories.\n\
==========\n\
Last week, we saw why self-hosting matters. It removed the friction: https://example.org/self-hosting\n\
\n\
[SCREENCAST]\n\
==========\n\
\n\
==========\n\
You have probably heard about the shader bug. A community project fixed it.\n\
==========\n\
See you next week.\n";

#[test]
fn plan_proto_an_episode_is_read_off_the_script_as_it_is_pasted_today() {
    let episode = plan::from_script("10-news", SCRIPT);
    assert_eq!(episode.title, "10-news");
    // Topics at the lines of `=`, an empty stretch between two of them being none; paragraphs at the empty lines.
    assert_eq!(
        episode
            .topics
            .iter()
            .map(|topic| (topic.title.as_str(), topic.beats.len()))
            .collect::<Vec<_>>(),
        [
            ("Opening", 1),
            ("Last week, we saw why self-hosting", 2),
            ("You have probably heard about the", 1),
            ("Closing", 1)
        ]
    );
    // The few words an episode opens and closes with are no topics: two topics, numbered from 1.
    assert_eq!(plan::number(&episode, 0), None);
    assert_eq!(plan::number(&episode, 2), Some(2));
    assert_eq!(plan::topic_name(&episode, 3), "Closing");
    assert_eq!(
        plan::listed("10-news", true, &episode).topics,
        [
            "1 Last week, we saw why self-hosting",
            "2 You have probably heard about the"
        ]
    );
    assert_eq!(episode.topics[1].beats[1].say, "[SCREENCAST]");
    // A link in the script is a source of its topic.
    assert_eq!(episode.topics[1].sources.len(), 1);
    assert_eq!(
        episode.topics[1].sources[0].link,
        "https://example.org/self-hosting"
    );
    // What a card says: only what is there.
    assert_eq!(plan::speaking_seconds(&"word ".repeat(150)), 60);
    assert_eq!(
        plan::topic_face(&episode.topics[1]),
        "0:05 \u{00b7} 1 source"
    );
    assert_eq!(plan::topic_face(&plan::Topic::default()), "empty");
    assert_eq!(plan::totals(&episode), "2 topics \u{00b7} 0:15");
    assert_eq!(plan::scope_face(&episode, Scope::Episode), "the episode");
    assert_eq!(plan::scope_face(&episode, Scope::Series), "the series");
    assert_eq!(
        plan::scope_face(&episode, Scope::Beat(1, 0)),
        "1 Last week, we saw why self-hosting \u{00b7} paragraph 1"
    );
    assert_eq!(plan::sample().topics.len(), 3, "no script: a sample");
}

/// An answer changes what is selected and nothing else, and the change is counted by the app.
#[test]
fn plan_proto_an_answer_changes_nothing_outside_what_is_selected() {
    let mut episode = plan::from_script("10-news", SCRIPT);
    let untouched = episode.topics[0].clone();
    let reply = plan::answer(&mut episode, Scope::Beat(1, 0), "shorter please");
    assert_eq!(
        reply.change.as_deref(),
        Some("Script: 1 paragraph(s) shortened, 0:02 shorter")
    );
    assert_eq!(
        episode.topics[1].beats[0].say,
        "Last week, we saw why self-hosting matters."
    );
    assert!(episode.topics[1].beats[0].changed, "marked until looked at");
    assert_eq!(episode.topics[0], untouched, "another topic is not touched");

    // A question changes nothing, and says no change.
    let before = episode.clone();
    let reply = plan::answer(&mut episode, Scope::Topic(1), "is this accurate?");
    assert_eq!(reply.change, None);
    assert!(!episode.topics[1].beats[0].changed, "the last mark is gone");
    episode.topics[1].beats[0].changed = before.topics[1].beats[0].changed;
    assert_eq!(episode, before);

    // A pasted link is a source of the open topic; with no topic open it has nowhere to go.
    let reply = plan::answer(&mut episode, Scope::Topic(2), "https://example.org/shaders");
    assert_eq!(reply.change.as_deref(), Some("Research: 1 source(s) added"));
    assert_eq!(episode.topics[2].sources.len(), 1);
    assert_eq!(
        plan::answer(&mut episode, Scope::Episode, "https://example.org/x").change,
        None
    );

    // The chat scrolls away; what is to hold next week is kept as a rule.
    let reply = plan::answer(
        &mut episode,
        Scope::Episode,
        "Remember: never say basically",
    );
    assert_eq!(reply.change.as_deref(), Some("Context: 1 rule added (1)"));
    assert_eq!(episode.rules, ["never say basically"]);
    // About the series, a rule is the series': it holds for every episode.
    let reply = plan::answer(&mut episode, Scope::Series, "remember: open with last week");
    assert_eq!(
        reply.change.as_deref(),
        Some("Series context: 1 rule added (1)")
    );
    assert_eq!(episode.series_rules, ["open with last week"]);
    assert_eq!(
        plan::answer(&mut episode, Scope::Series, "shorter").change,
        None,
        "nothing of an episode is changed from the series"
    );
    // A link by hand, with no model: a source of its topic, once.
    assert!(plan::add_link(&mut episode, 1, "see https://example.org/a"));
    assert!(!plan::add_link(&mut episode, 1, "https://example.org/a"));
    assert!(!plan::add_link(&mut episode, 1, "not a link"));
    assert_eq!(episode.topics[1].sources.len(), 2);

    // The usual requests, each a topic's.
    assert_eq!(
        plan::answer(&mut episode, Scope::Topic(2), "Slides")
            .change
            .as_deref(),
        Some("Slides: 1 written")
    );
    assert!(matches!(episode.topics[2].beats[0].show, Show::Slide(_)));
    assert_eq!(
        plan::answer(&mut episode, Scope::Beat(1, 1), "B-roll")
            .change
            .as_deref(),
        Some("B-roll: 1 clip added")
    );
    assert_eq!(
        episode.topics[1].beats[1].show,
        Show::Broll("animation".into(), 12)
    );
    let at = plan::add_topic(&mut episode);
    assert_eq!(at, 3, "before the closing");
    assert_eq!(
        plan::answer(&mut episode, Scope::Topic(at), "Draft")
            .change
            .as_deref(),
        Some("Script: 3 paragraphs added")
    );
    assert_eq!(
        plan::answer(&mut episode, Scope::Topic(at), "Research")
            .change
            .as_deref(),
        Some("Research: notes written, 1 source(s)")
    );
    assert_eq!(
        plan::answer(&mut episode, Scope::Episode, "Draft").change,
        None,
        "a draft is a topic's"
    );
    // By hand, with no model: moved and removed.
    assert!(plan::move_topic(&mut episode, at, false));
    assert!(!plan::move_topic(&mut episode, 0, false), "the first stays");
    assert!(plan::remove_topic(&mut episode, 0));
    assert_eq!(episode.topics.len(), 4);
}

/// The series above an episode is read off the folders beside it, as they stand: the projects of the same kind
/// by their names, each with its topics, and what the profile says the series is. Nothing is written.
#[test]
fn plan_proto_the_series_is_read_off_the_folders_beside_the_episode() {
    assert_eq!(plan::kind_of("12-news.naivepost"), Some("news"));
    assert_eq!(plan::kind_of("07-webarch.naivepost"), Some("webarch"));
    assert_eq!(plan::kind_of("news.naivepost"), None);
    assert_eq!(plan::kind_of("12-news"), None);
    let template = "---\nepisode: number required \"Episode\"\n---\nA weekly news segment.\n\nNo target \
                    length.\n\n****SCRIPT START****\n{{script}}\n****SCRIPT STOP****\n\n## system\nYou are called.\n";
    assert_eq!(
        plan::context_of(template),
        "A weekly news segment.\n\nNo target length."
    );
    assert_eq!(plan::context_of("Just words."), "Just words.");

    let root = common::temp_dir_created("plan-series");
    let write = |folder: &str, script: &str| {
        let dir = root.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        let file = serde_json::json!({
            "profile": { "name": "In the News", "values": { "script": script }, "template": template }
        });
        std::fs::write(dir.join("naivepost.json"), file.to_string()).unwrap();
        dir
    };
    write("11-news.naivepost", SCRIPT);
    write("12-dao.naivepost", "Another series entirely.");
    std::fs::create_dir_all(root.join("02-news.naivepost")).unwrap();
    let open = write(
        "12-news.naivepost",
        "Hello.\n=====\nOne story, with a link https://example.org/s\n=====\nBye.\n",
    );
    let before = std::fs::read(open.join("naivepost.json")).unwrap();
    let series = plan::series_of(&open);
    assert_eq!(series.name, "In the News");
    assert_eq!(
        series.context,
        "A weekly news segment.\n\nNo target length."
    );
    assert_eq!(
        series
            .episodes
            .iter()
            .map(|each| (each.name.as_str(), each.open, each.topics.len(), each.links))
            .collect::<Vec<_>>(),
        [
            ("02-news", false, 0, 0),
            ("11-news", false, 2, 1),
            ("12-news", true, 1, 1)
        ],
        "its own kind only, in the folders' order; one with no project file has no script"
    );
    assert_eq!(
        series.episodes[2].topics,
        ["1 One story, with a link https://example.org/s"]
    );
    assert_eq!(
        std::fs::read(open.join("naivepost.json")).unwrap(),
        before,
        "read, never written"
    );
}

static RAN: AtomicBool = AtomicBool::new(false);

/// The tab before Prepare: a project still opens on Prepare with its run bar; Plan shows the overview of cards
/// with the run bar put away, a topic's script beside what is shown, and the chat, whose answer arrives as a
/// change the app counted, marked in the text and taken back by Undo; back on Prepare everything is as it was.
#[test]
fn plan_proto_the_tab_stands_before_prepare_and_a_chat_change_can_be_undone() {
    use adw::prelude::*;
    use gtk4 as gtk;
    use naivepost::ui;

    common::pin_private_cwd();
    common::one_app_round(|app| {
        let window = ui::build_window(app, &naivepost::project::Project::default(), "");
        window.present();
        common::settle();
        let find = |name: &str| common::find_named(&window, name);
        let stack: adw::ViewStack = {
            fn walk(widget: &gtk::Widget) -> Option<adw::ViewStack> {
                if let Some(stack) = widget.downcast_ref::<adw::ViewStack>() {
                    return Some(stack.clone());
                }
                let mut child = widget.first_child();
                while let Some(each) = child {
                    if let Some(found) = walk(&each) {
                        return Some(found);
                    }
                    child = each.next_sibling();
                }
                None
            }
            walk(window.upcast_ref()).expect("the window has its pages")
        };
        let text = |name: &str| -> String {
            find(name)
                .unwrap_or_else(|| panic!("the page has {name}"))
                .downcast::<gtk::Label>()
                .unwrap()
                .text()
                .to_string()
        };
        let said = |name: &str| -> String {
            let view: gtk::TextView = find(name)
                .unwrap_or_else(|| panic!("the page has {name}"))
                .downcast()
                .unwrap();
            let (from, to) = view.buffer().bounds();
            view.buffer().text(&from, &to, false).to_string()
        };
        let press = |name: &str| {
            find(name)
                .unwrap_or_else(|| panic!("the page has {name}"))
                .downcast::<gtk::Button>()
                .unwrap()
                .emit_clicked()
        };
        let wait = || {
            common::real_input::drain(
                Duration::from_millis(ui::plan_proto_window::WORK_MS + 300),
                Duration::from_secs(5),
            )
        };
        let run_bar = find("run-bar").expect("the run bar");

        // Plan is the first tab, and a project still opens on Prepare, its run bar in place.
        let tabs: Vec<String> = stack
            .pages()
            .iter::<adw::ViewStackPage>()
            .flatten()
            .filter_map(|page| page.name())
            .map(|name| name.to_string())
            .collect();
        assert_eq!(tabs, ["Plan", "Prepare", "Cut", "Narrate", "Produce"]);
        assert_eq!(stack.visible_child_name().as_deref(), Some("Prepare"));
        assert!(run_bar.is_visible());
        fn tipped(widget: &gtk::Widget, tip: &str) -> bool {
            if widget.tooltip_text().as_deref() == Some(tip) {
                return true;
            }
            let mut child = widget.first_child();
            while let Some(each) = child {
                if tipped(&each, tip) {
                    return true;
                }
                child = each.next_sibling();
            }
            false
        }
        assert!(
            tipped(window.upcast_ref(), ui::plan_proto_window::TIP),
            "the tab says what it is"
        );

        // On Plan the run bar, which runs a step, is put away; the shell is still on Prepare.
        stack.set_visible_child_name(ui::plan_proto_window::TAB);
        common::settle();
        assert!(!run_bar.is_visible());
        assert_eq!(ui::state(&window).page, naivepost::shell::Page::Prepare);

        // No script in the project: the sample, as an overview of three cards, the chat about the episode.
        assert_eq!(text("plan-notice"), plan::NOTICE);
        for card in 0..3 {
            assert!(find(&format!("plan-topic-{card}")).is_some());
        }
        assert_eq!(text("plan-topic-face-2"), "empty");
        assert_eq!(text("plan-about"), "about: the episode");

        // One level up is the series: what it is, and every episode of it with its topics.
        let back = || -> gtk::Button { find("plan-back").unwrap().downcast().unwrap() };
        assert_eq!(back().label().as_deref(), Some("\u{2190} Series"));
        press("plan-back");
        assert!(!back().is_visible(), "nothing is above the series");
        assert_eq!(text("plan-about"), "about: the series");
        assert_eq!(
            text("plan-series-context"),
            "No profile says what this series is yet."
        );
        assert!(
            find("plan-episode-0").is_some(),
            "the open episode is listed"
        );
        assert_eq!(
            text("plan-series-totals"),
            "1 episode(s) \u{00b7} 3 topic(s)"
        );
        press("plan-episode-open");
        assert_eq!(text("plan-about"), "about: the episode");

        // A link by hand, on the topic's card: a source of it.
        let link: gtk::Entry = find("plan-link-1").unwrap().downcast().unwrap();
        link.set_text("https://example.org/voting");
        link.emit_activate();
        common::settle();
        assert_eq!(text("plan-topic-face-1"), "0:09 \u{00b7} 2 sources");

        // A card opens its topic: the script beside what is shown, and the chat follows.
        press("plan-open-1");
        assert_eq!(back().label().as_deref(), Some("\u{2190} Overview"));
        assert_eq!(text("plan-about"), "about: 2 Voting");
        let whole = said("plan-say-1-0");
        assert_eq!(
            whole,
            "Members vote with their tokens. A proposal needs a quorum before it counts."
        );
        assert!(find("plan-add-slide-1-0").is_some(), "nothing shown yet");

        // A message: one job, then the change the app counted, the text changed and marked.
        let entry: gtk::Entry = find("plan-chat-entry").unwrap().downcast().unwrap();
        entry.set_text("shorter");
        entry.emit_activate();
        assert!(find("plan-working").is_some(), "one job at a time, said");
        wait();
        assert!(find("plan-working").is_none());
        assert_eq!(
            said("plan-say-1-0"),
            "Members vote with their tokens.",
            "the answer changed the open topic"
        );
        assert!(find("plan-say-1-0").unwrap().has_css_class("plan-changed"));
        let change = (0..12)
            .find(|at| find(&format!("plan-change-{at}")).is_some())
            .expect("the chat names the change");
        // Undo on the change line takes it back, as the page's own does.
        press(&format!("plan-change-undo-{change}"));
        assert_eq!(said("plan-say-1-0"), whole);

        // A usual request is the same message, written for the person.
        press("plan-ask-Slides");
        wait();
        assert!(said("plan-slide-1-0").starts_with("Voting\n- Members vote"));
        press("plan-undo");
        assert!(find("plan-slide-1-0").is_none());

        // Back to the overview, where a topic is added by hand, with no model.
        press("plan-back");
        assert_eq!(text("plan-about"), "about: the episode");
        press("plan-add-topic");
        assert_eq!(text("plan-about"), "about: 4 New topic");

        // Back on Prepare: the run bar is there again, and what was planned is still on its tab.
        stack.set_visible_child_name("Prepare");
        common::settle();
        assert!(run_bar.is_visible());
        assert_eq!(ui::state(&window).page, naivepost::shell::Page::Prepare);
        stack.set_visible_child_name(ui::plan_proto_window::TAB);
        common::settle();
        assert_eq!(text("plan-about"), "about: 4 New topic");
        window.close();
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
