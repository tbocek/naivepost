//! F1.12 Hand-edit the text (04-prepare): a final.txt newer than retakes.tsv remakes the marks with no model;
//! never-said words drop with a warning and more than 40 % removed is refused.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use naivepost::hand_edit as edit;
use naivepost::layout::Tree;
use naivepost::textfmt::{self, Retake};
use naivepost::tools::retakes::RETAKE_CEIL;
use naivepost::wave::Wave;

const HZ: f64 = 200.0;

/// Never-said words, as the app's log line counts them (none when it says nothing).
fn never_said(outcome: &edit::Outcome) -> usize {
    outcome
        .logs
        .iter()
        .find_map(|line| {
            line.strip_prefix("!!! text edit: ")?
                .split(' ')
                .next()?
                .parse()
                .ok()
        })
        .unwrap_or(0)
}

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "naivepost-handedit-{tag}-{}-{}.naivepost",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn tree(tag: &str) -> Tree {
    Tree::new(temp(tag)).unwrap()
}

fn transcript(dir: &Path) -> PathBuf {
    let folder = dir.join("prepare/transcript");
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn write_final(tree: &Tree, text: &str) {
    edit::write_final(tree, text).unwrap();
}

const WORDS: [&str; 10] = [
    "so", "we", "take", "the", "clip", "and", "cut", "it", "there", "twice",
];

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| (*word).to_string()).collect()
}

/// Word `n` runs from n to n + 0.9 seconds.
fn times(count: usize) -> Vec<(f64, f64)> {
    (0..count).map(|n| (n as f64, n as f64 + 0.9)).collect()
}

/// The file as an editor hands it back: one sentence per line, and a trailing newline that is not a word.
fn text(list: &[&str]) -> String {
    format!("{}\n", list.join(" "))
}

#[test]
fn f1_12_s1_the_edited_file_is_read_back_as_words_and_joins() {
    let tree = tree("read");
    // Two words deleted, a `|cut 3|` join kept, and the prototype's whole-take spelling, which carries no words.
    let written = "so we take |cut 3| and cut |cut|whole take| there twice\n";
    write_final(&tree, written);

    let read = std::fs::read_to_string(tree.final_txt()).unwrap();
    let (kept, joins) = textfmt::read_final(&read);
    assert_eq!(
        kept,
        words(&["so", "we", "take", "and", "cut", "there", "twice"])
    );
    assert_eq!(
        joins,
        vec![3, 0],
        "both marks are joins; neither contributes a word"
    );

    // Deleting the join marks too is the same edit: what goes is in `retakes.tsv`, not in the text.
    let (same, _) = textfmt::read_final("so we take and cut there twice\n");
    assert_eq!(same, kept);
}

#[test]
fn f1_12_s1_the_file_round_trips_through_the_writer() {
    let tree = tree("roundtrip");
    let surviving = words(&["so", "we", "take", "and", "cut", "there", "twice"]);
    // One join with nothing gone is the bare `|cut|` §6 spells out.
    write_final(
        &tree,
        &textfmt::write_final(&surviving, &[0, 0, 2, 0, 0, 0]),
    );

    let read = std::fs::read_to_string(tree.final_txt()).unwrap();
    assert!(read.contains("|cut 2|"), "{read}");
    let (kept, joins) = textfmt::read_final(&read);
    assert_eq!(kept, surviving);
    assert_eq!(joins.len(), 6);
}

const MARKED: &str = "so we take |cut 3| and cut |cut|whole take| there twice\n";

#[test]
fn f1_12_s1_join_marks_left_in_the_text_are_not_read_as_words() {
    // Markers give no words, so 7 of the 10 stay and 3 go, as `|cut 3|` names; 3/10 is under retakeCeil 0.4.
    let marked = edit::remake(MARKED, &words(&WORDS), &times(10), |_| None);
    assert_eq!(marked.dropped, 3, "the three the |cut 3| marker stands for");
    assert_eq!(
        never_said(&marked),
        0,
        "a marker is a mark, never a never-said word"
    );
    assert!(!marked.refused, "3 of 10 is under the ceiling");
    assert!(
        marked.marks.iter().all(|mark| !mark.text.contains('|')),
        "no marker survives into a mark's text: {:?}",
        marked.marks
    );
}

#[test]
fn f1_12_s1_join_marks_removed_leaves_the_same_marks_as_keeping_them() {
    let marked = edit::remake(MARKED, &words(&WORDS), &times(10), |_| None);
    let plain = edit::remake(
        &text(&["so", "we", "take", "and", "cut", "there", "twice"]),
        &words(&WORDS),
        &times(10),
        |_| None,
    );
    assert_eq!(marked.dropped, plain.dropped);
    assert_eq!(never_said(&marked), never_said(&plain));
    assert_eq!(
        marked.marks.len(),
        plain.marks.len(),
        "same number of stretches"
    );
    for (kept, gone) in marked.marks.iter().zip(plain.marks.iter()) {
        assert_eq!((kept.s, kept.e, kept.to), (gone.s, gone.e, gone.to));
    }
}

#[test]
fn f1_12_s1_before_cut_reads_a_marked_final_txt() {
    let tree = tree("disk-marked");
    transcript(tree.dir());
    write_words(&tree, &WORDS);
    seed_marks(&tree);
    write_final(&tree, MARKED);
    set_stamp(&tree.retakes_tsv(), 60);
    set_stamp(&tree.final_txt(), 0);
    let written = std::fs::read(tree.final_txt()).unwrap();

    let outcome = edit::before_cut(&tree, &[SRC.to_string()]).expect("the edited text is newer");
    assert_eq!(outcome.logs[0], edit::EDITED_NOTE);
    assert_eq!(
        outcome.dropped, 3,
        "the markers were read as the deletion they name"
    );

    let on_disk = textfmt::read_retakes(&tree.retakes_tsv()).unwrap();
    assert_eq!(
        on_disk.len(),
        outcome.marks.len(),
        "what was written is what was decided"
    );
    for (row, mark) in on_disk.iter().zip(outcome.marks.iter()) {
        assert_eq!((row.s, row.e, row.to), (mark.s, mark.e, mark.to));
        assert!(!row.text.contains('|'), "{row:?}");
    }
    // The remake writes `retakes.tsv` only: the edited file stays byte-for-byte as the user typed it.
    assert_eq!(std::fs::read(tree.final_txt()).unwrap(), written);
}

fn stamp(seconds_ago: u64) -> SystemTime {
    SystemTime::now() - Duration::from_secs(seconds_ago)
}

#[test]
fn f1_12_s2_only_a_newer_text_is_an_edit() {
    let (new, old) = (stamp(0), stamp(60));
    assert!(
        edit::edited(Some(new), Some(old)),
        "the text was edited after Prepare"
    );
    assert!(
        !edit::edited(Some(old), Some(new)),
        "the model's marks stand"
    );
    let same = stamp(30);
    assert!(
        !edit::edited(Some(same), Some(same)),
        "equal times are not newer"
    );
    assert!(
        edit::edited(Some(new), None),
        "nothing marked yet: the edit is waiting"
    );
    assert!(!edit::edited(None, Some(old)), "no text, nothing to read");
    assert!(!edit::edited(None, None));
}

#[test]
fn f1_12_s2_the_files_own_times_are_what_count() {
    let dir = temp("mtimes");
    let (final_txt, retakes) = (
        transcript(&dir).join("final.txt"),
        transcript(&dir).join("retakes.tsv"),
    );
    std::fs::write(&final_txt, textfmt::write_final(&words(&WORDS), &[])).unwrap();
    textfmt::write_retakes(&[], &retakes).unwrap();

    // The marks are as fresh as the text: Cut keeps what the model said.
    let mtime = |path: &Path| std::fs::metadata(path).unwrap().modified().ok();
    assert!(!edit::edited(mtime(&final_txt), mtime(&retakes)));

    let later = SystemTime::now() + Duration::from_secs(2);
    std::fs::File::open(&final_txt)
        .unwrap()
        .set_modified(later)
        .unwrap();
    assert!(edit::edited(mtime(&final_txt), mtime(&retakes)));
}

#[test]
fn f1_12_s2_two_words_deleted_become_one_stretch_with_no_model() {
    let outcome = edit::remake(
        // "cut" and "it" deleted; neither appears elsewhere, so the backwards match cannot borrow one.
        &text(&["so", "we", "take", "the", "clip", "and", "there", "twice"]),
        &words(&WORDS),
        &times(10),
        |_| None,
    );

    assert!(!outcome.refused);
    assert_eq!(outcome.dropped, 2);
    assert_eq!(never_said(&outcome), 0);
    assert_eq!(outcome.marks.len(), 1);
    let mark = &outcome.marks[0];
    assert_eq!((mark.s, mark.e), (6.0, 7.9));
    assert_eq!(mark.again, 0.0);
    assert_eq!(mark.to, mark.e);
    assert_eq!(mark.text, "cut it");

    assert_eq!(outcome.logs[0], edit::EDITED_NOTE);
    assert_eq!(
        outcome.logs.last().unwrap(),
        ">>> text edit: 2 of 10 words removed in 1 stretch(es)"
    );
    assert!(
        outcome
            .logs
            .contains(&">>> text edit: 00:06-00:07 goes (\"cut it\")".to_string()),
        "{:?}",
        outcome.logs
    );
}

#[test]
fn f1_12_s2_two_separate_deletions_are_two_stretches() {
    let outcome = edit::remake(
        &text(&["so", "take", "the", "clip", "and", "cut", "it", "twice"]),
        &words(&WORDS),
        &times(10),
        |_| None,
    );
    assert_eq!(outcome.dropped, 2);
    assert_eq!(outcome.marks.len(), 2);
    assert_eq!((outcome.marks[0].s, outcome.marks[0].to), (1.0, 1.9));
    assert_eq!(
        (outcome.marks[1].s, outcome.marks[1].to),
        (8.0, 8.9),
        "there went out alone"
    );
}

#[test]
fn f1_12_s2_a_word_that_was_never_said_is_left_out_with_a_warning() {
    let outcome = edit::remake(
        // A word nobody spoke, spelled like nothing else: left out rather than shifting anything.
        &text(&[
            "so", "we", "take", "the", "clip", "and", "cut", "it", "typo", "there", "twice",
        ]),
        &words(&WORDS),
        &times(10),
        |_| None,
    );

    assert_eq!(never_said(&outcome), 1);
    assert_eq!(outcome.dropped, 0, "nothing spoken was lost by the typing");
    assert!(outcome.marks.is_empty());
    assert!(outcome.logs.contains(&"!!! text edit: 1 word(s) in the text were never said -- left out, there is no sound for them".to_string()), "{:?}", outcome.logs);
}

#[test]
fn f1_12_s2_more_than_the_ceiling_is_refused_and_nothing_is_marked() {
    assert_eq!(RETAKE_CEIL, 0.4);

    let five = text(&["we", "the", "and", "it", "there"]);
    let outcome = edit::remake(&five, &words(&WORDS), &times(10), |_| None);
    assert!(outcome.refused);
    assert_eq!(outcome.dropped, 5);
    assert!(outcome.marks.is_empty(), "nothing is marked");
    assert_eq!(
        outcome.logs.last().unwrap(),
        "!!! text edit: 5 of 10 words removed -- refused, that is not an edit, nothing is marked"
    );

    // Exactly 40 % is a hand edit the user meant.
    let four = text(&["so", "we", "clip", "and", "it", "there"]);
    let outcome = edit::remake(&four, &words(&WORDS), &times(10), |_| None);
    assert!(!outcome.refused);
    assert_eq!(outcome.dropped, 4, "exactly the ceiling is an edit");

    let outcome = edit::remake(&text(&[]), &words(&WORDS), &[], |_| None);
    assert!(!outcome.refused);
    assert!(outcome.marks.is_empty());
}

#[test]
fn f1_12_s2_a_word_only_matching_far_back_was_not_said() {
    // 260 words, and the text's tail word exists only at the very start: past KEEP_REACH, so it is a typing.
    assert_eq!(edit::KEEP_REACH, 200);
    let spoken: Vec<String> = (0..260).map(|n| format!("w{n}")).collect();
    let typed: Vec<String> = spoken[..259]
        .iter()
        .cloned()
        .chain(std::iter::once("w0".to_string()))
        .collect();
    let (kept, extra) = edit::keep_mask(&spoken, &typed);
    assert_eq!(extra, 1, "no match across the whole recording");
    assert_eq!(kept.iter().filter(|keep| !**keep).count(), 1);
    assert!(!kept[259], "the last word is the one nothing matched");

    // One word shorter, every word has its copy within the reach and nothing is extra.
    let near: Vec<String> = spoken[..258]
        .iter()
        .cloned()
        .chain(std::iter::once("w0".to_string()))
        .collect();
    let (kept, extra) = edit::keep_mask(&spoken, &near);
    assert_eq!(extra, 1, "the tail copy is still out of reach");
    assert_eq!(kept.iter().filter(|keep| !**keep).count(), 2);
}

#[test]
fn f1_12_s2_writing_the_marks_once_stops_the_remake() {
    let tree = tree("writeonce");
    write_final(
        &tree,
        &text(&["so", "we", "take", "the", "clip", "and", "there", "twice"]),
    );

    let outcome = edit::remake(
        &std::fs::read_to_string(tree.final_txt()).unwrap(),
        &words(&WORDS),
        &times(10),
        |_| None,
    );
    edit::write_marks(&tree, &outcome.marks).unwrap();

    let marks = textfmt::read_retakes(&tree.retakes_tsv()).unwrap();
    assert_eq!(marks.len(), 1);
    assert_eq!((marks[0].s, marks[0].to), (6.0, 7.9));

    // The fresh file is newer than the text, so the next Cut ▶ reads the marks without remaking them.
    let mtime = |path: &PathBuf| std::fs::metadata(path).unwrap().modified().ok();
    assert!(!edit::edited(
        mtime(&tree.final_txt()),
        mtime(&tree.retakes_tsv())
    ));

    // An empty mark list is still written: "asked, none" is a file, not an absence.
    edit::write_marks(&tree, &[]).unwrap();
    assert_eq!(
        textfmt::read_retakes(&tree.retakes_tsv()).unwrap(),
        Vec::<Retake>::new()
    );
}

#[test]
fn f1_12_s2_the_sound_moves_an_edge_when_there_is_one_to_ask() {
    let spoken = words(&WORDS);
    let when = times(10);
    let edited = text(&["so", "we", "take", "the", "clip", "and", "there", "twice"]);

    let plain = edit::remake(&edited, &spoken, &when, |_| None);
    assert_eq!((plain.marks[0].s, plain.marks[0].to), (6.0, 7.9));
    assert!(plain
        .logs
        .iter()
        .all(|line| !line.contains("the sound before it stops")));

    // Quiet before the dropped run ends the cut there instead, and says so (a bucket is 5 ms at this rate).
    let mut peaks = vec![8u8; (20.0 * HZ) as usize];
    // Sound up to 5.9 s, quiet past the deleted run; no resume edge, as hand-editing has no second take.
    for peak in &mut peaks[(5.0 * HZ) as usize..(5.9 * HZ) as usize] {
        *peak = 120;
    }
    let envelope = naivepost::edges::Edges::new(
        Wave {
            hz: HZ,
            chans: vec![peaks],
        },
        0.0,
    );
    let placed = edit::remake(&edited, &spoken, &when, |_| Some(&envelope));

    // The last sound bucket ends at 5.9 s, and the pad leaves 0.05 s of it: 5.9 + 0.05.
    assert_eq!((placed.marks[0].s, placed.marks[0].to), (5.95, 7.9));
    assert!(
        placed
            .logs
            .iter()
            .any(|line| line.contains("the sound before it stops")),
        "{:?}",
        placed.logs
    );
    assert_eq!(placed.dropped, plain.dropped);
    assert_eq!(placed.logs.last(), plain.logs.last());
}

/// A source's `words.json` with one word per second, as ASR writes it at 16 kHz.
fn write_words(tree: &Tree, list: &[&str]) {
    // Keyed as Prepare keys it (`prepare_data::base`): `lecture`, not `lecture.mkv`.
    let source = "lecture";
    use naivepost::requests::{Word, WordsDoc};
    const ASR_HZ: u64 = 16_000;
    let words = list
        .iter()
        .enumerate()
        .map(|(n, word)| Word {
            word: (*word).to_string(),
            start_sample: (n as u64) * ASR_HZ,
            end_sample: (n as u64 + 1) * ASR_HZ - (ASR_HZ / 10),
        })
        .collect();
    naivepost::requests::write_words(
        tree,
        source,
        &WordsDoc {
            text: list.join(" "),
            words,
        },
    )
    .unwrap();
}

fn seed_marks(tree: &Tree) -> String {
    std::fs::write(tree.retakes_tsv(), "1.0\t2.0\t0.0\t2.0\tthe old mark\n").unwrap();
    std::fs::read_to_string(tree.retakes_tsv()).unwrap()
}

/// Set a file's mtime by hand so the two files' order is fixed rather than raced.
fn set_stamp(path: &Path, offset: u64) {
    let when = SystemTime::now() - Duration::from_secs(offset);
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(when).unwrap();
}

const SRC: &str = "lecture.mkv";

#[test]
fn f1_12_s2_before_cut_remakes_and_writes_the_marks() {
    let tree = tree("disk-remake");
    transcript(tree.dir());
    write_words(&tree, &WORDS);
    let before = seed_marks(&tree);
    write_final(
        &tree,
        &text(&["so", "we", "take", "the", "clip", "and", "there", "twice"]),
    );
    set_stamp(&tree.retakes_tsv(), 60);
    set_stamp(&tree.final_txt(), 0);

    let outcome = edit::before_cut(&tree, &[SRC.to_string()]).expect("the edited text is newer");
    assert!(!outcome.refused, "two of ten removed is under the ceiling");
    assert_eq!(outcome.logs[0], edit::EDITED_NOTE);
    assert_eq!(outcome.marks.len(), 1, "one deleted stretch");
    assert_eq!(outcome.dropped, 2);

    let on_disk = textfmt::read_retakes(&tree.retakes_tsv()).unwrap();
    assert_eq!(on_disk.len(), 1, "the remade mark replaced the old one");
    assert_ne!(
        on_disk[0].text, "the old mark",
        "what is on disk now came from the edited text"
    );
    // Stamped ahead of the text, so a coarse filesystem clock's tie cannot stand in for the rule.
    set_stamp(&tree.retakes_tsv(), 0);
    assert!(
        !edit::edited(
            std::fs::metadata(tree.final_txt()).unwrap().modified().ok(),
            std::fs::metadata(tree.retakes_tsv())
                .unwrap()
                .modified()
                .ok()
        ),
        "S2: the fresh marks stop the next press remaking the same edit"
    );
    assert_ne!(
        std::fs::read_to_string(tree.retakes_tsv()).unwrap(),
        before,
        "the seeded marks are gone"
    );
    assert!(edit::before_cut(&tree, &[SRC.to_string()]).is_none());
}

#[test]
fn f1_12_s2_before_cut_refuses_and_leaves_the_marks_alone() {
    let tree = tree("disk-refuse");
    transcript(tree.dir());
    write_words(&tree, &WORDS);
    let before = seed_marks(&tree);
    write_final(&tree, &text(&["so", "we", "take", "the"]));
    set_stamp(&tree.retakes_tsv(), 60);
    set_stamp(&tree.final_txt(), 0);

    let outcome =
        edit::before_cut(&tree, &[SRC.to_string()]).expect("the text is newer, so it is asked");
    assert!(outcome.refused, "more than 40 % removed is refused");
    assert!(
        outcome.logs.iter().any(|line| line.contains("refused")),
        "the refusal says so: {:?}",
        outcome.logs
    );
    assert_eq!(
        std::fs::read_to_string(tree.retakes_tsv()).unwrap(),
        before,
        "a refusal writes nothing -- the marks that were there still are"
    );
}

#[test]
fn f1_12_s2_before_cut_says_the_marks_stand_when_nothing_was_edited() {
    let tree = tree("disk-stand");
    transcript(tree.dir());
    write_words(&tree, &WORDS);
    let before = seed_marks(&tree);
    write_final(&tree, &text(&WORDS));
    // final.txt older than retakes.tsv: the model's marks stand.
    set_stamp(&tree.final_txt(), 120);
    set_stamp(&tree.retakes_tsv(), 0);

    assert!(
        edit::before_cut(&tree, &[SRC.to_string()]).is_none(),
        "S2: nothing newer than the marks is nothing to do"
    );
    assert_eq!(std::fs::read_to_string(tree.retakes_tsv()).unwrap(), before);
}

#[test]
fn f1_12_s2_no_model_is_asked_and_nothing_is_exchanged() {
    let tree = tree("no-model");
    transcript(tree.dir());
    write_words(&tree, &WORDS);
    seed_marks(&tree);
    write_final(
        &tree,
        &text(&["so", "we", "take", "the", "clip", "and", "there", "twice"]),
    );
    set_stamp(&tree.retakes_tsv(), 60);
    set_stamp(&tree.final_txt(), 0);

    // What a model would leave behind, snapshotted before the remake: `llm/` exchange pages and requests.tsv.
    fn listing(path: &std::path::Path) -> Vec<String> {
        match std::fs::read_dir(path) {
            Ok(entries) => {
                let mut names: Vec<String> = entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect();
                names.sort();
                names
            }
            // Absent is its own state, so a directory the remake creates shows up as a change.
            Err(_) => vec!["<absent>".to_string()],
        }
    }
    let llm_before = listing(&tree.llm_dir());
    let requests_before = listing(&tree.requests_tsv());

    let outcome = edit::before_cut(&tree, &[SRC.to_string()]).expect("the text is newer");
    assert_eq!(outcome.dropped, 2, "the edit was recognised");
    assert_eq!(
        outcome.logs[0],
        edit::EDITED_NOTE,
        "the line printed is the one that says no model was asked"
    );
    assert!(
        listing(&tree.llm_dir()) == llm_before,
        "no exchange page was written: {:?} -> {:?}",
        llm_before,
        listing(&tree.llm_dir())
    );
    assert!(
        listing(&tree.requests_tsv()) == requests_before,
        "nothing was logged as sent outside: {:?} -> {:?}",
        requests_before,
        listing(&tree.requests_tsv())
    );
    assert_eq!(textfmt::read_retakes(&tree.retakes_tsv()).unwrap().len(), 1);
}

#[test]
fn f1_12_s2_a_never_said_word_survives_the_disk_path() {
    let tree = tree("disk-typo");
    transcript(tree.dir());
    write_words(&tree, &WORDS);
    seed_marks(&tree);
    // One invented word among the survivors, through `before_cut`, the door the ▶ uses.
    write_final(
        &tree,
        &text(&[
            "so", "we", "take", "the", "clip", "and", "typo", "there", "twice",
        ]),
    );
    set_stamp(&tree.retakes_tsv(), 60);
    set_stamp(&tree.final_txt(), 0);

    let outcome = edit::before_cut(&tree, &[SRC.to_string()]).expect("the edited text is newer");
    assert_eq!(never_said(&outcome), 1, "one word nobody spoke");
    assert!(
        !outcome.refused,
        "an invented word is dropped, not a reason to refuse: {:?}",
        outcome.logs
    );
    assert!(
        outcome
            .logs
            .iter()
            .any(|line| line.contains("were never said")),
        "the warning reached the log: {:?}",
        outcome.logs
    );
    assert!(
        !outcome.logs.iter().any(|line| line.contains("refused")),
        "no refusal line: {:?}",
        outcome.logs
    );
    let on_disk = textfmt::read_retakes(&tree.retakes_tsv()).unwrap();
    assert_eq!(on_disk.len(), 1, "the real deletion is still marked");
    assert!(
        on_disk.iter().all(|row| !row.text.contains("typo")),
        "{on_disk:?}"
    );
    assert_eq!(
        outcome.dropped, 2,
        "'it' and 'cut' went -- the typo is extra, not a substitute"
    );
}

/// The project's source file, written for real so `stat_recording` can stat it; returns it and its stored form.
/// Unstamped on purpose: it sits at offset 0.0, where the word times run from.
fn make_source(tree: &Tree) -> (PathBuf, String) {
    let dir = tree.dir().join("sources");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("lecture.mkv");
    std::fs::write(&path, b"a recording, standing in for the real one").unwrap();
    (path, "project:sources/lecture.mkv".to_string())
}

/// The recording's `(size, mtime)` in whole seconds, as the app reads them, so the cache matches the file.
fn stat_like_the_app(path: &Path) -> (i64, i64) {
    let meta = std::fs::metadata(path).unwrap();
    let mtime = meta
        .modified()
        .unwrap()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    (meta.len() as i64, mtime)
}

/// Two words deleted from the middle of ten, so the dropped run starts at second 5.
const CUT_TWO: [&str; 8] = ["so", "we", "take", "the", "clip", "and", "there", "twice"];

#[test]
fn f1_11_s6_before_cut_asks_the_wave_cache_and_the_sound_moves_the_edge() {
    let tree = tree("f111-cache-hit");
    transcript(tree.dir());
    write_words(&tree, &WORDS);
    seed_marks(&tree);
    write_final(&tree, &text(&CUT_TWO));
    set_stamp(&tree.retakes_tsv(), 60);
    set_stamp(&tree.final_txt(), 0);

    let (src, stored) = make_source(&tree);
    let (size, mtime) = stat_like_the_app(&src);
    let mut peaks = vec![8u8; (20.0 * HZ) as usize];
    for peak in &mut peaks[(5.0 * HZ) as usize..(5.9 * HZ) as usize] {
        *peak = 120;
    }
    naivepost::wave::write(
        &tree,
        "lecture",
        &Wave {
            hz: HZ,
            chans: vec![peaks],
        },
        size,
        mtime,
    )
    .unwrap();

    let outcome =
        edit::before_cut(&tree, &[stored]).expect("the text is newer, so the marks are remade");
    assert_eq!(outcome.marks.len(), 1);
    // Without the cache this edge would sit on the word time 6.0; 5.95 proves `cache/waves` was read.
    assert_eq!(
        outcome.marks[0].s, 5.95,
        "the cached envelope placed the edge, not the word time"
    );
    assert_ne!(outcome.marks[0].s, 6.0);
    assert!(
        outcome
            .logs
            .iter()
            .any(|line| line.contains("the sound before it stops")),
        "{:?}",
        outcome.logs
    );
}

#[test]
fn f1_11_s6_before_cut_without_a_cache_still_places_on_the_word_times() {
    let tree = tree("f111-no-cache");
    transcript(tree.dir());
    write_words(&tree, &WORDS);
    seed_marks(&tree);
    write_final(&tree, &text(&CUT_TWO));
    set_stamp(&tree.retakes_tsv(), 60);
    set_stamp(&tree.final_txt(), 0);

    // Nothing was ever cached for this recording: the run must carry on, not fail.
    let (_src, _stored) = make_source(&tree);
    assert!(!tree.wave("lecture").exists());

    let outcome = edit::before_cut(&tree, &[_stored])
        .expect("a missing cache is not a reason to refuse the remake");
    assert_eq!(outcome.marks.len(), 1);
    // With no envelope to ask, the edge stays on the aligner's own time.
    assert_eq!(
        outcome.marks[0].s, 6.0,
        "no envelope, so the word time stands"
    );
    assert!(
        outcome
            .logs
            .iter()
            .all(|line| !line.contains("the sound before it stops")),
        "nothing was asked, so nothing may claim the sound moved it: {:?}",
        outcome.logs
    );
}
