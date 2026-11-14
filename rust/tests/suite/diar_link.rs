//! F1.3 S5 (new): pass 1's windows are named as one recording by the speech neighbouring windows share
//! ([`naivepost::diarize::link`]), and only an unsure link asks pass 2 ([`naivepost::diarize::settle`]).
//! 10-interview (2026-11-12): two men at a table for an hour; every window's turns were kept under the
//! window's own speaker numbers beside the anchored pass's, the anchored pass heard both voices of whole windows
//! as one, and the camera that follows the speaker showed the listener for minutes at a time.

use naivepost::diarize::{self, Linked};
use naivepost::requests::Turn;
use naivepost::transcribe::SAMPLE_RATE;

fn turn(slot: u32, from: f64, to: f64) -> Turn {
    Turn {
        start_sample: (from * SAMPLE_RATE as f64) as u64,
        end_sample: (to * SAMPLE_RATE as f64) as u64,
        speaker_id: slot,
    }
}

/// Who the linked turns say speaks at `at`.
fn at(linked: &[Turn], at: f64) -> Option<u32> {
    let sample = (at * SAMPLE_RATE as f64) as u64;
    linked
        .iter()
        .find(|turn| turn.start_sample <= sample && sample < turn.end_sample)
        .map(|turn| turn.speaker_id)
}

/// A talk of two people, A and B, taking turns of 10 s from second 0 (A first), as each 90 s window hears it:
/// `flipped` windows call A "1" and B "0", the others A "0" and B "1".
fn talk(windows: &[(f64, f64)], flipped: &[usize]) -> Vec<Vec<Turn>> {
    windows
        .iter()
        .enumerate()
        .map(|(index, (from, to))| {
            let mut turns = Vec::new();
            let mut start = (*from / 10.0).floor() * 10.0;
            while start < *to {
                let a_speaks = ((start / 10.0) as u64).is_multiple_of(2);
                let slot = u32::from(a_speaks == flipped.contains(&index));
                turns.push(turn(slot, start.max(*from), (start + 10.0).min(*to)));
                start += 10.0;
            }
            turns
        })
        .collect()
}

#[test]
fn f1_3_s5_windows_that_number_the_voices_differently_are_one_recording() {
    let windows = diarize::scan_windows(600.0, 90.0);
    // Half the windows number the two voices the other way round, as a server does.
    let heard = talk(&windows, &[1, 2, 5, 8]);
    let linked: Linked = diarize::link(&windows, &heard);
    assert_eq!(
        linked.runs,
        vec![vec![0, 1]],
        "one run, two voices: {:?}",
        linked.unsure
    );
    assert!(linked.unsure.is_empty());
    for second in (5..600).step_by(10) {
        let a_speaks = (second / 10) % 2 == 0;
        assert_eq!(
            at(&linked.turns, second as f64),
            Some(u32::from(!a_speaks)),
            "at {second} s the same person has the same number all through the recording"
        );
    }
    // Every second is there once: a window gives the stretch up to the middle of what it shares with the next.
    let total: u64 = linked
        .turns
        .iter()
        .map(|t| t.end_sample - t.start_sample)
        .sum();
    assert!(
        (total as f64 / SAMPLE_RATE as f64 - 600.0).abs() < 0.01,
        "600 s of talk is 600 s of turns, not one copy per window: {}",
        total as f64 / SAMPLE_RATE as f64
    );
}

/// One of the two speaks alone through what two windows share: the other voice of the later window is the one
/// session voice left over, not a third person.
#[test]
fn f1_3_s5_a_voice_the_shared_stretch_does_not_hold_is_the_one_left_over() {
    let windows = vec![(0.0, 90.0), (60.0, 150.0)];
    let heard = vec![
        vec![turn(0, 0.0, 40.0), turn(1, 40.0, 90.0)],
        // The later window calls the long talker "0" and hears the other only after the shared stretch.
        vec![turn(0, 60.0, 100.0), turn(1, 100.0, 150.0)],
    ];
    let linked = diarize::link(&windows, &heard);
    assert_eq!(linked.runs, vec![vec![0, 1]], "{linked:?}");
    assert_eq!(
        at(&linked.turns, 80.0),
        Some(1),
        "the voice both windows heard keeps its number"
    );
    assert_eq!(
        at(&linked.turns, 120.0),
        Some(0),
        "and the other is the one left over"
    );
}

/// Two windows that share only silence cannot be linked: a new run starts, said as unsure, and pass 2's
/// anchored answer names the runs' voices.
#[test]
fn f1_3_s5_windows_that_share_no_speech_are_settled_by_the_anchored_pass() {
    let windows = vec![(0.0, 90.0), (60.0, 150.0)];
    let heard = vec![
        vec![turn(0, 5.0, 25.0), turn(1, 30.0, 55.0)],
        // Flipped numbering, and nothing spoken between 60 and 90 s.
        vec![turn(1, 95.0, 115.0), turn(0, 120.0, 145.0)],
    ];
    let linked = diarize::link(&windows, &heard);
    assert_eq!(linked.unsure, vec![1]);
    assert_eq!(
        linked.runs.len(),
        2,
        "two runs whose voices are not yet the same people"
    );
    // Pass 2, anchored: the first talker is voice 0 all through, the second voice 1.
    let anchored = vec![
        turn(0, 5.0, 25.0),
        turn(1, 30.0, 55.0),
        turn(0, 95.0, 115.0),
        turn(1, 120.0, 145.0),
    ];
    let settled = diarize::settle(&linked, &anchored);
    assert_eq!(at(&settled, 10.0), Some(0));
    assert_eq!(at(&settled, 40.0), Some(1));
    assert_eq!(
        at(&settled, 100.0),
        Some(0),
        "the later window's \"1\" is the first talker"
    );
    assert_eq!(at(&settled, 130.0), Some(1));
    assert!(diarize::unsure_log("talk", &linked.unsure, 2).contains("1 of 2 window(s)"));
}

/// Turns written before the windows were linked are heard again once, when they name two voices or more; one
/// voice reads the same under any numbering and is kept; the marker beside new turns ends it.
#[test]
fn f1_3_s5_old_turns_with_two_voices_are_heard_again_once() {
    let dir = crate::common::temp_dir_tagged("diar-link").join("talk.naivepost");
    std::fs::create_dir_all(&dir).expect("the project folder");
    let tree = naivepost::layout::Tree::new(&dir).expect("a tree");
    let two = vec![turn(0, 0.0, 5.0), turn(1, 5.0, 9.0)];
    let one = vec![turn(3, 0.0, 5.0), turn(3, 6.0, 9.0)];
    assert!(
        !naivepost::transcribe::turns_are_unlinked(&tree, "cam", &two),
        "no turns.json yet: nothing is stale"
    );
    std::fs::create_dir_all(tree.input_dir("cam")).unwrap();
    std::fs::write(tree.turns_json("cam"), serde_json::to_string(&two).unwrap()).unwrap();
    assert!(naivepost::transcribe::turns_are_unlinked(
        &tree, "cam", &two
    ));
    assert!(
        !naivepost::transcribe::turns_are_unlinked(&tree, "cam", &one),
        "one voice is kept"
    );
    assert!(
        !naivepost::transcribe::turns_are_unlinked(&tree, "cam", &[]),
        "nobody spoke is kept"
    );
    std::fs::write(naivepost::transcribe::turns_linked_path(&tree, "cam"), b"").unwrap();
    assert!(
        !naivepost::transcribe::turns_are_unlinked(&tree, "cam", &two),
        "linked turns are not heard again"
    );
}
