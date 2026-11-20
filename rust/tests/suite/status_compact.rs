//! 03-shell §2 (new) one spelling for the status line: counts as "3/12", parts joined by " · ".

use naivepost::runqueue::{self, Queue};

#[test]
fn f0_5_the_status_line_has_one_spelling() {
    // 10-htlc, 2026-11-13: "fix 2/2: 37 of 37, merging the timeline -- repairing join 26 of 33".
    let mut queue = Queue::default();
    queue.job(0, "fix", 2, 2);
    queue.push(0, 37, "chunk");
    queue.prog(
        0,
        0.9,
        "37 of 37, merging the timeline -- repairing join 26 of 33",
    );
    assert_eq!(
        queue.text(),
        "fix 2/2 \u{b7} 37/37 \u{b7} merging the timeline \u{b7} repairing join 26/33"
    );
    assert_eq!(
        runqueue::compact("pass 1 of 2, 3:20 of 10:00, 5 judge(s)"),
        "pass 1/2 \u{b7} 3:20/10:00 \u{b7} 5 judge(s)"
    );
    assert_eq!(
        runqueue::compact("thumbnail: drawing"),
        "thumbnail \u{b7} drawing"
    );
    assert_eq!(
        runqueue::compact("copying a of b.mkv"),
        "copying a of b.mkv"
    );
}

/// Before Prepare's first stage the status line says what is waited for (10-htlc, 2026-11-13: it stood empty over
/// a pulsing bar for the 30 s a model read the User Context).
#[test]
fn f1_1_the_status_names_what_prepare_does_before_its_first_stage() {
    use naivepost::run_stages as worker;
    for what in [
        worker::BEFORE_POLICY,
        worker::BEFORE_AUDIO,
        worker::BEFORE_PLAN,
    ] {
        let mut queue = Queue::default();
        queue.job(0, worker::BEFORE_JOB, 0, 0);
        queue.prog(0, 0.0, what);
        assert_eq!(queue.text(), format!("prepare \u{b7} {what}"));
        assert_eq!(
            queue.fraction(),
            0.0,
            "nothing countable yet: the bar keeps pulsing"
        );
    }
}
