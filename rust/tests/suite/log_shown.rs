//! 03-shell §1 (new) "The log shows what matters": the pane leaves out what repeats per frame and per recording.

use naivepost::log_shown;

fn lines(of: &[&str]) -> Vec<String> {
    of.iter().map(|each| each.to_string()).collect()
}

#[test]
fn sec_03_shell_1_the_log_pane_leaves_out_what_repeats() {
    let record = lines(&[
        ">>> frames \u{2014} stage 2 of 6",
        "    ffmpeg -ss 0.25 -i a.mkv -frames:v 1 -q:v 2 f.jpg",
        "    /opt/ff/ffprobe -show_entries format=duration a.mkv",
        "extracting frames 1/8",
        ">>> [a] stutters: 2 visible freeze(s), 8 a minute, up to 117 ms (the longest at 00:04)",
        "extracting frames 2/8",
        ">>> [a] stutters: 3 visible freeze(s), 4 a minute, up to 90 ms (the longest at 01:12)",
        ">>> [a] 311 frames, 4 scene changes",
        "extracting frames 1/8",
        ">>> [b] stutters: 8 visible freeze(s), 3 a minute, up to 134 ms (the longest at 01:56)",
        ">>> [b] 801 frames, 12 scene changes",
        "!!! [c] text gate: the model did not answer (timeout) -- the pixel pass's scenes stay",
        ">>> [c] 52 frames, 0 scene changes",
        ">>> describe \u{2014} stage 4 of 6",
        ">>> [a] 311 frames, 4 scene changes",
        "    a.jpg scaled without a measurable width: no ffprobe at ffprobe",
        "!!! describe failed \u{2014} a: no answer",
    ]);
    assert_eq!(
        log_shown::shown(&record),
        lines(&[
            ">>> frames \u{2014} stage 2 of 6",
            // The first recording's lines stand for the stage; the second's are the same sentences.
            ">>> [a] stutters: 2 visible freeze(s), 8 a minute, up to 117 ms (the longest at 00:04)",
            ">>> [a] 311 frames, 4 scene changes",
            // A warning is always shown, and what follows it starts fresh.
            "!!! [c] text gate: the model did not answer (timeout) -- the pixel pass's scenes stay",
            ">>> [c] 52 frames, 0 scene changes",
            ">>> describe \u{2014} stage 4 of 6",
            ">>> [a] 311 frames, 4 scene changes",
            "    a.jpg scaled without a measurable width: no ffprobe at ffprobe",
            "!!! describe failed \u{2014} a: no answer",
        ])
    );
}

#[test]
fn sec_03_shell_1_the_log_pane_only_ever_grows_at_its_end() {
    let record = lines(&[
        ">>> [a] ASR (qwen3-asr)",
        ">>> [b] ASR (qwen3-asr)",
        ">>> align \u{2014} stage 2 of 6",
        ">>> [a] 12 segments",
        ">>> [b] 3 segments",
        "!!! [b] align: failed -- the ASR's own times stand",
    ]);
    for upto in 0..record.len() {
        let shorter = log_shown::shown(&record[..upto]);
        let longer = log_shown::shown(&record[..upto + 1]);
        assert_eq!(&longer[..shorter.len()], &shorter[..], "at {upto}");
    }
    assert_eq!(
        log_shown::stage_line("describe", 4, 6),
        ">>> describe \u{2014} stage 4 of 6"
    );
    assert!(log_shown::is_command("    ffmpeg -y -i a b"));
    assert!(log_shown::is_progress("extracting frames 3/8"));
    assert!(!log_shown::is_progress("!!! describe failed at 3/8"));
    assert!(!log_shown::is_progress(">>> frames \u{2014} stage 2 of 6"));
    assert!(!log_shown::is_command("  this run's exchanges: llm/x.html"));
    assert_eq!(
        log_shown::recording_shape(">>> [a b] 12.5 s of audio"),
        log_shown::recording_shape(">>> [c] 3 s of audio")
    );
    assert_eq!(log_shown::recording_shape("!!! [a] align: x"), None);
}
