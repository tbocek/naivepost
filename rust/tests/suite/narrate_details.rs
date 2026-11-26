//! §07-narrate §6: the details confirmed against the code, one test per bullet.

use crate::common;
use crate::common::params::Param;
use common::entry_at as entry;
use naivepost::cut::Seg;
use naivepost::narrate_details as det;
use naivepost::narrate_pass as pass;
use naivepost::narrate_reply as reply;
use naivepost::narrate_rules as rules;
use naivepost::narrate_screen as screen;
use naivepost::narration::{Narration, Silent};

const ITEM: &str = "sec_07_narrate_6_details_confirmed_against_the_code_verification_pass";

fn seg(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        dur: e - s,
        ins: "media/clip.mp4".to_string(),
        ..Default::default()
    }
}

/// An id's value as §10's catalogue spells it.
fn spelled(rows: &[Param], id: &str) -> Option<String> {
    rows.iter()
        .find(|row| row.id == id)
        .map(|row| row.spelled.clone())
}

#[test]
fn sec_07_narrate_6_details_confirmed_against_the_code_verification_pass_s1_previous_and_silent_and_captions(
) {
    assert_eq!(
        ITEM,
        "sec_07_narrate_6_details_confirmed_against_the_code_verification_pass"
    );
    // Four leading spaces: the line hangs under the step's own line.
    assert_eq!(
        det::previous_kept_log("proj.naivepost/narrate/narration.prev.json"),
        "    the narration it replaced is kept at proj.naivepost/narrate/narration.prev.json"
    );

    // The silent marker goes with the narration it was written against: one real entry makes it a clip with a line.
    let record = Narration {
        entries: vec![entry(0.0, 10.0, 0.0, "the replacement's own line")],
        silent: vec![Silent { s: 0.0, e: 10.0 }],
    };
    assert!(record.is_silent(0.0, 10.0));
    assert!(record.has_line(0.0, 10.0));

    // §6 [F4.1]: a captions-only voice speaks nothing, yet progress counts clips, so the bar still closes.
    assert!(rules::voice_is_captions(
        naivepost::narrate_screen::CAPTIONS
    ));
    assert_eq!(naivepost::narrate_run::writing(2, 2), "writing 2/2 clips");
}

#[test]
fn sec_07_narrate_6_details_confirmed_against_the_code_verification_pass_s2_validation_forward_only(
) {
    assert_eq!(
        ITEM,
        "sec_07_narrate_6_details_confirmed_against_the_code_verification_pass"
    );

    let segs = [seg(0.0, 10.0), seg(10.0, 20.0), seg(20.0, 30.0)];
    assert_eq!(
        reply::clip_without_entry(2, &segs),
        "clip 3 (20.0-30.0) got no entry"
    );
    assert_eq!(
        pass::missing_clip_fault(3, 20.0, 30.0),
        "clip 3 (20.0-30.0) got no entry"
    );
    assert_eq!(
        pass::no_line_fault(),
        "every clip came back with no line at all"
    );

    // Forward-only: a reply walking back to an earlier clip is refused, not re-sorted.
    assert!(reply::unmatched_entry_fault(0.0, 10.0).contains("out of order"));

    assert_eq!(
        pass::rejected_log(2, &pass::missing_clip_fault(3, 20.0, 30.0)),
        ">>> narration attempt 2 rejected: clip 3 (20.0-30.0) got no entry"
    );

    // §10's word floor and ceiling per second of video.
    assert_eq!(pass::word_ceiling(5.0), 8);
    assert_eq!(pass::word_ceiling(120.0), 30);
    let rows = crate::common::params_narrate::rows();
    assert_eq!(
        spelled(&rows, "P.policy.narrationMinWords").as_deref(),
        Some("8")
    );
    assert_eq!(
        spelled(&rows, "P.policy.narrationMaxWords").as_deref(),
        Some("30")
    );
    assert_eq!(
        pass::MIN_WORDS as f64 * pass::WORDS_PER_SECOND / pass::WORDS_PER_SECOND,
        8.0
    );

    // Entries on one clip play in offset order whatever order they arrived in (`Narration::sort`).
    let mut record = Narration {
        entries: vec![
            entry(10.0, 20.0, 1.0, "the later clip"),
            entry(0.0, 10.0, 4.0, "said second in the first clip"),
            entry(0.0, 10.0, 1.0, "said first"),
        ],
        ..Default::default()
    };
    record.sort();
    let at: Vec<f64> = record.entries.iter().map(|line| line.at).collect();
    assert_eq!(at, vec![1.0, 4.0, 1.0]);

    // A placement stays inside the clip, never on its last second; none means the clip's head.
    assert_eq!(pass::at_offset(2.5, 10.0), 2.5);
    assert_eq!(pass::at_offset(0.0, 10.0), 0.0);
    assert_eq!(pass::at_offset(12.0, 10.0), 9.0);
}

#[test]
fn sec_07_narrate_6_details_confirmed_against_the_code_verification_pass_s3_inputs_tooltip() {
    assert_eq!(
        ITEM,
        "sec_07_narrate_6_details_confirmed_against_the_code_verification_pass"
    );
    assert_eq!(det::stale_mark(1, 0), "1 clip unwritten");
    assert_eq!(det::stale_mark(0, 1), "1 line off the cut");

    assert_eq!(pass::CONTEXT_SECONDS, 4.0);
    assert_eq!(
        det::timeline_line(688).unwrap(),
        "prepare/transcript/session.tsv \u{2014} 688 lines; the ones falling inside a clip (\u{b1}4 s) go with that clip"
    );
    assert_eq!(det::timeline_line(0), None);
    assert_eq!(
        det::cut_detail(2, 120.0),
        "cut/cut.json \u{2014} 2 clips, 02:00 of video to write for"
    );
    assert_eq!(
        det::voice_line("Mira", -1.5),
        "Spoken by Mira at -1.5 semitones (narrate/voice_ref.wav)"
    );

    let tip = det::inputs_tooltip(
        2,
        120.0,
        "the cut changed",
        688,
        "a demo of the app",
        Some(("Mira", -1.5)),
    );
    let rows: Vec<&str> = tip.split("\n\n").collect();
    assert_eq!(rows.len(), 5, "{tip}");
    assert_eq!(
        rows[1],
        "\u{26a0} the cut changed \u{2014} \u{25b6} writes the narration again"
    );
    assert_eq!(rows[2], det::timeline_line(688).unwrap());
    assert_eq!(
        rows[3],
        "Session context (Describe), sent with the narration:\na demo of the app"
    );

    assert_eq!(
        screen::inputs_readout(4, 95.0, 3, 2, true, true),
        "4 clip(s) \u{b7} 01:35 \u{b7} \u{26a0} 3 clip(s) unwritten, 2 line(s) off the cut"
    );
    assert_eq!(
        screen::inputs_readout(4, 95.0, 0, 0, false, true),
        "4 clip(s) \u{b7} 01:35 \u{b7} no timeline"
    );
    assert_eq!(
        screen::inputs_readout(0, 0.0, 0, 0, true, false),
        det::NO_CUT_LINE
    );
    assert_eq!(
        screen::outputs_readout(),
        "narrate/ \u{2014} narration.json, the voice reference and the synthesis cache"
    );
}

#[test]
fn sec_07_narrate_6_details_confirmed_against_the_code_verification_pass_s5_reference_build_log() {
    assert_eq!(
        ITEM,
        "sec_07_narrate_6_details_confirmed_against_the_code_verification_pass"
    );
    // The bar separates the two kinds of reference (they fail differently), so exactly one half appears.
    assert_eq!(
        det::reference_build_log(13.4, 41, 0, "rec-2025-08-14"),
        ">>> voice reference built: 13.4 s, 41 words from rec-2025-08-14"
    );
    assert_eq!(
        det::reference_build_log(13.4, 41, 3, "rec-2025-08-14"),
        ">>> voice reference built: 13.4 s, 3 hand-picked take(s) from rec-2025-08-14"
    );

    assert_eq!(
        det::reference_convert_log("guest.wav"),
        "guest.wav is not mono PCM \u{2014} converting it with ffmpeg"
    );

    // The ranking itself is F4.6's; here only its five numbers, catalogued once each in §07's section.
    let rows = crate::common::params_narrate::rows();
    assert_eq!(
        spelled(&rows, "P.machine.refWantSeconds").as_deref(),
        Some("14")
    );
    assert_eq!(spelled(&rows, "P.eng.refPadSeconds").as_deref(), Some("2"));
    assert_eq!(
        spelled(&rows, "P.eng.refMinWordsPerSecond").as_deref(),
        Some("1.5")
    );
}
