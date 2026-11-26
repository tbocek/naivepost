//! F1.4 ASR in chunks (spec/04-prepare.md): how many requests a recording becomes, where their edges land, what
//! each was asked with and which files end up on disk.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::asr::{self, Answer, Silence};
use naivepost::layout::Tree;
use naivepost::requests;
use naivepost::transcribe::seconds;

const SOURCE: &str = "mic.wav";

/// A project folder with the one file this flow reads; the caller probes its length, so its contents do not matter.
fn project(tag: &str) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("talk.naivepost");
    fs::create_dir_all(&dir).unwrap();
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    fs::create_dir_all(tree.input_dir(SOURCE)).unwrap();
    fs::write(tree.voice16k_wav(SOURCE), b"pcm").unwrap();
    (root, tree)
}

/// The audio box: every chunk asked for is recorded, and the first `fail` answers are "no room".
#[derive(Clone)]
struct Box_ {
    asked: Arc<Mutex<Vec<String>>>,
    fail_first: usize,
    text: fn(usize) -> String,
    words: bool,
}

impl Box_ {
    fn new(fail_first: usize) -> Self {
        Self {
            asked: Arc::new(Mutex::new(Vec::new())),
            fail_first,
            text: |index| format!("chunk {index}"),
            words: true,
        }
    }

    fn silent() -> Self {
        Self {
            text: |_| String::new(),
            words: false,
            fail_first: 0,
            asked: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    fn ask(&mut self, file: &str) -> Result<Answer, String> {
        let index = {
            let mut asked = self.asked.lock().unwrap();
            asked.push(file.to_string());
            asked.len() - 1
        };
        if index < self.fail_first {
            return Err("CUDA out of memory".into());
        }
        let words = if self.words {
            vec![naivepost::requests::Word {
                word: "word".into(),
                start_sample: 8_000,
                end_sample: 14_400,
            }]
        } else {
            vec![]
        };
        Ok(Answer {
            text: (self.text)(index),
            words,
        })
    }
}

#[test]
fn f1_4_s1_the_limit_is_sixty_seconds_for_qwen3_and_three_hundred_otherwise() {
    assert_eq!(asr::chunk_limit("qwen3-asr"), 60.0);
    assert_eq!(asr::chunk_limit("Qwen3-ASR-1.7B").min(60.0), 60.0);
    assert_eq!(asr::chunk_limit("nemotron-asr"), 300.0);
    // An unknown family gets the general ceiling: guessing qwen3 would shorten every request for nothing.
    assert_eq!(asr::chunk_limit(""), 300.0);
    assert_eq!(asr::chunk_limit("whisper-large"), 300.0);

    assert!(asr::fits(300.0, 300.0));
    assert!(!asr::fits(300.1, 300.0));
}

#[test]
fn f1_4_s1_out_of_memory_halves_the_limit_and_never_goes_under_twenty_seconds() {
    let halved = asr::halve("mic.wav", 300.0);
    assert_eq!(halved.limit, 150.0);
    let log = halved.log.expect("the halving is said out loud");
    // A plain line: a smaller piece is a recovery, not an error (§03 §1, red is for errors only).
    assert!(log.starts_with(">>> [mic.wav] ASR:"), "{log}");
    assert!(log.contains("no room"), "{log}");
    assert!(log.contains("trying 150 s at a time"), "{log}");

    let halved = asr::halve("mic.wav", 30.0);
    assert_eq!(halved.limit, 20.0);
    assert!(halved.log.is_some());
    let halved = asr::halve("mic.wav", 20.0);
    assert_eq!(halved.limit, 20.0);
    assert_eq!(halved.log, None, "the retry loop ends here");

    assert!(asr::retryable("CUDA out of memory"));
    assert!(asr::retryable("no room for 300 s"));
    assert!(asr::retryable("OOM killed"));
    assert!(!asr::retryable("model not loaded"));

    // The loop: two "no room" answers, then an ordinary one at the smaller ceiling.
    let (_root, tree) = project("s1-halve");
    let mut agent = Box_::new(2);
    let outcome = asr::run(&tree, SOURCE, 640.0, "nemotron-asr", "en", &[], |file| {
        agent.ask(file)
    })
    .expect("the third try had room");
    assert_eq!(outcome.logs.len(), 2, "{:?}", outcome.logs);
    assert!(
        outcome.logs[0].contains("trying 150 s"),
        "{:?}",
        outcome.logs
    );
    assert!(
        outcome.logs[1].contains("trying 75 s"),
        "{:?}",
        outcome.logs
    );
    let calls = agent.calls();
    assert_eq!(calls.len(), 15, "{calls:?}");

    // A refusal halving cannot help is a refusal, and it reaches the caller.
    let (_root, tree) = project("s1-refused");
    let err = asr::run(&tree, SOURCE, 60.0, "nemotron-asr", "en", &[], |_| {
        Err("model not loaded".to_string())
    })
    .expect_err("nothing to retry");
    assert_eq!(err, "model not loaded");
}

#[test]
fn f1_4_s2_a_file_that_fits_is_one_request() {
    let (_root, tree) = project("s2-one");
    let mut agent = Box_::new(0);
    asr::run(&tree, SOURCE, 40.0, "nemotron-asr", "en", &[], |file| {
        agent.ask(file)
    })
    .expect("one request");

    assert_eq!(agent.calls(), vec!["c00.wav".to_string()]);
    let chunks = requests::read_chunks(&tree, SOURCE).unwrap();
    assert_eq!(chunks.len(), 1);
    assert_eq!((chunks[0].s, chunks[0].e), (0.0, 40.0));

    // Just over the ceiling is two even pieces, not a full one and a runt.
    let (_root, tree) = project("s2-two");
    let mut agent = Box_::new(0);
    asr::run(&tree, SOURCE, 360.0, "nemotron-asr", "en", &[], |file| {
        agent.ask(file)
    })
    .expect("two requests");
    assert_eq!(
        agent.calls(),
        vec!["c00.wav".to_string(), "c01.wav".to_string()]
    );
    let edges: Vec<f64> = requests::read_chunks(&tree, SOURCE)
        .unwrap()
        .iter()
        .flat_map(|c| [c.s, c.e])
        .collect();
    assert_eq!(edges.len(), 4);
    assert_eq!(edges[0], 0.0);
    assert_eq!(*edges.last().unwrap(), 360.0);

    assert!(
        !tree.asr_scratch(SOURCE).exists(),
        "kept: {:?}",
        tree.asr_scratch(SOURCE)
    );
}

/// S2: even pieces cut at silence midpoints, each cut's reach paid for out of the piece so none passes the ceiling.
#[test]
fn f1_4_s2_pieces_are_even_and_cut_at_silence_midpoints() {
    let limit = 300.0;
    let edges = asr::cut_points(640.0, &[], limit, 20.0);
    assert_eq!(edges.len(), 4, "three pieces: {edges:?}");
    assert_eq!(edges[0], 0.0);
    assert_eq!(*edges.last().unwrap(), 640.0);
    for pair in edges.windows(2) {
        assert!(pair[1] > pair[0], "no empty piece: {edges:?}");
        assert!(
            pair[1] - pair[0] <= limit + 1e-9,
            "over the ceiling: {edges:?}"
        );
    }
    let spread = edges
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .collect::<Vec<_>>();
    assert!(
        spread.iter().all(|piece| (*piece - spread[0]).abs() < 1e-9),
        "{spread:?}"
    );

    // A silence midpoint near a cut is where the cut goes; one further than the reach is not considered.
    let silence = Silence {
        start: 200.0,
        end: 210.0,
    };
    let edges = asr::cut_points(640.0, &[silence], limit, 20.0);
    assert_eq!(edges[1], 205.0, "the midpoint, not the clock: {edges:?}");
    let far = Silence {
        start: 145.0,
        end: 155.0,
    };
    let edges = asr::cut_points(640.0, &[far], limit, 20.0);
    assert!(
        (edges[1] - 213.333_333).abs() < 0.01,
        "the nominal edge: {edges:?}"
    );

    // The reach is capped at a sixth of the ceiling: 20 s against 60 s would have made 19 s pieces.
    let edges = asr::cut_points(200.0, &[], 60.0, 20.0);
    let step = edges[1] - edges[0];
    assert!((step - 40.0).abs() < 1e-9, "five even pieces: {edges:?}");
    // A silence 12 s from the nominal cut is outside that 10 s reach and so is ignored.
    let out_of_reach = Silence {
        start: 26.0,
        end: 28.0,
    };
    let with_silence = asr::cut_points(200.0, &[out_of_reach], 60.0, 20.0);
    assert_eq!(
        with_silence, edges,
        "the reach was trimmed to 10 s: {with_silence:?}"
    );

    // Within the 20 s seek a silence 12 s off is taken; 25 s off is not considered.
    let near = Silence {
        start: 200.0,
        end: 202.0,
    };
    let edges = asr::cut_points(640.0, &[near], limit, 20.0);
    assert_eq!(edges[1], 201.0, "{edges:?}");
    let pieces: Vec<f64> = edges.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(pieces.iter().all(|piece| *piece <= limit), "{pieces:?}");

    assert_eq!(asr::cut_points(40.0, &[], limit, 20.0), vec![0.0, 40.0]);
}

#[test]
fn f1_4_s3_each_chunk_says_which_one_it_is_and_is_seeked_before_the_input() {
    assert_eq!(asr::progress(0, 3), "recognising speech 1/3");
    assert_eq!(asr::progress(2, 3), "recognising speech 3/3");

    let (_root, tree) = project("s3-progress");
    let mut agent = Box_::new(0);
    let outcome = asr::run(&tree, SOURCE, 640.0, "nemotron-asr", "en", &[], |file| {
        agent.ask(file)
    })
    .expect("three requests");
    assert_eq!(
        outcome.steps,
        vec![
            "recognising speech 1/3".to_string(),
            "recognising speech 2/3".to_string(),
            "recognising speech 3/3".to_string()
        ]
    );

    // `-ss` before `-i`: on the pcm this stage wrote, that seek is exact rather than a keyframe away.
    let plan = asr::cut_plan(213.0, 426.0);
    assert_eq!(plan, vec!["-ss", "213", "-t", "213"]);
    assert_eq!(plan[0], "-ss", "the seek leads");
    assert!(
        !plan.contains(&"-i".to_string()),
        "the caller appends its own input"
    );

    let body = asr::body("c01.wav", "de");
    assert_eq!(body["audio"], "c01.wav");
    assert_eq!(body["language"], "de");

    assert!(
        !tree.asr_scratch(SOURCE).exists(),
        "kept: {:?}",
        tree.asr_scratch(SOURCE)
    );
}

#[test]
fn f1_4_s4_words_are_shifted_by_their_chunks_start() {
    let words = vec![naivepost::requests::Word {
        word: "word".into(),
        start_sample: 8_000,
        end_sample: 14_400,
    }];

    let shifted = asr::shift(&words, 213 * 16_000);
    assert_eq!(seconds(shifted[0].start_sample), 213.5);
    assert_eq!(seconds(shifted[0].end_sample), 213.9);

    let (_root, tree) = project("s4-shift");
    let mut agent = Box_::new(0);
    let outcome = asr::run(&tree, SOURCE, 640.0, "nemotron-asr", "en", &[], |file| {
        agent.ask(file)
    })
    .expect("three requests");
    assert_eq!(outcome.words.len(), 3);
    assert_eq!(seconds(outcome.words[0].start_sample), 0.5);
    let second = seconds(outcome.words[1].start_sample);
    assert!((second - 213.833_333).abs() < 0.01, "{second}");
    assert!(outcome.words[1].start_sample > outcome.words[0].start_sample);

    // The join is one space: the seam is already the worst text in the file.
    assert_eq!(outcome.text, "chunk 0 chunk 1 chunk 2");
    let (text, _) = asr::stitch(&[]);
    assert_eq!(text, "");
}

/// S4: three files, `words.json` last: it is the marker, and nothing may exist after it that it does not stand for.
#[test]
fn f1_4_s4_the_three_files_and_the_order_they_appear_in() {
    let (_root, tree) = project("s4-files");
    let mut agent = Box_::new(0);
    let outcome = asr::run(&tree, SOURCE, 360.0, "nemotron-asr", "en", &[], |file| {
        agent.ask(file)
    })
    .expect("two requests");

    assert_eq!(
        fs::read_to_string(tree.transcript_txt(SOURCE)).unwrap(),
        "chunk 0 chunk 1\n"
    );

    let chunks = requests::read_chunks(&tree, SOURCE).unwrap();
    assert_eq!(chunks.len(), 2);
    assert_eq!(
        (chunks[0].s, chunks[0].e, chunks[0].text.as_str()),
        (0.0, 180.0, "chunk 0")
    );
    assert_eq!(chunks[1].s, 180.0);
    assert_eq!(chunks[1].e, 360.0);

    let saved = requests::read_words(&tree, SOURCE)
        .unwrap()
        .expect("the marker exists");
    assert_eq!(saved.text, outcome.text);
    assert_eq!(saved.words.len(), 2);
    assert_eq!(seconds(saved.words[1].start_sample), 180.5);

    // With `words.json` (the marker) deleted, the box is asked again.
    fs::remove_file(tree.words_json(SOURCE)).unwrap();
    assert!(
        tree.asrchunks_json(SOURCE).exists(),
        "the record of the requests stays"
    );
    let mut agent = Box_::new(0);
    asr::run(&tree, SOURCE, 360.0, "nemotron-asr", "en", &[], |file| {
        agent.ask(file)
    })
    .expect("asked again without its marker");
    assert_eq!(agent.calls().len(), 2);

    // A failed pass keeps `asr/cNN.wav` and its plan, to compare a chunk with its answer without asking again.
    let (_root, tree) = project("s4-kept");
    let mut agent = Box_::new(0);
    let err = asr::run(&tree, SOURCE, 640.0, "nemotron-asr", "en", &[], |file| {
        let answer = agent.ask(file)?;
        if answer.text == "chunk 1" {
            return Err("the server hung up".into());
        }
        Ok(answer)
    })
    .expect_err("a refusal is a refusal");
    assert_eq!(err, "the server hung up");
    let scratch = tree.asr_scratch(SOURCE);
    let kept: Vec<String> = fs::read_dir(&scratch)
        .expect("the scratch is kept on failure")
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .collect();
    assert!(kept.contains(&"c00.wav.plan".to_string()), "{kept:?}");
    let plan = fs::read_to_string(scratch.join("c00.wav.plan")).unwrap();
    assert!(plan.starts_with("-ss 0 -t "), "{plan}");
    assert!(plan.contains("\"language\":\"en\""), "{plan}");
}

/// S4: nothing heard is a real answer, not an error (a screen capture with no microphone).
#[test]
fn f1_4_s4_no_speech_at_all_is_a_real_answer() {
    let (_root, tree) = project("s4-empty");
    let mut agent = Box_::silent();
    let outcome = asr::run(&tree, SOURCE, 60.0, "nemotron-asr", "en", &[], |file| {
        agent.ask(file)
    })
    .expect("silence is not a failure");

    assert_eq!(
        outcome.logs,
        vec![">>> [mic.wav] no speech found -- an empty transcript"]
    );
    assert_eq!(
        asr::no_speech_log(SOURCE),
        ">>> [mic.wav] no speech found -- an empty transcript"
    );
    assert_eq!(outcome.text, "");
    assert!(outcome.words.is_empty());

    // A lone newline: a zero-byte file would read as "not written yet".
    assert_eq!(
        fs::read_to_string(tree.transcript_txt(SOURCE)).unwrap(),
        "\n"
    );
    // No `words` array: a second way to say nothing was heard is a second way to be wrong.
    assert_eq!(
        fs::read_to_string(tree.words_json(SOURCE)).unwrap(),
        r#"{"text":""}"#
    );
    let chunks = requests::read_chunks(&tree, SOURCE).unwrap();
    assert_eq!(chunks.len(), 1);
    assert_eq!((chunks[0].s, chunks[0].e), (0.0, 60.0));
}

/// The audio server's own words for no memory: a step meeting them makes room and asks again rather than failing.
#[test]
fn f1_4_a_server_that_cannot_allocate_is_out_of_memory() {
    assert!(naivepost::asr::retryable(
        "answered 500 asking \"sortformer-diar\" to diarize: Failed to allocate Sortformer diar backend tensors"
    ));
    assert!(!naivepost::asr::retryable("answered 404: no such model"));
}
