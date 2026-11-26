//! F1.8 Fix the transcripts, the session halves walked as ▶ walks them (spec/04-prepare.md): the files a run of the
//! `fix` stage leaves behind, read off the tree, and `P.machine.fixBlockLines`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::common;
use crate::common::params;
use common::temp_dir_tagged;
use naivepost::layout::Tree;
use naivepost::project::{MarkingPass, Origin, Project, Source};
use naivepost::settings::{self, Conf, Paths};
use naivepost::textfmt::{self, FrameEvent, Line, Retake};
use naivepost::{fix_transcripts, run, run_stages};

/// The env and working folder are process-wide and tests run as threads, so the checks that move them take turns.
static ENV: Mutex<()> = Mutex::new(());
static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// 90 s apart, so `placement` has real seconds to report and `offsets.tsv` a non-zero row.
const VIDEO: &str = "2026-05-01 10-00-00_deck.mkv";
const AUDIO: &str = "2026-05-01 10-01-30_mic.wav";
const DECK: &str = "2026-05-01 10-00-00_deck";
const MIC: &str = "2026-05-01 10-01-30_mic";

/// The §3 patience ladder divided by 1000, so a walk dialling a server that never answers sleeps no minutes.
fn scale_the_waits() {
    std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000");
}

/// The deck and the microphone, transcripts for both, events for the deck, and a settings folder naming a fake LLM.
struct Scene {
    root: PathBuf,
    tree: Tree,
}

impl Scene {
    /// `lines` transcript rows per source, spaced a second apart from each source's own second nought.
    fn new(lines: usize, llm_url: &str) -> Scene {
        let root = temp_dir_tagged(&format!(
            "f18-run-{}",
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let session = naivepost::startup::session_dir(&root);
        std::fs::create_dir_all(session.join("sources")).expect("the sources folder");
        for name in [VIDEO, AUDIO] {
            std::fs::write(session.join("sources").join(name), b"bytes").expect("the recording");
        }
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let mut conf = Conf::default();
        conf.server = llm_url.to_string();
        conf.model = "qwen-text".to_string();
        settings::save(&paths, &conf).expect("the conf is written");
        let project = Project {
            sources: vec![
                Source {
                    path: format!("project:sources/{VIDEO}"),
                    footage: true,
                    narrator: 0,
                    sepvoice: false,
                    tracks: vec![],
                    sound_off: false,
                    sound_from: Vec::new(),
                    group: String::new(),
                    clip: false,
                },
                Source {
                    path: format!("project:sources/{AUDIO}"),
                    footage: false,
                    narrator: 0,
                    sepvoice: false,
                    tracks: vec![],
                    sound_off: false,
                    sound_from: Vec::new(),
                    group: String::new(),
                    clip: false,
                },
            ],
            ..Project::default()
        };
        naivepost::project::save(&project, &session).expect("the session file");
        let tree = Tree::new(session).expect("the session is a project");
        for lane in [DECK, MIC] {
            let rows: Vec<Line> = (0..lines)
                .map(|index| Line {
                    start: index as f64,
                    end: index as f64 + 0.9,
                    speaker: "S1".to_string(),
                    text: format!("asr heard line {index} mispelled"),
                })
                .collect();
            textfmt::write_lines(&rows, &tree.transcript_tsv(lane)).expect("the transcript");
        }
        let events = vec![
            FrameEvent {
                start: 1.0,
                end: 4.0,
                text: "a slide appears".to_string(),
            },
            FrameEvent {
                start: 6.0,
                end: 8.0,
                text: "the speaker writes".to_string(),
            },
        ];
        crate::common::write_events(&events, &tree.events_tsv(DECK)).expect("events.tsv");
        Scene { root, tree }
    }

    /// The microphone as narrator: its words go to `commentary.fixed.tsv` (S4), its lane labels `session.txt` (S7).
    fn make_narrator(&mut self) {
        let mut project = self.project();
        project.sources[1].narrator = 1;
        naivepost::project::save(&project, self.tree.dir()).expect("the session saves");
    }

    /// Marks by hand in `retakes.tsv`; a walk under a named pass overwrites them, so only a `none` walk keeps them.
    fn plant_marks(&self, marks: &[Retake]) {
        textfmt::write_retakes(marks, &self.tree.retakes_tsv()).expect("retakes.tsv");
    }

    fn project(&self) -> Project {
        naivepost::project::load(self.tree.dir()).expect("the session")
    }

    fn enter(&self) {
        scale_the_waits();
        std::env::set_var("XDG_CONFIG_HOME", self.root.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", self.root.join("data"));
        std::env::set_current_dir(&self.root).expect("the scene is the working folder");
    }

    fn leave(&self) {
        crate::common::park_env("XDG_CONFIG_HOME");
        crate::common::park_env("XDG_DATA_HOME");
        std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("back to the crate folder");
    }

    /// Placement row, one row per source, merge row: the order §F1.8's flowchart draws.
    fn stages(&self) -> Vec<run_stages::Stage> {
        self.stages_named(MarkingPass::None)
    }

    fn stages_named(&self, pass: MarkingPass) -> Vec<run_stages::Stage> {
        let mut project = self.project();
        project.policy.marking_pass = naivepost::project::Field {
            value: pass,
            origin: Origin::User,
            because: None,
        };
        naivepost::project::save(&project, self.tree.dir()).expect("the pass is set");
        run_stages::plan(run::Step::Prepare, &project)
            .into_iter()
            .filter(|stage| stage.name == "fix")
            .collect()
    }

    /// No ENV guard here or in [`Scene::walk`]: the free helpers take it, and a re-lock on one thread blocks forever.
    fn walk_in(&self, pass: MarkingPass) -> (run_stages::Drive, Vec<String>) {
        self.enter();
        // Planned after the pass is named: `plan` reads the project it is handed.
        let stages = self.stages_named(pass);
        let drive = self.drive(&stages);
        self.leave();
        drive
    }

    /// Under no marking policy, which keeps the retake job's three pooled runs off a fake that only answers the fixer.
    fn walk(&self) -> (run_stages::Drive, Vec<String>) {
        self.enter();
        let stages = self.stages();
        let drive = self.drive(&stages);
        self.leave();
        drive
    }

    fn drive(&self, stages: &[run_stages::Stage]) -> (run_stages::Drive, Vec<String>) {
        let mut queue = naivepost::runqueue::Queue::new();
        let mut procs = run::Subprocesses::default();
        let mut log: Vec<String> = Vec::new();
        let drive = run_stages::drive_walk(
            stages,
            &mut queue,
            || false,
            || false,
            |line| {
                log.push(line.to_string());
            },
            &mut procs,
        );
        run_stages::say_outcome(&drive, |line| log.push(line.to_string()));
        (drive, log)
    }

    fn offsets(&self) -> String {
        std::fs::read_to_string(self.tree.offsets_tsv()).unwrap_or_default()
    }

    fn fixed(&self, lane: &str) -> Vec<Line> {
        let path = self.tree.transcript_fixed_tsv(lane);
        textfmt::read_lines(&path).unwrap_or_default()
    }

    fn commentary(&self, lane: &str) -> Vec<Line> {
        let path = self.tree.commentary_fixed_tsv(lane);
        textfmt::read_lines(&path).unwrap_or_default()
    }

    fn session_rows(&self) -> Vec<textfmt::SessionLine> {
        textfmt::read_session(&self.tree.session_tsv()).expect("session.tsv is readable")
    }

    fn session_txt(&self) -> String {
        std::fs::read_to_string(self.tree.session_txt()).unwrap_or_default()
    }
}

/// The only owner of the ENV guard for an unmarked walk: `Scene::walk` assumes the caller holds it.
fn walk(scene: &Scene) -> (run_stages::Drive, Vec<String>) {
    let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    scene.walk()
}

fn walk_marked(scene: &Scene, pass: MarkingPass) -> (run_stages::Drive, Vec<String>) {
    let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    scene.walk_in(pass)
}

/// The seconds a block's context names must be ones the timeline on disk already agrees with.
#[test]
fn f1_8_s1_offsets_tsv_is_written_before_any_block() {
    let fake = common::respelling_llm();
    let scene = Scene::new(4, &fake.url());
    let (drive, log) = walk(&scene);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "the stage walked: {drive:?} / {log:?}"
    );
    let offsets = scene.offsets();
    let rows: Vec<&str> = offsets.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(rows.len(), 1, "one video against one audio: {offsets}");
    let fields: Vec<&str> = rows[0].split('\t').collect();
    assert_eq!(fields.len(), 3, "video, audio, offset: {offsets}");
    assert_eq!(fields[0], DECK, "the video is named by its base: {offsets}");
    assert_eq!(fields[1], MIC, "and so is the audio: {offsets}");
    assert_eq!(
        fields[2].parse::<f64>().expect("the offset is a number"),
        -90.0,
        "the deck starts 90 s BEFORE the mic: {offsets}"
    );
    let offset_line = log
        .iter()
        .position(|line| line.starts_with(">>> offset:"))
        .expect("S1 said the pairing");
    let first_block = log
        .iter()
        .position(|line| line.starts_with(">>> fixing "))
        .expect("a block went out");
    assert!(
        offset_line < first_block,
        "offsets first, blocks after: {log:?}"
    );
    fake.wait_for(1);
}

#[test]
fn f1_8_s2_a_block_is_25_lines_and_the_message_names_its_context() {
    let fake = common::respelling_llm();
    let scene = Scene::new(30, &fake.url());
    let (_drive, log) = walk(&scene);
    // The second source's blocks are identical questions §S3's cache answers; only the fix job's asks are counted.
    let fix_asks: Vec<common::Seen> = fake
        .wait_for(6)
        .into_iter()
        .filter(|ask| ask.body.contains("Transcript lines to clean"))
        .collect();
    assert_eq!(
        fix_asks.len(),
        2,
        "the unchanged repeat blocks cost no fix ask: {log:?}"
    );
    let blocks: Vec<&String> = log
        .iter()
        .filter(|line| line.starts_with(">>> fixing "))
        .collect();
    assert_eq!(blocks.len(), 4, "two blocks per source: {blocks:?}");
    assert!(
        blocks[0].contains("block 1/2") && blocks[1].contains("block 2/2"),
        "thirty lines are two blocks: {blocks:?}"
    );
    let body = &fix_asks[0].body;
    assert!(
        body.contains("Transcript lines to clean (25 lines, return exactly 25)"),
        "the block counts itself out for the model: {}",
        &body[..body.len().min(400)]
    );
    assert!(
        body.contains("Context around these lines:"),
        "and grounds it: {body}"
    );
    assert_eq!(
        params::find("P.machine.fixBlockLines")
            .expect("the row is catalogued")
            .spelled,
        "25",
        "P.machine.fixBlockLines"
    );
    let second = &fix_asks[1].body;
    assert!(
        second.contains("Transcript lines to clean (5 lines, return exactly 5)"),
        "the tail block counts its own five lines: {}",
        &second[..second.len().min(400)]
    );
}

#[test]
fn f1_8_s3_a_fix_lands_on_disk() {
    let fake = common::respelling_llm();
    let scene = Scene::new(4, &fake.url());
    let (_drive, log) = walk(&scene);
    fake.wait_for(2);
    let fixed = scene.fixed(DECK);
    assert_eq!(
        fixed.len(),
        4,
        "every line survives the fix: {fixed:?} / {log:?}"
    );
    assert_eq!(
        fixed[0].text, "respelled line 1",
        "the model's words are what landed"
    );
    assert_eq!(
        fixed[0].speaker, "S1",
        "the speaker is untouched: {fixed:?}"
    );
    assert_eq!(fixed[0].start, 0.0);
    assert_eq!(fixed[0].end, 0.9);
    assert!(
        !scene.fixed(MIC).is_empty(),
        "the other source was fixed too: {:?}",
        scene.fixed(MIC)
    );
}

/// A refusal is retried, but a server that does not answer is reported per source; the block keeps the ASR's lines.
#[test]
fn f1_8_s3_a_refused_block_keeps_the_original_lines() {
    let dead = "http://127.0.0.1:1".to_string();
    let scene = Scene::new(4, &dead);
    let (_drive, log) = walk(&scene);
    assert!(
        log.iter()
            .any(|line| line.contains("block 1/1") && line.contains("deck")),
        "each source walked its one block: {log:?}"
    );
    let fixed = scene.fixed(DECK);
    assert_eq!(fixed.len(), 4, "the block still owes its lines: {fixed:?}");
    assert_eq!(
        fixed[0].text, "asr heard line 0 mispelled",
        "an unanswered block keeps what the ASR heard: {fixed:?}"
    );
    assert!(
        !scene.tree.subtitles_srt(DECK).exists()
            || std::fs::read_to_string(scene.tree.subtitles_srt(DECK))
                .unwrap_or_default()
                .contains("mispelled"),
        "and its subtitles show those originals, not an invented fix"
    );
}

#[test]
fn f1_8_s4_a_video_gets_subtitles_and_a_commentator_gets_none() {
    let fake = common::respelling_llm();
    let mut scene = Scene::new(4, &fake.url());
    scene.make_narrator();
    let (drive, log) = walk(&scene);
    fake.wait_for(2);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "the stage walked: {drive:?} / {log:?}"
    );
    assert!(
        scene.tree.transcript_fixed_tsv(DECK).exists(),
        "the video's fixed transcript"
    );
    let srt =
        std::fs::read_to_string(scene.tree.subtitles_srt(DECK)).expect("the video's subtitles");
    assert!(
        srt.contains("respelled line 1"),
        "subtitles show the FIXED text: {srt}"
    );
    assert!(!srt.contains("mispelled"), "not the ASR's words: {srt}");
    assert_eq!(
        scene.commentary(MIC).len(),
        4,
        "the recorder's words are commentary: {log:?}"
    );
    assert!(
        !scene.tree.transcript_fixed_tsv(MIC).exists(),
        "a commentator does not also get a plain fixed transcript"
    );
    assert!(
        !scene.tree.subtitles_srt(MIC).exists(),
        "and nothing to caption over an audio file"
    );
}

#[test]
fn f1_8_s5_session_tsv_merges_both_sources_and_the_log_counts_them() {
    let fake = common::respelling_llm();
    let scene = Scene::new(4, &fake.url());
    let (_drive, log) = walk(&scene);
    fake.wait_for(2);
    let rows = scene.session_rows();
    assert_eq!(rows.len(), 10, "both transcripts and the events: {rows:?}");
    let mut starts: Vec<f64> = rows.iter().map(|row| row.start).collect();
    let sorted = {
        starts.sort_by(|a, b| a.partial_cmp(b).unwrap());
        starts
    };
    assert_eq!(
        rows.iter().map(|row| row.start).collect::<Vec<_>>(),
        sorted,
        "sorted by start: {rows:?}"
    );
    let events: Vec<&textfmt::SessionLine> = rows.iter().filter(|row| row.who == "EVENT").collect();
    assert_eq!(events.len(), 2, "the picture events are rows too: {rows:?}");
    assert!(
        events.iter().all(|row| row.source == DECK),
        "and come from the deck: {events:?}"
    );
    let sources: std::collections::BTreeSet<&str> =
        rows.iter().map(|row| row.source.as_str()).collect();
    assert_eq!(
        sources.len(),
        2,
        "both recordings made the timeline: {sources:?}"
    );
    assert!(
        log.contains(&fix_transcripts::timeline_log(rows.len(), sources.len())),
        "the log says what it merged: {log:?}"
    );
}

#[test]
fn f1_8_s6_marking_none_leaves_the_timeline_unmarked() {
    let fake = common::respelling_llm();
    let scene = Scene::new(4, &fake.url());
    // A hand-planted mark: `none` means the fold asks for nothing, so it stays unfolded.
    scene.plant_marks(&[Retake {
        s: 1.0,
        e: 2.5,
        again: 0.0,
        to: 2.5,
        text: String::new(),
        whole: String::new(),
    }]);
    let (_drive, log) = walk_marked(&scene, MarkingPass::None);
    fake.wait_for(2);
    assert!(
        scene.tree.session_tsv().exists(),
        "the timeline still stands: {log:?}"
    );
    let text = scene.session_txt();
    assert!(
        !text.contains("abandoned attempt"),
        "nothing is folded: {text}"
    );
    assert!(
        !log.iter()
            .any(|line| line.contains("the timeline stands unmarked")),
        "`none` is a policy, not a failure: {log:?}"
    );
    assert!(!text.is_empty(), "and the text is still written: {text:?}");
}

/// Three lines are below §S1's floor, so the pass writes an empty `retakes.tsv` without dialling; the timeline stands.
#[test]
fn f1_8_s6_a_marking_pass_trouble_never_costs_the_timeline() {
    let fake = common::respelling_llm();
    let scene = Scene::new(3, &fake.url());
    let (_drive, log) = walk_marked(&scene, MarkingPass::Retakes);
    assert!(
        scene.tree.session_tsv().exists(),
        "the fixes are not lost to a marking problem: {log:?}"
    );
    assert!(
        log.iter().any(|line| line.contains("retakes:")),
        "the pass reported itself before the fold: {log:?}"
    );
    assert_eq!(
        scene.session_txt().lines().count(),
        scene.session_rows().len(),
        "unmarked means every row still gets its own line: {log:?}"
    );
}

#[test]
fn f1_8_s7_session_txt_is_the_text_the_cut_reads() {
    let fake = common::respelling_llm();
    let scene = Scene::new(4, &fake.url());
    let (_drive, log) = walk(&scene);
    fake.wait_for(2);
    let text = scene.session_txt();
    let rows = scene.session_rows();
    assert!(
        scene.tree.session_txt().exists(),
        "the file the cut opens: {log:?}"
    );
    assert_eq!(
        text.lines().count(),
        rows.len(),
        "one line per row with nothing marked: {text}"
    );
    // Stamped like `labelled`: "[start-end | mm:ss] SPEAKER: text".
    let first = text.lines().next().expect("a first line");
    assert!(
        first.contains('[') && first.contains(']') && first.contains(": "),
        "stamped: {first}"
    );
    assert!(
        first.contains("respelled line"),
        "and carrying the fixed words: {first}"
    );
    assert!(
        text.contains("EVENT: a slide appears"),
        "an event is labelled as one, not as a person: {text}"
    );
}

/// The stored marks read back (`fix_session::marks_to_fix`) and folded by `fix_transcripts::labelled`.
#[test]
fn f1_8_s7_a_marked_stretch_folds_into_one_line() {
    let fake = common::respelling_llm();
    let scene = Scene::new(4, &fake.url());
    let (_drive, log) = walk(&scene);
    fake.wait_for(2);
    let rows = scene.session_rows();
    let marks = naivepost::fix_session::marks_to_fix(&[Retake {
        s: 0.5,
        e: 2.5,
        again: 3.0,
        to: 2.5,
        text: String::new(),
        whole: String::new(),
    }]);
    let folded = fix_transcripts::labelled(&rows, "", &marks);
    assert!(
        folded.contains("abandoned attempt"),
        "the mark is folded into one line: {folded}"
    );
    assert!(
        folded.contains("said again at"),
        "and says where it was said again: {folded}"
    );
    assert!(
        folded.lines().count() < rows.len(),
        "fewer lines than rows, because the marked ones contribute one between them: {folded} / {log:?}"
    );
}

/// A recording with no transcript gets no fixed file and must not send the session through the fixer again.
#[test]
fn f1_8_a_silent_recording_owes_the_fixer_nothing() {
    use naivepost::fix_transcripts::{owes_the_fixer, Source};
    let root = crate::common::temp_dir_tagged("silent-owes");
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(&session).unwrap();
    naivepost::project::save(&naivepost::project::Project::default(), &session).unwrap();
    let tree = naivepost::layout::Tree::new(&session).unwrap();
    let source = Source {
        base: "take".to_string(),
        file_name: "take.mkv".to_string(),
        start: 0.0,
        duration: 0.0,
        is_video: true,
        is_commentary: false,
    };
    assert!(!owes_the_fixer(&tree, &source), "nothing was said");
    let spoken = tree.transcript_tsv("take");
    std::fs::create_dir_all(spoken.parent().unwrap()).unwrap();
    std::fs::write(&spoken, "1.00\t2.00\tSPEAKER_00\thallo\n").unwrap();
    assert!(
        owes_the_fixer(&tree, &source),
        "words, and no fixed file yet"
    );
}

/// A fake LLM that answers every request 503: a server up enough to refuse, not to answer.
fn refusing_server() -> common::Fake {
    common::Fake::start(vec![common::Reply::status(503, "")])
}

/// §09 §2 S8: a block no answer reached keeps its heard text and ends the recording's asks; nothing is filed.
#[test]
fn f1_8_s3_a_server_with_no_answer_is_asked_once_a_recording_and_nothing_is_filed() {
    let llm = refusing_server();
    let scene = Scene::new(30, &llm.url());
    let (_, log) = walk(&scene);
    // One ask a recording, each with §3's one retry for a 5xx: four requests.
    let asks = llm
        .seen()
        .iter()
        .filter(|seen| seen.method == "POST" && seen.path.contains("chat/completions"))
        .count();
    assert_eq!(asks, 4, "{log:#?}");
    let said: Vec<&String> = log
        .iter()
        .filter(|line| line.contains("the fix got no answer"))
        .collect();
    assert_eq!(said.len(), 2, "one line a recording: {log:#?}");
    assert!(
        said[0].contains("fix call to qwen-text"),
        "the sentence names the model: {}",
        said[0]
    );
    assert!(
        !log.iter().any(|line| line.contains("was refused")),
        "the server's fault is not the model's refusal: {log:#?}"
    );
    let filed = std::fs::read_dir(
        scene
            .tree
            .dir()
            .join("cache/llm")
            .join(fix_transcripts::FIX_STEP),
    )
    .map(|entries| entries.count())
    .unwrap_or(0);
    assert_eq!(filed, 0, "a block no answer reached is not filed");
    let deck = scene.fixed(DECK);
    assert!(
        deck.iter()
            .all(|line| line.text.starts_with("asr heard line")),
        "the text stays as heard: {deck:?}"
    );
}

#[test]
fn f1_8_s3_the_session_walk_files_nothing_no_answer_reached() {
    let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let scene = Scene::new(30, "http://127.0.0.1:9");
    let project = scene.project();
    let sources = naivepost::fix_session::placed_sources(&project);
    let mut asked = 0usize;
    let outcome = fix_transcripts::run(
        &scene.tree,
        &sources,
        "",
        MarkingPass::None,
        "",
        |_| {
            asked += 1;
            Ok(vec![fix_transcripts::Reply::Unreached(
                "fix call to qwen-text: llm (http://127.0.0.1:9) is not answering".to_string(),
            )])
        },
        || Ok(Vec::new()),
    )
    .expect("the walk still writes the timeline");
    assert_eq!(asked, 2, "one ask a recording, none for its later blocks");
    let filed = std::fs::read_dir(
        scene
            .tree
            .dir()
            .join("cache/llm")
            .join(fix_transcripts::FIX_STEP),
    )
    .map(|entries| entries.count())
    .unwrap_or(0);
    assert_eq!(
        filed, 0,
        "nothing no answer reached is filed: {:?}",
        outcome.logs
    );
    assert_eq!(
        outcome
            .logs
            .iter()
            .filter(|line| line.contains("the fix got no answer"))
            .count(),
        2,
        "{:?}",
        outcome.logs
    );
}
