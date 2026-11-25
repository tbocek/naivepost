//! 11-flow-index §2 Tab states: when each tab opens, and what the run bar's ▶ means there.

use naivepost::{
    cut, cut_screen,
    cut_screen::Preview,
    project::{Project, Source},
    run, shell, tab_states,
};

fn project(footage: bool) -> Project {
    let mut p = Project::default();
    p.sources.push(Source {
        path: "take.mp4".into(),
        footage,
        ..Default::default()
    });
    p
}

#[test]
fn sec_11_flow_index_2_tab_states_s1_three_tabs_open_always_and_cut_waits_for_footage() {
    // Prepare: "always" — an empty project must open it.
    assert_eq!(shell::lock(shell::Page::Prepare, &Project::default()), None);
    assert_eq!(
        shell::lock(shell::Page::Prepare, &project(false)),
        None,
        "Prepare opens with nothing filmed"
    );

    // Cut: "once a source is footage", and the reason names where to go.
    let no_footage = project(false);
    let reason = shell::lock(shell::Page::Cut, &no_footage).expect("Cut waits for footage");
    assert_eq!(reason, shell::CUT_LOCK);
    assert!(
        reason.contains("Add footage on the Prepare step first"),
        "the bounce says where the footage goes: {reason}"
    );
    assert_eq!(shell::lock(shell::Page::Cut, &project(true)), None);

    for page in [shell::Page::Narrate, shell::Page::Produce] {
        for footage in [false, true] {
            assert_eq!(
                shell::lock(page, &project(footage)),
                None,
                "{} opens whatever the state",
                page.label()
            );
        }
    }
}

#[test]
fn sec_11_flow_index_2_tab_states_s2_prepare_runs_prepare_whatever_else_is_going_on() {
    let states = [
        (false, run::Transport::default()),
        (true, run::Transport::default()),
        // A started-and-playing transport cannot take the button from Prepare: the page owns none.
        (
            true,
            run::Transport {
                playing: true,
                started: true,
            },
        ),
    ];
    for (has_cut, transport) in states {
        let (play, reason) = tab_states::play(shell::Page::Prepare, has_cut, transport);
        assert_eq!(
            play,
            tab_states::Play::Step(run::Step::Prepare),
            "cut={has_cut}"
        );
        assert_eq!(reason, None, "Prepare never refuses");
    }
    // Prepare has no preview transport at all (§2).
    assert_eq!(
        run::transport_for(
            shell::Page::Prepare,
            run::Transport {
                playing: true,
                started: true
            }
        ),
        None
    );
}

#[test]
fn sec_11_flow_index_2_tab_states_s3_cut_runs_suggest_until_the_preview_starts_then_drives_it() {
    assert_eq!(
        tab_states::play(shell::Page::Cut, false, run::Transport::default()).0,
        tab_states::Play::Step(run::Step::Suggest)
    );

    assert_eq!(
        tab_states::play(
            shell::Page::Cut,
            true,
            run::Transport {
                playing: true,
                started: true
            }
        )
        .0,
        tab_states::Play::Transport { resume: false }
    );

    assert_eq!(
        tab_states::play(
            shell::Page::Cut,
            true,
            run::Transport {
                playing: false,
                started: true
            }
        )
        .0,
        tab_states::Play::Transport { resume: true }
    );

    // ⏹ cleared `started`: ▶ is the page's step again, which is what "until ⏹" means.
    assert_eq!(
        tab_states::play(shell::Page::Cut, true, run::Transport::default()).0,
        tab_states::Play::Step(run::Step::Suggest)
    );

    // A Cut page with no footage is refused at the tab, not by ▶.
    assert!(shell::lock(shell::Page::Cut, &project(false)).is_some());
    assert_eq!(
        tab_states::play(shell::Page::Cut, false, run::Transport::default()).1,
        None,
        "▶ on Cut never refuses for missing footage; the tab lock already did"
    );

    for page in shell::Page::all() {
        let (play, _) = tab_states::play(page, true, run::Transport::default());
        assert_eq!(
            play,
            tab_states::Play::Step(run::step(page)),
            "{}",
            page.label()
        );
    }
}

#[test]
fn sec_11_flow_index_2_tab_states_s4_narrate_writes_and_speaks_once_there_is_a_cut() {
    assert_eq!(
        tab_states::play(shell::Page::Narrate, true, run::Transport::default()).0,
        tab_states::Play::Step(run::Step::Narrate)
    );

    // §3's refusal, byte for byte, while the tab itself stayed open.
    let (play, reason) = tab_states::play(shell::Page::Narrate, false, run::Transport::default());
    assert_eq!(play, tab_states::Play::Refused);
    assert_eq!(reason, Some(cut::NO_CUT_YET));
    assert_eq!(
        reason.unwrap(),
        "no cut yet \u{2014} build one on the Cut step first",
        "the sentence is §3's, em dash included"
    );

    // A started preview owns the button here too, playing or cued.
    assert_eq!(
        tab_states::play(
            shell::Page::Narrate,
            true,
            run::Transport {
                playing: true,
                started: true
            }
        )
        .0,
        tab_states::Play::Transport { resume: false }
    );
    assert_eq!(
        tab_states::play(
            shell::Page::Narrate,
            true,
            run::Transport {
                playing: false,
                started: true
            }
        )
        .0,
        tab_states::Play::Transport { resume: true }
    );
}

#[test]
fn sec_11_flow_index_2_tab_states_s5_narrate_refuses_only_without_a_cut() {
    let (play, reason) = tab_states::play(shell::Page::Narrate, false, run::Transport::default());
    assert_eq!(play, tab_states::Play::Refused);
    assert_eq!(reason, Some(cut::NO_CUT_YET));
    assert_eq!(
        tab_states::play(shell::Page::Narrate, true, run::Transport::default()),
        (tab_states::Play::Step(run::Step::Narrate), None),
        "with a cut, ▶ writes and speaks"
    );
}

#[test]
fn sec_11_flow_index_2_tab_states_s6_produce_renders_and_exactly_one_preview_mode_is_lit() {
    assert_eq!(
        tab_states::play(shell::Page::Produce, false, run::Transport::default()).1,
        Some(cut::NO_CUT_YET)
    );
    assert_eq!(
        tab_states::play(shell::Page::Produce, true, run::Transport::default()).0,
        tab_states::Play::Step(run::Step::Produce)
    );
    // Produce owns no preview transport, so a running player never holds its ▶.
    assert_eq!(
        run::transport_for(
            shell::Page::Produce,
            run::Transport {
                playing: true,
                started: true
            }
        ),
        None
    );
    assert_eq!(
        tab_states::play(
            shell::Page::Produce,
            true,
            run::Transport {
                playing: true,
                started: true
            }
        )
        .0,
        tab_states::Play::Step(run::Step::Produce),
        "a playing preview is not Produce's business"
    );

    // §2's "one lit, one ⏸": recording ▶, cut ▶✂, review ▶✂✂ — exactly one at a time.
    let recording = Preview {
        cut_only: false,
        reviewing: false,
    };
    let cut_mode = Preview {
        cut_only: true,
        reviewing: false,
    };
    let review = Preview {
        cut_only: false,
        reviewing: true,
    };
    assert!(
        tab_states::preview_lits(&recording)
            .iter()
            .filter(|lit| **lit)
            .count()
            == 1,
        "recording ▶ alone"
    );
    assert!(
        tab_states::preview_lits(&cut_mode)
            .iter()
            .filter(|lit| **lit)
            .count()
            == 1,
        "cut ▶✂ alone"
    );
    assert!(
        tab_states::preview_lits(&review)
            .iter()
            .filter(|lit| **lit)
            .count()
            == 1,
        "review ▶✂✂ alone"
    );
    // `play_cut_lit` goes dark under a review, which keeps §2's "one lit" true even there.
    assert!(
        tab_states::preview_lits(&Preview {
            cut_only: true,
            reviewing: true
        })
        .iter()
        .filter(|lit| **lit)
        .count()
            == 1,
        "a review lights ▶✂✂ alone even with cut_only left set"
    );
    assert!(!cut_screen::play_cut_lit(&Preview {
        cut_only: true,
        reviewing: true
    }));
    // P.policy.reviewPadSeconds either side of each join; `cut_screen::can_review` (≥2 real clips) gates it.
    assert_eq!(naivepost::cut_review::REVIEW_PAD_SECONDS, 10.0);
    assert!(cut_screen::play_cut_lit(&cut_mode));
    assert!(cut_screen::review_lit(&review));
    assert!(!cut_screen::play_cut_lit(&review));
}
