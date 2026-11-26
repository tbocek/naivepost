// F4.2: the narration call's own rules at the logic layer: progress is one step per closed clip; the answer may be
// the `{"entries":[..]}` document or a plain list, an unreadable one refused; the fit gate names which clip's lines
// will not fit (§12 #23). Then the wire: the call dials the address the Settings hold.

use crate::common::seg;
use naivepost::cut::Seg;
use naivepost::narrate_ask::unfitted_clips;
use naivepost::narrate_call::drive;
use naivepost::narrate_pass as pass;
use naivepost::narrate_run::Written;

/// Two clips, each 10 s of footage: enough for "N/M" to be unambiguous and for one line to overrun.
fn two_clips() -> Vec<Seg> {
    vec![seg(0.0, 10.0), seg(10.0, 20.0)]
}

/// One entry in the shape §F4.2 asks the model for: its own bounds echoed back, plus the placement.
fn entry(start: f64, end: f64, at: f64, text: &str) -> String {
    format!(
        "{{\"start\":{start},\"end\":{end},\"at\":{at},\"text\":\"{text}\",\"emotion\":\"calm\"}}"
    )
}

fn document(entries: &[String]) -> String {
    format!("{{\"entries\":[{}]}}", entries.join(","))
}

fn plain_list(entries: &[String]) -> String {
    format!("[{}]", entries.join(","))
}

const SHORT_LINE: &str = "Proof of stake changed the whole cost.";
/// ~28 s of speech: no remedy in the ladder absorbs it (grow to 14 s, slide to 13.7 s, ×1.25 still 22.4 s).
const TOO_LONG_LINE: &str = "And that is why every single person who ever tried to explain the whole history of consensus mechanisms to a room full of newcomers ended up writing another thousand words about it, which nobody read, and then they wrote a second thousand about why the first thousand went unread, and a third about the argument those two started online, which outlasted the upgrade itself.";

/// Everything fits: the gate is not what these first two checks are about.
fn everything_fits(_: &[Written]) -> Vec<u32> {
    Vec::new()
}

#[test]
fn f4_2_progress_reports_one_step_per_closed_clip() {
    let clips = two_clips();
    let answer = document(&[
        entry(0.0, 10.0, 1.0, SHORT_LINE),
        // Clip 2 answered with an empty line: silence is an ANSWER the writer gave, not a gap.
        entry(10.0, 20.0, 0.0, ""),
    ]);
    let mut steps: Vec<(u32, u32)> = Vec::new();
    let got = drive(
        &clips,
        |_, _| Ok(answer.clone()),
        |written, total| steps.push((written, total)),
        &everything_fits,
        |_| {},
    );
    got.expect("both clips were answered");
    // Only (2,2) would mean one jump at the end, which §F4.2 forbids.
    assert_eq!(
        steps,
        vec![(1, 2), (2, 2)],
        "one step per closed clip, in order"
    );
    assert_eq!(naivepost::narrate_run::writing(1, 2), "writing 1/2 clips");
    assert_eq!(naivepost::narrate_run::writing(2, 2), "writing 2/2 clips");
}

#[test]
fn f4_2_a_plain_json_answer_is_accepted_as_well_as_the_entries_document() {
    let clips = two_clips();
    let entries = [
        entry(0.0, 10.0, 1.0, SHORT_LINE),
        entry(10.0, 20.0, 0.0, ""),
    ];
    let wrapped = document(&entries);
    let plain = plain_list(&entries);
    let from_document = drive(
        &clips,
        |_, _| Ok(wrapped.clone()),
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect("the wrapper document parses");
    let from_list = drive(
        &clips,
        |_, _| Ok(plain.clone()),
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect("a plain JSON list is the same answer");
    assert_eq!(
        from_document, from_list,
        "both shapes describe one answer and must land identically"
    );
    // What was stored is the CLIP's own bounds and the echoed placement, with the silence kept.
    assert_eq!(from_list.len(), 2);
    assert_eq!((from_list[0].start, from_list[0].end), (0.0, 10.0));
    assert_eq!(from_list[0].at, 1.0);
    assert!(
        from_list[1].text.is_empty(),
        "clip 2's silence survives the parse"
    );

    // An unreadable answer costs an attempt and SAYS so; it is never mistaken for "nothing to write".
    let mut rejected: Vec<String> = Vec::new();
    let junk = "I'm sorry, but I can't write narration for this clip.".to_string();
    let refused = drive(
        &clips,
        |_, _| Ok(junk.clone()),
        |_, _| {},
        &everything_fits,
        |_| {},
    )
    .expect_err("prose is not an entries document");
    assert!(
        refused.contains("could not be read") || refused.contains("expected a list of entries"),
        "the refusal names the shape problem: {refused}"
    );
    drive(
        &clips,
        |_, _| Ok(junk.clone()),
        |_, _| {},
        &everything_fits,
        |line| rejected.push(line.to_string()),
    )
    .expect_err("same answer, this time watching the log");
    assert_eq!(
        rejected
            .iter()
            .filter(|l| l.contains("narration attempt"))
            .count(),
        pass::attempts() as usize,
        "each rejected attempt is logged with its number: {rejected:?}"
    );
}

#[test]
fn f4_2_the_fit_gate_names_the_clip_whose_lines_will_not_fit() {
    let clips = two_clips();
    let written = |text: &str| {
        vec![
            Written {
                start: 0.0,
                end: 10.0,
                at: 1.0,
                text: SHORT_LINE.into(),
                emotion: "calm".into(),
            },
            Written {
                start: 10.0,
                end: 20.0,
                at: 0.0,
                text: text.into(),
                emotion: "calm".into(),
            },
        ]
    };
    assert_eq!(
        unfitted_clips(&clips, &[], &written(SHORT_LINE)),
        Vec::<u32>::new(),
        "a line that fits is not named"
    );
    assert_eq!(
        unfitted_clips(&clips, &[], &written(TOO_LONG_LINE)),
        vec![2u32],
        "the gate names the clip whose lines overrun it"
    );
    // The refusal names the clip, phrased as the fix (§12 #23: rewrite shorter).
    let answer = document(&[
        entry(0.0, 10.0, 1.0, SHORT_LINE),
        entry(10.0, 20.0, 0.0, TOO_LONG_LINE),
    ]);
    let refused = drive(
        &clips,
        |_, _| Ok(answer.clone()),
        |_, _| {},
        |lines| unfitted_clips(&clips, &[], lines),
        |_| {},
    )
    .expect_err("an overrunning line is refused, not accepted");
    assert!(
        refused.contains("clip(s) 2") && refused.contains("will not fit"),
        "the refusal names the clip and the remedy: {refused}"
    );
    // Same call, same gate, short line: accepted. The gate is the only thing that differed.
    let fine = document(&[
        entry(0.0, 10.0, 1.0, SHORT_LINE),
        entry(10.0, 20.0, 0.0, SHORT_LINE),
    ]);
    let fine_answer = fine;
    drive(
        &clips,
        |_, _| Ok(fine_answer.clone()),
        |_, _| {},
        |lines| unfitted_clips(&clips, &[], lines),
        |_| {},
    )
    .expect("a fitting answer passes the same gate");
}

// The wire, headless: `narrate_live::ask_round` re-reads `llm.conf` per request (§02-services#1), and the reply
// comes back over a socket. `XDG_CONFIG_HOME` is process-wide, so one scenario per binary, writing nothing outside
// its root (sibling binaries point `$HOME/.config` at their own fakes).

static WIRE_SCENARIOS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A conf addressed at the fake writer, saved through the env the program resolves; returns its config folder.
fn point_the_settings_at(fake_url: &str) -> std::path::PathBuf {
    if WIRE_SCENARIOS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
        panic!("two live scenarios in one binary: the process-wide env races");
    }
    let root = std::env::temp_dir().join(format!("np-f42-wire-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    unsafe { std::env::set_var("XDG_CONFIG_HOME", &root) };
    let paths = naivepost::settings::Paths {
        config_dir: root.join("naivepost"),
        data_dir: root.join("data"),
    };
    // Field writes on `Conf::default()`: `parse` keeps what it sees last, so a literal could leave `LLM_SERVER` empty.
    let mut conf = naivepost::settings::Conf::default();
    conf.server = fake_url.to_string();
    conf.model = "f42-wire-model".to_string();
    naivepost::settings::save(&paths, &conf).expect("settings written under the temp root");
    assert!(
        naivepost::settings::from_environment()
            .and_then(|p| naivepost::settings::read(&p).ok())
            .is_some_and(|read| read.server == fake_url),
        "the address the program reads must be the fake's, not the compiled-in default"
    );
    root
}

#[test]
fn f4_2_the_writer_really_dials_the_configured_address() {
    let answer = entries_answer(&[
        (0.0, 10.0, 1.0, SHORT_LINE, "calm"),
        (10.0, 20.0, 0.0, "", ""),
    ]);
    let llm = crate::common::Fake::start(vec![answer]);
    let _root = point_the_settings_at(&llm.url());
    let session = _root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    let tree = naivepost::layout::Tree::new(&session).expect("a .naivepost folder is a project");
    naivepost::cut::save(
        &naivepost::cut::Cut {
            segs: two_clips(),
            ..Default::default()
        },
        &tree,
    )
    .expect("cut.json written");
    tree.write_file(
        std::path::Path::new("prepare/transcript/session.tsv"),
        b"1.0\t3.0\tlecture.mkv\tAnn\tThe chain moved to proof of stake.\n",
    )
    .expect("session.tsv written");
    let project = naivepost::project::Project {
        context: "A lecture about Ethereum.".to_string(),
        ..Default::default()
    };

    let request = naivepost::narrate_call::request_for_clips(
        &tree,
        &project,
        &naivepost::narrate_data::read_voice(&tree),
        "",
        "",
        &two_clips(),
    );
    let round = naivepost::narrate_live::ask_round(
        &tree,
        &request,
        &two_clips(),
        &[],
        "",
        1,
        true,
        &|| false,
    );
    let round = match round {
        Ok(round) => round,
        Err(why) => panic!("the live call should have dialled the fake; it said: {why}"),
    };
    assert_eq!(
        round.requests, 2,
        "the content answer is followed by the finish nudge round"
    );
    // What arrived, from the server's side: a chat-completion body, not a probe.
    let seen = llm.next_seen().body;
    assert!(
        seen.contains("messages"),
        "the chat body went out: {:.200}",
        seen
    );
    assert!(
        seen.contains("f42-wire-model"),
        "the model from the Settings file rode with the request"
    );
    let parsed = naivepost::narrate_reply::entries_of(&round.answer)
        .expect("the answer off the socket reads as narration entries");
    assert_eq!(
        parsed.len(),
        2,
        "one line and one silence, both clips answered"
    );
    assert_eq!(parsed[0].text, SHORT_LINE);
    assert!(
        parsed[1].text.is_empty(),
        "clip 2's silence survives the wire"
    );
}

fn entries_answer(entries: &[(f64, f64, f64, &str, &str)]) -> String {
    let list: Vec<serde_json::Value> = entries
        .iter()
        .map(|(start, end, at, text, emotion)| {
            serde_json::json!({ "start": start, "end": end, "at": at, "text": text, "emotion": emotion })
        })
        .collect();
    let document = serde_json::json!({ "entries": list }).to_string();
    serde_json::json!({ "choices": [ { "message": { "content": document } } ] }).to_string()
}
