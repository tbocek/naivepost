//! 02 §3.14, 03-shell Plan: a topic's three steps as asks of the model. What each is offered and told, how its
//! calls land on the topic, what the app refuses, and what it counts as changed.

use naivepost::exchanges::ToolCall;
use naivepost::plan_ask::{self, Ask};
use naivepost::plan_proto::{self as plan, Beat, Bullet, Broll, Episode, Source, Step, Topic};
use naivepost::tools::{self, Tool};

fn call(name: &str, args: serde_json::Value) -> ToolCall {
    ToolCall {
        name: name.to_string(),
        args: args.to_string(),
        result: String::new(),
    }
}

fn episode() -> Episode {
    Episode {
        title: "13-news".to_string(),
        topics: vec![
            Topic {
                title: "Post-quantum".to_string(),
                brief: "The migration is the story.\nhttps://example.org/nsa https://example.org/left-out"
                    .to_string(),
                sources: vec![
                    Source::of("https://example.org/nsa".to_string()),
                    Source {
                        used: false,
                        ..Source::of("https://example.org/left-out".to_string())
                    },
                ],
                ..Default::default()
            },
            Topic {
                title: "Self-hosting".to_string(),
                beats: vec![Beat {
                    say: "word ".repeat(183),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        rules: vec!["never say basically".to_string()],
        ..Default::default()
    }
}

/// Each step is offered what it answers with, and no more: research reads and keeps, an outline and a script
/// are one call each, and a change in the person's words may do any of it.
#[test]
fn sec_02_services_3_14_s1_each_step_is_offered_its_own_tools() {
    assert_eq!(
        tools::plan_tools(&Step::Research),
        [Tool::ReadSource, Tool::WebSearch, Tool::NoteSource, Tool::Finish]
    );
    assert_eq!(tools::plan_tools(&Step::Outline), [Tool::SetOutline]);
    assert_eq!(tools::plan_tools(&Step::Script), [Tool::SetScript]);
    let change = tools::plan_tools(&Step::Revise("shorter".to_string()));
    for tool in [Tool::NoteSource, Tool::SetOutline, Tool::SetScript, Tool::Finish] {
        assert!(change.contains(&tool));
    }
    // A source is read as a whole story, where a fact looked up is a short read.
    assert_eq!(
        (tools::READ_SOURCE_MAX_BYTES, tools::WEB_READ_MAX_BYTES),
        (16_000, 6_000)
    );
    // Every answering tool says what it is for.
    for tool in [Tool::ReadSource, Tool::NoteSource, Tool::SetOutline, Tool::SetScript] {
        assert!(naivepost::web_tools::description(&tool).is_some(), "{}", tool.name());
    }
}

/// A step is told what the steps before it left, and nothing of a later one: research starts from the links,
/// the outline from the facts, the script from the outline, the person's voice and a length in words.
#[test]
fn sec_02_services_3_14_s2_each_step_is_told_what_the_steps_before_it_left() {
    let mut episode = episode();
    let style = "Hello and welcome.\n=====\n".to_string() + &"said ".repeat(240) + "\n=====\nBye.\n";
    let told = |episode: &Episode, step: &Step| {
        plan_ask::user(&Ask {
            episode,
            at: 0,
            step,
            context: "",
            style: &style,
        })
    };
    let research = told(&episode, &Step::Research);
    assert!(research.contains("TOPIC: Post-quantum"));
    assert!(research.contains("THE PERSON'S INPUT:\nThe migration is the story."));
    assert!(research.contains("- https://example.org/nsa"));
    assert!(
        !research.contains("- https://example.org/left-out"),
        "an unticked source is not among the sources"
    );
    assert!(research.contains("- Self-hosting"), "the other topics, by name");
    assert!(research.contains("- never say basically"), "what was to be remembered");
    assert!(!research.contains("RESEARCH\n") && !research.contains("HOW THE PERSON WRITES"));
    assert!(research.ends_with("Then call finish."));

    episode.topics[0].sources[0].title = "NSA advises".to_string();
    episode.topics[0].sources[0].facts = vec!["Dec. 2, 2026: move now.".to_string()];
    let outline = told(&episode, &Step::Outline);
    assert!(outline.contains("RESEARCH\nSOURCE https://example.org/nsa\nNSA advises\n- Dec. 2, 2026: move now."));
    // The length is the episode's other topic's, to the ten: 183 words are asked for as 180.
    assert_eq!(plan::target_words(&episode, 0, &style), 180);
    assert!(outline.contains("about 180 words"));
    assert!(outline.contains("never put an opinion in their mouth"));
    assert!(!outline.contains("OUTLINE\n"));

    episode.topics[0].outline = vec![Bullet {
        text: "Move now".to_string(),
        sub: vec!["No algorithm named".to_string()],
    }];
    let script = told(&episode, &Step::Script);
    assert!(script.contains("OUTLINE\n- Move now\n  - No algorithm named"));
    assert!(script.contains("HOW THE PERSON WRITES"));
    assert!(script.contains("About 180 words in all, never more than 216"));
    assert!(!script.contains("SCRIPT\n"), "there is none to change yet");

    // With nothing else written this episode, the length is the last episode's topics': 240, not its 2-word aside.
    episode.topics.remove(1);
    assert_eq!(plan::target_words(&episode, 0, &style), 240);
    assert_eq!(plan::target_words(&episode, 0, ""), plan::TOPIC_WORDS);

    // The User Context is the system message's second half, and with none there is no heading for it.
    assert_eq!(plan_ask::system(&Step::Script, " "), plan_ask::PROMPT);
    assert!(plan_ask::system(&Step::Script, "For students.").ends_with("For students."));
}

/// The three answering calls land on the topic and nowhere else; a list written as a JSON string is read; an
/// empty answer is refused and changes nothing.
#[test]
fn sec_02_services_3_14_s3_the_calls_land_on_the_topic() {
    let mut topic = episode().topics.remove(0);
    let heard = plan_ask::apply(
        &mut topic,
        &call(
            "note_source",
            serde_json::json!({"link": "https://example.org/nsa/", "title": "NSA advises", "facts": "[\"One.\", \" Two. \", \"\"]"}),
        ),
    );
    assert_eq!(heard.as_deref(), Some("kept: 2 facts"));
    assert_eq!(topic.sources.len(), 2, "the same link, with or without its last slash");
    assert_eq!(topic.sources[0].facts, ["One.", "Two."]);
    assert_eq!(topic.sources[0].title, "NSA advises");
    // A page the search found becomes a source of the topic.
    plan_ask::apply(
        &mut topic,
        &call("note_source", serde_json::json!({"link": "https://example.org/found", "title": "Found", "facts": ["A."]})),
    );
    assert_eq!(topic.sources.len(), 3);
    assert!(topic.sources[2].used);

    let before = topic.clone();
    for (name, args) in [
        ("note_source", serde_json::json!({"link": "https://example.org/nsa", "title": "x", "facts": []})),
        ("set_outline", serde_json::json!({"bullets": []})),
        ("set_script", serde_json::json!({"paragraphs": [" "]})),
    ] {
        let heard = plan_ask::apply(&mut topic, &call(name, args)).expect("its own tool");
        assert!(heard.contains("\"error\""), "{name}: {heard}");
    }
    assert_eq!(topic, before, "a refused call changes nothing");
    assert_eq!(plan_ask::apply(&mut topic, &call("web_search", serde_json::json!({}))), None);

    plan_ask::apply(
        &mut topic,
        &call("set_outline", serde_json::json!({"bullets": [{"text": "Move now", "sub": ["No algorithm named"]}, {"text": "My view"}]})),
    );
    assert_eq!(plan::outline_text(&topic.outline), "- Move now\n  - No algorithm named\n- My view\n");

    topic.beats = vec![Beat {
        say: "Old.".to_string(),
        changed: false,
    }];
    let heard = plan_ask::apply(
        &mut topic,
        &call("set_script", serde_json::json!({"paragraphs": ["New one.", "New two."]})),
    );
    assert_eq!(heard.as_deref(), Some("kept: 2 paragraphs"));
    assert_eq!(topic.beats[0].say, "New one.");
    assert!(topic.beats[1].changed, "marked until looked at");
}

/// Research is not done while a source that could be read has no facts, and a script a fifth over its length is
/// sent back once; what changed is counted by the app from the topic before and after.
#[test]
fn sec_02_services_3_14_s4_the_app_checks_and_counts() {
    let mut topic = episode().topics.remove(0);
    let refusal = plan_ask::unkept(&topic, &[]).expect("one source has no facts");
    assert!(refusal.contains("https://example.org/nsa") && !refusal.contains("left-out"));
    // A page that could not be read is not waited for.
    assert_eq!(plan_ask::unkept(&topic, &["https://example.org/nsa".to_string()]), None);
    let before = topic.clone();
    topic.sources[0].facts = vec!["One.".to_string(), "Two.".to_string()];
    assert_eq!(plan_ask::unkept(&topic, &[]), None);
    assert_eq!(
        plan_ask::change(&before, &topic).as_deref(),
        Some("Research: 1 source(s) read, 2 facts kept")
    );
    assert_eq!(plan_ask::change(&topic, &topic), None, "nothing changed, nothing said");

    let read = topic.clone();
    topic.beats = vec![Beat {
        say: "word ".repeat(300),
        ..Default::default()
    }];
    assert_eq!(plan_ask::too_long(&topic, 250), None, "within a fifth");
    let shorter = plan_ask::too_long(&topic, 200).expect("300 words where 200 were asked for");
    assert!(shorter.starts_with("The script is 300 words and the topic has room for about 200, at most 240."));
    assert_eq!(
        plan_ask::change(&read, &topic).as_deref(),
        Some("Script: 1 paragraphs, 300 words, 2:00 to say")
    );
}

const CARD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080" viewBox="0 0 1920 1080">
  <rect width="1920" height="1080" fill="#14171c"/>
  <g>
    <animate attributeName="opacity" dur="8s" fill="freeze" values="0;0;1;1" keyTimes="0;0.1;0.3;1"/>
    <text x="960" y="540" font-family="DejaVu Sans, sans-serif" font-size="96" fill="#e6e9ef" text-anchor="middle">800 BTC</text>
  </g>
</svg>"##;

/// A piece of B-roll is one animated card, drawn from the person's description and checked against the card
/// contract before it is kept: what is refused says what to fix.
#[test]
fn sec_02_services_3_14_s5_a_piece_of_b_roll_is_a_checked_card() {
    assert_eq!(tools::plan_tools(&Step::Broll(0)), [Tool::WriteCard, Tool::Finish]);
    // Its own prompt and the card contract, not the script's.
    let system = plan_ask::system(&Step::Broll(0), "For students.");
    assert!(system.starts_with(plan_ask::BROLL_PROMPT));
    assert!(system.ends_with(naivepost::cut_insert::CARD_GUIDE));
    assert!(!system.contains("For students."));
    // It is told what it shows in the person's words, and the script it plays over.
    let mut episode = episode();
    episode.topics[0].beats = vec![Beat {
        say: "Old wallets woke up.".to_string(),
        ..Default::default()
    }];
    episode.topics[0].brolls = vec![
        Broll::default(),
        Broll {
            about: "A timeline from 2009 to 2026.".to_string(),
            ..Default::default()
        },
    ];
    let told = plan_ask::user(&Ask {
        episode: &episode,
        at: 0,
        step: &Step::Broll(1),
        context: "",
        style: "Hello.",
    });
    assert!(told.contains("SCRIPT -- what is said while it shows\nOld wallets woke up."));
    assert!(told.contains("WHAT IT SHOWS -- the person's own description\nA timeline from 2009 to 2026."));
    assert!(!told.contains("HOW THE PERSON WRITES"), "a card has no voice to take");
    assert!(told.ends_with("then finish."));

    // The card as the contract reads it: its length is its last moving moment.
    assert_eq!(plan_ask::check_card(CARD), Ok(8.0));
    let refused = |doc: String, says: &str| {
        let why = plan_ask::check_card(&doc).expect_err(says);
        assert!(why.contains(says), "{why}");
    };
    refused("Here is the card.".to_string(), "the whole file");
    refused(CARD.replace("0 0 1920 1080", "0 0 800 600"), "viewBox=\"0 0 1920 1080\"");
    refused(
        CARD.replace("<rect", "<image href=\"https://example.org/a.png\"/><rect"),
        "self-contained",
    );
    refused(CARD.replace("800 BTC", "{{amount}}"), "no {{placeholders}}");
    // Hidden as written is hidden wherever nothing plays it: the first card drawn was an empty background.
    refused(CARD.replace("<g>", "<g opacity=\"0\">"), "the finished card");
    refused(CARD.replace("dur=\"8s\"", "dur=\"1s\""), "it runs 1.0 s");
    let still = CARD.lines().filter(|line| !line.contains("<animate")).collect::<Vec<_>>().join("\n");
    refused(still, "nothing in it moves");

    // Kept under a name that says whose it is, and counted as every change is.
    assert_eq!(
        plan_ask::card_file("13-news", "Post-quantum scare, dormant Bitcoin: what now?", 1),
        "13-news-post-quantum-scare-dormant-2.svg"
    );
    // A card already in the folder is never written over: the next name not taken is (first build: a piece taken
    // out and another drawn, or two topics of one title, wrote over a card a cut may use).
    let folder = crate::common::temp_dir_created("plan-cards");
    let first = plan_ask::write_new_card(&folder, "13-news", "Post-quantum scare", 1, "<svg>one</svg>").unwrap();
    let second = plan_ask::write_new_card(&folder, "13-news", "Post-quantum scare", 1, "<svg>two</svg>").unwrap();
    assert_eq!(first, folder.join("13-news-post-quantum-scare-2.svg"));
    assert_eq!(second, folder.join("13-news-post-quantum-scare-3.svg"));
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "<svg>one</svg>", "the first card is as it was");
    // Kept by the one path rule, inside the project, so it goes where the project goes; read back to its file, and
    // a plan's absolute path from before is read as it is (first build: the absolute path, lost on a rename).
    let project = crate::common::temp_dir_created("plan-card-path").join("13-news.naivepost");
    let card = project.join("assets").join("13-news-post-quantum-scare-2.svg");
    let kept = plan::card_kept_as(&project, &card);
    assert_eq!(kept, "project:assets/13-news-post-quantum-scare-2.svg");
    assert_eq!(plan::card_path(&project, &kept), card);
    let renamed = project.with_file_name("14-news.naivepost");
    assert_eq!(plan::card_path(&renamed, &kept), renamed.join("assets/13-news-post-quantum-scare-2.svg"));
    assert_eq!(plan::card_path(&project, "/rec/assets/old.svg"), std::path::PathBuf::from("/rec/assets/old.svg"));
    let before = episode.topics[0].clone();
    episode.topics[0].brolls[1].file = "/rec/assets/13-news-post-quantum-2.svg".to_string();
    episode.topics[0].brolls[1].seconds = 8.0;
    assert_eq!(
        plan_ask::change(&before, &episode.topics[0]).as_deref(),
        Some("B-roll: 13-news-post-quantum-2.svg, 0:08")
    );
}

/// ▶ runs what a topic still needs, in order: research while a link is unread, the outline, the script, and every
/// piece of B-roll described and not drawn; written anew where the outline is cleared, and nothing once all is
/// there.
#[test]
fn sec_03_shell_plan_s6_run_does_research_outline_and_script_in_one_press() {
    let mut topic = episode().topics.remove(0);
    assert_eq!(
        plan::steps_to_run(&topic),
        [Step::Research, Step::Outline, Step::Script]
    );
    topic.sources[0].facts = vec!["One.".to_string()];
    assert_eq!(plan::steps_to_run(&topic), [Step::Outline, Step::Script]);
    topic.outline = plan::outline_from("- One\n");
    assert_eq!(plan::steps_to_run(&topic), [Step::Script]);
    topic.beats = vec![Beat {
        say: "Said.".to_string(),
        changed: false,
    }];
    assert_eq!(plan::steps_to_run(&topic), []);
    // A piece described and not drawn is drawn; one with no words is not asked for.
    topic.brolls = vec![
        Broll {
            after: 1,
            about: "A timeline.".to_string(),
            ..Default::default()
        },
        Broll::default(),
    ];
    assert_eq!(plan::steps_to_run(&topic), [Step::Broll(0)]);
    topic.brolls[0].file = "/a/card.svg".to_string();
    assert_eq!(plan::steps_to_run(&topic), []);
    // The outline cleared: it and the script are written anew.
    topic.outline.clear();
    assert_eq!(plan::steps_to_run(&topic), [Step::Outline, Step::Script]);
    // A page research found is no unread link of the input.
    topic.sources.push(Source {
        kept: true,
        ..Source::of("https://example.org/found".to_string())
    });
    assert_eq!(plan::steps_to_run(&topic)[0], Step::Outline);

    // A link research could not read waits: ▶ does not read it again, nor write the outline and the script anew
    // for it (first build: one dead link made every ▶ rewrite both). The mark comes with research's answer.
    let mut dead = episode().topics.remove(0);
    dead.outline = plan::outline_from("- One\n");
    dead.beats = vec![Beat {
        say: "Said.".to_string(),
        changed: false,
    }];
    assert_eq!(
        plan::steps_to_run(&dead),
        [Step::Research, Step::Outline, Step::Script],
        "its link is not read yet"
    );
    let asked = dead.clone();
    let mut answered = dead.clone();
    answered.sources[0].unread = true;
    plan::take_answer(&mut dead, &asked, &answered);
    assert!(dead.sources[0].unread, "research's mark is kept on the topic");
    assert_eq!(plan::steps_to_run(&dead), []);

    // The script marks each piece where it stands, and a script written anew keeps it within reach.
    topic.beats.push(Beat {
        say: "Second.".to_string(),
        changed: false,
    });
    topic.brolls[1].after = 9;
    assert_eq!(
        plan::topic_script(&topic),
        "Said.\n\n[B-ROLL: A timeline.]\n\nSecond.\n\n[B-ROLL]"
    );
    plan_ask::apply(
        &mut topic,
        &call("set_script", serde_json::json!({"paragraphs": ["Only one."]})),
    );
    assert_eq!(topic.brolls[1].after, 1);
}

/// A step with nothing to work from says what it waits for. And a plan from the day links had a box of their own
/// is read with them in the input.
#[test]
fn sec_03_shell_plan_s3_what_a_step_waits_for_and_an_older_plans_links() {
    // No link at all: the outline is made from the words alone, and waits for them.
    let bare = Topic::default();
    assert!(plan::not_ready(&bare, &Step::Outline).is_some());
    let links_only = Topic {
        brief: "https://example.org/a".to_string(),
        ..Default::default()
    };
    assert!(plan::not_ready(&links_only, &Step::Outline).is_some(), "a link is no word of the person's");

    let dir = crate::common::temp_dir_created("plan-older").join("13-news.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(plan::PLAN_FILE),
        r#"{"title":"13-news","topics":[{"title":"New topic","brief":"M","notes":"gone","sources":[
            {"link":"https://example.org/one","used":true,"title":"","facts":[]},
            {"link":"https://example.org/two","used":true,"title":"","facts":[]}]}]}"#,
    )
    .unwrap();
    let mut kept = plan::load(&dir).expect("read");
    assert_eq!(kept.topics[0].brief, "M\nhttps://example.org/one\nhttps://example.org/two");
    // So the first word typed there drops none of them.
    plan::sync_links(&mut kept.topics[0]);
    assert_eq!(kept.topics[0].sources.len(), 2);
}

/// The plan is kept in the project and read back as it was; the script goes to Prepare as the profile's Script
/// field holds it, and the User Context is sent without last week's script.
#[test]
fn sec_03_shell_plan_s1_the_plan_is_kept_and_handed_on() {
    let dir = crate::common::temp_dir_created("plan-kept").join("13-news.naivepost");
    assert_eq!(plan::load(&dir), None, "no plan yet");
    let mut episode = episode();
    episode.topics[0].beats = vec![
        Beat {
            say: "First paragraph.".to_string(),
            changed: true,
        },
        Beat {
            say: "Second paragraph.".to_string(),
            ..Default::default()
        },
    ];
    plan::save(&dir, &episode).expect("the folder is made for it");
    let mut kept = plan::load(&dir).expect("kept");
    assert!(!kept.topics[0].beats[0].changed, "a mark is the screen's, not the file's");
    kept.topics[0].beats[0].changed = true;
    assert_eq!(kept, episode);

    let script = plan::script_text(&episode);
    assert!(script.starts_with("First paragraph.\n\nSecond paragraph.\n================\nword word"));
    let back = plan::from_script("13-news", &script);
    assert_eq!(back.topics.len(), 2);
    assert_eq!(back.topics[0].beats.len(), 2);

    assert_eq!(
        plan::context_without_script("For students.\n\n****SCRIPT START****\nlast week\n****SCRIPT STOP****"),
        "For students."
    );
}
