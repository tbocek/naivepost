//! P.policy.narratorSlots (spec/10-parameters.md, default 4): how many voices a session can name, read by
//! [`naivepost::run`] when ▶ freezes the sources and by [`naivepost::sources`] on tagging and load.

use crate::common;
use crate::common::params::{self, Family};
use common::source_row as row;
use naivepost::narrate_rules as rules;
use naivepost::project::Project;
use naivepost::run::{self, NARRATOR_SLOTS};
use naivepost::sources;

/// One untagged row per slot, plus one extra — the case with no room left.
fn untagged(count: usize) -> Project {
    Project {
        sources: (0..count)
            .map(|i| row(&format!("voice{i}.wav"), false, 0))
            .collect(),
        ..Default::default()
    }
}

#[test]
fn p_policy_narratorslots_s1_four_slots_and_the_policy_family() {
    // Voices beyond the slots stay untagged and are still transcribed.
    assert_eq!(NARRATOR_SLOTS, 4);
    assert_eq!(params::family("P.policy.narratorSlots"), Family::Policy);
    // Unrowed by design: neither §04#4 nor §07#4 names this id; the number lives in run::NARRATOR_SLOTS.
    assert!(
        params::find("P.policy.narratorSlots").is_none(),
        "unrowed by design; see NARRATOR_SLOTS' doc comment"
    );
    // A sibling policy value IS rowed, so the omission reads as deliberate rather than missing.
    let caption_floor = crate::common::params_narrate::rows()
        .into_iter()
        .chain(params::cut())
        .find(|param| param.id == "P.policy.captionMinSeconds");
    assert!(caption_floor.is_some(), "another P.policy.* id has a row");
}

#[test]
fn p_policy_narratorslots_s2_only_these_numbers_are_slots() {
    for slot in 1..=NARRATOR_SLOTS as u32 {
        assert!(run::is_slot(slot), "{slot} is a slot");
    }
    assert!(!run::is_slot(0));
    assert!(!run::is_slot(NARRATOR_SLOTS as u32 + 1));
    assert!(!run::is_slot(99));
    assert_eq!(run::slot_index(1), Some(0));
    assert_eq!(
        run::slot_index(NARRATOR_SLOTS as u32),
        Some(NARRATOR_SLOTS - 1)
    );
    assert_eq!(run::slot_index(0), None);
    assert_eq!(run::slot_index(NARRATOR_SLOTS as u32 + 1), None);
}

#[test]
fn p_policy_narratorslots_s3_the_snapshot_holds_one_place_per_slot() {
    let project = Project {
        sources: vec![
            row("cam.mkv", true, 1),
            row("mic.wav", false, 3),
            row("screen.mkv", false, 0),
        ],
        ..Default::default()
    };
    let snap = run::snapshot_sources(&project);
    assert_eq!(snap.narrators.len(), NARRATOR_SLOTS);
    assert_eq!(snap.narrators[0].as_deref(), Some("cam.mkv"));
    assert_eq!(snap.narrators[1], None);
    assert_eq!(snap.narrators[2].as_deref(), Some("mic.wav"));
    assert_eq!(snap.narrators[NARRATOR_SLOTS - 1], None);
    // A wild slot in the file takes nothing at all rather than writing out of bounds.
    let wild = Project {
        sources: vec![row("odd.wav", false, NARRATOR_SLOTS as u32 + 2)],
        ..Default::default()
    };
    let frozen = run::snapshot_sources(&wild);
    assert_eq!(frozen.narrators.len(), NARRATOR_SLOTS, "still four places");
    assert!(
        frozen.narrators.iter().all(Option::is_none),
        "a slot past the bound holds nobody"
    );
}

#[test]
fn p_policy_narratorslots_s4_voice_ids_name_no_slot_past_the_bound() {
    assert_eq!(rules::narrator_slot("narrator2"), Some(2));
    assert_eq!(
        rules::narrator_slot(&format!("narrator{NARRATOR_SLOTS}")),
        Some(NARRATOR_SLOTS)
    );
    // One past it names nothing, which is why the picker goes empty rather than inventing a voice.
    assert_eq!(
        rules::narrator_slot(&format!("narrator{}", NARRATOR_SLOTS + 1)),
        None
    );
}

#[test]
fn p_policy_narratorslots_s5_the_cycle_walks_every_voice_then_back_to_one() {
    // The cycle has no "no voice": every recording is somebody; voices are not exclusive.
    let mut project = untagged(2);
    project.sources[0].narrator = 1;
    project.sources[1].narrator = 1;
    let given: Vec<u32> = (0..NARRATOR_SLOTS)
        .map(|_| sources::cycle_narrator(&mut project, 0))
        .collect();
    let expected: Vec<u32> = (2..=NARRATOR_SLOTS as u32).chain([1]).collect();
    assert_eq!(given, expected, "cycling 1..N and back to 1");
    assert_eq!(
        project.sources[1].narrator, 1,
        "the other row keeps its voice"
    );
}

#[test]
fn p_policy_narratorslots_s6_a_slot_past_the_bound_is_voice_one_on_load() {
    let too_many = NARRATOR_SLOTS as u32 + 1;
    let mut project = Project {
        sources: vec![
            row("cam.mkv", true, 1),
            row("extra.wav", false, too_many),
            row("older.wav", false, 0),
        ],
        ..Default::default()
    };
    let mut report: Vec<String> = Vec::new();
    sources::clean_on_load(&mut project, &mut report);
    // An older file's 0 ("no voice") is voice 1 now, and unsaid: it is no mistake of the person's.
    assert_eq!(project.sources[2].narrator, 1, "a 0 reads as voice 1");
    assert!(
        !report.iter().any(|line| line.contains("older.wav")),
        "the 0 goes unsaid: {report:?}"
    );
    // A voice that does not exist cannot be held, and there is no "no voice", so the row goes to voice 1.
    assert_eq!(project.sources[1].narrator, 1);
    assert!(
        report
            .iter()
            .any(|line| line.contains(&format!("voice {too_many} is past the last one"))),
        "{report:?}"
    );
    assert_eq!(project.sources[0].narrator, 1);
}

#[test]
fn p_policy_narratorslots_s7_a_video_with_a_voice_is_film_not_a_narrator_mic() {
    // Only an audio recording with a voice number is a narrator microphone (heard by the app, not the video).
    let project = Project {
        sources: vec![
            row("cam.mkv", true, 1),
            row("cam2.mkv", true, 1),
            row("mic.wav", false, 1),
            row("room.wav", false, 0),
        ],
        ..Default::default()
    };
    let mic: Vec<bool> = project
        .sources
        .iter()
        .map(sources::is_narrator_mic)
        .collect();
    assert_eq!(mic, [false, false, true, false]);
    // Voice 1's recording is its dedicated microphone when there is one, else the first with that number.
    assert_eq!(sources::narrator_of(&project, 1), Some("mic.wav"));
    let cameras_only = Project {
        sources: vec![row("cam.mkv", true, 1), row("cam2.mkv", true, 1)],
        ..Default::default()
    };
    assert_eq!(sources::narrator_of(&cameras_only, 1), Some("cam.mkv"));
    // The transcript step writes commentary only for the microphone.
    let stage = naivepost::fix_call::stage(&project);
    let commentary: Vec<&str> = stage
        .tasks
        .iter()
        .filter(|task| task.args.len() >= 3)
        .map(|task| task.args[2].as_str())
        .collect();
    assert_eq!(commentary, ["0", "0", "1", "0"]);
}
