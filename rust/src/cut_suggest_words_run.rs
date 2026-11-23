//! F2.14 §S2a — the WORDS cut: `P.policy.cutMode = words`, no model asked.

use crate::cut::Cut;
use crate::layout::Tree;
use crate::suggest::SpokenRun;

/// The three arguments [`crate::suggest::words_cut`] takes, read out of the project.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inputs {
    pub runs: Vec<SpokenRun>,
    pub marks: Vec<(f64, f64)>,
    pub silences: Vec<(f64, f64)>,
    /// Every filmed run on the session clock, spoken in or not: the footage the model cut may place a segment on.
    /// A run with no words is footage too (a demo, a slide shown in silence); `runs` holds only the spoken ones.
    pub filmed: Vec<(f64, f64)>,
    /// Prepare's picture changes on the session clock: where an edge may land when nobody speaks there.
    pub pictures: Vec<f64>,
}

/// Where one word starts and ends, in its recording's own seconds: the aligner's times when it answered and
/// otherwise the ASR's, which is the same preference [`crate::word_list`] uses to build its list —
/// one preference, spelled once, or the two would place cuts on different seconds.
fn word_spans(tree: &Tree, source: &str) -> Vec<(f64, f64)> {
    let hz = crate::transcribe::SAMPLE_RATE as f64;
    let timed = match crate::requests::read_aligned(tree, source) {
        Ok(Some(doc)) if !doc.words.is_empty() => doc.words,
        _ => crate::requests::read_words(tree, source)
            .ok()
            .flatten()
            .map(|doc| doc.words)
            .unwrap_or_default(),
    };
    timed
        .iter()
        .map(|word| (word.start_sample as f64 / hz, word.end_sample as f64 / hz))
        .collect()
}

/// §S2a's runs: every filmed run of the cut on screen, each carrying the seconds of the words its own
/// recording holds, MOVED ONTO THE SESSION CLOCK (§04 F1.9 keeps a tape's seconds in its own file).
/// The recordings the runs are read from: the page's tape, or the cut's own when the page has none.
fn recordings_of(cut: &Cut) -> Vec<crate::timeline::Recording> {
    let tape = crate::ui::page_recordings();
    if tape.is_empty() {
        crate::timeline::kept_footage_recordings(cut)
    } else {
        tape
    }
}

/// Prepare's picture changes ([`crate::describe::read_changes`], the ones describe reads by) of every recording the cut
/// shows, moved onto the session clock as its words are.
pub fn pictures_of(tree: &Tree, cut: &Cut) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for rec in recordings_of(cut) {
        let shift = crate::timeline::shift_of(cut, &rec.base);
        out.extend(
            crate::describe::read_changes(tree, &rec.base)
                .into_iter()
                .map(|local| crate::timeline::session_at(local, rec.start, 0.0, shift))
                .filter(|at| *at > rec.start && *at < rec.end),
        );
    }
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// Every filmed run on the session clock, spoken in or not ([`Inputs::filmed`]).
pub fn filmed_of(cut: &Cut) -> Vec<(f64, f64)> {
    crate::timeline::filmed_runs(&recordings_of(cut))
}

pub fn runs_of(tree: &Tree, cut: &Cut) -> Vec<SpokenRun> {
    let recordings = recordings_of(cut);
    let project = crate::project::load(tree.dir()).unwrap_or_default();
    // The envelopes the edges are placed on, as the marks' are (F1.11). A recording with none takes the word pad.
    let sources: Vec<String> = project.talk_paths();
    // Where each source starts by its name, for the words a video hears off another row (04 F1.15).
    let placed = crate::fix_session::placed_sources(&project);
    let placed_at = |base: &str| {
        placed
            .iter()
            .find(|source| source.base == base)
            .map(|source| source.start)
    };
    let held = crate::edges::load(tree, &crate::hand_edit::session_lanes(tree, &sources));
    let edge_of = crate::edges::finder(&held);
    let mut runs = Vec::new();
    for span in crate::timeline::filmed_runs(&recordings) {
        // The words of EVERY recording the run shows, each through the sound it carries and each carrier read once:
        // a run is merged from recordings that overlap or touch, and reading the first alone left a second
        // camera's speech out, dropped a run whose first second was a lane's, and gave a sound-off camera listed
        // first "0 segments" (2026-11-21).
        let mut read: Vec<String> = Vec::new();
        let mut inside: Vec<(f64, f64)> = Vec::new();
        for rec in recordings
            .iter()
            .filter(|rec| rec.start < span.1 && span.0 < rec.end)
        {
            let carrier =
                crate::sync_sound::same_as(tree, &rec.base).unwrap_or_else(|| rec.base.clone());
            if read.contains(&carrier) {
                continue;
            }
            read.push(carrier.clone());
            // §04 F1.9's preference, spelled once: the aligner's times when it answered, the ASR's otherwise.
            let spoken = word_spans(tree, &carrier);
            // Another row's words count from that row's start: moved onto this recording's own clock first.
            let lead = if carrier == rec.base {
                0.0
            } else {
                placed_at(&carrier).unwrap_or(0.0) - placed_at(&rec.base).unwrap_or(0.0)
            };
            // A tape's own second onto the session clock: `sessionAt(local)` for this recording, exactly as
            // §B defines it, so a word 5 s into a tape that opened at 0:20 is a word at 0:25 of the session.
            let on_session = |local: f64| {
                crate::timeline::session_at(
                    local + lead,
                    rec.start,
                    0.0,
                    crate::timeline::shift_of(cut, &rec.base),
                )
            };
            // Only words the run actually shows count; a recording that ran twice in the session keeps each
            // stretch to its own words.
            inside.extend(
                spoken
                    .iter()
                    .map(|(from, to)| (on_session(*from), on_session(*to)))
                    .filter(|(from, _)| *from >= span.0 && *from < span.1),
            );
        }
        inside.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The same correction the word list makes: a first word stamped ahead of its sound starts on the sound.
        if let Some(sound) = inside.first().and_then(|first| edge_of(first.0)) {
            if let Some(moved) =
                crate::edges::misplaced_first_word(&inside, |a, b| sound.peak_between(a, b))
            {
                inside[0] = moved;
            } else if let Some(onset) =
                crate::edges::late_first_word(&inside, span.0, |a, b| sound.peak_between(a, b))
            {
                // And one stamped after its voice started begins where the voice does (`edges::late_first_word`).
                inside[0].0 = onset;
            }
        }
        let earliest = inside.iter().map(|word| word.0).reduce(f64::min);
        let latest = inside.iter().map(|word| word.1).reduce(f64::max);
        let (Some(earliest), Some(latest)) = (earliest, latest) else {
            // Nothing was said while this footage is on screen. No run, rather than a run whose
            // "words" are the footage itself: §S2a builds the cut from what was said, and a silent
            // stretch answers "nothing", not "keep all of it".
            continue;
        };
        // Both edges placed by the sound, inside the reach of their words: the first word's onset and the last
        // word's own tail, the same fenced placement a mark's edges get.
        let word = |s: f64, e: f64| crate::edges::AlignedWord {
            word: String::new(),
            s,
            e,
        };
        let first = inside.iter().find(|w| w.0 == earliest).copied();
        let last = inside.iter().find(|w| w.1 == latest).copied();
        let placed = match (edge_of(earliest), edge_of(latest), first, last) {
            (Some(opening), Some(closing), Some(first), Some(last)) => Some((
                opening.start_before(
                    &word(first.0, first.1),
                    (earliest - crate::suggest::TRIM_REACH_SECONDS).max(span.0),
                ),
                closing.end_after(
                    &word(last.0, last.1),
                    (latest + crate::suggest::TRIM_REACH_SECONDS).min(span.1),
                ),
            )),
            _ => None,
        };
        runs.push(SpokenRun {
            span,
            first_spoken: earliest,
            last_spoken: latest,
            placed,
            words: inside,
        });
    }
    runs
}

/// §S2a's marks: the retake marks, as the session spans `words_cut` subtracts. A mark whose `to` is
/// not `e` removes everything up to the kept attempt, which is exactly the span written by
/// [`crate::hand_edit::write_marks`]; nothing about the file format is invented here.
pub fn marks_of(tree: &Tree) -> Vec<(f64, f64)> {
    match crate::textfmt::read_retakes(&tree.retakes_tsv()) {
        Ok(marks) => marks
            .iter()
            .map(|mark| (mark.s, if mark.to > mark.s { mark.to } else { mark.e }))
            .collect(),
        // An unreadable marks file is no marks: §S2a cuts the stretches it can see, and saying so is
        // the hand-edit flow's business (F1.12), not this cut's.
        Err(_) => Vec::new(),
    }
}

/// §S2a's silences: the dead air to take out of a kept clip, from each recording's cached wave: the seconds none of
/// the recordings running then has sound in ([`crate::cut_wave_edges::dead_air`]). A recording whose sound is off is
/// heard by nobody, so its level decides nothing.
pub fn silences_of(tree: &Tree, project: &crate::project::Project) -> Vec<(f64, f64)> {
    // A clip from elsewhere is not the talk: its sound neither makes nor fills the talk's dead air.
    let unheard: std::collections::HashSet<String> = project
        .sources
        .iter()
        .filter(|source| source.sound_off || source.clip)
        .map(|source| crate::audio_task::source_lane(&source.path))
        .collect();
    let lanes: Vec<crate::cut_wave_edges::Envelope> =
        crate::cut_wave_edges::read_lanes(tree, &project.sources, &Default::default())
            .into_iter()
            .filter(|env| !unheard.contains(&env.lane))
            .collect();
    crate::cut_wave_edges::dead_air(&lanes)
}

/// The stutters to take out of the sound, when the project's profile says `Cut stutters: yes`
/// ([`crate::word_list::stutters`]); none otherwise. Taken out as the marked stretches are, so both arms of the cut and
/// the walk-back after them leave them out.
pub fn stutters_of(tree: &Tree, project: &crate::project::Project) -> Vec<(f64, f64)> {
    // This machine's profile as it stands (a switch just saved in the Profiles window counts at once), else the copy
    // the project carries.
    let on = project.profile.as_ref().is_some_and(|used| {
        let text = crate::settings::from_environment()
            .and_then(|paths| crate::profile::load(&paths, &used.name).ok())
            .unwrap_or_else(|| used.template.clone());
        crate::profile::option_on(&text, crate::profile::OPTION_CUT_STUTTERS)
    });
    if !on {
        return Vec::new();
    }
    crate::word_list::load(tree)
        .ok()
        .flatten()
        .map(|words| crate::word_list::stutters(&words))
        .unwrap_or_default()
}

/// All three inputs, read together.
pub fn inputs(tree: &Tree, project: &crate::project::Project, cut: &Cut) -> Inputs {
    let mut marks = marks_of(tree);
    marks.extend(stutters_of(tree, project));
    Inputs {
        runs: runs_of(tree, cut),
        marks,
        silences: silences_of(tree, project),
        filmed: filmed_of(cut),
        pictures: pictures_of(tree, cut),
    }
}

/// What the words cut left behind, in the shape both a page and a test can read.
#[derive(Debug, Clone, PartialEq)]
pub struct Landed {
    /// The sentence for the status line — `cut by the words: N segments`, `suggest::WordsCut`'s own.
    pub status: String,
    /// The line for `cut.log.json`, `>>> cut by the words: …`, also the module's own wording.
    pub log: String,
    /// Whether anything was written: false when the cut came out empty, because a page that saved an
    /// empty cut would have thrown away the cut it opened with for a result of nothing.
    pub wrote: bool,
    /// The cut now on the page.
    pub cut: Cut,
}

/// The words press with the page's own state in hand — the door `ui::cut_suggest_land::press_words` calls. Everything
/// that reads the recordings ([`compute`]: the envelopes, the word list, the breaths at the joins) runs on a worker
/// under the run it opens, and the cut lands on the page when it is done; the run closes with the status, or goes on
/// into the passes after the cut. First rewrite: all of it on the window thread, so the page froze while every
/// recording's sound was read, twice. Says nothing at the press: the status comes when the cut lands.
pub fn press_words(window: &adw::ApplicationWindow) -> String {
    let Some(Some(tree)) = crate::ui::cut_suggest_land::session_tree() else {
        return String::new();
    };
    let project = crate::ui::window::session_handle().borrow().clone();
    let cut = crate::ui::window::newest_review_cut();
    let recordings = crate::ui::page_recordings();
    crate::ui::cut_suggest_land::open_run();
    let held = window.clone();
    crate::ui::background::run(
        "cut by the words",
        move || {
            crate::ui::hold_on_this_thread(recordings);
            compute(&tree, &project, &cut)
        },
        move |computed| {
            if crate::cancel_leg::cancelled() {
                crate::ui::cut_suggest_land::end_words_run(
                    &held,
                    crate::ui::cut_suggest_model_run::STOPPED,
                );
                return;
            }
            let made = finish(&held, computed, crate::ui::window::newest_review_cut());
            crate::ui::window::log_line(&made.log);
            // §S2b's second half runs after this cut too (2026-11-20): the policy's passes — the Interview's zooms —
            // were asked only after the model's cut, so a words cut never got the decorations its context asked for.
            if made.wrote {
                crate::ui::cut_suggest_land::passes_after_words(&held, &made.status);
            } else {
                crate::ui::cut_suggest_land::end_words_run(&held, &made.status);
            }
        },
    );
    String::new()
}

/// What the words cut worked out before anything lands: worker-safe, it touches no page.
#[derive(Debug, Clone)]
pub struct Computed {
    pub status: String,
    pub log: String,
    /// The spans to land, at most one breath at each join already; empty when nothing was kept.
    pub segs: Vec<(f64, f64)>,
    /// What the one-breath rule moved, logged as the cut lands.
    pub breath_lines: Vec<String>,
}

/// §S2a: build the cut from the words and land it, here and now. No server is asked, so no cache is written and no
/// exchange page is opened — this is the whole job.
pub fn run_words(
    window: &adw::ApplicationWindow,
    tree: &Tree,
    project: &crate::project::Project,
) -> Landed {
    let cut = crate::ui::window::newest_review_cut();
    let computed = compute(tree, project, &cut);
    finish(window, computed, cut)
}

/// Land what [`compute`] worked out onto `cut`, the cut on screen now.
pub fn finish(window: &adw::ApplicationWindow, computed: Computed, cut: Cut) -> Landed {
    if computed.segs.is_empty() {
        // Nothing was kept. `suggest` has no sentence for this and inventing one is not this module's
        // job, so the page hears the same status it would have heard and the cut on screen stands.
        return Landed {
            status: computed.status,
            log: computed.log,
            wrote: false,
            cut,
        };
    }
    for line in &computed.breath_lines {
        crate::ui::window::log_line(line);
    }
    let landed = crate::ui::cut_suggest_land::land_spans_as_is(window, &computed.segs);
    Landed {
        status: computed.status,
        log: computed.log,
        wrote: true,
        cut: landed,
    }
}

/// §S2a's cut from the words over `cut`, the cut on screen at the press: every read of the recordings happens here.
pub fn compute(tree: &Tree, project: &crate::project::Project, cut: &Cut) -> Computed {
    let read = inputs(tree, project, cut);
    let made = crate::suggest::words_cut(&read.runs, &read.marks, &read.silences);
    let walked = crate::suggest::walk_back_spans(
        &made.segs,
        &crate::ui::cut_suggest_model_run::walk_of(&read),
    );
    // The walk removes the marks again over what it closed, so the wordless pieces come back and go again here.
    let segs = crate::suggest::drop_wordless(&walked.segs, &read.runs);
    let changed = segs != made.segs;
    // S2b: after a full stop the cut waits a beat, where the recording has it. Read off the session's word list,
    // the one place a word's time and its punctuation meet; without the list the cut stands as it is.
    let spans: Vec<(f64, f64)> = read.runs.iter().map(|run| run.span).collect();
    // The beat is a quiet one, read off each recording's own sound; with no sound to read nothing is waited for.
    let held = crate::edges::load(tree, &crate::joins::project_lanes(tree, project));
    let sound_at = crate::edges::finder(&held);
    // From the word's own end in the sound (its tail followed into the first trough, as an edge after a kept word is
    // placed, F1.11), not the aligner's: the aligner often ends a word before its sound has faded.
    let quiet_until = |word: &crate::suggest::StopWord, limit: f64| {
        sound_at(word.end).map_or(limit, |edges| {
            let aligned = crate::edges::AlignedWord {
                word: String::new(),
                s: word.start,
                e: word.end,
            };
            let faded = edges.end_after(&aligned, limit);
            edges.quiet_until(&aligned, faded, limit)
        })
    };
    let (segs, breaths) = match crate::word_list::load(tree) {
        Ok(Some(words)) => crate::suggest::breathe_after_stops(
            &segs,
            &crate::suggest::stop_words(&words),
            &spans,
            crate::suggest::DEAD_AIR_KEEP_SECONDS,
            &quiet_until,
        ),
        _ => (segs, 0),
    };
    if segs.is_empty() {
        return Computed {
            status: made.status,
            log: made.log,
            segs,
            breath_lines: Vec::new(),
        };
    }
    let (segs, breath_lines) = crate::cut_breaths::apply(
        tree,
        project,
        &segs,
        &crate::ui::cut_suggest_land::inserts_of(cut),
    );
    let mut log = made.log;
    if breaths > 0 {
        log.push_str(&format!(
            "\n{}",
            crate::suggest::breath_log(breaths, crate::suggest::DEAD_AIR_KEEP_SECONDS)
        ));
    }
    if changed {
        // "The page shows what it did": the walk says its own account, appended to the words cut's line so
        // one log entry tells both halves of what the machine did to these seconds.
        log.push_str(&format!(
            "\n>>> {} ({} mark(s), {} of silence taken out)",
            crate::suggest::walk_report(walked.closed_len, walked.moved),
            walked.marks_out,
            crate::tools::mm_ss(walked.silence_out)
        ));
    }
    Computed {
        status: made.status,
        log,
        segs,
        breath_lines,
    }
}
