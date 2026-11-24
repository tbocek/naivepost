//! A project file one word of which this build does not know is read for everything it can be, and one it cannot read
//! at all is never written over by the autosave. The first rewrite answered a stale word ANYWHERE in the file with a
//! project holding the produce rows alone (sources, context, policy and profile dropped, the load reported as a
//! success), and a launch that could not read the file opened empty and autosaved that over it two seconds later.

use std::cell::RefCell;
use std::rc::Rc;

use naivepost::project;
use naivepost::project_autosave::{self, Tick};

fn folder(tag: &str, json: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "naivepost-load-{tag}-{}.naivepost",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(project::PROJECT_FILE), json).unwrap();
    dir
}

const SOURCES: &str = r#""sources": [{"path": "project:sources/talk.mkv", "footage": true, "narrator": 0, "sepvoice": false, "tracks": []}]"#;

#[test]
fn f0_6_a_stale_produce_word_costs_only_its_row() {
    let dir = folder(
        "stale-produce",
        &format!(
            r#"{{{SOURCES}, "context": "the weekly lecture", "produce": {{"preset": "placebo", "crf": 24}}}}"#
        ),
    );
    let (loaded, report) = project::load_report(&dir).expect("the file is read");
    assert_eq!(loaded.sources.len(), 1, "the sources stand: {report:?}");
    assert_eq!(loaded.context, "the weekly lecture", "and the context");
    assert_eq!(
        loaded.produce.preset,
        project::Produce::default().preset,
        "the row this app does not offer keeps its default"
    );
    assert!(
        report.iter().any(|line| line.contains("read row by row")),
        "and it is said: {report:?}"
    );
}

/// The policy reads its own stale words leniently: the field keeps its default and the rest of the file stands.
#[test]
fn f0_6_a_stale_policy_word_costs_only_its_field() {
    let dir = folder(
        "stale-policy",
        &format!(
            r#"{{{SOURCES}, "context": "x", "policy": {{"marking_pass": {{"value": "bogus"}}}}}}"#
        ),
    );
    let loaded = project::load(&dir).expect("the file is read");
    assert_eq!(loaded.sources.len(), 1);
    assert_eq!(loaded.context, "x");
}

#[test]
fn f0_6_a_file_the_launch_cannot_read_is_never_autosaved_over() {
    let broken = format!(r#"{{{SOURCES}, "context": "keep me", "produce": {{"crf": "#);
    let dir = folder("unreadable", &broken);
    let (opened, report) = naivepost::ui::launch::load_for_launch(&dir);
    assert!(opened.sources.is_empty(), "it opens empty");
    assert!(
        report
            .iter()
            .any(|line| line.starts_with("!!! the project file could not be read")),
        "and says why: {report:?}"
    );
    assert!(project_autosave::held(&dir));
    let session = Rc::new(RefCell::new(opened));
    let slot = project_autosave::slot_for_test(&session, &dir);
    assert_eq!(project_autosave::tick(&slot), Tick::Nothing);
    assert!(!project_autosave::flush_on_close(&session.borrow(), &dir));
    assert_eq!(
        std::fs::read_to_string(dir.join(project::PROJECT_FILE)).unwrap(),
        broken,
        "the file it could not read is as it was"
    );
    project_autosave::release(&dir);
    assert!(
        !project_autosave::held(&dir),
        "an explicit Save releases it"
    );
}
