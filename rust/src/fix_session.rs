//! F1.8's session halves: S1's placement row (`offsets.tsv`) and S5–S7's merge, marking pass and `session.txt`;
//! both dials, file arithmetic over the whole session.

use crate::layout::Tree;
use crate::project::{MarkingPass, Project};
use crate::textfmt::{FrameEvent, Line, Retake};
use crate::{fix_transcripts, joins, retakes, run_stages};

pub const PLACEMENT_TASK: &str = "naivepost:fix-placement";
pub const SESSION_TASK: &str = "naivepost:fix-session";

/// Only when the session has sources: an empty `session.tsv` would claim a run happened.
pub fn placement_rows(project: &Project) -> Vec<run_stages::Task> {
    (!project.sources.is_empty())
        .then(placement_row)
        .into_iter()
        .collect()
}

pub fn merge_rows(project: &Project) -> Vec<run_stages::Task> {
    (!project.sources.is_empty())
        .then(merge_row)
        .into_iter()
        .collect()
}

pub fn placement_row() -> run_stages::Task {
    run_stages::Task::run_it("placing sources", PLACEMENT_TASK, Vec::new())
}

pub fn merge_row() -> run_stages::Task {
    run_stages::Task::run_it("merging the timeline", SESSION_TASK, Vec::new())
}

pub fn run_placement(
    _task: &crate::run_stages::Task,
    log: &mut impl FnMut(&str),
) -> Result<(), String> {
    let tree = session_tree()?;
    let project = crate::project::load(tree.dir()).unwrap_or_default();
    place_and_write(&tree, &project, log)?;
    Ok(())
}

/// S5–S7, after [`session_fix`] when some source still has no answers on disk (cached blocks cost no ask).
pub fn run_session(
    _task: &crate::run_stages::Task,
    log: &mut impl FnMut(&str),
    reached: &mut dyn FnMut(f64, &str),
) -> Result<(), String> {
    let tree = session_tree()?;
    let project = crate::project::load(tree.dir()).unwrap_or_default();
    // §S3: a source whose fixed file is on disk was walked by this run's rows; any other still owes blocks.
    let placed = placed_sources(&project);
    if placed
        .iter()
        .any(|source| fix_transcripts::owes_the_fixer(&tree, source))
    {
        session_fix(&tree, &project, log, reached)?;
    }
    merge_mark_write(&tree, &project, log, reached)
}

/// §F1.8 S1–S4 for the whole session in one walk; `ask` is [`fix_call::ask_once`].
pub fn session_fix(
    tree: &Tree,
    project: &Project,
    log: &mut impl FnMut(&str),
    reached: &mut dyn FnMut(f64, &str),
) -> Result<(), String> {
    let Some(paths) = crate::settings::from_environment() else {
        return Ok(());
    };
    let conf = crate::settings::read(&paths).unwrap_or_default();
    let pass = crate::policy::marking_pass_of(&project.policy);
    let outcome = fix_transcripts::run(
        tree,
        &placed_sources(project),
        &narrator_of(project),
        pass,
        &crate::fix_call::cache_prompt(&paths, &project.context),
        |message| crate::fix_call::ask_once(tree, &paths, &conf, message),
        || run_marking_pass(tree, project, pass, log, reached),
    )?;
    for line in &outcome.logs {
        log(line);
    }
    Ok(())
}

fn session_tree() -> Result<Tree, String> {
    let session = crate::startup::open_dir();
    Tree::new(&session)
        .map_err(|_| format!("{}: not a project folder to fix into", session.display()))
}

/// By the start each file name's timestamp places it at; stable, so unstamped rows keep their added order.
pub fn in_clock_order(project: &Project) -> Vec<&crate::project::Source> {
    let talk: Vec<&crate::project::Source> = project
        .sources
        .iter()
        .filter(|source| !source.clip)
        .collect();
    let placed = placed_sources(project);
    let mut order: Vec<usize> = (0..talk.len()).collect();
    order.sort_by(|a, b| {
        let at = |index: usize| placed.get(index).map_or(0.0, |source| source.start);
        at(*a)
            .partial_cmp(&at(*b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    order.into_iter().map(|index| talk[index]).collect()
}

pub fn placed_sources(project: &Project) -> Vec<fix_transcripts::Source> {
    // A clip from elsewhere has no transcript to fix and no place on the session's clock.
    let talk: Vec<&crate::project::Source> = project
        .sources
        .iter()
        .filter(|source| !source.clip)
        .collect();
    let names: Vec<&str> = talk
        .iter()
        .map(|source| source.path.rsplit('/').next().unwrap_or(&source.path))
        .collect();
    let starts = fix_transcripts::placement(&names);
    talk.into_iter()
        .enumerate()
        .map(|(index, source)| {
            let name = names[index];
            fix_transcripts::Source {
                base: lane_of(source),
                file_name: name.to_string(),
                start: starts.get(index).copied().unwrap_or(0.0),
                duration: 0.0,
                is_video: source.footage,
                is_commentary: crate::sources::is_narrator_mic(source) && source.narrator == 1,
            }
        })
        .collect()
}

/// The file name less its last extension ([`crate::audio_task::source_lane`]), so a voice split's halves keep theirs.
pub(crate) fn lane_of(source: &crate::project::Source) -> String {
    crate::audio_task::source_lane(&source.path)
}

/// Returns the placed list so the merge reads the seconds from here, not a second clock computation.
pub fn place_and_write(
    tree: &Tree,
    project: &Project,
    log: &mut impl FnMut(&str),
) -> Result<Vec<fix_transcripts::Source>, String> {
    let placed = placed_sources(project);
    fix_transcripts::write_offsets(tree, &placed)?;
    for (video, audio, offset) in fix_transcripts::offsets_rows(&placed) {
        log(&fix_transcripts::offsets_log(&video, &audio, offset));
    }
    Ok(placed)
}

pub fn merge_mark_write(
    tree: &Tree,
    project: &Project,
    log: &mut impl FnMut(&str),
    reached: &mut dyn FnMut(f64, &str),
) -> Result<(), String> {
    let placed = place_and_write(tree, project, &mut |_| {})?;
    let mut lines_by_source: Vec<(String, Vec<Line>)> = Vec::new();
    let mut events_by_source: Vec<(String, Vec<FrameEvent>)> = Vec::new();
    for source in &placed {
        let at = source.start;
        // The fixed rows, else the ASR rows: a source whose fixer refused still belongs on the timeline.
        let mut lines = read_fixed(tree, source);
        for line in lines.iter_mut() {
            line.start += at;
            line.end += at;
        }
        let mut events = fix_transcripts::load_events(tree, &source.base);
        for event in events.iter_mut() {
            event.start += at;
            event.end += at;
        }
        if !lines.is_empty() || !events.is_empty() {
            lines_by_source.push((source.base.clone(), lines));
            events_by_source.push((source.base.clone(), events));
        }
    }

    let rows = fix_transcripts::merge_session(&lines_by_source, &events_by_source);
    crate::textfmt::write_session(&rows, &tree.session_tsv())?;
    let sources = lines_by_source
        .iter()
        .map(|(base, _)| base.clone())
        .chain(events_by_source.iter().map(|(base, _)| base.clone()))
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    log(&fix_transcripts::timeline_log(rows.len(), sources));

    // S6: a marking failure is a sentence, not this row's end: losing the fixes to it would be worse.
    let pass = crate::policy::marking_pass_of(&project.policy);
    let marks = match fix_transcripts::marks_for(pass, || {
        run_marking_pass(tree, project, pass, log, reached)
    }) {
        Ok(marks) => marks,
        Err(err) => {
            log(&fix_transcripts::marking_log(&err, pass));
            Vec::new()
        }
    };

    let narrator = narrator_of(project);
    let text = fix_transcripts::labelled(&rows, &narrator, &marks);
    fix_transcripts::write_session_text(tree, &text)?;
    log(&format!(
        ">>> session.txt: {} line(s), {} marked stretch(es)",
        text.lines().count(),
        marks.len()
    ));
    Ok(())
}

/// `session.tsv`'s EVENT rows, on the clock the marking pass numbers lines on; empty before it is written.
pub fn session_events(tree: &Tree) -> Vec<FrameEvent> {
    crate::textfmt::read_session(&tree.session_tsv())
        .unwrap_or_default()
        .into_iter()
        .filter(|row| row.who == "EVENT")
        .map(|row| FrameEvent {
            start: row.start,
            end: row.end,
            text: row.text,
        })
        .collect()
}

fn read_fixed(tree: &Tree, source: &fix_transcripts::Source) -> Vec<Line> {
    let path = match source.is_commentary {
        true => tree.commentary_fixed_tsv(&source.base),
        false => tree.transcript_fixed_tsv(&source.base),
    };
    crate::textfmt::read_lines(&path).unwrap_or_else(|_| fallback_transcript(tree, source))
}

fn fallback_transcript(tree: &Tree, source: &fix_transcripts::Source) -> Vec<Line> {
    fix_transcripts::load_transcript(tree, &source.base).unwrap_or_default()
}

/// The row ticked as narrator (§4); empty when nobody was named: no invented speaker.
pub fn narrator_of(project: &Project) -> String {
    project
        .sources
        .iter()
        .find(|source| crate::sources::is_narrator_mic(source) && source.narrator == 1)
        .map(lane_of)
        .unwrap_or_default()
}

/// A pass that ran and produced nothing is not an error.
pub fn run_marking_pass(
    tree: &Tree,
    project: &Project,
    pass: MarkingPass,
    log: &mut impl FnMut(&str),
    reached: &mut dyn FnMut(f64, &str),
) -> Result<Vec<fix_transcripts::Mark>, String> {
    let lines = match pass {
        MarkingPass::Retakes => {
            reached(0.0, "marking retakes");
            retakes::press_marking(tree, project, pass, log)
        }
        MarkingPass::Joins => joins::press_joins(tree, project, pass, reached, log),
        MarkingPass::None => Vec::new(),
    };
    let refused = lines.iter().any(|line| line.starts_with("!!!"));
    let stored = if refused {
        Vec::new()
    } else {
        crate::textfmt::read_retakes(&tree.retakes_tsv()).unwrap_or_default()
    };
    Ok(marks_to_fix(&stored))
}

/// `to` is where the removal ends (wider than `e` when abandoned words go too); `again == 0.0` means no later take.
pub fn marks_to_fix(stored: &[Retake]) -> Vec<fix_transcripts::Mark> {
    stored
        .iter()
        .map(|mark| fix_transcripts::Mark {
            start: mark.s,
            end: mark.to.max(mark.e),
            again: (mark.again > 0.0).then_some(mark.again),
        })
        .collect()
}
