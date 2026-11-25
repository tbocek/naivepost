//! F2.14 §S2b's second half — the passes after the cut: captions (F3.9), speeds (F3.10), decorations (F3.11).
//! A pass the policy switches off is never called; each pass calls its real endpoint, nothing is invented.

use crate::policy::{self, Pass};
use crate::project::Policy;
use crate::suggest;

/// The three passes in §S2b's order, minus every one the policy switched off.
pub fn order(policy_: &Policy) -> Vec<Pass> {
    [Pass::Captions, Pass::Speeds, Pass::Decorations]
        .into_iter()
        .filter(|pass| policy::pass_runs(policy_, *pass))
        .collect()
}

/// [`run_after_cut`]'s asks on a worker, each over the cut the one before left; [`land_after_cut`] lands them.
pub fn walk_after_cut(
    inputs: &crate::ui::window::PassInputs,
    cut_: &crate::cut::Cut,
    mut log: impl FnMut(&str),
) -> Vec<crate::ui::window::PassOut> {
    let mut cut_ = cut_.clone();
    let mut outs = Vec::new();
    // 05 F2.16: the cameras' pictures are put in step with their sound first, so the passes see the cut as it plays.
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
        // The speeds and decorations passes log their own line.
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

/// 05 F2.14: the suggestion the passes were asked over was taken back while they ran.
pub const TAKEN_BACK: &str =
    "the suggestion was taken back while its passes ran \u{2014} nothing they proposed was placed";

/// 05 F2.14: camera `row` (from one) had its shifts changed since the sync check measured; the person's shift stands.
pub fn shift_changed(row: i32) -> String {
    format!(
        "the sync check was not placed \u{2014} camera {}'s audio shift was changed by hand while it measured",
        row + 1
    )
}

/// 05 F2.14: one pass's work (effects taken out of `over` and placed on `left`) put onto the cut on screen, so what
/// the person did meanwhile stands. `Err` when it would shift a camera whose shifts were changed by hand.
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

/// `from` without one of each effect in `take`, in `from`'s order.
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

/// §S3's effect line when the passes placed something, and the status when a proposal was not placed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Landed {
    pub lines: Vec<String>,
    pub refused: Option<String>,
}

/// Land the walked passes onto the cut on screen ([`onto`]), answering §S3's effect line; with step `mark` taken
/// back meanwhile nothing is placed, as that would bring back what the person took back.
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
