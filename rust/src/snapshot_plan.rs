//! `02-plan*` snapshots: a plan kept in the fixture, the Plan tab shown, and a topic opened on one of its steps.

use adw::prelude::*;
use gtk4 as gtk;

use crate::plan_proto::{self as plan, Beat, Bullet, Episode, Source, Topic};

pub fn is_plan(screen: &str) -> bool {
    screen.starts_with("02-plan")
}

/// One topic through all three steps, one with links only: what the overview and each tab look like.
fn seed(dir: &std::path::Path) {
    let source = |link: &str, title: &str, facts: &[&str]| Source {
        link: link.to_string(),
        used: true,
        kept: false,
        title: title.to_string(),
        facts: facts.iter().map(|fact| fact.to_string()).collect(),
    };
    let episode = Episode {
        title: "13-news".to_string(),
        topics: vec![
            Topic {
                title: "Post-quantum scare, dormant Bitcoin".to_string(),
                brief: "The price is not the story. The story is how long a migration takes.\n\nhttps://example.org/Press-Room/Press-Releases-Statements/Press-Release-View/Article/4662430/nsa-advises-immediate-transition-to-post-quantum-cryptography-to-protect-nation/\nhttps://example.org/dormant-bitcoin-moves".to_string(),
                sources: vec![
                    source(
                        "https://example.org/Press-Room/Press-Releases-Statements/Press-Release-View/Article/4662430/nsa-advises-immediate-transition-to-post-quantum-cryptography-to-protect-nation/",
                        "NSA advises immediate transition to post-quantum cryptography",
                        &[
                            "Press release of Dec. 2, 2026: owners of national security systems are to accelerate the transition.",
                            "Adversaries are already collecting encrypted data to decrypt it later.",
                        ],
                    ),
                    source(
                        "https://example.org/dormant-bitcoin-moves",
                        "800 BTC move after nearly 17 years",
                        &[
                            "Mining rewards totalling 800 BTC moved for the first time in nearly 17 years.",
                            "Two rewards of 50 BTC went to fresh multisignature addresses.",
                        ],
                    ),
                ],
                outline: vec![
                    Bullet {
                        text: "The NSA says: move to post-quantum cryptography now".to_string(),
                        sub: vec![
                            "No algorithm was named".to_string(),
                            "Harvest now, decrypt later".to_string(),
                        ],
                    },
                    Bullet {
                        text: "Bitcoin fell, and old wallets woke up".to_string(),
                        sub: vec!["800 BTC after nearly 17 years".to_string()],
                    },
                    Bullet {
                        text: "My view: the migration is the hard part, not the maths".to_string(),
                        sub: Vec::new(),
                    },
                ],
                beats: vec![
                    Beat {
                        say: "On December 2, the NSA told the owners of national security systems to move to post-quantum cryptography now. It named no algorithm.".to_string(),
                        ..Default::default()
                    },
                    Beat {
                        say: "Bitcoin fell anyway, and wallets that had been quiet for nearly 17 years moved 800 BTC.".to_string(),
                        ..Default::default()
                    },
                ],
                brolls: vec![plan::Broll {
                    after: 1,
                    about: "A timeline: 2009 the coins are mined, 17 years of nothing, December 2026 they move."
                        .to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Topic {
                title: "A second story".to_string(),
                brief: "https://example.org/a-second-story".to_string(),
                sources: vec![Source::of("https://example.org/a-second-story".to_string())],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    plan::save(dir, &episode).expect("the fixture's copy takes a plan");
}

fn stack(widget: &gtk::Widget) -> Option<adw::ViewStack> {
    if let Some(stack) = widget.downcast_ref::<adw::ViewStack>() {
        return Some(stack.clone());
    }
    let mut child = widget.first_child();
    while let Some(each) = child {
        if let Some(found) = stack(&each) {
            return Some(found);
        }
        child = each.next_sibling();
    }
    None
}

pub fn stage(window: &adw::ApplicationWindow, screen: &str) {
    // Into the folder the window opened (its working copy of the fixture): the tab reads the plan as it is shown.
    seed(&crate::startup::open_dir());
    if let Some(stack) = stack(window.upcast_ref()) {
        stack.set_visible_child_name(crate::ui::plan_proto_window::TAB);
    }
    match screen {
        // A topic that holds an input of links and nothing else: where a story starts.
        "02-plan-new" => crate::ui::plan_proto_window::stage_for_shot(1),
        "02-plan-topic" => crate::ui::plan_proto_window::stage_for_shot(0),
        _ => {}
    }
}
