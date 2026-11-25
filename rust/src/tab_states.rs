//! The tab states — `spec/11-flow-index.md` §2.

use crate::{
    cut,
    cut_screen::{self, Preview},
    run::{self, Step},
    shell::Page,
};

/// What the run bar's ▶ means on a page right now (§2's third column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Play {
    Step(Step),
    /// The preview owns the button until ⏹ ends it.
    Transport {
        resume: bool,
    },
    Refused,
}

pub fn play(page: Page, has_cut: bool, transport: run::Transport) -> (Play, Option<&'static str>) {
    // Prepare owns no preview transport, so nothing takes the button from it.
    if page == Page::Prepare {
        return (Play::Step(run::step(page)), None);
    }

    // Narrate and Produce open without a cut (§1) and put the refusal on ▶.
    if !has_cut && matches!(page, Page::Narrate | Page::Produce) {
        return (Play::Refused, Some(cut::NO_CUT_YET));
    }

    // Once something was started on Cut or Narrate, the button is its transport's until ⏹ clears `started`.
    if run::transport_for(page, transport).is_some() && transport.started {
        return (
            Play::Transport {
                resume: transport.cued(),
            },
            None,
        );
    }

    (Play::Step(run::step(page)), None)
}

pub fn preview_lits(preview: &Preview) -> [bool; 3] {
    let lits = [
        !preview.cut_only && !preview.reviewing,
        cut_screen::play_cut_lit(preview),
        cut_screen::review_lit(preview),
    ];
    assert!(
        lits.iter().filter(|lit| **lit).count() == 1,
        "§2 asks for exactly one lit preview mode, got {lits:?}"
    );
    lits
}
