//! §07 F4.4 S3: the preview names its mix (duck, rate) on the log once when it changes, not on every tick.
//! First rewrite: "s3 at …: duck 0.30 …" went out ten times a second for as long as a voice spoke.

use naivepost::narrate_preview_leg::mix_news;

#[test]
fn f4_4_s3_the_mix_is_said_once_while_it_stands() {
    let mut last = None;
    let ducked: Vec<Option<String>> = (0..10)
        .map(|tick| mix_news(&mut last, 12.0 + tick as f64 * 0.1, 0.3, 1.0))
        .collect();
    assert_eq!(
        ducked.iter().flatten().count(),
        1,
        "a second of ducking is one line: {ducked:?}"
    );
    assert!(ducked[0]
        .as_deref()
        .is_some_and(|line| line.contains("duck 0.30")));
    // A sped-up scene is news; the same rate again is not.
    assert!(mix_news(&mut last, 13.0, 0.3, 2.0).is_some());
    assert!(mix_news(&mut last, 13.1, 0.3, 2.0).is_none());
    // The voice ends: nothing is said, and the next duck is news again.
    assert!(mix_news(&mut last, 14.0, 1.0, 1.0).is_none());
    assert!(mix_news(&mut last, 20.0, 0.3, 1.0).is_some());
}
