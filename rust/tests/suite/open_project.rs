//! §03-shell.md F0.9 Open a project, the plain-logic side: [`naivepost::open_project`] driven with real trees
//! and injected `is_file`/`exists` closures.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::open_project::{self, Choice, CANNOT_OPEN, NOT_A_PROJECT};
use naivepost::project::PROJECT_FILE;

/// A project folder with `body` as its `naivepost.json` and real files for the `present` sources.
fn project_folder(dir: &Path, body: &str, present: &[&str]) -> PathBuf {
    fs::create_dir_all(dir.join("sources")).unwrap();
    fs::write(dir.join(PROJECT_FILE), body).unwrap();
    for name in present {
        fs::write(dir.join("sources").join(name), "video bytes").unwrap();
    }
    dir.to_path_buf()
}

/// A two-source project body: `keep.mkv` and `gone.mkv`, both spelled the way a project stores them.
const TWO_SOURCES: &str = r#"{
  "sources": [
    {"path": "project:sources/keep.mkv", "footage": true, "narrator": 1, "sepvoice": false, "tracks": [0]},
    {"path": "project:sources/gone.mkv", "footage": true, "narrator": 0, "sepvoice": false, "tracks": [0]}
  ],
  "interval": 2.5,
  "language": "de",
  "no_narration": false,
  "reference_sources": true,
  "context": "a lecture opened from elsewhere"
}"#;

#[test]
fn f0_9_s1_picking_the_project_file_opens_its_folder() {
    let root = temp_dir("s1-file");
    let folder = project_folder(&root.join("show.naivepost"), "{}", &[]);

    let picked = folder.join(PROJECT_FILE);
    assert_eq!(
        naivepost::startup::project_folder(&picked),
        folder,
        "the file's own folder"
    );
}

#[test]
fn f0_9_s1_picking_the_folder_is_idempotent() {
    let root = temp_dir("s1-folder");
    let folder = project_folder(&root.join("show.naivepost"), "{}", &[]);

    let once = naivepost::startup::project_folder(&folder);
    assert_eq!(once, folder, "a folder stays itself");
    assert_eq!(
        naivepost::startup::project_folder(&once),
        folder,
        "resolving the answer again lands in the same place"
    );
}

#[test]
fn f0_9_s1_and_s3_opening_a_real_project_sets_root_out_and_sources() {
    let root = temp_dir("s1s3");
    let folder = project_folder(&root.join("eth.naivepost"), TWO_SOURCES, &["keep.mkv"]);
    // The second source really is there too here, so nothing drops.
    fs::write(folder.join("sources/gone.mkv"), "also video").unwrap();

    let applied = open_project::apply(&folder, |path| path.exists()).expect("opens");

    assert_eq!(
        applied.root, folder,
        "S3: the project path is the folder opened"
    );
    assert_eq!(
        applied.out, folder,
        "S3: the folder IS the output folder (§01 §1)"
    );
    assert_eq!(
        applied.project.sources.len(),
        2,
        "both sources carried over"
    );
    assert_eq!(
        applied.dropped,
        Vec::<String>::new(),
        "nothing missing, nothing dropped"
    );
    assert_eq!(applied.project.policy.language.value, "de", "S3: language");
    assert!(applied.project.reference_sources, "S3: the reference flag");
    assert_eq!(
        applied.project.context, "a lecture opened from elsewhere",
        "S3: context"
    );
}

#[test]
fn f0_9_s2_an_old_single_file_project_is_refused_by_name() {
    let root = temp_dir("s2-old");
    let file = root.join("old.json");
    fs::write(&file, "{\"sources\": []}").unwrap();

    let choice = open_project::classify(&file, |path| path.is_file());
    match choice {
        Choice::NotAFolder {
            target,
            log,
            status,
        } => {
            assert_eq!(target, file);
            assert_eq!(
                log,
                format!(
                    "!!! {} is an old single-file project -- not supported",
                    file.display()
                ),
                "the spec's literal wording, `!!!` prefix and double hyphen included"
            );
            assert_eq!(status, NOT_A_PROJECT);
            assert_eq!(status, "not a project folder");
        }
        Choice::Openable(other) => panic!("a plain file must not be openable, got {other:?}"),
    }
}

#[test]
fn f0_9_s2_a_naivepost_named_file_that_is_not_a_folder_is_also_refused() {
    // The suffix alone does not make a project: a file called `legacy.naivepost` is the pre-folders shape.
    let root = temp_dir("s2-suffix");
    let file = root.join("legacy.naivepost");
    fs::write(&file, "{}").unwrap();

    let choice = open_project::classify(&file, |path| path.is_file());
    match choice {
        Choice::NotAFolder { log, status, .. } => {
            assert!(log.ends_with("-- not supported"), "{log}");
            assert!(log.contains("old single-file project"), "{log}");
            assert_eq!(status, NOT_A_PROJECT);
        }
        Choice::Openable(other) => panic!("{file:?} is a file, not a folder; got {other:?}"),
    }
}

#[test]
fn f0_9_s4_a_folder_without_a_project_file_fails_generically() {
    // Not S2: an empty-ish directory takes the generic failure, never the single-file message.
    let root = temp_dir("s4-empty");
    let bare = root.join("somewhere");
    fs::create_dir_all(bare.join("photos")).unwrap();

    let failure = open_project::open(&bare, |path| path.is_file(), |path| path.exists())
        .expect_err("a folder with no naivepost.json cannot open");

    assert_eq!(failure.status, CANNOT_OPEN);
    assert_eq!(
        failure.status, "could not open that project \u{2014} see log",
        "em dash"
    );
    assert!(
        !failure.log.contains("single-file"),
        "an ordinary folder must not be called an old single-file project: {}",
        failure.log
    );
    assert!(failure.log.starts_with("!!! "), "{}", failure.log);
}

#[test]
fn f0_9_s3_a_missing_source_is_dropped_with_one_line_each() {
    // Dropped from the session, not deleted from the record, and said exactly once.
    let root = temp_dir("s3-missing");
    let folder = project_folder(&root.join("eth.naivepost"), TWO_SOURCES, &["keep.mkv"]);

    let applied = open_project::apply(&folder, |path| path.exists()).expect("opens");

    assert_eq!(
        applied.dropped,
        vec!["project:sources/gone.mkv".to_string()]
    );
    assert_eq!(
        applied.project.sources.len(),
        1,
        "only the file that exists is kept"
    );
    assert_eq!(applied.project.sources[0].path, "project:sources/keep.mkv");

    let complaint =
        "!!! project:sources/gone.mkv is not there any more -- dropped from the session";
    let hits: Vec<_> = applied
        .lines
        .iter()
        .filter(|line| *line == complaint)
        .collect();
    assert_eq!(hits.len(), 1, "said once, not twice: {:?}", applied.lines);

    // The paths were settled anyway: S3's "first" holds even when a later step logs.
    assert_eq!(applied.root, folder);
    assert_eq!(applied.out, folder);
}

#[test]
fn f0_9_s3_an_exists_closure_of_true_drops_nothing() {
    // The drop rule reads the injected closure, so this needs no filesystem.
    let root = temp_dir("s3-fake");
    let folder = project_folder(&root.join("eth.naivepost"), TWO_SOURCES, &[]);

    let applied = open_project::apply(&folder, |_| true).expect("opens");
    assert_eq!(
        applied.project.sources.len(),
        2,
        "the fake says both are present"
    );
    assert!(applied.dropped.is_empty(), "{:?}", applied.dropped);

    let all_gone = open_project::apply(&folder, |_| false).expect("still opens");
    assert!(all_gone.project.sources.is_empty());
    assert_eq!(all_gone.dropped.len(), 2, "{:?}", all_gone.dropped);
    assert_eq!(
        all_gone
            .lines
            .iter()
            .filter(|line| line.contains("is not there any more"))
            .count(),
        2
    );
}

#[test]
fn f0_9_s3_the_drop_line_is_the_spec_literal_once_per_missing_file() {
    // The spec's sentence pinned as bytes: two spaces before the `--`, no em dash.
    let root = temp_dir("s3-literal");
    let folder = project_folder(
        &root.join("eth.naivepost"),
        r#"{
  "sources": [
    {"path": "project:sources/keep.mkv", "footage": true},
    {"path": "project:sources/gone.mkv", "footage": true},
    {"path": "project:sources/gone.mkv", "footage": true},
    {"path": "project:sources/away.mkv", "footage": false}
  ]
}"#,
        &["keep.mkv"],
    );

    let applied = open_project::apply(&folder, |path| path.exists()).expect("opens");

    let literal = "!!! project:sources/gone.mkv is not there any more -- dropped from the session";
    assert_eq!(
        applied.lines.iter().filter(|line| *line == literal).count(),
        1,
        "a source listed twice is still one complaint: {:?}",
        applied.lines
    );
    assert_eq!(
        applied
            .lines
            .iter()
            .filter(|line| line.contains("is not there any more"))
            .count(),
        2,
        "each missing file once, and nothing else said: {:?}",
        applied.lines
    );
    assert_eq!(
        open_project::dropped_line("project:sources/gone.mkv"),
        literal,
        "the helper spells the spec's sentence"
    );
    assert_eq!(
        applied.project.sources.len(),
        1,
        "only the present file survives"
    );
}

#[test]
fn f0_9_s3_a_launch_reopen_says_the_dropped_source() {
    // A launch reopening a remembered folder drops sources too (`ui::launch::load_for_launch`) and must say so.
    let root = temp_dir("s3-launch");
    let folder = project_folder(&root.join("eth.naivepost"), TWO_SOURCES, &["keep.mkv"]);

    let (project, lines) = naivepost::ui::launch::load_for_launch(&folder);

    assert_eq!(
        project.sources.len(),
        1,
        "the gone file is out of the opened session"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| **line
                == "!!! project:sources/gone.mkv is not there any more -- dropped from the session")
            .count(),
        1,
        "the launch says it once: {lines:?}"
    );
}

#[test]
fn f0_9_s4_unreadable_project_json_refuses_and_leaves_the_session_where_it_was() {
    // An error rather than a partly-built Applied, which keeps the open session untouched.
    let root = temp_dir("s4-broken");
    let broken = root.join("broken.naivepost");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join(PROJECT_FILE), "{ this is not json").unwrap();

    // The session that was open before this attempt, held by the caller.
    let previous = open_project::apply(
        &project_folder(&root.join("good.naivepost"), "{}", &[]),
        |path| path.exists(),
    )
    .expect("the good one opens");

    let failure = open_project::open(&broken, |path| path.is_file(), |path| path.exists())
        .expect_err("garbage must not open");

    assert_eq!(failure.status, CANNOT_OPEN);
    assert!(failure.log.starts_with("!!! "), "{}", failure.log);
    assert!(
        failure.log.len() > 4,
        "the load's own reason travels behind the prefix: {}",
        failure.log
    );

    let same = open_project::apply(
        &project_folder(&root.join("good.naivepost"), "{}", &[]),
        |path| path.exists(),
    )
    .expect("still opens");
    assert_eq!(previous.root, same.root);
    assert_eq!(previous.out, same.out);
    assert_eq!(previous.project, same.project);
}

#[test]
fn f0_9_s4_remembering_a_project_keys_it_by_root() {
    // The pair settings writes as PROJECT_<n>_ROOT / PROJECT_<n>_FILE.
    let root = temp_dir("s4-remember");
    let folder = project_folder(&root.join("eth.naivepost"), "{}", &[]);
    let mut projects: BTreeMap<String, String> = BTreeMap::new();

    let remembered = open_project::remember(
        &mut projects,
        &root,
        &open_project::project_file_in(&folder),
    );

    assert_eq!(remembered.root, root.display().to_string());
    assert_eq!(
        remembered.file,
        folder.join(PROJECT_FILE).display().to_string()
    );
    assert_eq!(projects.len(), 1, "one entry for one root");
    assert_eq!(
        projects
            .get(&root.display().to_string())
            .map(String::as_str),
        Some(remembered.file.as_str()),
        "looked up by root, it answers with the project file"
    );
}

#[test]
fn f0_9_s4_reopening_the_same_root_replaces_rather_than_duplicates() {
    // Two entries for one folder would make the remembered list disagree with itself.
    let root = temp_dir("s4-replace");
    let first = project_folder(&root.join("first.naivepost"), "{}", &[]);
    let second = project_folder(&root.join("second.naivepost"), "{}", &[]);
    let mut projects: BTreeMap<String, String> = BTreeMap::new();

    open_project::remember(&mut projects, &root, &first.join(PROJECT_FILE));
    open_project::remember(&mut projects, &root, &second.join(PROJECT_FILE));

    assert_eq!(projects.len(), 1, "replaced, not stacked");
    assert_eq!(
        projects
            .get(&root.display().to_string())
            .map(String::as_str),
        Some(second.join(PROJECT_FILE).display().to_string().as_str()),
        "the newest open wins"
    );
}

#[test]
fn f0_9_s4_finish_moves_the_old_step_folders_and_says_so() {
    // Every rename is logged: a folder that silently changed name costs somebody an afternoon.
    let root = temp_dir("s4-migrate");
    let folder = project_folder(&root.join("old.naivepost"), "{}", &[]);
    for step in 1..=6 {
        fs::create_dir_all(folder.join(format!("step{step}"))).unwrap();
        fs::write(folder.join(format!("step{step}/x.tsv")), "x").unwrap();
    }

    let applied = open_project::apply(&folder, |path| path.exists()).expect("opens");
    let migration = open_project::finish(&applied);

    assert!(
        !migration.lines.is_empty(),
        "six old step folders should have moved: {:?}",
        migration.lines
    );
    assert!(
        migration
            .lines
            .iter()
            .any(|line| line.starts_with(">>> moved step1/ to ")),
        "{:?}",
        migration.lines
    );
    assert!(migration.failures.is_empty(), "{:?}", migration.failures);
    assert!(
        !folder.join("step1").exists(),
        "step1/ became a named folder"
    );
}

#[test]
fn a_clean_project_has_nothing_to_migrate_and_finish_says_nothing() {
    let root = temp_dir("s4-clean");
    let folder = project_folder(&root.join("new.naivepost"), "{}", &[]);

    let applied = open_project::apply(&folder, |path| path.exists()).expect("opens");
    let migration = open_project::finish(&applied);

    assert!(migration.lines.is_empty(), "{:?}", migration.lines);
    assert!(migration.failures.is_empty(), "{:?}", migration.failures);
}
