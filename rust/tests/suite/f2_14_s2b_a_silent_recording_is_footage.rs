//! Review Cut logic #7: the model cut's footage is every filmed run, spoken in or not. A recording nobody spoke in (a
//! demo, a slide shown in silence) is footage a segment may sit on: not a gap, and its end is the footage's end
//! (first rewrite: only the runs with words were footage, so such a recording was "no footage" to the gaps, the end
//! and every refusal that names them).

use naivepost::cut_suggest_words_run::Inputs;
use naivepost::suggest::SpokenRun;
use naivepost::ui::cut_suggest_model_run as model;

#[test]
fn f2_14_s2b_a_recording_nobody_spoke_in_is_footage_for_the_model_cut() {
    let spoken = SpokenRun {
        span: (0.0, 60.0),
        first_spoken: 1.0,
        last_spoken: 59.0,
        placed: None,
        words: vec![(1.0, 2.0), (58.0, 59.0)],
    };
    let inputs = Inputs {
        runs: vec![spoken],
        marks: Vec::new(),
        silences: Vec::new(),
        // A talk from 0 s to 60 s and a silent demo from 100 s to 160 s.
        filmed: vec![(0.0, 60.0), (100.0, 160.0)],
        pictures: Vec::new(),
    };
    assert_eq!(
        model::footage_end(&inputs),
        160.0,
        "the demo's end is the footage's end"
    );
    assert_eq!(
        model::gaps_of(&inputs, 160.0),
        vec![(60.0, 100.0)],
        "only the stretch nothing films is a gap"
    );
    assert_eq!(
        model::filmed_spans(&inputs),
        vec![(0.0, 60.0), (100.0, 160.0)]
    );
}
