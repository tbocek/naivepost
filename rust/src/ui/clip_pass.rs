//! What the Speeds and Decorations passes share between the page and their rules.

use crate::cut::{Cut, Fx};
use crate::cut_speed_pass::{Answer, Reply};
use crate::policy;
use crate::tools::clips::Clips;
use crate::ui::window;
use crate::ui::window::{PassInputs, PassOut};

/// One ask: the calls, and why no answer came when none did.
pub(crate) type Asked<C> = (Vec<C>, Option<String>);

/// The page's half of every pass: read the page, walk, land the result as one undo step (`land_pass`).
pub(crate) fn run(
    window: &adw::ApplicationWindow,
    walk: impl FnOnce(&PassInputs, &Cut) -> PassOut,
) -> String {
    let inputs = window::pass_inputs();
    let over = window::newest_review_cut();
    let out = walk(&inputs, &over);
    window::land_pass(window, &over, &out);
    out.said
}

/// The sentence of a pass the User Context switched off; `None` when it runs. Off means never asked.
pub(crate) fn ruled_out(policy: &crate::project::Policy, pass: policy::Pass) -> Option<String> {
    let name = match pass {
        policy::Pass::Captions => "captions",
        policy::Pass::Speeds => "speeds",
        policy::Pass::Decorations => "decorations",
    };
    (!policy::pass_runs(policy, pass))
        .then(|| format!("{name} are off \u{2014} the context ruled them out"))
}

/// A pass that changes nothing and says why.
pub(crate) fn unchanged(said: String) -> PassOut {
    PassOut { said, cut: None }
}

/// Keeps why an ask reached no answer, so it is said as that and not as an answer of nothing (§09 §2 S8).
pub(crate) fn noting<C>(failed: &std::cell::RefCell<Option<String>>, asked: Asked<C>) -> Vec<C> {
    let (calls, why) = asked;
    if why.is_some() {
        *failed.borrow_mut() = why;
    }
    calls
}

/// The pass's last word, logged once: a failed ask that left the cut alone is said as no answer under `name`.
pub(crate) fn finish(
    name: &str,
    said: String,
    failed: Option<String>,
    changed: Option<Cut>,
) -> PassOut {
    let said = match failed.filter(|_| changed.is_none()) {
        Some(why) => {
            let said =
                format!("{name}: no answer came back ({why}) \u{2014} the cut stands as it was");
            window::log_line(&format!("!!! {said}"));
            said
        }
        None => {
            window::log_line(&said);
            said
        }
    };
    PassOut { said, cut: changed }
}

/// Visible segments in play order, numbered from 1 — not `cut_play::kept_runs`, which merges touching ones and
/// shifts clip numbers. A caption across a clip boundary is clamped to the overlap, not skipped.
pub(crate) fn visible_clips(cut_: &Cut) -> Clips {
    let mut segs: Vec<(f64, f64)> = cut_
        .segs
        .iter()
        .filter(|seg| seg.e > seg.s)
        .map(|seg| (seg.s, seg.e))
        .collect();
    segs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let triples: Vec<(u32, f64, f64)> = segs
        .iter()
        .enumerate()
        .map(|(i, (start, end))| (i as u32 + 1, *start, end - start))
        .collect();
    let mut batch = Clips::new(&triples);
    for fx in cut_.fx.iter().filter(|fx| fx.kind == "text") {
        let clips_now: Vec<(u32, f64, f64)> = batch
            .clips()
            .iter()
            .map(|clip| (clip.n, clip.start, clip.length))
            .collect();
        for (n, start, length) in clips_now {
            let from = fx.t.max(start);
            let to = (fx.t + fx.dur).min(start + length);
            if to - from > 0.0 {
                // Whether a caption fits is not this pass's question.
                let _ = batch.add_caption(n, from - start, to - start, &fx.text);
            }
        }
    }
    batch
}

/// The camera rows the brief names, once there is more than one to tell apart (§9).
pub(crate) fn rows_of(cut_: &Cut) -> Vec<String> {
    let mut rows: Vec<String> = cut_
        .segs
        .iter()
        .filter(|scene| scene.ins.is_empty())
        .map(|scene| (crate::cut_cam::scene_row(scene) + 1).to_string())
        .collect();
    rows.sort_unstable();
    rows.dedup();
    rows
}

/// Two rounds at most (F3.9): a fault or an `over_limit` reply costs the round; a per-call refusal does not.
pub(crate) fn rounds(
    round: &dyn Fn(u32) -> Reply,
    over_limit: &dyn Fn(&[Fx]) -> Option<String>,
    rejected: fn(&str) -> String,
) -> (Option<Vec<Fx>>, Vec<String>) {
    let mut refused = Vec::new();
    for attempt in 1..=2u32 {
        let reply = round(attempt);
        for answer in &reply.answers {
            if let Answer::Refused(reason) = answer {
                refused.push(reason.clone());
            }
        }
        let problem = reply.fault.or_else(|| over_limit(&reply.effects));
        let Some(problem) = problem else {
            return (Some(reply.effects), refused);
        };
        window::log_line(&rejected(&problem));
        if !crate::cut_captions::retries(attempt) {
            break;
        }
    }
    (None, refused)
}

/// A refused call is said in the sentence and the log, or the lane shows less than the reply with no reason.
pub(crate) fn say_refusals(said: &mut String, refused: Vec<String>) {
    for reason in refused {
        said.push_str(" \u{2014} ");
        said.push_str(&reason);
        window::log_line(&reason);
    }
}
