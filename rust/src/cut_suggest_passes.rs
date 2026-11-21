//! F2.14 §S2b's second half — the three passes that run AFTER the cut: captions (F3.9), speeds (F3.10),
//! decorations (F3.11), and only the ones the policy switches on.
//!
//! They run between a `finish_cut` that passed and the walk-back's landing (`M2 → WB`); kept out of `ui::window` and `cut_suggest_land` (which owns the write, not the ask).
//!
//! - **A pass that is off is never called** ("never called, not called and told to return nothing"): [`order`] filters before anything is dialed.
//! - **Nothing is invented here.** Each door calls its real endpoint and places what came back through `record_edit`; headless, they say their own "no usable answer" line, logged as it stands.

use crate::policy::{self, Pass};
use crate::project::Policy;
use crate::suggest;

/// The three passes in the order §S2b lists them — captions, then speeds, then decorations — minus every one
/// the policy switched off. Pure: a test can enumerate all eight switch combinations without a window.
pub fn order(policy_: &Policy) -> Vec<Pass> {
    [Pass::Captions, Pass::Speeds, Pass::Decorations]
        .into_iter()
        .filter(|pass| policy::pass_runs(policy_, *pass))
        .collect()
}

/// Ask each switched-on pass, in order, over the cut that just landed, and answer §S3's effect line.
///
/// Every door returns the sentence it said (and prints it on the status line), so sentences go to the log unchanged. The count is what the cut holds afterwards minus what it held before: the passes place through `record_edit`.
pub fn run_after_cut(
    window: &adw::ApplicationWindow,
    policy_: &Policy,
    mut log: impl FnMut(&str),
) -> Vec<String> {
    let passes = order(policy_);
    if passes.is_empty() {
        // Nothing to ask: not a refusal and not a zero-count line; "…and 0 effect(s)" would claim a pass ran.
        return Vec::new();
    }
    let before = crate::ui::window_preview::newest_review_cut().fx.len();
    let mut lines: Vec<String> = Vec::new();
    for pass in passes {
        let said = match pass {
            Pass::Captions => crate::ui::run_captions_pass(window),
            Pass::Speeds => crate::ui::run_speeds_pass(window),
            Pass::Decorations => crate::ui::run_effects_pass(window),
        };
        // The speeds and decorations passes log their own line; said again here it stood twice in the log.
        if !said.is_empty() && pass == Pass::Captions {
            log(&said);
        }
    }
    let after = crate::ui::window_preview::newest_review_cut().fx.len();
    // Only ever a gain: a negative count would mean the cut changed for another reason.
    let landed = after.saturating_sub(before);
    // The §S3 line is printed only when it counts something this call placed; `press_model` already logged the walk-back's effect line for the clamped list.
    if landed > 0 {
        lines.push(suggest::effects_line(landed));
    }
    lines
}

/// [`run_after_cut`]'s asks, walked off the window (§03-shell §1: Suggest's run asks on a worker): each pass over the cut the one before it left. Nothing is written: [`land_after_cut`] lands the answers on the window thread, one undo step per pass.
pub fn walk_after_cut(
    inputs: &crate::ui::window::PassInputs,
    cut_: &crate::cut::Cut,
    mut log: impl FnMut(&str),
) -> Vec<crate::ui::window::PassOut> {
    let mut cut_ = cut_.clone();
    let mut outs = Vec::new();
    // 05 F2.16: the cameras' pictures are brought into step with their sound first, so the passes see the cut as it
    // will play.
    if !inputs.sync_cameras.is_empty() && !crate::cancel_leg::cancelled() {
        let out = crate::ui::window::walk_sync(inputs, &cut_);
        if !out.said.is_empty() {
            log(&out.said);
        }
        if let Some(placed) = &out.cut {
            cut_ = placed.clone();
        }
        outs.push(out);
    }
    for pass in order(&inputs.policy) {
        let out = match pass {
            Pass::Captions => crate::ui::window::walk_captions(inputs, &cut_),
            Pass::Speeds => crate::ui::cut_speeds_pass::walk_speeds(inputs, &cut_),
            Pass::Decorations => crate::ui::cut_effects_pass::walk_effects(inputs, &cut_),
        };
        // The speeds and decorations passes log their own line; said again here it stood twice in the log (11-news,
        // 2026-11-21: "5 clip(s) run fast" and "4 decoration(s)" each twice).
        if !out.said.is_empty() && pass == Pass::Captions {
            log(&out.said);
        }
        if let Some(placed) = &out.cut {
            cut_ = placed.clone();
        }
        outs.push(out);
    }
    outs
}

/// 05 F2.14 "Where it runs": the status when the suggestion the passes were asked over was taken back while they ran.
pub const TAKEN_BACK: &str =
    "the suggestion was taken back while its passes ran \u{2014} nothing they proposed was placed";

/// 05 F2.14: the status when the sync check found camera `row` (counted from one) with other shifts than it measured
/// against: the person's shift stands.
pub fn shift_changed(row: i32) -> String {
    format!(
        "the sync check was not placed \u{2014} camera {}'s audio shift was changed by hand while it measured",
        row + 1
    )
}

/// 05 F2.14 "Where it runs": what one pass did — the effects it took out of the cut it was asked over (`over`) and the
/// ones it placed, read off the cut it left (`left`) — put onto the cut on screen, so what the person did while it ran
/// stands: a trim, a scene taken out, an effect taken out or placed. Every pass after the cut works on the effects
/// alone (captions, speeds and decorations place effects; the sync check replaces a camera's audio shifts), so this
/// is the whole of its work. An effect it takes out that is no longer on screen is already out. `Err` is the status
/// for the one edit the work would overwrite: a camera it shifts whose shifts were changed meanwhile (F2.16 measures
/// a camera against the shifts in force on it, so a shift set by hand then stands).
pub fn onto(
    screen: &crate::cut::Cut,
    over: &crate::cut::Cut,
    left: &crate::cut::Cut,
) -> Result<crate::cut::Cut, String> {
    use crate::fx_audio_shift::is_shift;
    let taken = less(&over.fx, &left.fx);
    let placed = less(&left.fx, &over.fx);
    let mut rows: Vec<i32> = taken
        .iter()
        .chain(&placed)
        .filter(|fx| is_shift(fx))
        .map(|fx| fx.cam)
        .collect();
    rows.sort_unstable();
    rows.dedup();
    for row in rows {
        let shifts = |cut: &crate::cut::Cut| -> Vec<crate::cut::Fx> {
            cut.fx
                .iter()
                .filter(|fx| is_shift(fx) && fx.cam == row)
                .cloned()
                .collect()
        };
        let (now, found) = (shifts(screen), shifts(over));
        if !less(&now, &found).is_empty() || !less(&found, &now).is_empty() {
            return Err(shift_changed(row));
        }
    }
    let mut fx = less(&screen.fx, &taken);
    fx.extend(placed);
    Ok(crate::cut::Cut {
        fx,
        ..screen.clone()
    })
}

/// `from` without one of each effect in `take`, in `from`'s order: what one list holds that the other does not.
fn less(from: &[crate::cut::Fx], take: &[crate::cut::Fx]) -> Vec<crate::cut::Fx> {
    let mut rest: Vec<&crate::cut::Fx> = take.iter().collect();
    from.iter()
        .filter(|fx| match rest.iter().position(|other| other == fx) {
            Some(at) => {
                rest.remove(at);
                false
            }
            None => true,
        })
        .cloned()
        .collect()
}

/// What [`land_after_cut`] came to: §S3's effect line when the passes placed something, and the status when
/// something they proposed was not placed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Landed {
    pub lines: Vec<String>,
    pub refused: Option<String>,
}

/// Land what [`walk_after_cut`] walked over `over`, in its order, each pass as what it did onto the cut on screen
/// ([`onto`]), and answer §S3's effect line as [`run_after_cut`] does: what the cut holds afterwards minus what it held
/// before. `mark` is the step `over` landed as ([`crate::cut::History::mark`]): with it taken back while the passes ran
/// (↶ past it, or a new edit after that ↶), nothing they proposed is placed, as landing it would bring back what the
/// person took back and throw away the step ↷ brings back.
pub fn land_after_cut(
    window: &adw::ApplicationWindow,
    over: &crate::cut::Cut,
    mark: u64,
    outs: &[crate::ui::window::PassOut],
) -> Landed {
    if outs.is_empty() {
        return Landed::default();
    }
    let proposed = outs.iter().any(|out| out.cut.is_some());
    if proposed
        && !crate::ui::window::cut_history(window)
            .borrow()
            .stands_on(mark)
    {
        crate::ui::window::log_line(&format!(">>> {TAKEN_BACK}"));
        return Landed {
            lines: Vec::new(),
            refused: Some(TAKEN_BACK.to_string()),
        };
    }
    let before = crate::ui::window_preview::newest_review_cut().fx.len();
    let mut over = over.clone();
    let mut refused: Vec<String> = Vec::new();
    for out in outs {
        if let Some(why) = crate::ui::window::land_pass(window, &over, out) {
            refused.push(why);
        }
        if let Some(left) = &out.cut {
            over = left.clone();
        }
    }
    let after = crate::ui::window_preview::newest_review_cut().fx.len();
    let landed = after.saturating_sub(before);
    Landed {
        lines: if landed > 0 {
            vec![suggest::effects_line(landed)]
        } else {
            Vec::new()
        },
        refused: (!refused.is_empty()).then(|| refused.join("; ")),
    }
}
