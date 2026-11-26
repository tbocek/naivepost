//! F3.10 S1–S5 (`⏩ Speeds`) — the pass's half of the shell: read the page, ask, write back. Rules live in
//! [`crate::cut_speed_pass`], the wire leg in [`crate::speeds_ask`].

use crate::policy;
use crate::ui::clip_pass;
use crate::ui::window;

/// Placed speeds go through `record_edit`, never `seed_review_cut`, so one ↶ takes the pass back.
pub fn run_speeds_pass(window: &adw::ApplicationWindow) -> String {
    let inputs = window::pass_inputs();
    let cut_ = window::newest_review_cut();
    let out = walk_speeds(&inputs, &cut_);
    window::land_pass(window, &cut_, &out);
    out.said
}

pub fn walk_speeds(inputs: &window::PassInputs, cut_: &crate::cut::Cut) -> window::PassOut {
    // An ask no answer reached is said as that, not as an answer of nothing (§09 §2 S8).
    let failed: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
    walk_speeds_with(inputs, cut_, &failed, &|round, batch| {
        let (calls, why) = ask_speeds(inputs, cut_, batch, round);
        if why.is_some() {
            *failed.borrow_mut() = why;
        }
        calls
    })
}

pub fn run_speeds_pass_with_reply(
    window: &adw::ApplicationWindow,
    calls: &[crate::cut_speed_pass::Call],
) -> String {
    let inputs = window::pass_inputs();
    let over = window::newest_review_cut();
    let out = walk_speeds_with(&inputs, &over, &std::cell::RefCell::new(None), &|_, _| {
        calls.to_vec()
    });
    window::land_pass(window, &over, &out);
    out.said
}

/// No calls when there is nothing to ask about or nowhere to ask it.
fn ask_speeds(
    inputs: &window::PassInputs,
    cut_: &crate::cut::Cut,
    batch: &crate::tools::clips::Clips,
    attempt: u32,
) -> (Vec<crate::cut_speed_pass::Call>, Option<String>) {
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
    if asked.failed {
        return (asked.calls, Some(asked.reason));
    }
    (asked.calls, None)
}

/// `ask` is called once per round, so a retry asks again.
fn walk_speeds_with(
    inputs: &window::PassInputs,
    cut_: &crate::cut::Cut,
    failed: &std::cell::RefCell<Option<String>>,
    ask: &dyn Fn(u32, &crate::tools::clips::Clips) -> Vec<crate::cut_speed_pass::Call>,
) -> window::PassOut {
    if !policy::pass_runs(&inputs.policy, policy::Pass::Speeds) {
        return window::PassOut {
            said: "speeds are off \u{2014} the context ruled them out".to_string(),
            cut: None,
        };
    }
    let mut cut_ = cut_.clone();
    let mut changed = false;
    let mut batch = clip_pass::visible_clips(&cut_);
    // Speech stays at 1 unless the User Context switched the pass on.
    if inputs.policy.speed_pass.origin == crate::project::Origin::Default {
        batch.mark_spoken(&spoken_clips(inputs.tree.as_ref(), &batch));
    }
    let footage = crate::cut_speed_pass::footage_total(&batch);

    let (placed, refusals) = clip_pass::rounds(
        &|attempt| crate::cut_speed_pass::place(&batch, &ask(attempt, &batch)),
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
    if let (Some(why), false) = (failed.borrow().clone(), changed) {
        said = format!("speed: no answer came back ({why}) \u{2014} the cut stands as it was");
        window::log_line(&format!("!!! {said}"));
    } else {
        window::log_line(&said);
    }
    window::PassOut {
        said,
        cut: changed.then_some(cut_),
    }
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
