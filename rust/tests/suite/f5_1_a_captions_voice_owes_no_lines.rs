//! §08 §1 Inputs: with the voice on "No audio — captions only", no line is owed, so the row never says "N to
//! speak". First rewrite: it counted every line with words that had no take, though the render never speaks one.

use naivepost::narration::{Entry, Narration};
use naivepost::ui;

use crate::common::temp_dir_tagged;

#[test]
fn f5_1_a_captions_voice_owes_no_lines() {
    let root = temp_dir_tagged("captions-owe");
    let tree =
        naivepost::layout::Tree::new(naivepost::startup::session_dir(&root)).expect("a project");
    let line = Entry {
        s: 0.0,
        e: 10.0,
        at: 1.0,
        text: "Welcome back.".into(),
        emotion: "calm".into(),
        ..Default::default()
    };
    naivepost::narration::save(
        &Narration {
            entries: vec![line],
            silent: Vec::new(),
        },
        &tree,
    )
    .expect("narration written");
    let mut state = ui::produce_page::read_state();
    state.voice = "narrator1".into();
    ui::produce_page::set_state(state.clone());
    assert_eq!(
        ui::produce_page::session_counts(&tree).owed,
        1,
        "a voice owes the line"
    );
    state.voice = naivepost::narrate_screen::CAPTIONS.into();
    ui::produce_page::set_state(state);
    let counts = ui::produce_page::session_counts(&tree);
    assert_eq!(counts.owed, 0, "captions only owes nothing");
    assert!(counts.narrated, "it is still narrated, as captions");
}
