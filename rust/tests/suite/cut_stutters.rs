//! The profile's `Cut stutters` option (2026-11-22): the cut takes out the sound of a stutter the transcript fix wrote
//! out of the text. A stutter is an emptied word repeating the word before it that kept its text ("der der"), or an
//! emptied filler; a word emptied because the fix wrote several heard words as one is speech, and stays.

use naivepost::profile;
use naivepost::word_list::{self, Word};

fn word(source: &str, said: &str, written: &str, start: f64) -> Word {
    Word {
        source: source.to_string(),
        match_word: said.to_string(),
        written: written.to_string(),
        start,
        end: start + 0.2,
        stray: false,
        dropped: false,
    }
}

#[test]
fn f2_14_a_stutter_is_a_repeat_or_a_filler_the_fix_wrote_out() {
    let words = vec![
        // "ist der der JSON": the second "der" written out.
        word("a", "ist", "ist", 10.0),
        word("a", "der", "der", 10.3),
        word("a", "der", "", 10.6),
        word("a", "json", "JSON", 10.9),
        // "HTTP eins eins" written "HTTP/1.1": the emptied words are speech.
        word("a", "http", "HTTP/1.1", 20.0),
        word("a", "eins", "", 20.3),
        word("a", "eins", "", 20.6),
        // "ähm" written out: a filler. "um" written out: a German word too, not taken.
        word("a", "ähm", "", 30.0),
        word("a", "um", "", 31.0),
        // A repeat across recordings is no stutter.
        word("b", "der", "", 10.65),
    ];
    let found: Vec<f64> = word_list::stutters(&words)
        .iter()
        .map(|(start, _)| *start)
        .collect();
    assert_eq!(
        found,
        vec![10.6, 30.0],
        "the written-out repeat and the filler: {found:?}"
    );
}

#[test]
fn f2_14_the_option_is_read_off_the_profile() {
    let base = "---\ntitle: text \"Title\"\n---\nA lecture.\n";
    assert!(
        !profile::option_on(base, profile::OPTION_CUT_STUTTERS),
        "off unless said"
    );
    let on = format!("{base}\n## options\nCut stutters: yes\n");
    assert!(profile::option_on(&on, profile::OPTION_CUT_STUTTERS));
    let parsed = profile::parse(&on).expect("it parses");
    assert!(
        parsed.sections.iter().all(|(key, _)| key != "options"),
        "not a prompt section"
    );
    let off = format!("{base}\n## options\nCut stutters: no\n");
    assert!(!profile::option_on(&off, profile::OPTION_CUT_STUTTERS));
    let wrong = format!("{base}\n## options\nCut everything: yes\n");
    let errors = profile::parse(&wrong).expect_err("an unknown option is refused");
    assert!(
        errors.iter().any(|e| e.contains("is no option")),
        "{errors:?}"
    );
    // Split off for the window and joined back for the file.
    let (text, rows) = profile::split_options(&on);
    assert!(!text.contains("## options"));
    assert_eq!(
        rows,
        vec![(profile::OPTION_CUT_STUTTERS.to_string(), "yes".to_string())]
    );
    assert!(profile::option_on(
        &profile::join_options(&text, &rows),
        profile::OPTION_CUT_STUTTERS
    ));
}

#[test]
fn f2_14_the_cut_takes_the_stutters_out_when_the_profile_says_so() {
    let root = crate::common::temp_dir_tagged("cut-stutters");
    let dir = root.join("lecture.naivepost");
    std::fs::create_dir_all(dir.join("prepare")).expect("the project folder");
    let tree = naivepost::layout::Tree::new(&dir).expect("a tree");
    let words = vec![word("a", "der", "der", 10.3), word("a", "der", "", 10.6)];
    std::fs::write(
        tree.session_word_list_json(),
        serde_json::to_string(&words).expect("the words"),
    )
    .expect("the word list");
    let mut project = naivepost::project::Project {
        profile: Some(naivepost::project::ProfileUse {
            name: "not-on-this-machine".into(),
            template: "---\n---\nA lecture.\n".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(
        naivepost::cut_suggest_words_run::stutters_of(&tree, &project).is_empty(),
        "off: the stutter stays in the sound"
    );
    project.profile.as_mut().unwrap().template =
        "---\n---\nA lecture.\n\n## options\nCut stutters: yes\n".into();
    let taken = naivepost::cut_suggest_words_run::stutters_of(&tree, &project);
    assert_eq!(
        taken.len(),
        1,
        "on: the written-out repeat goes from the sound: {taken:?}"
    );
    assert_eq!(taken[0].0, 10.6);
    let _ = std::fs::remove_dir_all(&root);
}
