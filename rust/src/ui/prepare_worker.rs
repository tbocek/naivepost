//! The Prepare ▶ on a worker (§03-shell §1): the policy derivation (F0.7), F1.1's start, the audio.cpp
//! preflight (S5), the describe plan and the walk run in [`work`]; the window applies the [`Answer`].

use crate::layout::Tree;
use crate::prepare_run;
use crate::project::{Policy, Project};
use crate::run_stages::Drive;
use crate::runqueue::Queue;

pub(crate) struct Ask {
    pub asked: Project,
    pub derive: Option<(String, Policy)>,
}

pub(crate) enum Note {
    /// The ▶ door's derivation landed: applied to the session before anything else is said.
    Policy(Policy, crate::policy::Derived, String),
    Queue(Queue, String),
}

pub(crate) enum Answer {
    /// F1.1's start or the preflight refused: the status sentence (its log line is said).
    Refused(String),
    Walked(Drive, Project),
}

pub(crate) fn work(ask: Ask, queue: Queue, note: &dyn Fn(Note)) -> Answer {
    crate::exchange_leg::note_run_started();
    let answer = press(ask, queue, note);
    crate::exchange_leg::note_run_ended();
    answer
}

use crate::run_stages::{BEFORE_AUDIO, BEFORE_JOB, BEFORE_PLAN, BEFORE_POLICY};

fn press(ask: Ask, queue: Queue, note: &dyn Fn(Note)) -> Answer {
    let log = crate::ui::window::log_line;
    let mut asked = ask.asked;
    // Each slow step before the first stage is said on a copy of the queue, so the stages start from it as handed.
    let say = |what: &str| {
        let mut before = queue.clone();
        before.job(0, BEFORE_JOB, 0, 0);
        before.prog(0, 0.0, what);
        note(Note::Queue(before, String::new()));
    };
    // F0.7's second door: an underived context is derived before the step reads it.
    if let Some((context, live)) = ask.derive {
        say(BEFORE_POLICY);
        crate::policy_call::set_live_policy(&live);
        let mut policy = asked.policy.clone();
        let derived = crate::policy::derive(&mut policy, &context, &mut crate::policy_call::answer);
        asked.policy = policy.clone();
        note(Note::Policy(policy, derived, context));
    }
    // F1.1 S1-S4 against the project's folder; with none the run walks the empty session.
    if let Ok(tree) = Tree::new(crate::startup::open_dir()) {
        match prepare_run::begin(&asked, &tree) {
            prepare_run::Start::Refused { log: line, status } => {
                log(&line);
                return Answer::Refused(status);
            }
            prepare_run::Start::SaveFailed { error } => {
                log(&format!("!!! could not save the project -- {error}"));
                return Answer::Refused(prepare_run::failed_status(&error));
            }
            prepare_run::Start::Started { lines, .. } => {
                for line in &lines {
                    log(line);
                }
                // S5: audio.cpp is asked before any stage runs, said before and after: it can take minutes.
                log(&asking_audio_line());
                say(BEFORE_AUDIO);
                let asked_at = std::time::Instant::now();
                let refused = crate::ui::prepare_guard::why_not(&asked);
                // Said only when audio.cpp answered: a refused probe is its own line, never "answered".
                if let Some(why) = refused {
                    log(&format!("!!! {why}"));
                    return Answer::Refused(why);
                }
                log(&answered_audio_line(asked_at.elapsed()));
                say(BEFORE_PLAN);
                say_describe_plan(&tree, &asked);
                // §4's bill counts the frames on disk, so it is said here and not by the press.
                let bill =
                    crate::ui::run_bill::bill_for(crate::run::Step::Prepare, &asked, Some(&tree));
                // A first run has no frames or words yet, so describe and fix are said as not counted.
                let later = crate::prepare::ingest_pending(&tree, &asked)
                    .then_some(crate::model_calls::COUNTED_LATER);
                let bill = if later.is_some() {
                    bill.before_ingest()
                } else {
                    bill
                };
                if bill.asked() > 0 || later.is_some() {
                    log(&format!(
                        "{}: {}",
                        bill.stage.label(),
                        bill.line_with(later)
                    ));
                }
            }
        }
    }
    let drive = crate::run_stages::drive_worker(
        crate::run::Step::Prepare,
        &asked,
        queue,
        &mut |queue, stage| note(Note::Queue(queue.clone(), stage.to_string())),
    );
    Answer::Walked(drive, asked)
}

/// F1.7's plan, one line for all footage sources ([`crate::describe::plan_lines`]).
fn say_describe_plan(tree: &Tree, asked: &Project) {
    let lanes: Vec<String> = asked
        .sources
        .iter()
        .filter(|source| source.footage && !source.clip)
        .map(|source| crate::audio_task::source_lane(&source.path))
        .collect();
    for line in crate::describe::plan_lines(tree, &lanes) {
        crate::ui::window::log_line(&line);
    }
}

/// F1.1 S5's first line: which audio.cpp is asked, and that ⏹ ends the wait.
fn asking_audio_line() -> String {
    let url = crate::settings::from_environment()
        .and_then(|paths| crate::settings::read(&paths).ok())
        .map(|conf| crate::services::audio_endpoint(&conf, |name| std::env::var(name).ok()).url)
        .unwrap_or_default();
    format!(
        ">>> prepare: asking audio.cpp at {url} whether it is up and serves what Prepare needs \
         (a server loading a model can take minutes; \u{23f9} stops the wait)"
    )
}

fn answered_audio_line(took: std::time::Duration) -> String {
    format!(
        ">>> prepare: audio.cpp answered in {:.1} s",
        took.as_secs_f64()
    )
}
