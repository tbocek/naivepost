//! §05-cut#2 — "base = the last suggestion or what the page opened with" (`spec/05-cut.md` §2).

use glib::object::Cast;

use crate::cut::{self, Cut, Seg};
use crate::suggest::Applied;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub(crate) type Recorder = fn(&adw::ApplicationWindow, &Cut);

/// §F2.14 S2a/S2b: which half of Suggest this press runs.
#[derive(Debug, Clone, PartialEq)]
pub struct SuggestAnswer {
    pub said: String,
    pub refused: bool,
    pub stops: bool,
}

pub fn suggest_press(
    window: &adw::ApplicationWindow,
    policy_: &crate::project::Policy,
    busy: bool,
) -> SuggestAnswer {
    use crate::project::CutMode;
    if let Some(reason) = refuse_suggest_run(busy) {
        return SuggestAnswer {
            said: reason,
            refused: true,
            stops: true,
        };
    }
    let said = match crate::policy::cut_mode_of(policy_) {
        CutMode::Words => press_words(window),
        CutMode::Model => press_model(window),
    };
    SuggestAnswer {
        said,
        refused: false,
        stops: true,
    }
}

fn press_words(window: &adw::ApplicationWindow) -> String {
    let made = crate::cut_suggest_words_run::press_words(window);
    // §S2a: the log takes the long line, the status `cut by the words: N segments`; an empty cut says nothing.
    if !made.is_empty() {
        if let Some(status) = crate::ui::window::find_status(window.upcast_ref()) {
            status.set_text(&made);
        }
    }
    made
}

fn press_model(window: &adw::ApplicationWindow) -> String {
    let (tree, parts) = match crate::ui::cut_suggest_model_run::press_parts() {
        Ok(got) => got,
        Err(why) => return crate::ui::cut_suggest_model_run::blocked(why).said,
    };
    open_run();
    let held = window.clone();
    // The breaths at the joins are read off the whole voice tracks, on the worker (on the window thread it froze).
    let project = parts.project.clone();
    let breath_tree = tree.clone();
    crate::ui::background::run(
        "suggest",
        move || {
            let made = crate::ui::cut_suggest_model_run::ask_on_worker(tree, parts);
            let breathed = if made.wrote {
                crate::cut_breaths::proposed(&breath_tree, &project, &made.applied.segs)
            } else {
                Vec::new()
            };
            (made, breathed)
        },
        move |(made, breathed)| land_model(&held, made, &breathed),
    );
    String::new()
}

pub(crate) fn open_run() {
    let Some(bar) = WINDOW_PAGE.with(
        |WindowPage {
             window_bar: bars, ..
         }| bars.borrow().last().cloned(),
    ) else {
        return;
    };
    let Some(queue) = WINDOW_PAGE.with(
        |WindowPage {
             window_queue: slots,
             ..
         }| slots.borrow().last().cloned(),
    ) else {
        return;
    };
    let project = crate::ui::window::session_handle().borrow().clone();
    crate::runqueue::start_run(
        &mut bar.borrow_mut(),
        &mut queue.borrow_mut(),
        &mut crate::exchanges::RunLog::new(),
        crate::run::Step::Suggest,
        crate::run::snapshot_sources(&project),
    );
    crate::ui::run_close::note_started_run(&bar);
    crate::run_stages::mirror_switches(&bar.borrow());
}

fn land_model(
    window: &adw::ApplicationWindow,
    made: crate::ui::cut_suggest_model_run::Landed,
    breathed: &[(f64, f64)],
) {
    // ⏹ outranks whatever the call came back with: the run was stopped, nothing failed.
    if crate::cancel_leg::cancelled() {
        end_run(window, crate::ui::cut_suggest_model_run::STOPPED);
        return;
    }
    if !made.wrote {
        // Nothing landed (§S2 S6, no answer, a refusal): the cut on screen stands as it was.
        end_run(window, &made.said);
        return;
    }
    land_breathed(window, &made.applied, breathed);
    let inputs = crate::ui::window::pass_inputs();
    if nothing_after(&inputs) || crate::cancel_leg::cancelled() {
        end_run(window, &made.said);
        return;
    }
    walk_passes(window, inputs, made.said);
}

/// 05 F2.14 "Where it runs": each pass lands onto the cut on screen then, so an edit made meanwhile stands, and
/// nothing lands once the suggestion was taken back.
fn walk_passes(
    window: &adw::ApplicationWindow,
    inputs: crate::ui::window::PassInputs,
    said: String,
) {
    let cut_ = crate::ui::window::newest_review_cut();
    let over = cut_.clone();
    let mark = crate::ui::window::cut_history(window).borrow().mark();
    let held = window.clone();
    crate::ui::background::run(
        "suggest passes",
        move || {
            crate::cut_suggest_passes::walk_after_cut(&inputs, &cut_, crate::ui::window::log_line)
        },
        move |outs| {
            let landed = crate::cut_suggest_passes::land_after_cut(&held, &over, mark, &outs);
            for line in &landed.lines {
                crate::ui::window::log_line(line);
            }
            end_run(&held, landed.refused.as_deref().unwrap_or(&said));
        },
    );
}

/// F2.14 S2a: the passes the policy switches on, asked over the words cut on a worker. None on: this closes the run
/// the words press opened.
pub(crate) fn passes_after_words(window: &adw::ApplicationWindow, said: &str) {
    let inputs = crate::ui::window::pass_inputs();
    if nothing_after(&inputs) || crate::cancel_leg::cancelled() {
        end_run(window, said);
        return;
    }
    walk_passes(window, inputs, said.to_string());
}

pub(crate) fn end_words_run(window: &adw::ApplicationWindow, said: &str) {
    end_run(window, said);
}

fn nothing_after(inputs: &crate::ui::window::PassInputs) -> bool {
    crate::cut_suggest_passes::order(&inputs.policy).is_empty() && inputs.sync_cameras.is_empty()
}

fn end_run(window: &adw::ApplicationWindow, said: &str) {
    crate::ui::run_close::close_window_run();
    if !said.is_empty() {
        if let Some(status) = crate::ui::window::find_status(window.upcast_ref()) {
            status.set_text(said);
        }
    }
}

pub fn land_effects(window: &adw::ApplicationWindow, answer: &Applied) {
    if answer.effects.is_empty() {
        return;
    }
    let mut with_effects = screen_cut();
    with_effects.fx = answer.effects.clone();
    if let Some(recorder) = CUT_PAGE.with(|CutPage { recorder: slot, .. }| slot.get()) {
        recorder(window, &with_effects);
    }
    if let Some(Some(tree)) = session_tree() {
        if let Err(why) = crate::cut_save::write_cut_at(&with_effects, &tree) {
            crate::ui::window_logs::say_failure(&format!("!!! could not save the cut -- {why}"));
        }
    }
}

pub(crate) type Session = Option<crate::layout::Tree>;

pub fn point_session_at(tree: Option<crate::layout::Tree>) {
    CUT_PAGE.with(|CutPage { session: slot, .. }| *slot.borrow_mut() = Some(tree));
}

pub(crate) fn session_tree() -> Option<Option<crate::layout::Tree>> {
    CUT_PAGE
        .with(|CutPage { session: slot, .. }| slot.borrow().clone())
        .or_else(crate::ui::window_line_step::last_session_tree)
        .or_else(|| {
            let dir = crate::startup::open_dir();
            crate::layout::Tree::new(&dir).ok().map(Some)
        })
}

pub fn session() -> Option<crate::layout::Tree> {
    session_tree().flatten()
}

/// §F2.14 S1: in the flowchart's fixed order; `None` when the press may run.
pub fn refuse_suggest_run(busy: bool) -> Option<String> {
    let tree = match session_tree() {
        Some(Some(tree)) => tree,
        _ => return Some(crate::suggest::NO_TIMELINE.to_string()),
    };
    // F1.12 S2 first: this press remakes the marks from an edited `final.txt`, and the remake's fresh `retakes.tsv`
    // stamp makes the hand-edit question below refuse only while an edit really still stands.
    if crate::hand_edit::edited(mtime(&tree.final_txt()), mtime(&tree.retakes_tsv())) {
        let sources = crate::ui::window::session_sources();
        if let Some(outcome) = crate::hand_edit::before_cut(&tree, &sources) {
            for line in &outcome.logs {
                crate::ui::window::log_line(line);
            }
            // The ceiling refusal is this press's answer; `refuse` below would overwrite it with the wrong advice.
            if outcome.refused {
                let said = outcome
                    .logs
                    .last()
                    .map(|line| line.trim_start_matches('!').trim_start().to_string())
                    .unwrap_or_else(|| "the edit was refused".to_string());
                return Some(said);
            }
        }
    }
    let hand_edits = crate::hand_edit::edited(mtime(&tree.final_txt()), mtime(&tree.retakes_tsv()));
    let has_timeline = tree.session_txt().exists();
    if let Some(refuse) = crate::suggest::refuse(busy, hand_edits, has_timeline) {
        return Some(refuse.said().to_string());
    }
    let states = crate::cut_suggest_words::read_word_states(
        &tree,
        &crate::ui::window::newest_review_cut(),
        &crate::ui::cut_folds::page_recordings(),
    );
    let (may_run, sentence) = crate::cut_suggest_words::press_answer(&states);
    (!may_run).then_some(sentence)
}

fn mtime(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

pub fn install(read: fn() -> Cut, recorder: Recorder) {
    CUT_PAGE.with(|CutPage { read: slot, .. }| slot.set(Some(read)));
    CUT_PAGE.with(|CutPage { recorder: slot, .. }| slot.set(Some(recorder)));
}

fn screen_cut() -> Cut {
    CUT_PAGE
        .with(|CutPage { read: slot, .. }| slot.get())
        .map(|read| read())
        .unwrap_or_default()
}

/// The walk-back's segments, every insert of `before` once as it stands (§7: "Suggest replaces the footage half and
/// the effects, keeps inserts"; `kept_inserts` are the same cards), and the effects clamped against that cut.
pub fn suggested_cut(before: &Cut, answer: &Applied) -> Cut {
    let mut landed = before.clone();
    let rows: Vec<i32> = crate::cut_suggest_words::depended_cam_slots(before);
    let footage: Vec<Seg> = answer
        .segs
        .iter()
        .map(|(s, e)| {
            let scene = Seg {
                s: *s,
                e: *e,
                ..Default::default()
            };
            Seg {
                cam: crate::effect_overlap::suggested_scene_cam_of(&scene, &rows),
                ..scene
            }
        })
        .collect();
    landed.segs = cut::keep_inserts(&footage, &before.segs);
    landed.fx = answer.effects.clone();
    follow_the_speaker(&mut landed);
    landed
}

pub(crate) fn inserts_of(cut: &Cut) -> Vec<Seg> {
    cut.segs
        .iter()
        .filter(|seg| !seg.ins.is_empty())
        .cloned()
        .collect()
}

/// §F2.15: with two camera rows and Prepare's who.json, each landed scene shows whoever speaks; undone with the rest.
fn follow_the_speaker(landed: &mut Cut) {
    let recordings = crate::ui::page_recordings();
    let rows = crate::timeline::rows_for(&recordings, landed);
    let mut distinct = rows.clone();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() < 2 {
        return;
    }
    let Some(Some(tree)) = session_tree() else {
        return;
    };
    match crate::cut_follow::follow(&tree, &landed.segs, &recordings, &rows) {
        Ok((segs, logs)) => {
            landed.segs = segs;
            for line in &logs {
                crate::ui::window::log_line(line);
            }
        }
        Err(why) => {
            crate::ui::window::log_line(&format!(">>> cameras: nothing to follow -- {why}"))
        }
    }
}

/// The words cut (§S2a), its breaths read on this thread; with no session folder it lands as it came.
pub fn land_spans(window: &adw::ApplicationWindow, spans: &[(f64, f64)]) -> Cut {
    let breathed = match session_tree() {
        Some(Some(tree)) => {
            let project = crate::ui::window::session_handle().borrow().clone();
            crate::cut_breaths::proposed(&tree, &project, spans)
        }
        _ => spans.to_vec(),
    };
    land_breathed(window, &spans_answer(spans), &breathed)
}

pub(crate) fn spans_answer(spans: &[(f64, f64)]) -> Applied {
    Applied {
        segs: spans.to_vec(),
        kept_inserts: Vec::new(),
        effects: Vec::new(),
        log: Vec::new(),
    }
}

/// A join with a card in it in the cut on screen NOW keeps its two breaths (S3b), so a card placed meanwhile counts.
pub fn land_breathed(
    window: &adw::ApplicationWindow,
    answer: &Applied,
    breathed: &[(f64, f64)],
) -> Cut {
    let (segs, lines) =
        crate::cut_breaths::kept_at_cards(&answer.segs, breathed, &inserts_of(&screen_cut()));
    for line in &lines {
        crate::ui::window::log_line(line);
    }
    land_as_is(
        window,
        &Applied {
            segs,
            ..answer.clone()
        },
    )
}

/// The base moves to the landed cut in the same write: §2 says the base IS the last suggestion.
fn land_as_is(window: &adw::ApplicationWindow, answer: &Applied) -> Cut {
    let before = screen_cut();
    let landed = suggested_cut(&before, answer);
    // The recorder first: one undo step, so ↶ takes the suggestion back like any edit.
    if let Some(recorder) = CUT_PAGE.with(|CutPage { recorder: slot, .. }| slot.get()) {
        recorder(window, &landed);
    }
    if let Some(Some(tree)) = session_tree() {
        if let Err(why) = crate::cut_save::write_cut_at(&landed, &tree) {
            crate::ui::window_logs::say_failure(&format!("!!! could not save the cut -- {why}"));
        }
    }
    landed
}
