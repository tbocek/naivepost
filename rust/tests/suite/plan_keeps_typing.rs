//! 03-shell Plan: what is typed is kept. Every keystroke reaches `plan.json`, not only a run's first; closing the
//! window or leaving the tab writes what the timer has not yet; and a step's answer, landing after the person
//! typed on, leaves their words as they are now. (2026-12-03: a topic's input, typed after its first keystroke,
//! was never written and was gone when the project was opened again.)

use std::time::Duration;

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::plan_proto::{self as plan, Source, Topic};

use crate::common;

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[test]
fn sec_03_shell_plan_s4_every_keystroke_is_kept_and_closing_writes_the_rest() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        let project = naivepost::project::Project {
            profile: Some(naivepost::project::ProfileUse {
                name: "Talk".to_string(),
                values: [("script".to_string(), "A first topic with enough words in it to be one.\n=====\nA second.".to_string())].into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let window = naivepost::ui::build_window(app, &project, "");
        window.present();
        common::settle();
        let find = |name: &str| common::find_named(&window, name);
        naivepost::ui::view_stack(&window)
            .unwrap()
            .set_visible_child_name(naivepost::ui::plan_proto_window::TAB);
        common::settle();
        find("plan-open-0").unwrap().downcast::<gtk::Button>().unwrap().emit_clicked();
        common::settle();
        let brief: gtk::TextView = find("plan-brief").unwrap().downcast().unwrap();
        let kept = || {
            plan::load(&naivepost::startup::open_dir())
                .map(|episode| episode.topics[0].brief.clone())
                .unwrap_or_default()
        };
        let wait = |ms: u64| common::real_input::drain(Duration::from_millis(ms), Duration::from_secs(5));

        // Typed in one run, key after key: the last of them is what is kept, a moment later.
        let buffer = brief.buffer();
        buffer.set_text("T");
        for word in [" trust", " the", " math."] {
            let mut end = buffer.end_iter();
            buffer.insert(&mut end, word);
            wait(200);
        }
        wait(1500);
        assert_eq!(kept(), "T trust the math.");

        // Typed and closed at once: closing writes it, the timer not having come round yet.
        let mut end = buffer.end_iter();
        buffer.insert(&mut end, " Cracks.");
        window.close();
        common::settle();
        assert_eq!(kept(), "T trust the math. Cracks.");
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(RAN.load(std::sync::atomic::Ordering::SeqCst), "the round never ran");
}

/// A step's answer lands on the topic as it is now: only what the step writes, so the input typed while it ran,
/// and a link taken out meanwhile, stay as the person left them.
#[test]
fn sec_03_shell_plan_s5_an_answer_leaves_what_was_typed_while_it_ran() {
    let asked = Topic {
        title: "Topic".to_string(),
        brief: "Trust. https://example.org/a https://example.org/b".to_string(),
        sources: vec![
            Source::of("https://example.org/a".to_string()),
            Source::of("https://example.org/b".to_string()),
        ],
        ..Default::default()
    };
    let mut answered = asked.clone();
    answered.sources[0].facts = vec!["A fact of a.".to_string()];
    answered.sources[1].facts = vec!["A fact of b.".to_string()];
    answered.sources.push(Source {
        kept: true,
        facts: vec!["Found.".to_string()],
        ..Source::of("https://example.org/found".to_string())
    });
    // Meanwhile the person wrote on, and took b out of the input.
    let mut now = asked.clone();
    now.brief = "Trust the math; it has cracks. https://example.org/a".to_string();
    plan::sync_links(&mut now);
    plan::take_answer(&mut now, &asked, &answered);
    assert_eq!(now.brief, "Trust the math; it has cracks. https://example.org/a");
    let links: Vec<&str> = now.sources.iter().map(|source| source.link.as_str()).collect();
    assert_eq!(links, ["https://example.org/a", "https://example.org/found"]);
    assert_eq!(now.sources[0].facts, ["A fact of a."]);
}

/// A card drawn lands on the piece it was drawn for, found by its words: a piece taken out meanwhile moves the
/// rest (first build: the card went to whichever piece was at its place by then, here none).
#[test]
fn sec_03_shell_plan_s5_a_card_lands_on_its_piece_when_another_is_taken_out() {
    let piece = |about: &str| plan::Broll {
        after: 1,
        about: about.to_string(),
        ..Default::default()
    };
    let asked = Topic {
        brolls: vec![piece("A map."), piece("A timeline.")],
        ..Default::default()
    };
    let mut answered = asked.clone();
    answered.brolls[1].file = "/p/assets/13-news-topic-2.svg".to_string();
    answered.brolls[1].seconds = 8.0;
    let mut now = asked.clone();
    now.brolls.remove(0);
    plan::take_answer(&mut now, &asked, &answered);
    assert_eq!(now.brolls.len(), 1);
    assert_eq!(now.brolls[0].about, "A timeline.");
    assert_eq!(now.brolls[0].file, "/p/assets/13-news-topic-2.svg");
    assert_eq!(now.brolls[0].seconds, 8.0);
}
