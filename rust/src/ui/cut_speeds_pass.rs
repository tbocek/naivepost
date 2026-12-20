//! F3.10 S1–S5 (`⏩ Speeds`) — the pass's half of the shell: read the page, ask, write back. Rules live in
//! [`crate::cut_speed_pass`], the wire leg in [`crate::speeds_ask`].

use crate::policy;
use crate::ui::clip_pass;
use crate::ui::window;

/// Placed speeds go through `record_edit`, never `seed_review_cut`, so one ↶ takes the pass back.
pub fn run_speeds_pass(window: &adw::ApplicationWindow) -> String {
    clip_pass::run(window, walk_speeds)
}

pub fn walk_speeds(inputs: &window::PassInputs, cut_: &crate::cut::Cut) -> window::PassOut {
    walk_speeds_with(inputs, cut_, &|round, batch| {
        ask_speeds(inputs, cut_, batch, round)
    })
}

pub fn run_speeds_pass_with_reply(
    window: &adw::ApplicationWindow,
    calls: &[crate::cut_speed_pass::Call],
) -> String {
    clip_pass::run(window, |inputs, over| {
        walk_speeds_with(inputs, over, &|_, _| (calls.to_vec(), None))
    })
}

/// No calls when there is nothing to ask about or nowhere to ask it.
fn ask_speeds(
    inputs: &window::PassInputs,
    cut_: &crate::cut::Cut,
    batch: &crate::tools::clips::Clips,
    attempt: u32,
) -> clip_pass::Asked<crate::cut_speed_pass::Call> {
    let Some(tree) = inputs.tree.as_ref() else {
        window::log_line("!!! speed: no project folder to ask from -- nothing asked");
        return (Vec::new(), None);
    };
    let clips: Vec<(u32, f64)> = batch
        .clips()
        .iter()
        .map(|clip| (clip.n, clip.length))
        .collect();
    // Off the batch itself, so the brief says what the refusal will (§F3.10 S1).
    let captioned: Vec<(u32, usize)> = batch
        .clips()
        .iter()
        .map(|clip| (clip.n, batch.captions_of(clip.n).len()))
        .filter(|(_, count)| *count > 0)
        .collect();
    let rows = clip_pass::rows_of(cut_);
    let asked = crate::speeds_ask::ask_named(
        tree,
        &inputs.context,
        &clips,
        &captioned,
        &rows,
        attempt,
        &crate::cancel_leg::cancel_check_now(),
    );
    (asked.calls, asked.failed.then_some(asked.reason))
}

/// `ask` is called once per round, so a retry asks again.
fn walk_speeds_with(
    inputs: &window::PassInputs,
    cut_: &crate::cut::Cut,
    ask: &dyn Fn(u32, &crate::tools::clips::Clips) -> clip_pass::Asked<crate::cut_speed_pass::Call>,
) -> window::PassOut {
    if let Some(off) = clip_pass::ruled_out(&inputs.policy, policy::Pass::Speeds) {
        return clip_pass::unchanged(off);
    }
    let failed = std::cell::RefCell::new(None);
    let mut cut_ = cut_.clone();
    let mut changed = false;
    let mut batch = clip_pass::visible_clips(&cut_);
    // Speech stays at 1 unless the User Context switched the pass on.
    if inputs.policy.speed_pass.origin == crate::project::Origin::Default {
        batch.mark_spoken(&spoken_clips(inputs.tree.as_ref(), &batch));
    }
    let footage = crate::cut_speed_pass::footage_total(&batch);

    let (placed, refusals) = clip_pass::rounds(
        &|attempt| {
            let calls = clip_pass::noting(&failed, ask(attempt, &batch));
            crate::cut_speed_pass::place(&batch, &calls)
        },
        &|_| None,
        crate::cut_speed_pass::rejected,
    );
    let mut said = match placed {
        Some(effects) => {
            if effects.is_empty() {
                "nothing runs fast \u{2014} every clip plays at 1".to_string()
            } else {
                cut_.fx.extend(effects.iter().cloned());
                changed = true;
                crate::cut_speed_pass::runs_fast(&batch, &effects, footage)
            }
        }
        None => crate::cut_speed_pass::no_answer(),
    };
    clip_pass::say_refusals(&mut said, refusals);
    clip_pass::finish("speed", said, failed.into_inner(), changed.then_some(cut_))
}

/// The clips some spoken line of the session timeline overlaps (`session.tsv`, its SPEAKER and NARRATOR rows).
pub fn spoken_clips(
    tree: Option<&crate::layout::Tree>,
    batch: &crate::tools::clips::Clips,
) -> Vec<u32> {
    let Some(tree) = tree else {
        return Vec::new();
    };
    let rows = crate::textfmt::read_session(&tree.session_tsv()).unwrap_or_default();
    batch
        .clips()
        .iter()
        .filter(|clip| {
            rows.iter().any(|row| {
                row.who != "EVENT"
                    && !row.text.trim().is_empty()
                    && row.start < clip.start + clip.length
                    && row.end > clip.start
            })
        })
        .map(|clip| clip.n)
        .collect()
}
