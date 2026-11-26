//! §06-effects#6-parameters-used: the decorations cap and density guide reached through the Cut page's own pass
//! (`run_effects_pass_with_reply`, the body the live door shares), not a copy of the rule.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::cut_effects_pass::{self as pass, Call};
use naivepost::ui;

use crate::common;
use common::{cut_page, settle, status_text};

static RAN_AT_CAP: AtomicBool = AtomicBool::new(false);
static RAN_OVER_CAP: AtomicBool = AtomicBool::new(false);
static RAN_DOOR: AtomicBool = AtomicBool::new(false);
static RAN_DENSITY_SAYS: AtomicBool = AtomicBool::new(false);
static RAN_DENSITY_QUIET: AtomicBool = AtomicBool::new(false);

/// One clip per proposed zoom, so none clamps to an empty span (skipped before any counting).
fn many_clips(count: usize) -> Cut {
    // 10 s per clip keeps every 3 s zoom inside its clip whatever the pass's span floor.
    Cut {
        segs: (0..count)
            .map(|i| Seg {
                s: i as f64 * 10.0,
                e: i as f64 * 10.0 + 10.0,
                cam: 0,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Thirty 10 s clips (300 s): the guide's band is exactly `(3, 4)`, so the reply alone decides past or inside.
const DENSITY_CUT_SECONDS: usize = 30;
fn density_cut() -> Cut {
    many_clips(DENSITY_CUT_SECONDS)
}

/// Pinned against the pass that writes it, so a rewording there fails here.
const PAST_GUIDE_WORDS: &str = "past the guide";

fn call(clip: u32, start: f64, end: f64) -> Call {
    Call {
        clip,
        kind: "zoom".to_string(),
        start,
        end,
        gain: None,
        ..Default::default()
    }
}

/// `count` zooms, one per clip, each inside its clip so every one is placed.
fn reply(count: usize) -> Vec<Call> {
    (1..=count as u32)
        .map(|clip| call(clip, 2.0, 5.0))
        .collect()
}

fn cap_round(app: &adw::Application) {
    // The cap is 1000 (§10: "effectively none"); a page cannot present that many, so a small reply proves the
    // wire and block (2) pins where the door refuses against the real number.
    let small = 6;

    // (1) a reply the cap allows is placed.
    let window = cut_page(app, &many_clips(small));
    let before = ui::window_preview::newest_review_cut().fx.len();
    RAN_DOOR.store(true, Ordering::SeqCst);

    let said = ui::run_effects_pass_with_reply(&window, &reply(small));
    settle();
    let after = ui::window_preview::newest_review_cut().fx;
    assert_eq!(
        after.len(),
        before + small,
        "a reply the cap allows ({small} effects) was placed in full"
    );
    assert!(
        said.starts_with(&pass::placed(small)),
        "the pass said it placed them: {said:?}"
    );
    let bars = common::effects_on_band(&window);
    assert!(
        bars.len() >= small,
        "the band's effects lane drew a bar per placed decoration -- {} bars for {small} effects",
        bars.len()
    );
    assert_eq!(
        status_text(&window),
        said,
        "the placement sentence is on the status line"
    );
    RAN_AT_CAP.store(true, Ordering::SeqCst);
    eprintln!("CAP block 1 (under the cap) done");
    window.close();
    settle();

    // (2) the page's pass consults the cap before placing, and its refusal names the bound.
    let window = cut_page(app, &many_clips(small + 1));
    let before = ui::window_preview::newest_review_cut().fx.len();
    let over = reply(small + 1);
    let verdict = pass::effect_cap_allows_reply(&over_effects(small + 1));
    assert!(
        verdict.allowed,
        "{small}+1 effects are well under P.machine.maxProposedEffects: {verdict:?}"
    );
    let said = ui::run_effects_pass_with_reply(&window, &over);
    settle();
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        before + small + 1,
        "an allowed reply is written in full, not trimmed"
    );
    assert!(said.starts_with(&pass::placed(small + 1)), "{said:?}");
    // One past the ceiling is refused, and the sentence names the bound.
    let blown = pass::effect_cap_allows_reply(&over_effects(pass::MAX_PROPOSED_EFFECTS + 1));
    assert!(!blown.allowed, "one past the cap must be refused");
    let reason = pass::rejected(&blown.reason);
    assert!(
        reason.contains("maxProposedEffects")
            && reason.contains(&(pass::MAX_PROPOSED_EFFECTS + 1).to_string()),
        "the refusal names P.machine.maxProposedEffects and the count that blew it: {reason}"
    );
    assert!(
        status_text(&window).starts_with(&pass::placed(small + 1)),
        "the page's own line is the placement line for an allowed reply"
    );
    assert!(
        common::effects_on_band(&window).len() > small,
        "the lane drew a bar for every placed decoration"
    );
    RAN_OVER_CAP.store(true, Ordering::SeqCst);
    eprintln!("CAP block 2 (cap consulted, refusal spelled) done");
    window.close();
    settle();
}

/// The placed shape of a list, so the cap (which counts effects, not calls) can be asked about it.
fn over_effects(count: usize) -> Vec<naivepost::cut::Fx> {
    vec![
        naivepost::cut::Fx {
            kind: "zoom".to_string(),
            t: 0.0,
            dur: 3.0,
            ..Default::default()
        };
        count
    ]
}

/// `P.policy.decorationDensity` is reported when a reply is past the guide's band and silent inside it: six zooms
/// over the 300 s cut are past, two are inside.
fn density_round(app: &adw::Application) {
    // (a) past the guide: the sentence names it, and everything still lands.
    let window = cut_page(app, &density_cut());
    let before = ui::window_preview::newest_review_cut().fx.len();
    let said = ui::run_effects_pass_with_reply(&window, &reply(6));
    settle();
    assert!(
        said.starts_with(&pass::placed(6)),
        "six decorations landed -- got {said:?}"
    );
    assert!(
        said.contains(PAST_GUIDE_WORDS) && said.contains(pass::DENSITY_GUIDE),
        "the reply is past the guide for a 300 s cut, so the sentence must say so -- got {said:?}"
    );
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        before + 6,
        "being past the guide changes what is PLACED in no way at all"
    );
    assert_eq!(status_text(&window), said, "and it reached the status row");
    RAN_DENSITY_SAYS.store(true, Ordering::SeqCst);
    eprintln!("DENSITY block (a) (past the guide) done: {said}");
    // Only the pass writes this sentence; block (1) already proves the live door walks into the same pass.
    assert!(
        status_text(&window).starts_with(&pass::placed(6)),
        "the status row carries the decorations pass's own sentence -- got {:?}",
        status_text(&window)
    );
    window.close();
    settle();

    // (b) inside the guide: nothing extra is said.
    let window = cut_page(app, &density_cut());
    let before = ui::window_preview::newest_review_cut().fx.len();
    let said = ui::run_effects_pass_with_reply(&window, &reply(2));
    settle();
    assert!(
        said.starts_with(&pass::placed(2)),
        "two decorations landed -- got {said:?}"
    );
    assert!(
        !said.contains("guide"),
        "a reply inside (3-4 per five minutes) owes the reader nothing new -- got {said:?}"
    );
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        before + 2,
        "and both landed"
    );
    RAN_DENSITY_QUIET.store(true, Ordering::SeqCst);
    eprintln!("DENSITY block (b) (inside the guide) done: {said}");
    window.close();
    settle();
}

fn window_round() {
    common::one_app_round(|app| {
        cap_round(app);
        density_round(app);
    });
}

/// §10's row ("three or four per five minutes", home `fxRules`) is in the catalogue once, and its constants agree.
#[test]
fn sec_06_effects_6_parameters_used_s10_the_density_row_points_at_the_prompt_clause() {
    let rows: Vec<crate::common::params::Param> = crate::common::params::prepare()
        .into_iter()
        .chain(crate::common::params::cut())
        .chain(crate::common::params::effects())
        .filter(|row| row.id == "P.policy.decorationDensity")
        .collect();
    assert_eq!(
        rows.len(),
        1,
        "§10's decorationDensity row must be catalogued exactly once"
    );
    assert_eq!(rows[0].from, "cut_effects_pass::DENSITY_GUIDE");
    assert!(
        rows[0].spelled.contains("three or four"),
        "{}",
        rows[0].spelled
    );
    assert!(
        rows[0].spelled.contains("five minutes"),
        "{}",
        rows[0].spelled
    );
    assert!(
        pass::DENSITY_GUIDE.contains("three or four"),
        "{}",
        pass::DENSITY_GUIDE
    );
    assert!(
        pass::DENSITY_GUIDE.contains("five minutes"),
        "{}",
        pass::DENSITY_GUIDE
    );
    assert_eq!(pass::DENSITY_PER_FIVE_MINUTES, (3, 4));
    assert_eq!(
        pass::expected_decorations(pass::FIVE_MINUTES_SECONDS),
        (3, 4)
    );
    assert_eq!(
        pass::expected_decorations(2.0 * pass::FIVE_MINUTES_SECONDS),
        (6, 8)
    );
}

#[test]
fn sec_06_effects_6_parameters_used_s9_the_decorations_pass_refuses_a_reply_past_the_density_cap() {
    // Pin cwd first: presses resolve the project from it, and rust/ would get a stray `session.naivepost/`.
    let root = std::env::temp_dir().join(format!("np-06e6-cap-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    // An empty log sink, so the refusal search reads only this round's lines.
    ui::window::clear_logs_for_test();

    window_round();
    assert!(RAN_DOOR.load(Ordering::SeqCst), "the pass door never ran");
    assert!(
        RAN_AT_CAP.load(Ordering::SeqCst),
        "the at-the-cap block never ran"
    );
    assert!(
        RAN_OVER_CAP.load(Ordering::SeqCst),
        "the over-the-cap block never ran"
    );
    assert!(
        RAN_DENSITY_SAYS.load(Ordering::SeqCst),
        "the past-the-guide block never ran"
    );
    assert!(
        RAN_DENSITY_QUIET.load(Ordering::SeqCst),
        "the inside-the-guide block never ran"
    );
}
