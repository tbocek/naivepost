//! §09-llm-and-tools#5 Context budgets: one bound (`P.machine.promptMaxChars`, applied in `llm_request::body`),
//! batching, the rest read through tools, and the size logged but not put on the exchange page.

use crate::common::params;
use naivepost::exchanges::{self, Call, Message, Mode, Part};
use naivepost::layout::Tree;
use naivepost::llm_budget::{self, PROMPT_MAX_CHARS};
use naivepost::produce_subtitles as subs;
use naivepost::project::{Project, Source};
use naivepost::run;
use naivepost::run_stages;
use naivepost::settings::{self, Conf, Paths};
use naivepost::textfmt::{self, Line};
use naivepost::tools::{self, clips::Clips, Tool};
use naivepost::{cut_captions, roles};
use std::path::PathBuf;

use crate::common;
use common::temp_dir_tagged;

/// The fix walk moves the process-wide LLM address and working folder, so its case takes them one at a time.
static FIX_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Above §S1's floor on the source side, small enough that each block goes out in one ask.
const FIX_LINES: usize = 4;
const DECK: &str = "2026-05-01 10-00-00_deck";
const MIC: &str = "2026-05-01 10-01-30_mic";
/// The two recordings' stamped names, 90 s apart, so `placement` has real seconds to report.
const VIDEO: &str = "2026-05-01 10-00-00_deck.mkv";
const AUDIO: &str = "2026-05-01 10-01-30_mic.wav";

/// One lane already fixed, so the merge row runs `fix_transcripts::run` rather than skipping it.
struct FixScene {
    root: PathBuf,
    tree: Tree,
}

impl FixScene {
    fn new(lines: usize, llm_url: &str) -> FixScene {
        let root = temp_dir_tagged("ctx-budgets-fix");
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
        // The deck comes back fixed, so the mic's file can only appear if `fix_transcripts::run` walks it.
        let done: Vec<Line> = (0..lines)
            .map(|index| Line {
                start: index as f64,
                end: index as f64 + 0.9,
                speaker: "S1".to_string(),
                text: format!("respelled line {index}"),
            })
            .collect();
        textfmt::write_lines(&done, &tree.transcript_fixed_tsv(DECK))
            .expect("the deck is already fixed");
        FixScene { root, tree }
    }

    /// Points the process at this scene; the §3 patience ladder down by 1000, so a refused ask cannot park the walk.
    fn enter(&self) {
        std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000");
        std::env::set_var("XDG_CONFIG_HOME", self.root.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", self.root.join("data"));
        std::env::set_current_dir(&self.root).expect("the scene is the working folder");
    }

    fn leave(&self) {
        crate::common::park_env("XDG_CONFIG_HOME");
        crate::common::park_env("XDG_DATA_HOME");
        std::env::remove_var("NAIVEPOST_RETRY_SCALE");
        std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("back to the crate folder");
    }

    fn project(&self) -> Project {
        naivepost::project::load(self.tree.dir()).expect("the session")
    }

    /// The fix stage as ▶ plans it, minus the mic's own fix task: the resume state where only the walk fixes it.
    fn stages(&self) -> Vec<run_stages::Stage> {
        run_stages::plan(run::Step::Prepare, &self.project())
            .into_iter()
            .filter(|stage| stage.name == "fix")
            .map(|mut stage| {
                let before = stage.tasks.len();
                stage
                    .tasks
                    .retain(|task| !format!("{:?}", task).contains(MIC));
                assert!(
                    stage.tasks.len() < before,
                    "the mic had a fix task to remove"
                );
                stage
            })
            .collect()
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
}

/// Messages of `n` ASCII characters: one text part each, so a size is easy to state exactly.
fn ascii_messages(count: usize, parts_each: usize) -> Vec<Message> {
    let per = count / parts_each.max(1);
    (0..parts_each)
        .map(|i| Message {
            role: "user".to_string(),
            parts: vec![Part::Text(
                "x".repeat(per + if i == 0 { count - per * parts_each } else { 0 }),
            )],
        })
        .collect()
}

#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s1_every_request_is_bounded() {
    assert_eq!(PROMPT_MAX_CHARS, 120_000);
    let row = params::find("P.machine.promptMaxChars").expect("the cap is catalogued");
    assert_eq!(
        row.spelled, "120000",
        "spelled plain, as P.eng.thumbnailJPEGMax spells its cap"
    );
    assert_eq!(
        row.from, "llm_budget::PROMPT_MAX_CHARS",
        "one home for the number"
    );
    assert_eq!(
        params::family("P.machine.promptMaxChars"),
        params::Family::Machine
    );

    // Inclusive: exactly the cap goes, one char more does not.
    assert!(llm_budget::fits(0));
    assert!(llm_budget::fits(PROMPT_MAX_CHARS));
    assert!(!llm_budget::fits(PROMPT_MAX_CHARS + 1));

    let under = llm_budget::check("Marking", PROMPT_MAX_CHARS);
    assert!(
        under.is_ok(),
        "the cap itself is inside the budget: {under:?}"
    );
    let over = llm_budget::check("Marking", PROMPT_MAX_CHARS + 1).unwrap_err();
    // The message names the step, the size, the limit and both ways out.
    assert!(over.starts_with(">>> Marking: "), "{over}");
    assert!(over.contains("120001"), "{over}");
    assert!(over.contains("120000"), "{over}");
    assert!(over.contains("get_lines"), "{over}");
    assert!(over.contains("batches"), "{over}");

    // `body()` builds every chat request, so no call site can forget the cap.
    let too_big = ascii_messages(PROMPT_MAX_CHARS + 1, 1);
    let refused =
        naivepost::llm_request::body("Marking", "m", &too_big, Mode::Execute, None, false)
            .expect_err("a request over the cap is not sent");
    assert_eq!(
        refused, over,
        "body reports the budget's own sentence, step included"
    );

    let at_cap = ascii_messages(PROMPT_MAX_CHARS, 2);
    assert!(
        naivepost::llm_request::body("Marking", "m", &at_cap, Mode::Execute, None, false).is_ok()
    );
}

#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s1_chars_counts_characters_not_bytes() {
    // Cyrillic is twice the bytes and the same context: the budget reads chars, the log prints bytes.
    let cyrillic = "я".repeat(1000);
    assert_eq!(cyrillic.len(), 2000, "two bytes per char in UTF-8");
    let messages = vec![Message {
        role: "user".into(),
        parts: vec![Part::Text(cyrillic.clone())],
    }];
    assert_eq!(
        llm_budget::chars(&messages),
        1000,
        "the budget sees 1000 chars"
    );

    let mut call = Call {
        step: "Describe".into(),
        model: "m".into(),
        mode: Mode::Execute,
        took_secs: 0,
        thinking_secs: None,
        messages,
        reply: String::new(),
        reasoning: None,
        tool_calls: Vec::new(),
        cut_off: false,
        error: None,
    };
    assert_eq!(
        call.sent().0,
        2000,
        "the log figure is bytes, deliberately not the budget's number"
    );
    // An image is no context at all: it cannot push a request over the cap by itself.
    call.messages.push(Message {
        role: "user".into(),
        parts: vec![Part::Image("data:image/png;base64,AAAA".repeat(50_000))],
    });
    assert_eq!(
        llm_budget::chars(&call.messages),
        1000,
        "images count zero against the cap"
    );
    assert!(llm_budget::fits(llm_budget::chars(&call.messages)));
}

#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s2_jobs_over_the_cap_run_in_batches() {
    assert_eq!(cut_captions::BATCH, 5);
    assert_eq!(
        params::find("P.machine.captionBatch")
            .expect("catalogued")
            .spelled,
        "5"
    );
    let forty = cut_captions::batches(40);
    assert_eq!(forty.len(), 8, "40 clips is eight requests of five");
    assert!(
        forty.iter().all(|(first, last)| last - first == 4),
        "every batch holds five"
    );
    let odd = cut_captions::batches(23);
    assert_eq!(
        odd.last(),
        Some(&(21, 23)),
        "the final batch is short rather than dropped"
    );

    assert_eq!(subs::BATCH, 150);
    let row = params::produce()
        .into_iter()
        .find(|p| p.id == "P.machine.translateBatch")
        .expect("catalogued in the Produce rows");
    assert_eq!(row.spelled, "150");

    // §5's 778-line translation call, with the real formatter: past the cap as one message.
    let track: Vec<(usize, String)> = (1..=778)
        .map(|n| (n, format!("{n}: {}", "word ".repeat(32))))
        .collect();
    let whole = subs::numbered(&track);
    assert!(
        whole.chars().count() > PROMPT_MAX_CHARS,
        "the whole track would be refused"
    );
    assert!(!llm_budget::fits(whole.chars().count()));

    // Cut to batches, every request fits and the batches tile the track — nothing is lost by splitting.
    let ranges = subs::batches(track.len());
    assert_eq!(ranges.len(), 6, "778 lines is six requests of at most 150");
    assert!(ranges
        .iter()
        .all(|(first, last)| last - first <= subs::BATCH));
    assert_eq!(ranges.first(), Some(&(0, 150)));
    assert_eq!(ranges.last(), Some(&(750, 778)));
    let covered: usize = ranges.iter().map(|(f, l)| l - f).sum();
    assert_eq!(covered, 778, "the batches add up to the whole track");
    for range in &ranges {
        let slice: Vec<(usize, String)> = track[range.0..range.1].to_vec();
        let sent = subs::numbered(&slice);
        assert!(
            llm_budget::fits(sent.chars().count()),
            "batch {range:?} is {} chars",
            sent.chars().count()
        );
    }
}

#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s2_the_cut_brief_is_folded_per_clip() {
    // The cut brief carries one folded line per clip, not the transcript, so it scales with the clips.
    let many: Vec<(u32, f64, f64)> = (1..=200u32)
        .map(|n| (n, f64::from(n) * 12.0, 12.0))
        .collect();
    let clips = Clips::new(&many);
    let brief = crate::common::speed_brief(&clips);
    assert!(
        brief.chars().count() < PROMPT_MAX_CHARS,
        "a 200-clip brief is {} chars",
        brief.chars().count()
    );

    let lines: Vec<&str> = brief
        .lines()
        .filter(|line| line.starts_with("CLIP "))
        .collect();
    assert_eq!(lines.len(), 200, "one line per clip");
    assert!(lines[0].starts_with("CLIP 1:"), "{}", lines[0]);
    assert!(lines[199].starts_with("CLIP 200:"), "{}", lines[199]);
    // Around the list the brief is fixed, so it grows by exactly one line a clip.
    let total = brief.lines().count();
    let one = crate::common::speed_brief(&Clips::new(&many[..1]))
        .lines()
        .count();
    assert_eq!(
        total,
        200 + one - 1,
        "one line per clip and nothing else grows"
    );

    // The effects pass folds the same way: one line per clip, with the speed noted on it.
    let speeds: Vec<(u32, f64)> = (1..=200u32).map(|n| (n, 2.0)).collect();
    let fx_brief = naivepost::cut_effects_pass::brief_with(&clips, &speeds, &[], &[]);
    assert!(fx_brief.chars().count() < PROMPT_MAX_CHARS);
    let fx_lines: Vec<&str> = fx_brief
        .lines()
        .filter(|line| line.starts_with("CLIP "))
        .collect();
    assert_eq!(fx_lines.len(), 200);
    assert!(fx_lines[7].contains("plays at 2x"), "{}", fx_lines[7]);
}

#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s3_the_rest_is_read_through_tools() {
    // What is not sent may be asked for, by the jobs whose request carries only part of the session.
    use roles::Job;
    for job in [Job::Retakes, Job::ModelCut, Job::UploadText] {
        let offered = tools::offered(job);
        assert!(
            offered.contains(&Tool::GetLines) && offered.contains(&Tool::GetEvents),
            "{job:?} reads lines and events: {offered:?}"
        );
    }
    assert!(tools::offered(Job::Narrate).contains(&Tool::GetLines));
    for job in [Job::Joins, Job::CleanTranscript] {
        assert!(tools::offered(job).is_empty(), "{job:?} is offered no tool");
    }
    let describe = tools::offered(Job::Describe);
    assert!(
        !describe.contains(&Tool::GetEvents) && !describe.contains(&Tool::GetContext),
        "Describe is offered no read: {describe:?}"
    );
}

/// §5's `>>> <step>: …`: a refusal must name which job was over.
#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s1_the_refusal_names_the_step() {
    let too_big = ascii_messages(PROMPT_MAX_CHARS + 1, 1);
    let refused =
        naivepost::llm_request::body("Marking", "qwen", &too_big, Mode::Execute, None, false)
            .expect_err("a request over the cap is not built, so it cannot be sent");
    assert!(
        refused.starts_with(&format!(
            ">>> Marking: prompt is over the budget: {} chars against {PROMPT_MAX_CHARS}",
            PROMPT_MAX_CHARS + 1
        )),
        "the refusal opens with the step that was over: {refused}"
    );
    assert!(
        refused.contains(&format!("against {PROMPT_MAX_CHARS}")),
        "{refused}"
    );
    assert!(refused.contains("run the job in batches"), "{refused}");
    assert!(refused.contains("get_lines/get_events"), "{refused}");

    // A different step gets its own name: the sentence is built per request, not stored once.
    let other =
        naivepost::llm_request::body("translate", "qwen", &too_big, Mode::Execute, None, false)
            .expect_err("the cap does not care which job asks");
    assert!(other.starts_with(">>> translate: "), "{other}");

    assert!(naivepost::llm_request::body(
        "Marking",
        "qwen",
        &ascii_messages(PROMPT_MAX_CHARS, 2),
        Mode::Execute,
        None,
        false
    )
    .is_ok());
}

/// §5's size line is `N kB of text`: every size in kB, one decimal, under a kilobyte too.
#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s1_the_size_line_names_kilobytes_under_one_kilobyte()
{
    let call_with = |bytes: usize| Call {
        step: "Describe".into(),
        model: "vision".into(),
        mode: Mode::Execute,
        took_secs: 1,
        thinking_secs: None,
        messages: vec![Message {
            role: "user".into(),
            parts: vec![Part::Text("z".repeat(bytes))],
        }],
        reply: "an answer".into(),
        reasoning: None,
        tool_calls: Vec::new(),
        cut_off: false,
        error: None,
    };
    assert_eq!(exchanges::kb_of(812), "0.8 kB");
    assert_eq!(
        exchanges::log_lines(&call_with(812))[0],
        ">>> Describe: 0.8 kB of text and 0 image(s) went to the LLM"
    );
    assert_eq!(exchanges::kb_of(462_132), "451.3 kB");
    assert_eq!(
        exchanges::log_lines(&call_with(462_132))[0],
        ">>> Describe: 451.3 kB of text and 0 image(s) went to the LLM"
    );
    // A megabyte is still kB, so the line stays summable across a run.
    assert_eq!(exchanges::kb_of(1_572_864), "1536.0 kB");

    // The size belongs to the log only (§5: "not on the exchange page").
    let page = exchanges::section_html(1, &call_with(812));
    assert!(!page.contains("went to the LLM"), "{page}");
    assert!(!page.contains("kB of text"), "{page}");
}

/// Each translation batch's real request (heading + numbered lines, as `produce_translate::track` builds it) fits.
#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s2_translation_batches_stay_under_the_cap() {
    let cues: Vec<subs::Cue> = (1..=778usize)
        .map(|n| subs::Cue {
            s: f64::from(n as u32) * 4.0,
            e: f64::from(n as u32) * 4.0 + 3.5,
            text: format!("cue {n}: {}", "word ".repeat(30)),
            pos: String::new(),
        })
        .collect();
    assert_eq!(cues.len(), 778);
    assert_eq!(subs::BATCH, 150, "P.machine.translateBatch");

    // As one message, the track is refused outright.
    let original: Vec<(usize, String)> = (1..=cues.len())
        .map(|n| (n, subs::sent_text(&cues[n - 1])))
        .collect();
    let whole = format!(
        "{}\n{}",
        subs::message(cues.len(), "de"),
        subs::numbered(&original)
    );
    assert!(
        whole.chars().count() > PROMPT_MAX_CHARS,
        "one message for the track is {} chars",
        whole.chars().count()
    );
    assert!(!llm_budget::fits(whole.chars().count()));

    // Each request the batching actually sends fits, and every cue is asked about exactly once.
    let ranges = subs::batches(cues.len());
    assert!(ranges.len() > 1, "the track has to be split: {ranges:?}");
    let mut asked = 0usize;
    for range in &ranges {
        assert!(
            range.1 - range.0 <= subs::BATCH,
            "batch {range:?} holds more than BATCH lines"
        );
        let part: Vec<(usize, String)> = original[range.0..range.1].to_vec();
        let request = format!(
            "{}\n{}",
            subs::message(part.len(), "de"),
            subs::numbered(&part)
        );
        assert!(
            llm_budget::fits(request.chars().count()),
            "batch {range:?} is {} chars, past the cap",
            request.chars().count()
        );
        asked += part.len();
    }
    assert_eq!(asked, cues.len(), "splitting must not drop or repeat a cue");
}

/// §5's escape routes only help if the job runs: the fix stage's merge row drives `fix_transcripts::run`, walked
/// here for real against a loopback fake.
#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s2_the_session_fix_walk_runs_in_a_real_run() {
    let _turn = FIX_ENV
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // Only one source has a fixed file, so the merge row runs the session walk (§S3's resume rule).
    let fake = common::respelling_llm();
    let scene = FixScene::new(FIX_LINES, &fake.url());
    scene.enter();
    let stages = scene.stages();
    let (_drive, log) = scene.drive(&stages);
    scene.leave();

    assert!(
        matches!(_drive, run_stages::Drive::Done { .. }),
        "the fix stage finished: {_drive:?}"
    );
    // Only `fix_transcripts::run` writes this file here: the source's own fix row was removed.
    assert!(
        scene.tree.transcript_fixed_tsv(MIC).exists(),
        "the session walk fixed the source whose own fix row did not run"
    );
    let fixed =
        std::fs::read_to_string(scene.tree.transcript_fixed_tsv(MIC)).expect("the fixed file");
    assert!(
        fixed.contains("respelled line 1"),
        "the walk's answers landed: {fixed}"
    );
    // `session_txt` is only written by the merge, so it proves the merge and its walk ran.
    assert!(
        scene.tree.session_tsv().exists(),
        "the merge still wrote the timeline"
    );
    assert!(
        scene.tree.session_txt().exists(),
        "and the text the cut reads"
    );
    // §3.3's message wording goes on the wire only from that leg.
    let fix_asks = fake
        .wait_for(1)
        .into_iter()
        .filter(|seen| seen.body.contains("Transcript lines to clean"))
        .count();
    let _ = &log;
    assert!(
        fix_asks >= 1,
        "the session walk asked the fixer: {fix_asks} asks"
    );
}

#[test]
fn sec_09_llm_and_tools_5_context_budgets_new_s4_size_logged_not_on_the_page() {
    let text = "z".repeat(1200);
    let images = vec![
        Part::Image("data:image/jpeg;base64,AAA".to_string()),
        Part::Image("data:image/jpeg;base64,BBB".to_string()),
    ];
    let call = Call {
        step: "Describe".into(),
        model: "vision".into(),
        mode: Mode::Thinking,
        took_secs: 3,
        thinking_secs: None,
        messages: vec![
            Message {
                role: "user".into(),
                parts: vec![Part::Text(text.clone())],
            },
            Message {
                role: "user".into(),
                parts: images,
            },
        ],
        reply: "an answer".into(),
        reasoning: None,
        tool_calls: Vec::new(),
        cut_off: false,
        error: None,
    };
    // 1200 bytes of text is 1.2 kB, and two pictures.
    let lines = exchanges::log_lines(&call);
    assert_eq!(
        lines[0],
        ">>> Describe: 1.2 kB of text and 2 image(s) went to the LLM"
    );
    assert_eq!(
        lines[0],
        format!(
            ">>> {}: {} of text and 2 image(s) went to the LLM",
            call.step,
            exchanges::kb_of(text.len())
        )
    );

    let page = exchanges::section_html(1, &call);
    assert!(!page.contains("went to the LLM"), "{page}");
    assert!(!page.contains("of text"), "{page}");
    assert!(page.contains(&text), "the page shows the text itself");
    assert!(page.contains("<img"), "and the pictures");
}
