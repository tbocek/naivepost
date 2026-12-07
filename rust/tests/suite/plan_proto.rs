//! Plan: the episode read off a script, what its cards say, the chat's own answers, which change nothing outside
//! what is selected, which messages are the model's, and the window with its two panes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::common;
use naivepost::plan_proto::{self as plan, Scope};

const DAO: &str = "A DAO is an organisation whose rules are a smart contract. Nobody can change them alone.\n\n\
Members hold tokens, and the tokens are the membership.\n\
=====\n\
Members vote with their tokens. A proposal needs a quorum before it counts.\n\n\
Compound asks for four percent of all tokens: https://compound.finance/governance\n\
=====\n";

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
}

/// An answer changes what is selected and nothing else, and the change is counted by the app.
#[test]
fn plan_proto_an_answer_changes_nothing_outside_what_is_selected() {
    let mut episode = plan::from_script("10-news", SCRIPT);

    // The three steps by their names and a change in the person's words are the model's; a rule, a link and
    // what is not built yet are the app's own.
    assert_eq!(plan::step_of("Research"), Some(plan::Step::Research));
    assert_eq!(plan::step_of("outline"), Some(plan::Step::Outline));
    assert_eq!(plan::step_of(" Script "), Some(plan::Step::Script));
    assert_eq!(
        plan::step_of("shorter please"),
        Some(plan::Step::Revise("shorter please".to_string()))
    );
    // A piece of B-roll is asked for by its place among the topic's.
    assert_eq!(plan::step_of("B-roll"), Some(plan::Step::Broll(0)));
    assert_eq!(plan::step_of("b-roll 3"), Some(plan::Step::Broll(2)));
    // Words after it are a change in the person's words (first build: they drew the first piece).
    assert_eq!(
        plan::step_of("B-roll a bit calmer, please"),
        Some(plan::Step::Revise("B-roll a bit calmer, please".to_string()))
    );
    for own in ["remember: no jargon", "https://example.org/a", ""] {
        assert_eq!(plan::step_of(own), None, "{own:?} is the app's");
    }

    // Outside a topic a change has nothing to work on: said, and nothing changed.
    let before = episode.clone();
    let reply = plan::answer(&mut episode, Scope::Episode, "shorter please");
    assert_eq!(reply.change, None);
    assert!(reply.said.starts_with("Open a topic"));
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
    // The links are part of the input: one written there is a source, once; one taken out is none any more,
    // and what was read from it goes with it. The link the script held, and a page research found, stay.
    assert_eq!(episode.topics[2].brief, "https://example.org/shaders", "pasted in the chat, it is in the input");
    assert_eq!(episode.topics[1].sources.len(), 1, "the link the script held");
    episode.topics[1].brief = "My view.\nhttps://example.org/a https://example.org/b, https://example.org/a".to_string();
    plan::sync_links(&mut episode.topics[1]);
    let links = |topic: &plan::Topic| -> Vec<String> {
        topic.sources.iter().map(|source| source.link.clone()).collect()
    };
    assert_eq!(
        links(&episode.topics[1]),
        ["https://example.org/self-hosting", "https://example.org/a", "https://example.org/b"]
    );
    episode.topics[1].sources[1].facts = vec!["A fact.".to_string()];
    episode.topics[1].brief = "My view. https://example.org/b".to_string();
    plan::sync_links(&mut episode.topics[1]);
    assert_eq!(
        links(&episode.topics[1]),
        ["https://example.org/self-hosting", "https://example.org/b"]
    );
    assert_eq!(plan::brief_words(&episode.topics[1].brief), "My view.");

    let at = plan::add_topic(&mut episode);
    assert_eq!(at, 3, "before the closing");
    // Each step waits for the one before it, and says what is missing.
    let empty = episode.topics[at].clone();
    assert_eq!(
        plan::not_ready(&empty, &plan::Step::Research),
        Some("Research reads the links in your input: paste a link there first.")
    );
    assert!(plan::not_ready(&empty, &plan::Step::Outline).is_some());
    assert!(plan::not_ready(&empty, &plan::Step::Script).is_some());
    let mut written = empty.clone();
    written.brief = "My own view of it.".to_string();
    assert_eq!(plan::not_ready(&written, &plan::Step::Outline), None, "from the input alone");
    // A piece of B-roll is drawn from its description, and waits for one.
    assert_eq!(
        plan::not_ready(&written, &plan::Step::Broll(0)),
        Some("A piece of B-roll is drawn from its description: write what it shows first.")
    );
    written.brolls.push(plan::Broll::default());
    assert!(plan::not_ready(&written, &plan::Step::Broll(0)).is_some());
    written.brolls[0].about = "A timeline.".to_string();
    assert_eq!(plan::not_ready(&written, &plan::Step::Broll(0)), None);
    assert_eq!(plan::topic_face(&written), "1 B-roll");
    written.outline = plan::outline_from("- One\n  - a detail\n- Two\n");
    assert_eq!(plan::not_ready(&written, &plan::Step::Script), None);
    assert_eq!(written.outline.len(), 2);
    assert_eq!(written.outline[0].sub, ["a detail"]);
    assert_eq!(plan::outline_text(&written.outline), "- One\n  - a detail\n- Two\n");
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
    assert_eq!(series.rules, Vec::<String>::new(), "no rule of the series kept yet");

    // "remember …" about the series, said in last week's episode, holds for this one too: the series gathers the
    // rules its other episodes keep, each once (first build: the rule held only where it was said).
    let mut last_week = plan::from_script("11-news", SCRIPT);
    last_week.series_rules = vec!["Say BTC, never bitcoin.".to_string()];
    plan::save(&root.join("11-news.naivepost"), &last_week).unwrap();
    let mut other_kind = plan::from_script("12-dao", "Another series entirely.");
    other_kind.series_rules = vec!["Not ours.".to_string()];
    plan::save(&root.join("12-dao.naivepost"), &other_kind).unwrap();
    assert_eq!(plan::series_of(&open).rules, ["Say BTC, never bitcoin."]);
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
        // A project whose profile holds this week's script, as it is pasted today.
        let project = naivepost::project::Project {
            profile: Some(naivepost::project::ProfileUse {
                name: "Talk".to_string(),
                values: [("script".to_string(), DAO.to_string())].into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let window = ui::build_window(app, &project, "");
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

        // On Plan the run bar stays, as on every tab; the shell is still on Prepare.
        stack.set_visible_child_name(ui::plan_proto_window::TAB);
        common::settle();
        assert!(run_bar.is_visible());
        assert_eq!(ui::state(&window).page, naivepost::shell::Page::Prepare);

        // The script's two topics as an overview of two cards, and no bar, no hand-over button over the page.
        assert!(find("plan-notice").is_none() && find("plan-to-prepare").is_none() && find("plan-about").is_none());
        // The upper right is the script: the episode's, every topic's in a row.
        assert_eq!(text("plan-script-head"), "Script \u{00b7} 47 words \u{00b7} 0:19");
        assert!(text("plan-script-whole").starts_with("A DAO is an organisation"));
        for card in 0..2 {
            assert!(find(&format!("plan-topic-{card}")).is_some());
        }
        assert!(find("plan-topic-2").is_none());
        assert!(find("plan-profile").is_some(), "the profile is chosen here too");

        // One level up is the series: what it is, and every episode of it with its topics.
        let back = || -> gtk::Button { find("plan-back").unwrap().downcast().unwrap() };
        assert_eq!(back().label().as_deref(), Some("\u{2190} Series"));
        press("plan-back");
        assert!(!back().is_visible(), "nothing is above the series");
        // Its folders are read off the window's thread: the page says so until they are in (first build: read
        // on the window's thread as the page was drawn).
        assert!(find("plan-series-reading").is_some(), "the page says it reads the series");
        let context = glib::MainContext::default();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while find("plan-series-context").is_none() && std::time::Instant::now() < until {
            if !context.iteration(false) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        assert_eq!(
            text("plan-series-context"),
            "No profile says what this series is yet."
        );
        assert!(find("plan-episode-0").is_some(), "the open episode is listed");
        assert_eq!(text("plan-series-totals"), "1 episode(s) \u{00b7} 2 topic(s)");
        press("plan-episode-open");

        // A card shows, short: what it holds, and nothing to edit.
        assert_eq!(text("plan-topic-face-1"), "0:09 \u{00b7} 1 source");
        assert!(find("plan-topic-input-1").is_none(), "no words of the person's yet");

        // A topic is one page, no tabs: its input, its outline; the script at the upper right.
        press("plan-open-1");
        assert_eq!(back().label().as_deref(), Some("\u{2190} Overview"));
        assert!(!find("plan-profile").unwrap().is_visible(), "the profile is chosen on the overview only");
        for gone in ["plan-tab-research", "plan-tab-outline", "plan-tab-broll", "plan-run-outline-says"] {
            assert!(find(gone).is_none(), "{gone}");
        }
        assert_eq!(said("plan-brief"), "");
        assert_eq!(said("plan-outline"), "", "no outline yet");
        assert_eq!(text("plan-script-head"), "Script \u{00b7} 22 words \u{00b7} 0:09");
        let whole = said("plan-say-1-0");
        assert_eq!(
            whole,
            "Members vote with their tokens. A proposal needs a quorum before it counts."
        );

        // The window's own \u{25b6} runs Plan, as it runs every tab's step: the bar stays, with ↺ at rest.
        let button = |name: &str| -> gtk::Button { find(name).unwrap().downcast().unwrap() };
        assert!(run_bar.is_visible());
        assert!(button("play-button").is_sensitive());
        assert_eq!(
            button("play-button").tooltip_text().as_deref(),
            Some(ui::plan_proto_window::RUN_TIP)
        );
        assert!(!button("stop-button").is_sensitive());
        // It runs what is still to do, in order; the first that has nothing to work from asks no model, says
        // why, and the rest wait: this topic has a link but nothing read and no words of the person's.
        button("play-button").emit_clicked();
        wait();
        assert!(find("plan-working").is_none());
        let lines: Vec<String> = (0..12)
            .filter(|at| find(&format!("plan-said-{at}")).is_some())
            .map(|at| text(&format!("plan-said-{at}")))
            .collect();
        assert_eq!(
            lines,
            ["An outline is made from the research or your input: run Research or write the input first."]
        );
        assert!(find("plan-ask-Research").is_none(), "no buttons under the chat");
        // The input is the words and the links together.
        let brief: gtk::TextView = find("plan-brief").unwrap().downcast().unwrap();
        brief
            .buffer()
            .set_text("Voting is the point.\nhttps://example.org/voting https://example.org/quorum");
        common::settle();

        // One click on a paragraph puts a piece of B-roll after it, described in the person's words.
        assert!(find("plan-broll-0").is_none());
        press("plan-add-broll-0");
        assert!(find("plan-broll-0").is_some());
        assert_eq!(said("plan-broll-about-0"), "");
        let about: gtk::TextView = find("plan-broll-about-0").unwrap().downcast().unwrap();
        about.buffer().set_text("A bar that fills to four percent.");
        common::settle();
        assert!(
            text("plan-script-head").starts_with("Script \u{00b7} 22 words"),
            "a B-ROLL mark is not said"
        );

        // A message of the app's own: one job, then the change the app counted, and it is kept in the project.
        let entry: gtk::Entry = find("plan-chat-entry").unwrap().downcast().unwrap();
        entry.set_text("remember: no jargon");
        entry.emit_activate();
        assert!(find("plan-working").is_some(), "one job at a time, said");
        wait();
        assert!(find("plan-working").is_none());
        common::real_input::drain(Duration::from_millis(1500), Duration::from_secs(5));
        let kept = plan::load(&naivepost::startup::open_dir()).expect("the plan is in the project");
        assert_eq!(kept.topics.len(), 2);
        assert_eq!(kept.rules, ["no jargon"]);
        assert_eq!(kept.topics[1].brolls[0].about, "A bar that fills to four percent.");
        assert_eq!(kept.topics[1].brolls[0].after, 1, "after the first paragraph");
        assert_eq!(kept.topics[1].sources.len(), 3, "the script's link and the two written in the input");
        assert!(kept.topics[1].brief.starts_with("Voting is the point."));
        assert!(plan::script_text(&kept).contains(
            "before it counts.\n\n[B-ROLL: A bar that fills to four percent.]\n\nCompound asks"
        ));
        let change = (0..12)
            .find(|at| find(&format!("plan-change-{at}")).is_some())
            .expect("the chat names the change");
        // Undo on the change line takes it back, as the page's own does.
        press(&format!("plan-change-undo-{change}"));
        assert_eq!(said("plan-say-1-0"), whole);

        // Back to the overview, where a topic is added by hand, with no model.
        press("plan-back");
        assert!(find("plan-profile").unwrap().is_visible());
        press("plan-add-topic");
        assert!(text("plan-title").ends_with("3 New topic"));

        // Back on Prepare: the run bar is there again, and what was planned is still on its tab.
        stack.set_visible_child_name("Prepare");
        common::settle();
        assert!(run_bar.is_visible());
        assert_eq!(ui::state(&window).page, naivepost::shell::Page::Prepare);
        stack.set_visible_child_name(ui::plan_proto_window::TAB);
        common::settle();
        assert!(text("plan-title").ends_with("3 New topic"));
        window.close();
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
