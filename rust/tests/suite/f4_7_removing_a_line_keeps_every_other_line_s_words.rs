//! §F4.7: 🗑 on one narration line removes that line and no other's words. The write that follows a removal (or a
//! move) read every text box back onto the line of the same number BEFORE the rows were rebuilt, so with lines A, B,
//! C, removing A left "A" on B's second and "B" on C's: C's words were gone and the removed text stood.

use std::path::{Path, PathBuf};

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::layout::Tree;
use naivepost::narration::Entry;
use naivepost::project::{Project, Source};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;

fn project(root: &Path) -> PathBuf {
    let dir = root.join("lines.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    let mut project = Project::default();
    project.sources.push(Source {
        path: "/media/lecture.mkv".into(),
        footage: true,
        narrator: 1,
        ..Default::default()
    });
    naivepost::project::save(&project, &dir).unwrap();
    let tree = Tree::new(&dir).unwrap();
    let cut = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 20.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    naivepost::cut::save(&cut, &tree).unwrap();
    dir
}

fn line(at: f64, text: &str) -> Entry {
    Entry {
        s: 0.0,
        e: 20.0,
        at,
        text: text.into(),
        emotion: "calm".into(),
        ..Default::default()
    }
}

fn texts(entries: &[Entry]) -> Vec<(f64, String)> {
    entries.iter().map(|e| (e.at, e.text.clone())).collect()
}

#[test]
fn f4_7_removing_a_line_keeps_every_other_line_s_words() {
    common::pin_private_cwd();
    let root = common::temp_dir("remove-line");
    let dir = project(&root);
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("loads");
        let window = ui::window::build_window_at(app, &loaded, "Prepare", &dir);
        window.present();
        ui::tab_button(&window, Page::Narrate)
            .expect("a Narrate tab")
            .emit_clicked();
        common::settle();
        let mut state = ui::read_state();
        state.entries = vec![
            line(1.0, "line A"),
            line(5.0, "line B"),
            line(9.0, "line C"),
        ];
        state.segs = vec![Seg {
            s: 0.0,
            e: 20.0,
            ..Default::default()
        }];
        state.has_cut = true;
        ui::set_state(state);
        ui::refresh(&window);
        common::settle();

        common::narrate_button(&window, "line-remove-0").emit_clicked();
        common::settle();
        let kept = vec![(5.0, "line B".to_string()), (9.0, "line C".to_string())];
        assert_eq!(
            texts(&ui::read_state().entries),
            kept,
            "the page keeps B and C as they were"
        );
        let tree = Tree::new(&dir).unwrap();
        let on_disk = naivepost::narration::load(&tree).expect("narration.json parses");
        assert_eq!(texts(&on_disk.entries), kept, "and so does the file");
    });
}
