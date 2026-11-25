// F2.14 S1 and §2: ▶'s word gate and the one list of word kinds, with §5's two causes kept apart on disk: no
// `words.json` at all, and one whose aligner never answered. Real files through the app's own `requests` doors.

use naivepost::cut::{Cut, Seg};
use naivepost::cut_suggest_words::{self as words, WordState};
use naivepost::layout::Tree;
use naivepost::requests::{self, AlignedDoc, Word, WordsDoc};
use naivepost::timeline::Recording;

use crate::common;
use common::temp_dir;

struct Dir {
    root: std::path::PathBuf,
    tree: Tree,
}

impl Dir {
    fn fresh(name: &str) -> Self {
        let root = temp_dir(name);
        let dir = root.join(format!("f2_14_{name}.naivepost"));
        std::fs::create_dir_all(&dir).expect("create the fixture project");
        let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
        Self { root, tree }
    }

    fn tree(&self) -> &Tree {
        &self.tree
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// One word of a `words.json` / `words.aligned.json`, at the aligner's 16 kHz sample rate.
fn word(text: &str, start_s: f64) -> Word {
    Word {
        word: text.to_string(),
        start_sample: (start_s * 16000.0) as u64,
        end_sample: ((start_s + 0.3) * 16000.0) as u64,
    }
}

fn write_words(tree: &Tree, source: &str, spoken: &[(&str, f64)]) {
    let doc = WordsDoc {
        text: spoken
            .iter()
            .map(|(w, _)| *w)
            .collect::<Vec<&str>>()
            .join(" "),
        words: spoken.iter().map(|(w, t)| word(w, *t)).collect(),
    };
    requests::write_words(tree, source, &doc).expect("write words.json");
}

/// `false` stands for an aligner that did not answer.
fn write_aligned(tree: &Tree, source: &str, aligned: bool) {
    let doc = AlignedDoc {
        words: if aligned {
            vec![word("hello", 1.0)]
        } else {
            Vec::new()
        },
    };
    requests::write_aligned(tree, source, &doc).expect("write words.aligned.json");
}

/// A `words.json` that is not JSON: §5's "unreadable" cause.
fn write_unreadable_words(tree: &Tree, source: &str) {
    std::fs::create_dir_all(tree.input_dir(source)).expect("the input folder");
    std::fs::write(tree.words_json(source), "not json at all").expect("write an unreadable file");
}

fn cam_cut(cam: i32) -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 60.0,
            cam,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn recordings(cams: &[i32]) -> Vec<Recording> {
    cams.iter()
        .map(|cam| Recording {
            base: format!("cam{cam}"),
            start: 0.0,
            end: 120.0,
        })
        .collect()
}

#[test]
fn f2_14_s2_the_three_kinds_are_one_list_spelled_once() {
    // §2: the kinds exist once, as `Candidate`, with the weights §S3 quotes.
    use naivepost::cut_effect_decisions::{
        Candidate, WEIGHT_SILENCE, WEIGHT_VISUAL_CUT, WEIGHT_WORD_EDGE,
    };
    let kinds = [
        Candidate::SilenceMidpoint,
        Candidate::WordEdge,
        Candidate::VisualCut,
    ];
    // §S3's numbers: silence 0.8, word edge 0.9, a picture change where nobody talks 1.0.
    assert_eq!(
        Candidate::weight(Candidate::SilenceMidpoint),
        WEIGHT_SILENCE
    );
    assert_eq!(Candidate::weight(Candidate::WordEdge), WEIGHT_WORD_EDGE);
    assert_eq!(Candidate::weight(Candidate::VisualCut), WEIGHT_VISUAL_CUT);
    assert_eq!(
        kinds.map(|kind| kind.weight()),
        [0.8_f64, 0.9, 1.0],
        "§S3's weights, in §S3's order"
    );
    // At equal distance and direction the better kind wins.
    let score = |kind: Candidate| {
        naivepost::cut_effect_decisions::edge_score(kind, 10.0, 10.5, 5.0, false)
            .expect("inside the tolerance")
    };
    assert!(score(Candidate::VisualCut) > score(Candidate::WordEdge));
    assert!(score(Candidate::WordEdge) > score(Candidate::SilenceMidpoint));
}

#[test]
fn f2_14_s1_no_words_file_refuses_and_names_nothing_more() {
    // §1: no `words.json` on either camera: the plain refusal, nothing runs.
    let dir = Dir::fresh("missing");
    let tree = dir.tree();
    let cut = Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 10.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 10.0,
                e: 20.0,
                cam: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let recs = recordings(&[0, 1]);

    let states = words::read_word_states(tree, &cut, &recs)
        .expect("reading an empty project is not a failure");
    assert_eq!(states, vec![WordState::Missing, WordState::Missing]);
    assert_eq!(words::gate(&states), words::Words::Needed);
    assert_eq!(words::reason_for(&states), None);
    assert_eq!(
        words::press_answer(&Ok(states)),
        (false, words::WORDS_NEEDED.to_string())
    );
}

#[test]
fn f2_14_s5_words_present_but_never_aligned_refuses_naming_the_cause() {
    // §5: an aligner that did not answer is a different cause from no file, and the sentence says which.
    let states = vec![WordState::NotAligned];
    assert_eq!(
        words::reason_for(&states),
        Some("1 of 1 recording(s) have words we cannot use: not aligned".to_string())
    );
    let (may_run, said) = words::press_answer(&Ok(states));
    assert!(!may_run);
    assert!(said.starts_with(words::WORDS_NEEDED), "{said}");
    assert!(said.contains("not aligned"), "{said}");
    assert!(!said.contains("no words.json"), "{said}");
}

#[test]
fn f2_14_s5_an_unanswered_aligner_does_not_pass_the_gate() {
    // An empty `words.aligned.json` is an aligner that answered nothing: refused, and the reason names it.
    let states = vec![WordState::NotAligned];
    assert_eq!(words::gate(&states), words::Words::Needed);
    assert!(words::reason_for(&states).is_some_and(|said| said.contains("not aligned")));
    let dir = Dir::fresh("alignedok");
    write_words(dir.tree(), "cam0", &[("hello", 1.0)]);
    write_aligned(dir.tree(), "cam0", true);
    let read = words::read_word_states(dir.tree(), &cam_cut(0), &recordings(&[0])).expect("read");
    assert_eq!(read, vec![WordState::Usable]);
}

#[test]
fn f2_14_s1_aligned_words_let_the_press_run() {
    let dir = fresh_aligned_project("usable");
    let tree = dir.tree();
    let states = words::read_word_states(tree, &cam_cut(0), &recordings(&[0])).expect("read");
    assert_eq!(states, vec![WordState::Usable]);
    assert_eq!(words::gate(&states), words::Words::Present);
    assert_eq!(words::press_answer(&Ok(states)), (true, String::new()));
}

#[test]
fn f2_14_s1_only_the_cameras_the_cut_shows_are_asked_for_words() {
    // The cut shows only cam0, so cam1's missing words do not hold the press.
    let dir = Dir::fresh("onecam");
    let tree = dir.tree();
    write_words(tree, "cam0", &[("hello", 1.0)]);
    write_aligned(tree, "cam0", true);

    let recs = recordings(&[0, 1]);
    assert_eq!(
        words::depended_recordings(&cam_cut(0), &recs),
        vec!["cam0".to_string()]
    );
    let states = words::read_word_states(tree, &cam_cut(0), &recs).expect("read");
    assert_eq!(states, vec![WordState::Usable]);
}

#[test]
fn f2_14_s5_two_bad_causes_are_both_said() {
    // Two cameras, one with no file and one unaligned: the reason names both.
    let dir = Dir::fresh("twocauses");
    let tree = dir.tree();
    write_aligned(tree, "cam1", true);
    write_unreadable_words(tree, "cam1");

    let cut = Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 10.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 10.0,
                e: 20.0,
                cam: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let states = words::read_word_states(tree, &cut, &recordings(&[0, 1])).expect("read");
    assert_eq!(states, vec![WordState::Missing, WordState::Unreadable]);
    let (may_run, said) = words::press_answer(&Ok(states));
    assert!(!may_run);
    assert!(
        said.contains("no words.json") && said.contains("words.json unreadable"),
        "{said}"
    );
    assert!(said.contains("2 of 2"), "{said}");
}

#[test]
fn f2_14_s1_a_cut_with_nothing_in_it_needs_no_words() {
    // A page with no segments depends on no recording: the gate has nothing to refuse for.
    assert_eq!(words::press_answer(&Ok(Vec::new())), (true, String::new()));
    assert_eq!(
        words::depended_cam_slots(&Cut::default()),
        Vec::<i32>::new()
    );
}

#[test]
fn f2_14_s1_a_lane_segment_counts_as_its_own_camera() {
    // A cut lane is a recording too (§01 §B): its camera's words are depended on like a row's.
    let cut = Cut {
        segs: vec![Seg {
            s: 5.0,
            e: 9.0,
            cam: 2,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(words::depended_cam_slots(&cut), vec![2]);
}

fn fresh_aligned_project(name: &str) -> Dir {
    let dir = Dir::fresh(name);
    let tree = dir.tree();
    write_words(tree, "cam0", &[("hello", 1.0)]);
    write_aligned(tree, "cam0", true);
    dir
}

/// The gate asks about the recordings on the rows the cut shows, whatever their files are named.
#[test]
fn f2_14_the_gate_asks_about_the_rows_the_cut_shows_whatever_the_files_are_called() {
    let files = vec![
        Recording {
            base: "cam1".to_string(),
            start: 0.0,
            end: 120.0,
        },
        Recording {
            base: "cam2".to_string(),
            start: 0.0,
            end: 120.0,
        },
    ];
    assert_eq!(
        words::depended_recordings(&cam_cut(1), &files),
        ["cam1", "cam2"],
        "the lower row's file is asked about (and `cam1`, which a list that spells its own rows would mean)"
    );
    assert_eq!(words::depended_recordings(&cam_cut(0), &files), ["cam1"]);
    let dated = vec![
        Recording {
            base: "2026-11-10 14-00-00".to_string(),
            start: 0.0,
            end: 120.0,
        },
        Recording {
            base: "2026-11-10 14-00-01".to_string(),
            start: 0.0,
            end: 120.0,
        },
    ];
    assert_eq!(
        words::depended_recordings(&cam_cut(1), &dated),
        ["2026-11-10 14-00-01"],
        "first rewrite: no dated file was ever asked about, so the gate let every press through unread"
    );
}

/// An ASR model that leaves word times to the aligner writes `words.json` with its text and no word; the
/// aligner's words are the usable ones. And a video that hears another row's sound has that row's words.
#[test]
fn f2_14_aligned_words_are_usable_without_asr_word_times_and_a_lent_row_has_its_carriers() {
    let dir = Dir::fresh("aligned_only");
    let tree = dir.tree();
    requests::write_words(
        tree,
        "cam1",
        &WordsDoc {
            text: "hello there".to_string(),
            words: Vec::new(),
        },
    )
    .expect("words.json with the text alone");
    write_aligned(tree, "cam1", true);
    std::fs::create_dir_all(tree.prepare_dir()).unwrap();
    std::fs::write(
        naivepost::sync_sound::same_sound_path(tree),
        "final\tcam1\ncam2\tcam1\n",
    )
    .unwrap();
    let files = vec![
        Recording {
            base: "cam1".to_string(),
            start: 0.0,
            end: 120.0,
        },
        Recording {
            base: "cam2".to_string(),
            start: 0.0,
            end: 120.0,
        },
    ];
    let states = words::read_word_states(tree, &cam_cut(1), &files);
    assert_eq!(
        states,
        Ok(vec![WordState::Usable, WordState::Usable]),
        "the carrier by its aligned words, the lent row by its carrier's"
    );
    assert!(words::press_answer(&states).0, "▶ Cut may run");
}
