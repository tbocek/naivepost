//! §07 F4.1 S6: the voice changed while the narration is spoken stops the pass: no line after the switch is spoken
//! with the new voice's sound filed under the old voice's key, and one line says how many wait. First rewrite: every
//! later line was, under the wrong key.

use naivepost::narration::Entry;
use naivepost::ui::narrate_run_speak::{self, Halt, VOICE_CHANGED};

fn line(s: f64, text: &str) -> Entry {
    Entry {
        s,
        e: s + 20.0,
        at: 1.0,
        text: text.into(),
        emotion: "calm".into(),
        ..Default::default()
    }
}

#[test]
fn f4_1_s6_a_voice_changed_mid_pass_stops_the_pass() {
    let root =
        std::env::temp_dir().join(format!("np-voice-switch-{}.naivepost", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let tree = naivepost::layout::Tree::new(&root).expect("a project folder");
    // The pass started on narrator1; the page has since picked aria.
    naivepost::narrate_data::write_voice(&tree, "aria").expect("the new voice stored");
    let entries = vec![line(0.0, "one"), line(20.0, "two"), line(40.0, "three")];
    let run = narrate_run_speak::speak_lines(
        &entries,
        |_| false,
        |entry| narrate_run_speak::dial_line(&tree, "narrator1", "en", entry),
    );
    assert_eq!(run.halted, Some(Halt::VoiceChanged));
    let refused: Vec<&str> = run
        .lines
        .iter()
        .filter_map(narrate_run_speak::refused)
        .collect();
    assert_eq!(refused, vec![VOICE_CHANGED], "said once");
    assert_eq!(run.not_asked, 2);
    assert!(narrate_run_speak::voice_changed_log(2).contains("2 more line(s) not spoken"));
}
