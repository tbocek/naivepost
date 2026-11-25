// §07 F4.4 S3 / §08 F5.2: the preview speaks a line in full, as the render mixes every take over the bed turned down
// to the game volume; Original audio is the bed's level, never the voice's.

#[test]
fn f4_4_the_voice_plays_in_full_whatever_the_game_audio() {
    for game in [0.0, 0.22, 0.5, 1.0] {
        assert_eq!(
            naivepost::narrate_preview_leg::voice_gain(game),
            1.0,
            "at Original audio {game}"
        );
    }
}
