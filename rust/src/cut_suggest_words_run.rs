//! F2.14 §S2a — the WORDS cut: `P.policy.cutMode = words`, no model asked.

use crate::cut::Cut;
use crate::layout::Tree;
use crate::suggest::SpokenRun;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inputs {
    pub runs: Vec<SpokenRun>,
    pub marks: Vec<(f64, f64)>,
    pub silences: Vec<(f64, f64)>,
    /// Every filmed run on the session clock, spoken in or not; `runs` holds only the spoken ones.
    pub filmed: Vec<(f64, f64)>,
    pub pictures: Vec<f64>,
}

/// One word's span in its recording's seconds: the aligner's times, else the ASR's, as [`crate::word_list`] prefers.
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

fn recordings_of(cut: &Cut) -> Vec<crate::timeline::Recording> {
    let tape = crate::ui::page_recordings();
    if tape.is_empty() {
        crate::timeline::kept_footage_recordings(cut)
    } else {
        tape
    }
}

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

pub fn filmed_of(cut: &Cut) -> Vec<(f64, f64)> {
    crate::timeline::filmed_runs(&recordings_of(cut))
}

pub fn runs_of(tree: &Tree, cut: &Cut) -> Vec<SpokenRun> {
    let recordings = recordings_of(cut);
    let project = crate::project::load(tree.dir()).unwrap_or_default();
    // The envelopes edges are placed on (F1.11); a recording with none takes the word pad.
    let sources: Vec<String> = project.talk_paths();
    // Each source's start by name, for words a video hears off another row (04 F1.15).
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
        // A run merges recordings that overlap or touch, so every one it shows is read, each carrier once.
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
            let spoken = word_spans(tree, &carrier);
            // Another row's words count from that row's start, so they move onto this recording's clock first.
            let lead = if carrier == rec.base {
                0.0
            } else {
                placed_at(&carrier).unwrap_or(0.0) - placed_at(&rec.base).unwrap_or(0.0)
            };
            let on_session = |local: f64| {
                crate::timeline::session_at(
                    local + lead,
                    rec.start,
                    0.0,
                    crate::timeline::shift_of(cut, &rec.base),
                )
            };
            let on: Vec<(f64, f64)> = spoken
                .iter()
                .map(|(from, to)| (on_session(*from), on_session(*to)))
                .collect();
            // A word the session list times on no sound (04 F1.13) holds no clip open: 11-cloud 14:24, "Ich habe
            // mir das nicht angesehen." heard in digital silence kept 3 s of it.
            let stray = match on.first().and_then(|first| edge_of(first.0)) {
                Some(sound) => crate::word_list::strays(&on, |a, b| sound.peak_between(a, b)),
                None => vec![false; on.len()],
            };
            inside.extend(
                on.into_iter()
                    .zip(stray)
                    .filter(|(_, stray)| !stray)
                    .map(|(word, _)| word)
                    .filter(|(from, _)| *from >= span.0 && *from < span.1),
            );
        }
        inside.sort_by(|a, b| a.0.total_cmp(&b.0));
        // As the word list does: a first word stamped ahead of its sound starts on the sound.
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
            // Nothing said while this footage shows: no run, since §S2a builds the cut from what was said.
            continue;
        };
        // Both edges placed by the sound within their words' reach, as a mark's edges are.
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

pub fn marks_of(tree: &Tree) -> Vec<(f64, f64)> {
    match crate::textfmt::read_retakes(&tree.retakes_tsv()) {
        Ok(marks) => marks
            .iter()
            .map(|mark| (mark.s, if mark.to > mark.s { mark.to } else { mark.e }))
            .collect(),
        // An unreadable marks file is no marks; saying so is the hand-edit flow's business (F1.12).
        Err(_) => Vec::new(),
    }
}

/// §S2a's silences: seconds none of the heard recordings has sound in ([`crate::cut_wave_edges::dead_air`]).
pub fn silences_of(tree: &Tree, project: &crate::project::Project) -> Vec<(f64, f64)> {
    // A clip from elsewhere is not the talk: its sound neither makes nor fills the talk's dead air.
    let unheard: std::collections::HashSet<String> = project
        .sources
        .iter()
        .enumerate()
        .filter(|(index, source)| {
            source.clip || !crate::sources::heard_by(project, *index).is_empty()
        })
        .map(|(_, source)| crate::audio_task::source_lane(&source.path))
        .collect();
    let lanes: Vec<crate::cut_wave_edges::Envelope> =
        crate::cut_wave_edges::read_lanes(tree, project, &Default::default())
            .into_iter()
            .filter(|env| !unheard.contains(&env.lane))
            .collect();
    crate::cut_wave_edges::dead_air(&lanes)
}

/// With the profile's `Cut stutters: yes`, the stutters ([`crate::word_list::stutters`]), taken out as marks are.
pub fn stutters_of(tree: &Tree, project: &crate::project::Project) -> Vec<(f64, f64)> {
    // This machine's profile as it stands, else the copy the project carries.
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

#[derive(Debug, Clone, PartialEq)]
pub struct Landed {
    pub status: String,
    pub log: String,
    /// False when the cut came out empty: saving it would throw away the cut the page opened with.
    pub wrote: bool,
    pub cut: Cut,
}

/// The words press: [`compute`] reads the recordings on a worker under the run it opens, and the cut lands when done.
/// Says nothing at the press; the status comes when the cut lands.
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
            // §S2b's second half runs after this cut too: the policy's passes (an Interview's zooms).
            if made.wrote {
                crate::ui::cut_suggest_land::passes_after_words(&held, &made.status);
            } else {
                crate::ui::cut_suggest_land::end_words_run(&held, &made.status);
            }
        },
    );
    String::new()
}

/// What the words cut worked out before anything lands; touches no page, so worker-safe.
#[derive(Debug, Clone)]
pub struct Computed {
    pub status: String,
    pub log: String,
    pub segs: Vec<(f64, f64)>,
    /// What the one-breath rule would end each clip at ([`crate::cut_breaths::proposed`]), decided as the cut lands.
    pub breathed: Vec<(f64, f64)>,
}

/// §S2a: build the cut from the words and land it now; no server, so no cache and no exchange page.
pub fn run_words(
    window: &adw::ApplicationWindow,
    tree: &Tree,
    project: &crate::project::Project,
) -> Landed {
    let cut = crate::ui::window::newest_review_cut();
    let computed = compute(tree, project, &cut);
    finish(window, computed, cut)
}

pub fn finish(window: &adw::ApplicationWindow, computed: Computed, cut: Cut) -> Landed {
    if computed.segs.is_empty() {
        // Nothing was kept: no sentence is invented, so the cut on screen stands.
        return Landed {
            status: computed.status,
            log: computed.log,
            wrote: false,
            cut,
        };
    }
    let landed = crate::ui::cut_suggest_land::land_breathed(
        window,
        &crate::ui::cut_suggest_land::spans_answer(&computed.segs),
        &computed.breathed,
    );
    Landed {
        status: computed.status,
        log: computed.log,
        wrote: true,
        cut: landed,
    }
}

pub fn compute(tree: &Tree, project: &crate::project::Project, cut: &Cut) -> Computed {
    let read = inputs(tree, project, cut);
    let made = crate::suggest::words_cut(&read.runs, &read.marks, &read.silences);
    let walked = crate::suggest::walk_back_spans(
        &made.segs,
        &crate::ui::cut_suggest_model_run::walk_of(&read),
    );
    // The walk removes the marks again over what it closed, so the wordless pieces go again here.
    let segs = crate::suggest::drop_wordless(&walked.segs, &read.runs);
    let changed = segs != made.segs;
    // S2b: after a full stop the cut waits a beat where the recording has it, read off the session's word list.
    let spans: Vec<(f64, f64)> = read.runs.iter().map(|run| run.span).collect();
    let held = crate::edges::load(tree, &crate::joins::project_lanes(tree, project));
    let sound_at = crate::edges::finder(&held);
    // From the word's end in the sound (F1.11), not the aligner's, which often ends before the sound has faded.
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
            breathed: Vec::new(),
        };
    }
    let breathed = crate::cut_breaths::proposed(tree, project, &segs);
    let mut log = made.log;
    if breaths > 0 {
        log.push_str(&format!(
            "\n{}",
            crate::suggest::breath_log(breaths, crate::suggest::DEAD_AIR_KEEP_SECONDS)
        ));
    }
    if changed {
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
        breathed,
    }
}
