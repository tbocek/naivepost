//! Review Narrate #7: ▶ Write-and-speak reads the row boxes back (`window_narrate::pull_half_typed`) with the
//! one parse typing uses (`narrate_edit::parsed_text`). First rewrite: a parser of its own filed every caption at
//! the bottom, a `[top]` too, and read an unknown tag such as `[Applause]` as an emotion where typing kept it as words.

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Seg};
use naivepost::layout::Tree;
use naivepost::narration::{self, Entry};
use naivepost::project::{self, Project, Source};
use naivepost::startup;
use naivepost::ui;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;

static RAN: AtomicBool = AtomicBool::new(false);

fn entry(s: f64, e: f64, text: &str) -> Entry {
    Entry {
        s,
        e,
        text: text.into(),
        ..Default::default()
    }
}

fn check(app: &adw::Application) {
    let dir = std::env::temp_dir().join(format!("naivepost-n7parse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    std::env::set_current_dir(&dir).expect("chdir");
    let project = Project {
        sources: vec![Source {
            path: "project:sources/lecture.mkv".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let sess = startup::session_dir(&std::env::current_dir().unwrap());
    project::save(&project, &sess).expect("project saved");
    let tree = Tree::new(&sess).expect("a project folder");
    let lines = vec![entry(5.0, 12.0, "first"), entry(20.0, 30.0, "second")];
    cut::save(
        &cut::Cut {
            segs: vec![
                Seg {
                    s: 5.0,
                    e: 12.0,
                    ..Default::default()
                },
                Seg {
                    s: 20.0,
                    e: 30.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        &tree,
    )
    .expect("cut written");
    let record = narration::Narration {
        entries: lines.clone(),
        ..Default::default()
    };
    narration::save(&record, &tree).expect("narration written");
    let window = ui::build_window(app, &project, "Narrate");
    window.present();
    ui::set_state(naivepost::ui::NarrateState {
        entries: lines,
        ..Default::default()
    });
    ui::refresh(&window);
    let boxed = |index: usize| -> gtk::TextView {
        ui::find_source_widget(&window, &format!("line-text-{index}"))
            .and_then(|w| w.downcast().ok())
            .expect("the row has a text box")
    };
    ui::narrate_row::set_box_text(&boxed(0), "[top] a caption up top");
    ui::narrate_row::set_box_text(&boxed(1), "[Applause] and then words");
    let read = ui::window::pull_half_typed(&window, &record);
    let first = read
        .entries
        .iter()
        .find(|line| line.s == 5.0)
        .expect("the first line");
    assert_eq!(
        first.pos, "top",
        "a [top] caption stays at the top: {first:?}"
    );
    assert_eq!(first.text, "a caption up top");
    let second = read
        .entries
        .iter()
        .find(|line| line.s == 20.0)
        .expect("the second line");
    assert_eq!(
        second.emotion, "",
        "an unknown tag is no emotion: {second:?}"
    );
    assert_eq!(
        second.text, "[Applause] and then words",
        "it stays in the words, as typing keeps it"
    );
    window.close();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn narrate_7_play_reads_a_box_as_typing_does() {
    common::one_app_round(|app| {
        check(app);
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the check never ran");
}
