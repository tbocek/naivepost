//! spec/03-shell.md F0.3 S3 inside spec/04-prepare.md F1.14: ⏹ is felt inside the sound matching, which on
//! an hour of recording is seconds of arithmetic with no subprocess for the press to kill. A file of its own:
//! the stop switch is process-wide, and the measuring tests beside it must not see it pressed.

use naivepost::cancel_leg;
use naivepost::sync_sound::{self, RATE};

/// Loud and quiet stretches, so both the loudness and the windows have something to find.
fn talk(seconds: usize) -> Vec<f32> {
    let mut seed = 7u64;
    (0..seconds * RATE)
        .map(|i| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let noise = ((seed >> 33) as f32 / (1u64 << 31) as f32) - 0.5;
            if (i / (RATE / 3)).is_multiple_of(3) {
                noise * 0.02
            } else {
                noise
            }
        })
        .collect()
}

#[test]
fn f0_3_s3_a_stop_ends_the_sound_matching_at_its_next_check() {
    let reference = talk(60);
    let other = reference[RATE * 2..].to_vec();
    cancel_leg::reset_to(1);
    assert!(
        !sync_sound::windows(&reference, &other, 2.0).is_empty(),
        "with no stop the walk finds windows"
    );
    cancel_leg::cancel_now();
    assert!(
        sync_sound::coarse(
            &sync_sound::envelope(&reference),
            &sync_sound::envelope(&other),
            0.0,
            20.0
        )
        .is_none(),
        "the coarse search lets go"
    );
    assert!(
        sync_sound::windows(&reference, &other, 2.0).is_empty(),
        "the walk along the recording lets go"
    );
    assert!(matches!(
        sync_sound::measure(&reference, &other, 0.0),
        sync_sound::Verdict::NotFound
    ));
    cancel_leg::clear();
}
