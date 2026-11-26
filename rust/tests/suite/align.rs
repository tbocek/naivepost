//! F1.5 Forced alignment (spec/04-prepare.md): which models were asked, in what order, over which seconds and
//! with what text.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::align::{self, Span, MIN_PIECE, PAD, WINDOW};
use naivepost::asr::{self, Silence};
use naivepost::layout::Tree;
use naivepost::requests::{self, Chunk, Word};
use naivepost::services::AudioModel;
use naivepost::transcribe::seconds;

const SOURCE: &str = "mic.wav";
const URL: &str = "http://box:8000/v1";

/// A project folder with the one file this flow reads; the caller hands over duration and silences, as ▶ does.
fn project(tag: &str) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("talk.naivepost");
    fs::create_dir_all(&dir).unwrap();
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    fs::create_dir_all(tree.input_dir(SOURCE)).unwrap();
    (root, tree)
}

fn model(id: &str, task: &str) -> AudioModel {
    AudioModel {
        id: id.to_string(),
        family: String::new(),
        task: task.to_string(),
    }
}

/// One word of an answer, in the clip's own seconds.
fn word(text: &str, from: f64, to: f64) -> Value {
    json!({"word": text, "start": from, "end": to})
}

fn loud(duration: f64) -> Vec<Silence> {
    let _ = duration;
    Vec::new()
}

/// The audio box: every ask recorded as `(model, clip, text)`.
#[derive(Clone)]
struct Box_ {
    asked: Arc<Mutex<Vec<(String, String, String)>>>,
    /// Models that refuse this window; anything else answers with one word per second of clip.
    refuses: Vec<String>,
    /// Answers handed back verbatim, in the order the windows are asked.
    scripted: Vec<Value>,
    words: Value,
    /// S5: whether `words.aligned.json` existed at each ask.
    mid_run: Arc<Mutex<Vec<bool>>>,
    aligned_path: PathBuf,
}

impl Box_ {
    fn new(aligned_path: PathBuf) -> Self {
        Self {
            asked: Arc::new(Mutex::new(Vec::new())),
            refuses: Vec::new(),
            scripted: Vec::new(),
            words: json!({"words": [word("hello", 0.5, 1.0)]}),
            mid_run: Arc::new(Mutex::new(Vec::new())),
            aligned_path,
        }
    }

    fn refusing(mut self, models: &[&str], err: &str) -> Self {
        let _ = err;
        self.refuses = models.iter().map(|m| m.to_string()).collect();
        self
    }

    fn scripted(mut self, answers: Vec<Value>) -> Self {
        self.scripted = answers;
        self
    }

    fn always(mut self, answer: Value) -> Self {
        self.words = answer;
        self
    }

    fn calls(&self) -> Vec<(String, String, String)> {
        self.asked.lock().unwrap().clone()
    }

    /// The seconds each clip was cut at, read back out of its name (`w000650000.wav` → 650.0).
    fn clips(&self) -> Vec<f64> {
        self.calls()
            .iter()
            .map(|(_, clip, _)| clip[1..clip.len() - 4].parse::<f64>().unwrap() / 1000.0)
            .collect()
    }

    fn mid_run(&self) -> Vec<bool> {
        self.mid_run.lock().unwrap().clone()
    }

    fn ask(&mut self, model: &str, clip: &str, text: &str) -> Result<Value, String> {
        let index = {
            let mut asked = self.asked.lock().unwrap();
            asked.push((model.to_string(), clip.to_string(), text.to_string()));
            asked.len() - 1
        };
        self.mid_run
            .lock()
            .unwrap()
            .push(self.aligned_path.is_file());
        if self.refuses.iter().any(|refused| refused == model) {
            return Err("unsupported model family hint".into());
        }
        Ok(match self.scripted.get(index) {
            Some(answer) => answer.clone(),
            None if self.scripted.is_empty() => self.words.clone(),
            None => self.words.clone(),
        })
    }
}

#[test]
fn f1_5_s1_the_configured_id_is_the_whole_list_when_it_is_declared_for_align() {
    let models = [model("qwen3-aligner", "align"), model("whisper", "asr")];
    assert_eq!(
        align::aligners("qwen3-aligner", URL, &models).unwrap(),
        vec!["qwen3-aligner".to_string()]
    );
    // A model declared for another task is not an aligner.
    let models = [model("qwen3-aligner", "asr")];
    assert!(align::aligners("qwen3-aligner", URL, &models).is_err());
}

/// S1: a configured id not served for alignment is not replaced; the refusal names server and id, no other model.
#[test]
fn f1_5_s1_a_configured_id_that_is_not_served_skips_alignment_for_the_run() {
    let models = [model("mms-aligner", "align"), model("whisper", "asr")];
    let err = align::aligners("qwen3-aligner", URL, &models).unwrap_err();
    assert_eq!(
        err,
        format!("!!! align: {URL} does not serve \"qwen3-aligner\" for alignment -- cut points come off the waveform")
    );
    assert!(!err.contains("mms-aligner"), "{err}");

    let (_root, tree) = project("s1-skipped");
    let mut agent = Box_::new(tree.words_aligned_json(SOURCE));
    // `aligners` came back Err, so the run skips: one log line, nothing asked, no marker left.
    let outcome = align::run(
        &tree,
        SOURCE,
        60.0,
        "en",
        &loud(60.0),
        &[],
        &[],
        "one two three",
        &[],
        |model, clip, text| agent.ask(model, clip, text),
    )
    .expect("no aligner is a working setup");
    assert!(outcome.skipped);
    assert!(outcome.logs.is_empty(), "{:?}", outcome.logs);
    assert!(agent.calls().is_empty());
    assert!(!tree.words_aligned_json(SOURCE).exists());
}

/// S1: with an empty box every model declared for `align` is tried, the preferred one first (not by name order).
#[test]
fn f1_5_s1_an_empty_box_offers_every_align_model_preferencing_qwen3() {
    let models = [
        model("aaa-aligner", "align"),
        model("qwen3-aligner", "align"),
        model("mms-aligner", "align"),
        model("whisper", "asr"),
        model("bs-roformer", "sep"),
    ];
    assert_eq!(
        align::aligners("", URL, &models).unwrap(),
        vec![
            "qwen3-aligner".to_string(),
            "aaa-aligner".to_string(),
            "mms-aligner".to_string()
        ]
    );
    assert!(align::aligners("", URL, &[model("whisper", "asr")])
        .unwrap()
        .is_empty());
}

#[test]
fn f1_5_s1_the_first_to_answer_serves_the_rest_of_the_run() {
    let (_root, tree) = project("s1-picker");
    let mut agent = Box_::new(tree.words_aligned_json(SOURCE))
        .refusing(&["mms-aligner"], "unsupported model family hint");
    let all = vec!["mms-aligner".to_string(), "qwen3-aligner".to_string()];
    // Two windows 60 s apart: neither is over the limit.
    let chunks = vec![
        Chunk {
            s: 0.0,
            e: 60.0,
            text: "one two three".into(),
        },
        Chunk {
            s: 60.0,
            e: 120.0,
            text: "four five six".into(),
        },
    ];
    let outcome = align::run(
        &tree,
        SOURCE,
        120.0,
        "en",
        &loud(120.0),
        &chunks,
        &[],
        "one two three four five six",
        &all,
        |model, clip, text| agent.ask(model, clip, text),
    )
    .expect("the second aligner answered");

    let calls = agent.calls();
    // Three asks for two pieces: window one walked the list, window two asked only the aligner that answered.
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert_eq!(calls[0].0, "mms-aligner");
    assert!(
        calls[1..]
            .iter()
            .all(|(model, _, _)| model == "qwen3-aligner"),
        "{calls:?}"
    );
    let log = outcome
        .logs
        .iter()
        .find(|line| line.contains("answers where"))
        .expect("which aligner served the run is worth knowing");
    assert!(
        log.ends_with("-- using it for the rest of the run"),
        "{log}"
    );
    assert!(log.contains("mms-aligner"), "{log}");
    assert_eq!(outcome.model, "qwen3-aligner");
    assert!(outcome
        .logs
        .iter()
        .any(|line| line.contains("mms-aligner: unsupported model family hint")));
}

#[test]
fn f1_5_s2_pieces_are_the_asrs_own_chunks_when_the_word_counts_agree() {
    let chunks = vec![
        Chunk {
            s: 0.0,
            e: 60.0,
            text: "one two three".into(),
        },
        Chunk {
            s: 60.0,
            e: 120.0,
            text: "four five".into(),
        },
    ];
    let timed = |secs: &[f64]| -> Vec<Word> {
        secs.iter()
            .map(|at| Word {
                word: "word".into(),
                start_sample: (*at * 16_000.0) as u64,
                end_sample: (*at * 16_000.0) as u64 + 8_000,
            })
            .collect()
    };
    assert!(align::counts_agree(
        &chunks,
        &timed(&[1.0, 20.0, 40.0, 70.0, 100.0])
    ));
    // One word's time in the wrong chunk is enough.
    assert!(!align::counts_agree(
        &chunks,
        &timed(&[1.0, 20.0, 40.0, 59.0, 100.0])
    ));
    // So is a total that does not add up (no word times at all).
    assert!(!align::counts_agree(&chunks, &timed(&[])));
    assert!(!align::counts_agree(&[], &timed(&[1.0])));

    let agreed = timed(&[1.0, 20.0, 40.0, 70.0, 100.0]);
    assert_eq!(
        align::pieces(&chunks, &agreed, 120.0, &[], WINDOW),
        vec![(0.0, 60.0), (60.0, 120.0)]
    );
}

#[test]
fn f1_5_s2_otherwise_windows_are_cut_at_silences_and_text_shared_by_voiced_seconds() {
    let duration = 640.0;
    let silence = Silence {
        start: 200.0,
        end: 210.0,
    };
    let silences = [silence];
    let pieces = align::pieces(&[], &[], duration, &silences, WINDOW);
    assert_eq!(pieces[0].0, 0.0);
    assert_eq!(pieces.last().unwrap().1, duration);
    // The ASR's ceiling but the aligner's own 4 s reach (`P.eng.alignCutSeekSeconds`), not the chunker's 20 s.
    let asr_edges = asr::cut_points(duration, &silences, asr::CHUNK_QWEN, align::CUT_SEEK);
    for pair in asr_edges.windows(2) {
        assert!(
            pieces.contains(&(pair[0], pair[1])),
            "{pieces:?} vs {asr_edges:?}"
        );
    }
    for (from, to) in &pieces {
        assert!(to > from, "no empty piece: {pieces:?}");
        assert!(to - from <= WINDOW + 1e-9, "over the window: {pieces:?}");
    }
    // Step 640/13 = 49.23..: the silence midpoint 205.0 is 8.08 past the nearest want, outside the 4 s reach, so
    // every edge sits on its nominal multiple.
    let step = duration / 13.0;
    for piece in 1..13 {
        let want = step * piece as f64;
        assert!(
            pieces.iter().any(|(from, _)| (*from - want).abs() < 1e-9),
            "edge {piece} stayed at its nominal {want}: {pieces:?}"
        );
    }
    assert!(
        !pieces.iter().any(|(from, _)| (*from - 205.0).abs() < 1e-9),
        "the silence midpoint 205.0 is out of the align reach and was not slid onto: {pieces:?}"
    );

    // Each window's share is proportional to its sound, and together they are the whole transcript.
    let text = "a b c d e f g h i j k l";
    // Neither 60 s window overlaps the silence, so the shares are proportional to their lengths.
    let even = [(0.0, 60.0), (210.0, 270.0)];
    let skewed = [(0.0, 90.0), (210.0, 240.0)];
    let shared = align::share_text(&even, text, &[]);
    let uneven = align::share_text(&skewed, text, &[]);
    assert_eq!(shared[0].split_whitespace().count(), 6, "{shared:?}");
    assert!(
        uneven[0].split_whitespace().count() > shared[0].split_whitespace().count(),
        "the window with more speech in it gets more text: {shared:?} vs {uneven:?}"
    );
    for shares in [&shared, &uneven] {
        assert_eq!(shares.join(" "), text, "{shares:?}");
    }

    // A window with no sound is handed no words; where nothing has sound every word still goes somewhere.
    let over_silence = [(0.0, 60.0), (200.0, 210.0)];
    let placed = align::share_text(&over_silence, text, &silences);
    assert_eq!(placed[1], "", "{placed:?}");
    // Each share ends in this flow's own joiner, so concatenating shows nothing was lost or duplicated.
    assert_eq!(placed.concat(), text, "{placed:?}");
    let all_quiet = align::share_text(&[(0.0, 30.0), (200.0, 210.0)], text, &silences);
    assert_eq!(all_quiet.concat(), text, "{all_quiet:?}");
}

#[test]
fn f1_5_s3_a_window_is_trimmed_to_its_sound_plus_a_quarter_second() {
    let silences = [Silence {
        start: 10.0,
        end: 20.0,
    }];
    assert_eq!(align::voiced(&silences, 0.0, 30.0), 20.0);
    assert_eq!(align::voiced(&silences, 12.0, 15.0), 0.0);
    assert_eq!(align::voiced(&silences, 15.0, 30.0), 10.0);

    let window = align::trim((0.0, 30.0), &silences).expect("something has sound");
    // Sound runs 0..10 and 20..30: the pad reaches back from the sound, with no quiet before 0.
    assert_eq!(window, (0.0, 30.0));
    let inside = align::trim((9.5, 20.5), &silences).unwrap();
    // A tenth of a second of sound at each end: the pad reaches into the quiet, clipped by the window's edges.
    assert_eq!(inside, (9.5, 20.5));
    assert!((PAD - 0.25).abs() < 1e-12);
    assert_eq!(
        align::trim((10.0, 20.0), &silences),
        None,
        "all quiet asks nothing"
    );
}

#[test]
fn f1_5_s3_an_over_long_window_is_cut_at_the_quietest_moment_nearest_the_middle() {
    let span = Span {
        from: 0.0,
        to: 120.0,
        text: "a b c d e f g h".into(),
    };
    // One silence near the middle, one near an edge that is not a candidate.
    let silences = [
        Silence {
            start: 58.0,
            end: 62.0,
        },
        Silence {
            start: 2.0,
            end: 40.0,
        },
    ];
    let (left, right) = align::split_at(&span, &silences);
    let cut = left.to;
    assert!(
        cut > 30.0 && cut < 90.0,
        "inside the middle three quarters: {cut}"
    );
    assert!(
        (cut - 60.0).abs() < 1e-9,
        "the quietest moment nearest the middle: {cut}"
    );
    assert!(left.to - left.from < span.to - span.from);
    assert!(right.to - right.from < span.to - span.from);
    assert_eq!(format!("{} {}", left.text, right.text), span.text);

    // With no silence anywhere the middle is still a legal cut, so this never returns nothing.
    let (left, right) = align::split_at(&span, &[]);
    assert!((left.to - 60.0).abs() < 1e-9 && (right.from - 60.0).abs() < 1e-9);

    // Through the driver: one span over the limit becomes asks whose clips tile it.
    let (_root, tree) = project("s3-split");
    let mut agent = Box_::new(tree.words_aligned_json(SOURCE));
    align::run(
        &tree,
        SOURCE,
        100.0,
        "en",
        &[Silence { start: 48.0, end: 52.0 }],
        &[],
        &[],
        "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty",
        &["qwen3-aligner".to_string()],
        |model, clip, text| agent.ask(model, clip, text),
    )
    .expect("three windows");
    let clips = agent.clips();
    // ceil(100/(60-2·4)) = 2 pieces of 50; piece two's sound starts at 52 (the end of the 48-52 silence), padded
    // back by 0.25 to 51.75.
    assert_eq!(clips, vec![0.0, 51.75], "{clips:?}");
    assert_eq!(clips[0], 0.0);
    // A clip starts where its sound does: an edge reached back into the quiet by exactly PAD, except at 0.
    let silence = Silence {
        start: 48.0,
        end: 52.0,
    };
    // The edges `pieces` built with: the aligner's own reach.
    let edges = asr::cut_points(100.0, &[silence], WINDOW, align::CUT_SEEK);
    assert_eq!(edges.len(), 3, "{edges:?}");
    // Clip names carry milliseconds, so edges compare to three decimals.
    let as_ms = |edge: f64| (edge * 1000.0).round() / 1000.0;
    assert_eq!(clips.len(), edges.len() - 1, "{clips:?} vs {edges:?}");
    assert_eq!(
        clips[0],
        as_ms(edges[0]),
        "the first clip starts at the recording's start"
    );
    assert!(
        clips[1] > edges[1],
        "the second clip starts past its piece edge, where the sound resumes: {clips:?} vs {edges:?}"
    );

    // At or under the floor a window is sent as it stands: no split, so no recursion that never ends.
    let halved = align::halve(SOURCE, MIN_PIECE);
    assert_eq!(halved.window, MIN_PIECE);
    assert_eq!(halved.log, None, "the retry loop ends here");
    let halved = align::halve(SOURCE, 30.0);
    assert_eq!(halved.window, 15.0);
    assert!(halved
        .log
        .expect("said out loud")
        .contains("15 s at a time"));
}

#[test]
fn f1_5_s3_out_of_memory_halves_the_window_and_never_goes_under_fifteen_seconds() {
    OOM.lock().unwrap().clear();
    let (_root, tree) = project("s3-oom");
    // The 20 s clip is under the 100 s ceiling, so it went whole and halving is all that is left.
    let outcome = align::run(
        &tree,
        SOURCE,
        20.0,
        "en",
        &loud(20.0),
        &[],
        &[],
        "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen",
        &["qwen3-aligner".to_string()],
        |model, clip, _text| {
            let mut agent = OOM.lock().unwrap();
            agent.push((model.to_string(), clip.to_string()));
            if agent.len() == 1 {
                return Err("CUDA out of memory".into());
            }
            Ok(json!({"words": [word("hello", 0.5, 1.0)]}))
        },
    )
    .expect("the second try had room");

    let log = outcome
        .logs
        .iter()
        .find(|line| line.contains("no room"))
        .expect("that the machine is out of room is said out loud");
    assert!(log.contains(SOURCE), "{log}");
    assert!(
        log.contains("50 s at a time"),
        "half the 100 s ceiling: {log}"
    );
    // Both asks were for the same window: halving changes what a piece may be, not where it starts.
    let asks = OOM.lock().unwrap().clone();
    assert_eq!(asks.len(), 2, "{asks:?}");
    assert_eq!(asks[0].1, asks[1].1, "{asks:?}");

    // At the floor: 30 s splits into two 15 s halves, and the second half's "no room" reaches the caller.
    let (_root, tree) = project("s3-oom-floor");
    let mut tries = 0usize;
    let err = align::run(
        &tree,
        SOURCE,
        30.0,
        "en",
        &loud(30.0),
        &[],
        &[],
        "one two three",
        &["qwen3-aligner".to_string()],
        |_, _, _| {
            tries += 1;
            Err("CUDA out of memory".into())
        },
    )
    .expect_err("nothing left to halve");
    assert_eq!(err, "CUDA out of memory");
    assert!(
        tries >= 2,
        "{tries} asks: the floor is reached, not skipped"
    );
}

/// S5: `words.aligned.json` is written whole at the end, never per window (a partial file is F1.3's marker).
#[test]
fn f1_5_s5_the_aligned_words_are_written_whole_at_the_end() {
    let (_root, tree) = project("s5-once");
    // One answer per piece, each a word of its own, so their order is checkable.
    let answers = vec![
        json!({"words": [word("one", 0.5, 1.0)]}),
        json!({"words": [word("two", 40.5, 41.0)]}),
    ];
    let mut agent = Box_::new(tree.words_aligned_json(SOURCE)).scripted(answers);
    let outcome = align::run(
        &tree,
        SOURCE,
        100.0,
        "en",
        &loud(100.0),
        &[],
        &[],
        "one two three",
        &["qwen3-aligner".to_string()],
        |model, clip, text| agent.ask(model, clip, text),
    )
    .expect("three windows");

    // Every window was asked before the file existed (two 50 s pieces, no silences).
    let mid_run = agent.mid_run();
    assert_eq!(mid_run.len(), 2, "{mid_run:?}");
    assert!(
        mid_run.iter().all(|existed| !*existed),
        "the marker appeared mid-run: {mid_run:?}"
    );

    // One document, in order across piece boundaries, timed in the recording's own seconds.
    let saved = requests::read_aligned(&tree, SOURCE)
        .unwrap()
        .expect("written whole");
    let placed: Vec<&str> = saved.words.iter().map(|word| word.word.as_str()).collect();
    assert_eq!(
        placed,
        vec!["one", "two"],
        "every word of every piece, in piece order"
    );
    let starts: Vec<f64> = saved
        .words
        .iter()
        .map(|word| seconds(word.start_sample))
        .collect();
    assert_eq!(starts.len(), 2);
    for pair in starts.windows(2) {
        assert!(pair[1] > pair[0], "in order across the pieces: {starts:?}");
    }
    assert!((starts[0] - 0.5).abs() < 1e-9, "{starts:?}");
    assert_eq!(outcome.words.len(), 2);
}

#[test]
fn f1_5_s4_the_request_carries_audio_text_and_language_and_times_are_read_four_ways() {
    let body = align::body("w000033333.wav", "one two", "de");
    assert_eq!(body["audio"], "w000033333.wav");
    assert_eq!(body["text"], "one two");
    assert_eq!(body["language"], "de");

    // `-ss` before the caller's own `-i`, as in F1.4: on the pcm this stage wrote that seek is exact.
    let plan = align::clip_plan(33.333, 60.0);
    assert_eq!(plan[0], "-ss");
    assert!(
        !plan.contains(&"-i".to_string()),
        "the caller appends its own input: {plan:?}"
    );

    // Each of the five places a server puts its words is read.
    for (key, value) in [
        ("words", json!({"word": "hello", "start": 1.0, "end": 2.0})),
        (
            "alignment",
            json!({"word": "hello", "start": 1.0, "end": 2.0}),
        ),
        (
            "segments",
            json!({"word": "hello", "start": 1.0, "end": 2.0}),
        ),
    ] {
        let found = align::parse_words(&json!({key: [value]})).expect(key);
        assert_eq!(found.len(), 1, "{key}");
    }
    let nested = json!({"result": {"words": [word("hello", 1.0, 2.0)]}});
    assert_eq!(align::parse_words(&nested).unwrap().len(), 1);
    let nested_alignment = json!({"result": {"alignment": [word("hello", 1.0, 2.0)]}});
    assert_eq!(align::parse_words(&nested_alignment).unwrap().len(), 1);

    // The four ways a time is spelled, all landing on the same second.
    let read = |body: Value| align::parse_words(&body).expect("one word")[0].clone();
    let samples = json!({"words": [{"word": "a", "start_sample": 16_000, "end_sample": 32_000}]});
    assert_eq!(seconds(read(samples).start_sample), 1.0);
    let millis = json!({"words": [{"word": "a", "start_ms": 1000.0, "end_ms": 2000.0}]});
    assert_eq!(seconds(read(millis).start_sample), 1.0);
    let times = json!({"words": [{"word": "a", "start_time": 1.0, "end_time": 2.0}]});
    assert_eq!(seconds(read(times).start_sample), 1.0);
    let seconds_given = json!({"words": [{"word": "a", "start": 1.5, "end": 2.5}]});
    assert_eq!(seconds(read(seconds_given).start_sample), 1.5);
    // A bare number past a clip's length was samples that forgot to say so.
    let bare_samples = json!({"words": [{"word": "a", "start": 16_000.0, "end": 32_000.0}]});
    assert_eq!(seconds(read(bare_samples).start_sample), 1.0);

    // Words are stored lower-cased; case and punctuation come back from the transcript without any time moving.
    let dressed = json!({"words": [{"word": "Hello", "start": 1.0, "end": 2.0}]});
    let heard = align::parse_words(&dressed).unwrap();
    assert_eq!(heard[0].word, "hello");
    let restored = align::restore(&heard, "Hello, world");
    assert_eq!(restored[0].word, "Hello,");
    assert_eq!(restored[0].start_sample, heard[0].start_sample);
    assert_eq!(restored[0].end_sample, heard[0].end_sample);

    // An answer with no words is an error, logged with what did come back.
    let empty = json!({"text": "not what this expected"});
    let err = align::parse_words(&empty).unwrap_err();
    assert_eq!(err, "no words in the answer");
    let log = align::unreadable_log(&err, &empty.to_string());
    assert!(
        log.starts_with("!!! align: no words in the answer -- the answer began: "),
        "{log}"
    );
    assert!(log.contains("not what this expected"), "{log}");

    let (_root, tree) = project("s4-unreadable");
    let mut agent = Box_::new(tree.words_aligned_json(SOURCE)).always(empty);
    let outcome = align::run(
        &tree,
        SOURCE,
        20.0,
        "en",
        &loud(20.0),
        &[],
        &[],
        "one two",
        &["qwen3-aligner".to_string()],
        |model, clip, text| agent.ask(model, clip, text),
    )
    .expect_err("an answer with no words is a refusal");
    assert!(outcome.contains("no words in the answer"), "{outcome}");
}

#[test]
fn f1_5_s6_bare_voiced_seconds_are_warned_about_once() {
    // Ten bare seconds of four hours is rounding; of a twenty-second clip, the whole clip.
    assert!(
        !align::bare_warns(9.0, 10.0),
        "under ten seconds is rounding"
    );
    assert!(
        !align::bare_warns(9.9, 9.9),
        "and under ten seconds even at every second spoken"
    );
    assert!(
        !align::bare_warns(10.0, 200.0),
        "ten of two hundred is five percent"
    );
    assert!(
        align::bare_warns(16.0, 200.0),
        "eight percent and sixteen seconds"
    );
    assert!(align::bare_warns(10.0, 100.0));

    assert_eq!(
        align::bare_warning(12.0, 100.0),
        "!!! align: 12 s of the 100 s spoken has no word over it -- the times are wrong, and the cut will drop that footage"
    );

    let duration = 60.0;
    let gap = json!({"words": [
        word("one", 0.5, 2.0),
        word("two", 14.0, 20.0),
        word("three", 20.0, 26.0),
        word("four", 26.0, 32.0),
        word("five", 32.0, 38.0),
        word("six", 38.0, 44.0),
        word("seven", 44.0, 50.0),
        word("eight", 50.0, 56.0),
        word("nine", 56.0, 59.5)
    ]});
    let (_root, tree) = project("s6-bare");
    let mut agent = Box_::new(tree.words_aligned_json(SOURCE)).always(gap.clone());
    let outcome = align::run(
        &tree,
        SOURCE,
        duration,
        "en",
        &loud(duration),
        &[],
        &[],
        "one two three four five six seven eight nine",
        &["qwen3-aligner".to_string()],
        |model, clip, text| agent.ask(model, clip, text),
    )
    .expect("the words came back");
    let warning = outcome
        .logs
        .iter()
        .find(|line| line.contains("has no word over it"))
        .expect("twelve bare seconds of speech is the cut deleting them");
    assert!(warning.contains("the times are wrong"), "{warning}");

    let (_root, tree) = project("s6-covered");
    let mut agent = Box_::new(tree.words_aligned_json(SOURCE)).always(json!({"words": [
        word("one", 0.0, duration)
    ]}));
    let outcome = align::run(
        &tree,
        SOURCE,
        duration,
        "en",
        &loud(duration),
        &[],
        &[],
        "one",
        &["qwen3-aligner".to_string()],
        |model, clip, text| agent.ask(model, clip, text),
    )
    .expect("the word came back");
    assert!(
        !outcome
            .logs
            .iter()
            .any(|line| line.contains("has no word over it")),
        "{:?}",
        outcome.logs
    );
}

static OOM: std::sync::LazyLock<Mutex<Vec<(String, String)>>> =
    std::sync::LazyLock::new(|| Mutex::new(Vec::new()));

/// S3: a window over the limit holding a single word still splits: the word goes with the half that has more sound.
#[test]
fn f1_5_s3_a_long_window_with_one_word_splits_without_losing_it() {
    let span = Span {
        from: 0.0,
        to: 140.0,
        text: "word".into(),
    };
    let silences = vec![
        Silence {
            start: 60.0,
            end: 61.0,
        },
        Silence {
            start: 80.0,
            end: 140.0,
        },
    ];
    let (left, right) = align::split_at(&span, &silences);
    assert_eq!(
        (left.text.as_str(), right.text.as_str()),
        ("word", ""),
        "{left:?} {right:?}"
    );
}

/// S2: the ASR's chunks are the pieces whenever their texts make up the transcript, a timing-less ASR included.
#[test]
fn f1_5_s2_each_asr_chunk_is_aligned_with_its_own_text() {
    let chunks = vec![
        Chunk {
            s: 0.0,
            e: 40.0,
            text: "a b c d e f g h".into(),
        },
        Chunk {
            s: 40.0,
            e: 100.0,
            text: "i j".into(),
        },
    ];
    let own = align::own_pieces(&chunks, "a b c d e f g h i j")
        .expect("the texts make up the transcript");
    assert_eq!(
        own,
        vec![
            ((0.0, 40.0), "a b c d e f g h".to_string()),
            ((40.0, 100.0), "i j".to_string())
        ]
    );
    // A transcript that is not the chunks' text (edited since, or another source) falls back to the estimate.
    assert!(align::own_pieces(&chunks, "a b c d e f g h i").is_none());
    assert!(align::own_pieces(&[], "a").is_none());

    // Through the stage: each window asked with its own words (a voiced share would give the 60 s window most).
    let (_root, tree) = project("s2-own-text");
    let mut agent = Box_::new(tree.words_aligned_json(SOURCE));
    align::run(
        &tree,
        SOURCE,
        100.0,
        "en",
        &loud(100.0),
        &chunks,
        &[],
        "a b c d e f g h i j",
        &["qwen3-aligner".to_string()],
        |model, clip, text| agent.ask(model, clip, text),
    )
    .expect("aligned");
    let texts: Vec<String> = agent.calls().into_iter().map(|(_, _, text)| text).collect();
    assert_eq!(texts, ["a b c d e f g h", "i j"]);
}

#[test]
fn f1_5_s4_a_server_error_is_asked_once_more() {
    let chunks = vec![Chunk {
        s: 0.0,
        e: 30.0,
        text: "one two".into(),
    }];
    let fell_over = "the audio.cpp server at http://box:8765 answered 500 asking \"qwen3-aligner\" to align: \
        {\"error\":{\"message\":\"Qwen3 forced aligner produced negative timestamp id\",\"type\":\"server_error\"}}";
    assert!(align::transient(fell_over));
    assert!(
        !align::transient("out of memory"),
        "memory has its own way down"
    );

    for failures in [1usize, 2] {
        let (_root, tree) = project(&format!("s4-transient-{failures}"));
        let asked = std::cell::Cell::new(0usize);
        let outcome = align::run(
            &tree,
            SOURCE,
            30.0,
            "en",
            &loud(30.0),
            &chunks,
            &[],
            "one two",
            &["qwen3-aligner".to_string()],
            |_model, _clip, _text| {
                asked.set(asked.get() + 1);
                if asked.get() <= failures {
                    Err(fell_over.to_string())
                } else {
                    Ok(json!({"words": [word("one", 0.5, 0.9), word("two", 1.0, 1.4)]}))
                }
            },
        );
        assert_eq!(asked.get(), 2, "asked twice, never more");
        match failures {
            1 => {
                let outcome = outcome.expect("the second ask answered");
                assert_eq!(outcome.words.len(), 2);
                assert!(
                    outcome.logs.iter().any(|l| l.contains("asking once more")),
                    "{:?}",
                    outcome.logs
                );
            }
            _ => assert!(
                outcome.is_err(),
                "two failures in a row fail the window, as before"
            ),
        }
    }
}

/// S2: a piece the ASR heard nothing in is not asked about (an empty text fails the aligner and the recording).
#[test]
fn f1_5_s2_a_piece_with_no_text_is_not_asked_about() {
    let chunks = vec![
        Chunk {
            s: 0.0,
            e: 30.0,
            text: "".into(),
        },
        Chunk {
            s: 30.0,
            e: 60.0,
            text: "hello".into(),
        },
    ];
    let (_root, tree) = project("s2-empty-piece");
    let mut agent = Box_::new(tree.words_aligned_json(SOURCE));
    align::run(
        &tree,
        SOURCE,
        60.0,
        "en",
        &loud(60.0),
        &chunks,
        &[],
        "hello",
        &["qwen3-aligner".to_string()],
        |model, clip, text| agent.ask(model, clip, text),
    )
    .expect("aligned");
    let texts: Vec<String> = agent.calls().into_iter().map(|(_, _, text)| text).collect();
    assert_eq!(texts, ["hello"]);
}

/// S3: an aligner refusing a window too long for its model is answered like no room: halved, never re-asked whole.
#[test]
fn f1_5_s3_a_window_too_long_for_the_model_is_halved() {
    let refusal = "the audio.cpp server at http://box:8765 answered 500 asking \"qwen3-aligner\" to align: \
        {\"error\":{\"message\":\"Qwen3 ASR audio encoder token count exceeds max_source_positions\",\"type\":\"server_error\"}}";
    assert!(align::too_long(refusal));
    assert!(
        !align::transient(refusal),
        "asking the same window again would only be refused again"
    );
    let chunks = vec![Chunk {
        s: 0.0,
        e: 90.0,
        text: "one two three four".into(),
    }];
    let (_root, tree) = project("s3-too-long");
    let asked: std::cell::RefCell<Vec<String>> = Default::default();
    let outcome = align::run(
        &tree,
        SOURCE,
        90.0,
        "en",
        &loud(90.0),
        &chunks,
        &[],
        "one two three four",
        &["qwen3-aligner".to_string()],
        |_model, clip, _text| {
            asked.borrow_mut().push(clip.to_string());
            if asked.borrow().len() == 1 {
                return Err(refusal.to_string());
            }
            Ok(json!({"words": [word("one", 0.5, 1.0)]}))
        },
    )
    .expect("the halves fit");
    let asked = asked.into_inner();
    assert!(
        asked.len() >= 3,
        "the 90 s window, then its halves: {asked:?}"
    );
    assert!(
        outcome.logs.iter().any(|l| l.contains("no room")),
        "{:?}",
        outcome.logs
    );
}

#[test]
fn f1_5_s4_words_timed_past_the_clip_are_cut_to_it() {
    let w = |text: &str, from: f64, to: f64| Word {
        word: text.into(),
        start_sample: (from * 16000.0) as u64,
        end_sample: (to * 16000.0) as u64,
    };
    let end = (3.0 * 16000.0) as u64;
    let kept = align::within_clip(
        vec![w("ja", 1.0, 1.5), w("und", 2.8, 3.4), w("mann", 3.2, 3.6)],
        end,
    );
    assert_eq!(
        kept,
        vec![w("ja", 1.0, 1.5), w("und", 2.8, 3.0), w("mann", 3.0, 3.0)]
    );

    // Through the stage: the window is the whole 30 s chunk (no silences), so a word at 31 s is past it.
    let chunks = vec![Chunk {
        s: 0.0,
        e: 30.0,
        text: "one two".into(),
    }];
    let (_root, tree) = project("s4-past-the-clip");
    let outcome = align::run(
        &tree,
        SOURCE,
        30.0,
        "en",
        &loud(30.0),
        &chunks,
        &[],
        "one two",
        &["qwen3-aligner".to_string()],
        |_model, _clip, _text| {
            Ok(json!({"words": [word("one", 0.5, 0.9), word("two", 31.0, 31.4)]}))
        },
    )
    .expect("aligned");
    let words: Vec<(&str, f64)> = outcome
        .words
        .iter()
        .map(|w| (w.word.as_str(), seconds(w.start_sample)))
        .collect();
    assert_eq!(words, [("one", 0.5), ("two", 30.0)]);
}

/// S3: after a split, words the left answer times past its clip go to the front of the right piece's ask.
#[test]
fn f1_5_s3_words_past_a_split_piece_go_to_the_next_piece() {
    // One 150 s chunk: over the 100 s ceiling, split at the silence nearest the middle (74-76 s).
    let silences = vec![Silence {
        start: 74.0,
        end: 76.0,
    }];
    let text = "a b c d e f";
    let chunks = vec![Chunk {
        s: 0.0,
        e: 150.0,
        text: text.into(),
    }];
    let (_root, tree) = project("s3-carry");
    let asked: std::cell::RefCell<Vec<String>> = Default::default();
    let outcome = align::run(
        &tree, SOURCE, 150.0, "en", &silences, &chunks, &[], text,
        &["qwen3-aligner".to_string()],
        |_model, _clip, text| {
            asked.borrow_mut().push(text.to_string());
            let words: Vec<&str> = text.split_whitespace().collect();
            Ok(match asked.borrow().len() {
                // The left clip is 0-75 s (trimmed to 74.25): its last word was not heard in it.
                1 => json!({"words": words.iter().enumerate().map(|(i, w)| {
                    let at = if i + 1 == words.len() { 80.0 } else { 10.0 * (i as f64 + 1.0) };
                    word(w, at, at + 0.5)
                }).collect::<Vec<_>>()}),
                _ => json!({"words": words.iter().enumerate().map(|(i, w)| word(w, 1.0 + i as f64, 1.5 + i as f64)).collect::<Vec<_>>()}),
            })
        },
    )
    .expect("aligned");
    let asked = asked.into_inner();
    assert_eq!(asked.len(), 2, "{asked:?}");
    let left: Vec<&str> = asked[0].split_whitespace().collect();
    let carried = left.last().copied().unwrap();
    assert!(
        asked[1].starts_with(carried),
        "the unheard word went to the next piece: {asked:?}"
    );
    let names: Vec<&str> = outcome.words.iter().map(|w| w.word.as_str()).collect();
    assert_eq!(
        names,
        ["a", "b", "c", "d", "e", "f"],
        "every word once, in order"
    );
    assert!(
        outcome
            .words
            .windows(2)
            .all(|p| p[0].start_sample <= p[1].start_sample),
        "in order of time: {:?}",
        outcome.words
    );
}
