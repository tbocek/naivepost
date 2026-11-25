// F4.5 Preview the cut with narration (spec/07-narrate.md F4.5): one test per step and flowchart branch, all on
// the plain rules in naivepost::narrate_preview, so no display or player is needed.

use naivepost::cut::Fx;
use naivepost::cut_hear;
use naivepost::narrate_preview as view;
use naivepost::narrate_preview::Take;
use naivepost::narrate_screen::AUDITION_LEAD_SECONDS;
use naivepost::narration::Entry;

use crate::common;
use common::seg;

/// A line written against the clip `s..e`, starting `at` seconds into it.
fn clip(s: f64, e: f64, text: &str, at: f64) -> Entry {
    Entry {
        s,
        e,
        at,
        text: text.into(),
        ..Default::default()
    }
}

/// A line over the standing 10–20 clip.
fn line(at: f64, text: &str) -> Entry {
    clip(10.0, 20.0, text, at)
}

/// Session seconds the recordings cover, including the stretch the cut removed between the clips.
fn covered() -> Vec<(f64, f64)> {
    vec![(0.0, 45.0)]
}

#[test]
fn f4_5_s1_clicking_plays_from_the_line_else_the_cut_starts() {
    assert_eq!(
        view::start_point(&[], None, &covered()),
        view::Start::NoClips
    );
    assert_eq!(
        view::NOTHING_TO_PREVIEW,
        "nothing to preview yet \u{2014} cut some clips first"
    );

    let clips = [seg(10.0, 20.0), seg(30.0, 40.0)];
    assert_eq!(
        view::start_point(&clips, None, &covered()),
        view::Start::Play(10.0)
    );

    assert_eq!(
        view::start_point(&clips, Some(35.0), &covered()),
        view::Start::Play(35.0)
    );

    // A second no recording covers: an empty pipeline would report playing over a black frame.
    assert_eq!(
        view::start_point(&clips, None, &[(12.0, 30.0)]),
        view::Start::Uncovered { at: 10.0 }
    );
    assert_eq!(
        view::NO_RECORDING_AT_START,
        "no recording covers the start of the cut"
    );
}

#[test]
fn f4_5_s2_the_tick_follows_the_picture_and_the_narration_rides_along() {
    // P.eng.narrationMaxExtendSeconds
    let clips = [seg(10.0, 20.0), seg(30.0, 40.0)];

    // Audio starts at the picture's offset into the line, so a mid-line entry does not restart the take.
    let entries = [line(2.0, "spoken")];
    let takes = [Take::Exists];
    assert_eq!(
        view::tick(14.5, &clips, &entries, &takes, None),
        view::Tick::Speak {
            line: 0,
            offset: 2.5
        }
    );

    // A blank line is a deliberate silence: never spoken.
    let blank = [line(2.0, "   ")];
    assert_eq!(view::line_at(14.0, &blank), None);
    assert_eq!(
        view::tick(14.0, &clips, &blank, &[], None),
        view::Tick::Idle
    );

    // A line owns its seconds until the next spoken line on the same clip starts.
    let two = [line(2.0, "first"), line(6.0, "second")];
    assert_eq!(view::line_end(0, &two), 16.0);
    assert_eq!(
        view::line_end(1, &two),
        20.0,
        "the last line runs to the clip's end"
    );
    assert_eq!(view::line_at(17.0, &two), Some(1));

    assert_eq!(
        view::tick(25.0, &clips, &entries, &takes, None),
        view::Tick::SkipTo(30.0)
    );
    assert_eq!(
        view::tick(45.0, &clips, &entries, &takes, None),
        view::Tick::Pause
    );

    let speaking = Some(0usize);
    assert_eq!(
        view::tick(23.9, &clips, &entries, &takes, speaking),
        view::Tick::Hold
    );
    assert_eq!(
        view::tick(24.1, &clips, &entries, &takes, speaking),
        view::Tick::SkipTo(30.0)
    );

    assert_eq!(
        view::tick(14.0, &clips, &entries, &[Take::Missing], None),
        view::Tick::Synthesize { line: 0 }
    );
    assert_eq!(view::synthesizing(2), "synthesizing line 3");
    // A take nobody has looked for at all counts as missing rather than existing.
    assert_eq!(
        view::tick(14.0, &clips, &entries, &[], None),
        view::Tick::Synthesize { line: 0 }
    );

    // A refused take runs the clip mute, and says so every time it comes around.
    assert_eq!(
        view::tick(14.0, &clips, &entries, &[Take::Failed], None),
        view::Tick::Mute { line: 0 }
    );

    assert_eq!(view::line_ready(2), "line 3 ready");
    assert!(view::sticky_failed(0).contains('\u{2014}'));
    assert!(!view::failed_playing_on(0).contains('\u{2014}'));
    assert!(view::failed_playing_on(0).contains("--"));

    // A finished synthesis resumes at the line's start, not where the picture froze (a new wav may be shorter).
    assert_eq!(view::resume_after_synthesis(17.4, 12.0, true), 12.0);
    assert_eq!(view::resume_after_synthesis(17.4, 12.0, false), 17.4);
}

/// The app's clock walks the head at the cut's rate (speed effects have no player-side flag).
#[test]
fn f4_5_s2_the_clock_walks_the_picture_along() {
    let clips = [seg(10.0, 20.0), seg(30.0, 40.0)];
    let delta = naivepost::preview::TICK_SECONDS;

    assert_eq!(view::advance(15.0, delta, 1.0, &clips), 15.0 + delta);
    // The boundary is `tick`'s business, so the clock stops on it rather than walking through it.
    assert_eq!(
        view::advance(19.97, delta, 1.0, &clips),
        20.0,
        "never past the clip's end"
    );
    assert_eq!(
        view::advance(20.0, delta, 1.0, &clips),
        20.0,
        "a second in a gap stands"
    );
    // In a gap or past the cut the clock stands still, so `tick` can answer hold/skip.
    assert_eq!(view::advance(25.0, delta, 1.0, &clips), 25.0);
    assert_eq!(view::advance(45.0, delta, 1.0, &clips), 45.0);

    assert_eq!(view::advance(15.0, delta, 2.0, &clips), 15.0 + 2.0 * delta);
    assert_eq!(view::advance(15.0, delta, 0.5, &clips), 15.0 + 0.5 * delta);
    assert_eq!(
        view::advance(19.98, delta, 2.0, &clips),
        20.0,
        "the rate cannot cross a boundary either"
    );

    let walked = view::advance(19.95, delta, 1.0, &clips);
    assert_eq!(walked, 20.0);
    let no_lines: [Entry; 0] = [];
    assert_eq!(
        view::tick(walked, &clips, &no_lines, &[], None),
        view::Tick::SkipTo(30.0),
        "the boundary the clock stopped on is the gap the rules skip forward from"
    );
}

#[test]
fn f4_5_s3_sound_equals_the_render_and_speed_applies_at_seeks() {
    // P.policy.gameVolume
    assert_eq!(view::duck(true, 0.22), 0.22);
    assert_eq!(
        view::duck(false, 0.22),
        1.0,
        "nothing spoken, nothing ducked"
    );

    // Speed effects apply at seeks: the rate under the target, and the footage's own speed outside it.
    let fast = Fx {
        kind: "speed".into(),
        t: 12.0,
        dur: 4.0,
        rate: 2.0,
        ..Default::default()
    };
    assert_eq!(cut_hear::rate_under(std::slice::from_ref(&fast), 13.0), 2.0);
    assert_eq!(cut_hear::rate_under(&[fast], 17.0), 1.0);
    assert_eq!(cut_hear::rate_under(&[], 13.0), 1.0);
}

/// Clips overlap here (two cameras), so a seek snaps to the nearest boundary, not the previous listed clip.
#[test]
fn f4_5_s4_a_seek_in_a_gap_lands_on_the_cut() {
    let clips = [seg(10.0, 20.0), seg(30.0, 40.0)];

    assert_eq!(
        view::snap_seek(15.0, &clips, false),
        15.0,
        "inside a clip: its own answer"
    );
    assert_eq!(view::snap_seek(15.0, &clips, true), 15.0);

    assert_eq!(view::snap_seek(25.0, &clips, false), 20.0);
    assert_eq!(view::snap_seek(25.0, &clips, true), 30.0);

    // Outside the cut there is no boundary in the asked direction, so the target stands.
    assert_eq!(view::snap_seek(5.0, &clips, false), 5.0);
    assert_eq!(
        view::snap_seek(5.0, &clips, true),
        10.0,
        "the cut does start there"
    );
    assert_eq!(
        view::snap_seek(45.0, &clips, false),
        40.0,
        "and it did end there"
    );
    assert_eq!(view::snap_seek(45.0, &clips, true), 45.0);

    let shuffled = [seg(30.0, 40.0), seg(10.0, 20.0)];
    assert_eq!(view::snap_seek(25.0, &shuffled, false), 20.0);
    assert_eq!(view::snap_seek(25.0, &shuffled, true), 30.0);

    // Inside a stretch two clips bracket: the end behind and the start ahead, not the first-listed clip.
    let bracketed = [seg(0.0, 24.0), seg(10.0, 20.0), seg(26.0, 40.0)];
    assert_eq!(view::snap_seek(25.0, &bracketed, false), 24.0);
    assert_eq!(view::snap_seek(25.0, &bracketed, true), 26.0);
}

/// §C.4 `cutEdge`: the clock lands inside the clip it fell back to, so its frame exists; the cue gets the end.
#[test]
fn f4_5_s4_the_clock_lands_inside_the_clip_the_scrub_edge_defines() {
    let clips = [seg(10.0, 20.0), seg(30.0, 40.0)];

    assert_eq!(
        view::snap_seek(25.0, &clips, false),
        20.0,
        "the player is cued at the boundary"
    );
    assert_eq!(
        view::snap_clock(25.0, &clips, false),
        20.0 - view::SCRUB_EDGE_SECONDS,
        "the reading is inside the clip whose frame shows"
    );
    assert_eq!(
        view::snap_clock(25.0, &clips, true),
        view::snap_seek(25.0, &clips, true)
    );
    assert_eq!(view::snap_clock(15.0, &clips, false), 15.0);
    assert_eq!(view::snap_clock(15.0, &clips, true), 15.0);
    // A clip too short to hold the edge cannot be left again: the clock stays on it.
    let sliver = [seg(19.98, 20.0)];
    assert_eq!(
        view::snap_clock(25.0, &sliver, false),
        19.98,
        "never below the clip's own start"
    );
}

#[test]
fn f4_5_s5_the_row_follows_the_playhead_and_selecting_one_seeks_to_its_lead_in() {
    // P.eng.narrationRunInSeconds
    assert_eq!(AUDITION_LEAD_SECONDS, 3.0);

    let entries = [line(10.0, "spoken")];
    assert_eq!(view::line_at(21.0, &entries), None);

    // Three seconds ahead of the line — and never back before the clip starts, where there is no video.
    assert_eq!(view::lead_in(0, &entries), 17.0);
    let early = [line(1.0, "spoken")];
    assert_eq!(
        view::lead_in(0, &early),
        10.0,
        "the clip's start rather than a second before it"
    );

    // Unless those seconds belong to the line before: then this line starts the preview.
    let two = [line(2.0, "first"), line(6.0, "second")];
    assert_eq!(view::lead_in(1, &two), 16.0);
    assert_eq!(
        view::line_at(15.0, &two),
        Some(0),
        "and 15 s really is the first line's"
    );
}

#[test]
fn f4_5_s6_the_square_stops_both_players_and_hands_the_triangle_back() {
    let stopped = view::stop();
    assert!(stopped.picture_paused);
    assert!(
        stopped.voice_paused,
        "the narration riding along stops with the picture"
    );
    assert!(!stopped.started);
    assert_eq!(stopped.play_button, view::PLAY_ICON);
    assert_eq!(view::PLAY_ICON, "\u{25b6}");
}

#[test]
fn f4_5_s7_a_failed_line_is_sticky_per_wav_until_its_own_button_retries_it() {
    let mut failed = view::Failed::default();
    assert!(!failed.holds("a.wav"), "nothing has failed yet");

    failed.add("a.wav");
    assert!(failed.holds("a.wav"));
    failed.add("a.wav");
    assert!(
        failed.holds("a.wav"),
        "remembering it twice is still one failure"
    );

    // The row's ▶ clears the failure first, so a second failure is noticed as one.
    assert!(failed.retry("a.wav"));
    assert!(!failed.holds("a.wav"));
    assert!(!failed.retry("a.wav"), "nothing was left to clear");

    // Keyed on the take: a re-edited line's fresh take is not refused for an older failure.
    failed.add("a.wav");
    assert!(!failed.holds("b.wav"));
}

/// The page stores this `playing()` as the state bar's answer.
#[test]
fn f4_5_s8_the_composed_press_answers_pause_refusal_or_a_start_second() {
    let clips = [seg(10.0, 20.0), seg(30.0, 40.0)];

    let paused = view::press_picture(true, &clips, Some(35.0), &covered());
    assert_eq!(paused, view::Pressed::Paused);
    assert!(
        !paused.playing(),
        "a pause leaves the preview not running -- the state stored must go false"
    );

    let empty = view::press_picture(false, &[], None, &covered());
    assert_eq!(
        empty,
        view::Pressed::Refused(view::NOTHING_TO_PREVIEW.to_string())
    );
    assert_eq!(
        view::NOTHING_TO_PREVIEW,
        "nothing to preview yet \u{2014} cut some clips first",
        "S1's sentence is the string the status line gets"
    );
    assert!(!empty.playing());

    let from_line = view::press_picture(false, &clips, Some(35.0), &covered());
    assert_eq!(from_line, view::Pressed::Playing { from: 35.0 });
    assert!(from_line.playing(), "this press leaves the preview running");

    let from_top = view::press_picture(false, &clips, None, &covered());
    assert_eq!(from_top, view::Pressed::Playing { from: 10.0 });

    // Clips exist but the cue lands off every covered span: the recording sentence, not the empty-cut one.
    let off_recording = view::press_picture(false, &clips, Some(35.0), &[(0.0, 12.0)]);
    assert_eq!(
        off_recording,
        view::Pressed::Refused(view::NO_RECORDING_AT_START.to_string())
    );
    assert_ne!(
        view::NO_RECORDING_AT_START,
        view::NOTHING_TO_PREVIEW,
        "an uncovered cue is not the same complaint as no clips"
    );
    assert!(
        !off_recording.playing(),
        "a refused cue must never set playing"
    );
}

/// F4.4's row ▶ path: the retry clears first, while a key nobody retried keeps answering mute.
#[test]
fn f4_5_s9_retrying_a_take_clears_its_key_so_the_next_attempt_is_allowed() {
    let mut failed = view::Failed::default();
    failed.add("take-7.wav");
    failed.add("take-9.wav");

    assert!(failed.holds("take-9.wav"));
    assert!(
        failed.holds("take-9.wav"),
        "sticky means sticky across repeat asks"
    );

    assert!(failed.retry("take-7.wav"), "there was a failure to clear");
    assert!(
        !failed.holds("take-7.wav"),
        "cleared, so the next synthesis may run"
    );
    assert!(
        failed.holds("take-9.wav"),
        "clearing one take must not free the others -- stickiness is per wav"
    );

    // ▶ on a take that never failed answers false: a first attempt, not a rescue.
    assert!(!failed.retry("never-failed.wav"));
    assert!(!failed.retry("take-7.wav"));

    failed.add("take-7.wav");
    assert!(
        failed.holds("take-7.wav"),
        "it failed again after the retry"
    );
    assert!(
        !failed.holds("take-7-edited.wav"),
        "a new take is not punished for its predecessor"
    );
}

#[test]
fn f4_5_s10_resume_lands_on_the_line_after_success_and_on_frozen_after_failure() {
    // Success resumes at the line's start: a hold can land mid-line and a shorter take would start past its end.
    assert_eq!(view::resume_after_synthesis(17.4, 16.0, true), 16.0);
    assert_eq!(view::resume_after_synthesis(17.4, 16.0, false), 17.4);
    // If the halves collapsed, the failure path would silently replay the line.
    assert_ne!(
        view::resume_after_synthesis(17.4, 16.0, true),
        view::resume_after_synthesis(17.4, 16.0, false)
    );

    let played_on = view::failed_playing_on(6);
    let sticky = view::sticky_failed(6);
    assert_eq!(played_on, "line 7 failed -- see log; playing on without it");
    assert!(
        played_on.contains("--"),
        "two hyphens, as the prototype writes them"
    );
    assert!(
        !played_on.contains('\u{2014}'),
        "not the sticky sentence's em dash"
    );
    assert_eq!(
        sticky,
        "line 7 failed to synthesize \u{2014} see log; its \u{25b6} retries"
    );
    assert!(
        sticky.contains('\u{2014}'),
        "the em dash belongs to this one"
    );
    assert!(
        sticky.contains('\u{25b6}'),
        "and it names the row's own button as the way out"
    );
    assert_ne!(
        played_on, sticky,
        "one is said once, the other every time round"
    );
    assert!(played_on.starts_with("line 7 ") && sticky.starts_with("line 7 "));
}

#[test]
fn f4_5_s11_stop_reports_both_players_stopped_and_play_returned() {
    let stopped = view::stop();
    assert!(stopped.picture_paused, "the picture stopped");
    assert!(
        stopped.voice_paused,
        "the narration riding along stopped with it"
    );
    assert!(
        !stopped.started,
        "nothing is left cued: the preview is ended, not parked"
    );
    assert_eq!(
        stopped.play_button,
        view::PLAY_ICON,
        "\u{25b6} is handed back, not kept"
    );

    assert_eq!(view::hand_play_back(stopped), Some(view::HANDED_BACK));
    assert_eq!(
        view::HANDED_BACK,
        "\u{25b6} is the step's again \u{2014} the preview stopped"
    );

    // The bar reads `None` as "do not hand ▶ back", so a half-stopped preview is not reported as ended.
    let voice_running = view::Stopped {
        voice_paused: false,
        ..stopped
    };
    assert_eq!(view::hand_play_back(voice_running), None);
    let picture_running = view::Stopped {
        picture_paused: false,
        ..stopped
    };
    assert_eq!(view::hand_play_back(picture_running), None);
    let still_cued = view::Stopped {
        started: true,
        ..stopped
    };
    assert_eq!(
        view::hand_play_back(still_cued),
        None,
        "a preview parked part-way is not 'stopped', so ▶ stays the preview's"
    );
}

#[test]
fn f4_5_s1_play_starts_at_the_line_else_the_red_line_else_the_next_clip() {
    let clips = [seg(10.0, 20.0), seg(30.0, 40.0)];
    let entries = [line(1.5, "a line two seconds into the first clip")];
    assert_eq!(
        view::cue_from(12.5, &clips, &entries),
        Some(11.5),
        "the line's own start"
    );
    assert_eq!(
        view::cue_from(35.0, &clips, &entries),
        Some(35.0),
        "the red line"
    );
    assert_eq!(
        view::cue_from(25.0, &clips, &entries),
        Some(30.0),
        "the next clip"
    );
    assert_eq!(
        view::cue_from(0.0, &clips, &entries),
        Some(10.0),
        "before the cut: its first clip"
    );
    assert_eq!(view::cue_from(45.0, &clips, &entries), None, "past the cut");
    assert_eq!(
        view::press_picture(
            false,
            &clips,
            view::cue_from(35.0, &clips, &entries),
            &covered()
        ),
        view::Pressed::Playing { from: 35.0 }
    );
}

/// The slider's clock: a cut second back to the recordings' second, the inverse of `cut_play::cut_time`.
#[test]
fn f4_5_the_cut_clock_converts_both_ways() {
    let clips = [seg(10.0, 20.0), seg(30.0, 40.0)];
    for session in [10.0, 15.0, 30.0, 39.5] {
        let cut = naivepost::cut_play::cut_time(&clips, session).expect("inside a clip");
        assert_eq!(naivepost::cut_play::session_time(&clips, cut), session);
    }
    assert_eq!(naivepost::cut_play::session_time(&clips, 12.0), 32.0);
    assert_eq!(
        naivepost::cut_play::session_time(&clips, 25.0),
        40.0,
        "past the cut: its last second"
    );
}
