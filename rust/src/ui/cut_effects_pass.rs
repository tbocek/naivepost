//! F3.11 S1–S5 (`✨ Decorations`) — the pass's half of the shell: read the page, ask, write back.

use crate::policy;
use crate::tools::clips::Clips;
use crate::ui::clip_pass;
use crate::ui::window;

pub fn run_effects_pass(window: &adw::ApplicationWindow) -> String {
    clip_pass::run(window, walk_effects)
}

pub fn walk_effects(inputs: &window::PassInputs, cut_: &crate::cut::Cut) -> window::PassOut {
    walk_effects_with(inputs, cut_, &|round, batch| {
        ask_effects(inputs, cut_, batch, round)
    })
}

pub fn run_effects_pass_with_reply(
    window: &adw::ApplicationWindow,
    calls: &[crate::cut_effects_pass::Call],
) -> String {
    clip_pass::run(window, |inputs, over| {
        walk_effects_with(inputs, over, &|_, _| (calls.to_vec(), None))
    })
}

fn ask_effects(
    inputs: &window::PassInputs,
    cut_: &crate::cut::Cut,
    batch: &Clips,
    attempt: u32,
) -> clip_pass::Asked<crate::cut_effects_pass::Call> {
    let Some(tree) = inputs.tree.as_ref() else {
        window::log_line("!!! effects: no project folder to ask from -- nothing asked");
        return (Vec::new(), None);
    };
    // Captions and speeds both come off the batch, so the brief cannot disagree with the rules that read it (S1).
    let rates = clip_rates(batch);
    let rows = clip_pass::rows_of(cut_);
    // Who each clip shows, so the User Context's "whose answers come closer" can be followed.
    let people = crate::who::read(tree)
        .map(|who| who.people)
        .unwrap_or_default();
    let said = crate::textfmt::read_session(&tree.session_tsv()).unwrap_or_default();
    let notes =
        crate::cut_effects_pass::clip_notes(batch, &cut_.segs, &inputs.cameras, &people, &said);
    let asked = crate::effects_ask::ask_noted(
        tree,
        &inputs.context,
        batch,
        &rates,
        &rows,
        &notes,
        attempt,
        &crate::cancel_leg::cancel_check_now(),
    );
    (asked.calls, asked.failed.then_some(asked.reason))
}

fn walk_effects_with(
    inputs: &window::PassInputs,
    cut_: &crate::cut::Cut,
    ask: &dyn Fn(u32, &Clips) -> clip_pass::Asked<crate::cut_effects_pass::Call>,
) -> window::PassOut {
    if let Some(off) = clip_pass::ruled_out(&inputs.policy, policy::Pass::Decorations) {
        return clip_pass::unchanged(off);
    }
    let failed = std::cell::RefCell::new(None);
    let mut cut_ = cut_.clone();
    let mut changed = false;
    let batch = clip_pass::visible_clips(&cut_);
    // `None`: no usable answer, nothing to weigh against the density guide.
    let mut placed_count: Option<usize> = None;
    // P.machine.maxProposedEffects: the density guide only says; this cap refuses.
    let (placed, skipped) = clip_pass::rounds(
        &|attempt| {
            let calls = clip_pass::noting(&failed, ask(attempt, &batch));
            crate::cut_effects_pass::place(&batch, &calls)
        },
        &|effects| {
            let verdict = crate::cut_effects_pass::effect_cap_allows_reply(effects);
            (!verdict.allowed).then_some(verdict.reason)
        },
        crate::cut_effects_pass::rejected,
    );
    let mut said = match placed {
        Some(effects) => {
            if effects.is_empty() {
                // Nothing landed: a right answer to a cut that wants no decoration, not `no_answer`'s failed run.
                placed_count = Some(0);
                "nothing proposed \u{2014} the cut stands as it is".to_string()
            } else {
                placed_count = Some(effects.len());
                let mut effects = effects;
                crate::cut_effects_pass::fit_to_scenes(&mut effects, &cut_.segs);
                cut_.fx.extend(effects.iter().cloned());
                changed = true;
                crate::cut_effects_pass::placed(effects.len())
            }
        }
        None => crate::cut_effects_pass::no_answer(),
    };
    clip_pass::say_refusals(&mut said, skipped);
    if let Some(count) = placed_count {
        // The seconds the page's "Cut" readout shows (`cut_screen::cut_seconds`).
        let seconds = crate::cut_screen::cut_seconds(&cut_);
        let (low, high) = crate::cut_effects_pass::expected_decorations(seconds);
        if crate::cut_effects_pass::above_density_guide(count, seconds) {
            said.push_str(&format!(
                " \u{2014} past the guide: {} ({}-{high} for {})",
                crate::cut_effects_pass::DENSITY_GUIDE,
                low,
                crate::tools::mm_ss(seconds)
            ));
        }
    }
    clip_pass::finish(
        "effects",
        said,
        failed.into_inner(),
        changed.then_some(cut_),
    )
}

fn clip_rates(batch: &Clips) -> Vec<(u32, f64)> {
    let mut rates: Vec<(u32, f64)> = Vec::new();
    for clip in batch.clips() {
        // A stop reports 0 and a fast clip its rate; anything else stays unlisted.
        if clip.rate != 1.0 {
            rates.push((clip.n, clip.rate));
        }
    }
    rates
}
