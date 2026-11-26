//! §05-cut §8 bullet 3, the Suggest call's own lines: `run_model` driven with scripted answers (no socket); the
//! sibling `_press_wired` file drives the real ▶ over a loopback fake server.

use std::cell::RefCell;
use std::rc::Rc;

use naivepost::cut::{Cut, Seg};
use naivepost::cut_suggest;
use naivepost::tool_loop::Turn;
use naivepost::ui::cut_suggest_model_run as model;

use crate::common;
use common::temp_dir;

/// A throwaway `.naivepost` plus the settings folder the ask reads, with the shipped prompt wording in place.
struct Scenario {
    root: std::path::PathBuf,
    tree: naivepost::layout::Tree,
    project: naivepost::project::Project,
    paths: naivepost::settings::Paths,
}

impl Scenario {
    fn fresh(tag: &str) -> Self {
        let root = temp_dir(tag);
        let dir = root.join(format!("{tag}.naivepost"));
        std::fs::create_dir_all(&dir).expect("create the throwaway project");
        let tree = naivepost::layout::Tree::new(&dir).expect("a .naivepost folder is a project");
        std::fs::create_dir_all(tree.session_txt().parent().unwrap()).expect("transcript folder");
        std::fs::write(tree.session_txt(), "0:00 hello there\n0:31 second half\n")
            .expect("session.txt");
        std::fs::create_dir_all(root.join("config/naivepost")).expect("settings folder");
        let paths = naivepost::settings::Paths {
            config_dir: root.join("config/naivepost"),
            data_dir: root.join("data"),
        };
        for key in ["system", "cut"] {
            let shipped = naivepost::prompts::shipped_text(key).expect("shipped prompt text");
            std::fs::create_dir_all(paths.prompts_dir()).expect("prompts folder");
            std::fs::write(paths.prompt_file(key), shipped).expect("write the wording");
        }
        // Words in each tape's own seconds (§04 F1.9), inside the span that camera films; `runs_of` moves them onto
        // the session clock, and words outside their recording would shrink every landed scene to nothing.
        for source in ["cam0", "cam1"] {
            let words: Vec<naivepost::requests::Word> = [2.0_f64, 9.0, 16.0]
                .iter()
                .enumerate()
                .map(|(i, at)| naivepost::requests::Word {
                    word: format!("w{i}"),
                    start_sample: (*at * 16000.0) as u64,
                    end_sample: ((*at + 0.3) * 16000.0) as u64,
                })
                .collect();
            let doc = naivepost::requests::WordsDoc {
                text: "w0 w1 w2".to_string(),
                words: words.clone(),
            };
            naivepost::requests::write_words(&tree, source, &doc).expect("words.json");
            naivepost::requests::write_aligned(
                &tree,
                source,
                &naivepost::requests::AlignedDoc { words },
            )
            .expect("words.aligned.json");
        }
        Scenario {
            root,
            tree,
            project: naivepost::project::load(&common::fixture_dir()).expect("fixture loads"),
            paths,
        }
    }
}

impl Drop for Scenario {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn add(start: f64, end: f64) -> naivepost::exchanges::ToolCall {
    common::call(
        "add_segment",
        &format!("{{\"start\": {start}, \"end\": {end}, \"why\": \"the point\"}}"),
    )
}

/// The camera rows a two-camera cut shows, with §A's 1-based camera number as every brief spells them.
fn camera_rows(cut: &Cut) -> Vec<String> {
    let mut rows: Vec<String> = cut
        .segs
        .iter()
        .filter(|scene| scene.ins.is_empty())
        .map(|scene| (naivepost::cut_cam::scene_row(scene) + 1).to_string())
        .collect();
    rows.sort();
    rows.dedup();
    rows
}

/// §9's last paragraph on the wire: two camera rows put the naming line before the material, one row sends the
/// plain message. Asserted on the turn the scripted ask received.
#[test]
fn sec_06_effects_9_where_recordings_overlap_s15_the_cut_pass_puts_the_naming_line_on_the_wire() {
    let s = Scenario::fresh("naming");
    let two = two_cam_cut();
    let mut scripted = Scripted::new(vec![good_turn("")]);
    let asked_for = scripted.asked.clone();
    let made = model::run_model(&s.tree, &s.project, &two, 30.0, Some(&s.paths), |c, t| {
        scripted.ask(c, t)
    });
    assert!(made.wrote, "the scripted answer landed: {:?}", made.said);
    let turn = asked_for
        .borrow()
        .first()
        .expect("the pass asked at least once")
        .clone();
    let header = naivepost::effect_overlap::brief_lines(&camera_rows(&two))
        .expect("two camera rows are named");
    assert!(turn.contains(&header), "{turn}");
    assert!(turn.contains("camera 1, camera 2"), "{turn}");
    assert!(
        turn.find("SHOWN FROM").expect("naming") < turn.find("SESSION TIMELINE").expect("timeline"),
        "the naming line leads the material: {turn}"
    );
    let one = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 20.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut plain = Scripted::new(vec![good_turn("")]);
    let plain_for = plain.asked.clone();
    model::run_model(&s.tree, &s.project, &one, 30.0, Some(&s.paths), |c, t| {
        plain.ask(c, t)
    });
    let turn = plain_for.borrow().first().expect("asked").clone();
    assert!(!turn.contains("SHOWN FROM"), "{turn}");
}

/// A turn that only thinks: no content, no calls.
fn empty_turn() -> Turn {
    Turn {
        content: String::new(),
        calls: Vec::new(),
        finish: false,
    }
}

/// A refused segment (under `cutpass::MIN_SCENE_SECONDS`), then `finish_cut`: the round ends, the cut does not.
fn refused_turn() -> Turn {
    Turn {
        content: String::new(),
        calls: vec![add(2.0, 2.5), common::call("finish_cut", "{}")],
        finish: true,
    }
}

/// No content and no calls: §8's "spent the whole call thinking and wrote nothing" (a tool call is an answer).
fn all_reasoning_turn() -> Turn {
    Turn {
        content: String::new(),
        calls: Vec::new(),
        finish: false,
    }
}
/// Footage placed, then no more calls: an answer with no verdict, so the web tools go and thinking stays.
fn unfinished_turn() -> Turn {
    Turn {
        content: String::new(),
        calls: vec![add(2.0, 16.0)],
        finish: false,
    }
}

/// A finished cut inside the footage and its words: the walk-back changes nothing and `finish_cut` accepts 28 s.
fn good_turn(content: &str) -> Turn {
    Turn {
        content: content.to_string(),
        calls: vec![
            add(2.0, 16.0),
            add(32.0, 46.0),
            common::call("finish_cut", "{}"),
        ],
        finish: true,
    }
}

/// The scripted answers in order; past the end a turn that places nothing, so a script one turn short fails.
struct Scripted {
    turns: Rc<RefCell<std::collections::VecDeque<Turn>>>,
    /// What each ask was offered: the proof the web tools came off the request.
    offered: Rc<RefCell<Vec<Vec<String>>>>,
    /// The user turn of each ask, verbatim.
    asked: Rc<RefCell<Vec<String>>>,
}

impl Scripted {
    fn new(turns: Vec<Turn>) -> Self {
        Scripted {
            turns: Rc::new(RefCell::new(turns.into_iter().collect())),
            offered: Rc::new(RefCell::new(Vec::new())),
            asked: Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn ask(
        &mut self,
        messages: &[naivepost::exchanges::Message],
        tools: &[naivepost::tools::Tool],
    ) -> Result<Turn, String> {
        self.offered
            .borrow_mut()
            .push(tools.iter().map(|t| t.name().to_string()).collect());
        self.asked.borrow_mut().push(
            messages
                .last()
                .map(|m| {
                    m.parts
                        .iter()
                        .filter_map(|p| match p {
                            naivepost::exchanges::Part::Text(text) => Some(text.as_str()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default(),
        );
        let next = self.turns.borrow_mut().pop_front();
        Ok(next.unwrap_or_else(empty_turn))
    }
}

/// Two camera recordings with nothing filmed between them: §8's "no recording at either end".
fn two_cam_cut() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 20.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 30.0,
                e: 50.0,
                cam: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// An all-thinking reply: the log says it asks again without reasoning, and the next ask's answer lands.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_an_all_reasoning_reply_switches_thinking_off(
) {
    let s = Scenario::fresh("thinking");
    // Two blank asks reject attempt 1, so §8's switch is logged once and attempt 2, with thinking off, lands.
    let mut scripted = Scripted::new(vec![
        all_reasoning_turn(),
        all_reasoning_turn(),
        good_turn(""),
    ]);
    let mut thinking = Vec::new();
    let made = model::run_model(
        &s.tree,
        &s.project,
        &two_cam_cut(),
        30.0,
        Some(&s.paths),
        |c, t| {
            thinking.push(model::thinking_now());
            scripted.ask(c, t)
        },
    );
    assert_eq!(
        thinking,
        [true, true, false],
        "attempt 1 thinks, the attempt after its all-reasoning replies does not"
    );
    assert!(
        made.log
            .iter()
            .any(|line| *line == cut_suggest::THINKING_RETRY_LOG),
        "the retry says why the next call asks differently: {:?}",
        made.log
    );
    // The line goes out before the next ask is built: the round that thought, the switch, the round that answered.
    let lines = &made.log;
    let switched = lines
        .iter()
        .position(|line| *line == cut_suggest::THINKING_RETRY_LOG)
        .expect("the switch was logged");
    let answered = lines
        .iter()
        .rposition(|line| line.contains("add_segment"))
        .expect("the answering round is logged too");
    assert!(
        switched < answered,
        "the switch precedes the round it caused: {lines:?}"
    );
    assert!(
        made.wrote,
        "the answer after it still landed: {:?}",
        made.said
    );
    assert!(
        cut_suggest::thinking_after_empty_reply(false, 1),
        "the first attempt thinks"
    );
    assert!(
        !cut_suggest::thinking_after_empty_reply(true, 2),
        "after an all-reasoning reply it does not"
    );
    assert!(
        cut_suggest::thinking_after_empty_reply(false, 2),
        "but a reply that DID answer keeps it"
    );
}

fn web_named(names: &[String]) -> Vec<&str> {
    names
        .iter()
        .filter(|n| *n == "web_search" || *n == "web_read")
        .map(String::as_str)
        .collect()
}

/// Every ask's tool list, one per attempt: a refusal round repeats its attempt's offer.
fn offers_by_attempt(offers: &[Vec<String>]) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    for offer in offers {
        if out.last().map(|last| last != offer).unwrap_or(true) {
            out.push(offer.clone());
        }
    }
    out
}

/// The first rejection takes the web tools off the NEXT request, and says so once.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_a_rejection_withdraws_the_web_tools(
) {
    let s = Scenario::fresh("web");
    assert!(cut_suggest::offers_web(0), "the first call gets them");
    assert!(!cut_suggest::offers_web(1), "a rejection takes them away");
    // Attempt 1 ends with no verdict, attempt 2 is the rejection §8 counts (refused, then `finish_cut`), 3 finishes.
    let mut scripted = Scripted::new(vec![unfinished_turn(), refused_turn(), good_turn("")]);
    let made = model::run_model(
        &s.tree,
        &s.project,
        &two_cam_cut(),
        30.0,
        Some(&s.paths),
        |c, t| scripted.ask(c, t),
    );
    assert!(
        made.log
            .iter()
            .any(|line| *line == cut_suggest::WEB_TOOLS_WITHDRAWN_LOG),
        "the withdrawal is logged: {:?}",
        made.log
    );
    let offers = offers_by_attempt(&scripted.offered.borrow());
    assert!(offers.len() >= 2, "a second attempt asked: {offers:?}");
    assert_eq!(
        web_named(&offers[0]).len(),
        2,
        "the first attempt was offered both web tools: {:?}",
        offers[0]
    );
    assert!(
        web_named(&offers[1]).is_empty(),
        "the next attempt was offered neither: {:?}",
        offers[1]
    );
    for name in [
        "add_segment",
        "remove_segment",
        "set_speed",
        "cut_status",
        "finish_cut",
    ] {
        assert!(
            offers[1].iter().any(|n| n == name),
            "{name} is still offered: {:?}",
            offers[1]
        );
    }
    assert_eq!(
        made.log
            .iter()
            .filter(|line| *line == cut_suggest::WEB_TOOLS_WITHDRAWN_LOG)
            .count(),
        1,
        "said once, not once per later attempt: {:?}",
        made.log
    );
}

/// A segment with no footage at either end is dropped before its length is judged, and the log says how many.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_void_segments_are_dropped_first(
) {
    let runs = vec![(0.0_f64, 20.0_f64), (30.0, 50.0)];
    let (kept, dropped) =
        cut_suggest::drop_unfilmed(vec![(2.0, 18.0), (21.0, 29.0), (32.0, 46.0)], &runs);
    assert_eq!(dropped, 1, "the straddle is the only void one");
    assert_eq!(
        kept,
        vec![(2.0, 18.0), (32.0, 46.0)],
        "the length is judged on what survived"
    );
    assert_eq!(
        cut_suggest::dropped_log(2, 1),
        ">>> suggest attempt 2: 1 segment(s) dropped for having no footage"
    );

    let s = Scenario::fresh("dropped");
    let straddling = Turn {
        content: String::new(),
        calls: vec![add(18.0, 32.0)],
        finish: false,
    };
    let mut scripted = Scripted::new(vec![straddling, good_turn("")]);
    let made = model::run_model(
        &s.tree,
        &s.project,
        &two_cam_cut(),
        30.0,
        Some(&s.paths),
        |c, t| scripted.ask(c, t),
    );
    // The walk-back may widen a kept edge into real footage but never lands one in the session's gap.
    let gaps: Vec<(f64, f64)> = vec![(20.0, 30.0)];
    for span in &made.segs {
        for (from, to) in &gaps {
            assert!(
                span.1 <= *from || span.0 >= *to,
                "a landed segment spends its length on a gap nobody filmed: {span:?} vs {from}-{to}"
            );
        }
    }
    assert_eq!(
        cut_suggest::dropped_log(2, 1),
        ">>> suggest attempt 2: 1 segment(s) dropped for having no footage"
    );
}

/// Every fault at once, worst first, joined by `"; "`; the past-the-end fault converts the model's own number.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_every_fault_at_once_worst_first(
) {
    assert_eq!(
        cut_suggest::past_end_fault(2804),
        "2804 is not a second: a stamp [28:04] is mm*60+ss, 1684"
    );
    let said = model::correction_from(
        &["10:00 kept is under the 18:00 this cut accepts -- add footage".to_string()],
        Some(2804),
    );
    assert!(said.starts_with("That is not a valid cut: "), "{said}");
    assert!(
        said.contains(
            "2804 is not a second: a stamp [28:04] is mm*60+ss, 1684; 10:00 kept is under"
        ),
        "worst first, joined by \"; \": {said}"
    );
    assert!(said.ends_with("Add, drop or move segments and call finish_cut again."));
    let plain = model::correction_from(&["one fault".to_string()], None);
    assert_eq!(
        plain,
        "That is not a valid cut: one fault. Add, drop or move segments and call finish_cut again."
    );
    let refusal = "28:04 is past the end of the footage, which runs to 00:50 -- keep your segment inside 0 to 00:50".to_string();
    assert_eq!(model::past_end_claim(&[refusal], 50.0), Some(2804));
    assert_eq!(
        model::past_end_claim(&["a length complaint".to_string()], 50.0),
        None
    );
}

/// The progress a streamed reply allows: placed by the last closed segment's end, never below 0.02 nor
/// backwards, pulsing under the thinking sentence until the first segment closes.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s3_the_progress_rules_hold() {
    use naivepost::ui::cut_suggest_watch::Live;
    let mut call = Live::new(60.0);
    // Nothing closed yet: the bar pulses under the thinking sentence rather than claiming 0%.
    let first = call.report("{ \"segments\": [");
    assert_eq!(first.line, cut_suggest::THINKING_STATUS);
    assert!(first.pulsing, "nothing has closed, so it pulses");
    assert!(
        first.fraction >= cut_suggest::PROGRESS_FLOOR_SECONDS,
        "never below the floor"
    );
    let second = call.report(
        "{ \"segments\": [ {\"start\": 2.0, \"end\": 10.0}, {\"start\": 12.0, \"end\": 24.0} ]",
    );
    assert_eq!(
        second.line,
        cut_suggest::progress(2, 24.0, 60.0),
        "the line is the module's own sentence"
    );
    assert!(
        !second.pulsing,
        "a closed segment is a position, not a pulse"
    );
    let third = call.report("{ \"segments\": [");
    assert!(
        third.fraction >= second.fraction,
        "the line stands still or moves on, never back"
    );
    assert_eq!(
        cut_suggest::place_progress(5.0, 24.0),
        24.0,
        "a nearer last end does not drag the line backwards"
    );
    assert_eq!(
        cut_suggest::place_progress(0.0, 0.0),
        cut_suggest::PROGRESS_FLOOR_SECONDS
    );
    // Braces inside strings are ignored: a caption containing `}` is not a closed segment.
    let text = "{ \"segments\": [ {\"caption\": \"a } brace\", \"end\": 7.0} ]";
    assert_eq!(
        cut_suggest::streamed(text, "segments"),
        Some((1, Some(7.0)))
    );
    assert_eq!(
        cut_suggest::streamed(
            "{\"segments\":[{\"start\":1,\"end\":9},{\"start\":12,\"end\":20",
            "segments"
        ),
        Some((1, Some(9.0)))
    );
    // A list asked for in chunks (S2b) counts the earlier chunks' kept segments first.
    call.after(2);
    let chunk = call.report("{\"segments\": [{\"start\": 30.0, \"end\": 36.0}");
    assert_eq!(chunk.line, cut_suggest::progress(3, 36.0, 60.0));
}
