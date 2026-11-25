//! §02-services.md §2 Model roles, the diarization row (s3): [`naivepost::diar_scan::run`] walks the 90 → 45 → 25 s
//! ladder when a window cannot hold its own anchor, driven here by a fake ask.

use naivepost::diar_scan::{self, Rung};
use naivepost::diarize;
use naivepost::requests::Turn;
use naivepost::transcribe::SAMPLE_RATE;

fn turn(slot: u32, from: f64, to: f64) -> Turn {
    Turn {
        start_sample: (from * SAMPLE_RATE as f64) as u64,
        end_sample: (to * SAMPLE_RATE as f64) as u64,
        speaker_id: slot,
    }
}

/// Turns long enough to count as a voice (`diarize::ANCHOR_MIN_SECONDS`) rather than a flicker.
fn speaks(slot: u32, from: f64, every: f64, seconds: f64, times: usize) -> Vec<Turn> {
    (0..times)
        .map(|at| {
            turn(
                slot,
                from + at as f64 * every,
                from + at as f64 * every + seconds,
            )
        })
        .collect()
}

/// Seven voices, each a quarter of the window (`diarize::anchor_per`): the anchor leaves nothing on any rung.
fn crowded_room() -> Vec<Turn> {
    let mut turns = speaks(0, 1.0, 8.0, 6.0, 4);
    for slot in 1..7 {
        turns.extend(speaks(slot, 2.0 + slot as f64, 8.0, 6.0, 4));
    }
    turns
}

/// A two-voice room any rung can hold.
fn quiet_room() -> Vec<Turn> {
    let mut turns = speaks(0, 1.0, 8.0, 6.0, 4);
    turns.extend(speaks(1, 3.0, 8.0, 6.0, 4));
    turns
}

/// One entry per ask, each the size of window that ask was about.
#[derive(Default)]
struct Recorder {
    asked: std::sync::Arc<std::sync::Mutex<Vec<f64>>>,
    calls: std::sync::Arc<std::sync::Mutex<usize>>,
}

impl Recorder {
    fn new() -> Self {
        Self::default()
    }

    /// The rungs asked about, in order; rounded, as a recording's last window ends at e.g. 25.000…4.
    fn trail(&self) -> Vec<u32> {
        self.asked
            .lock()
            .expect("the recorder")
            .iter()
            .map(|width| width.round() as u32)
            .collect()
    }

    fn call(&self) -> usize {
        let mut calls = self.calls.lock().expect("the counter");
        *calls += 1;
        *calls - 1
    }
}

type Scanned = Result<Vec<Vec<Turn>>, String>;

/// Answers the rungs in `refuse` with the room no such window can anchor, every other rung with `turns`.
fn fake<'a>(
    turns: Vec<Turn>,
    refuse: Vec<u32>,
    recorder: &'a Recorder,
) -> impl FnMut(&[(f64, f64)]) -> Scanned + 'a {
    let asked = recorder.asked.clone();
    move |windows: &[(f64, f64)]| {
        let width = windows
            .iter()
            .map(|(from, to)| to - from)
            .fold(0.0f64, f64::max);
        asked.lock().expect("the recorder").push(width);
        if refuse.contains(&(width.round() as u32)) {
            return Ok(windows.iter().map(|_| crowded_room()).collect());
        }
        Ok(windows.iter().map(|_| turns.clone()).collect())
    }
}

/// Refusals by order of ask rather than window size: the first `refusals` asks get the room nothing can anchor.
fn fake_by_order<'a>(
    turns: Vec<Turn>,
    refusals: usize,
    recorder: &'a Recorder,
) -> impl FnMut(&[(f64, f64)]) -> Scanned + 'a {
    move |windows: &[(f64, f64)]| {
        let call = recorder.call();
        recorder.asked.lock().expect("the recorder").push(
            windows
                .iter()
                .map(|(from, to)| to - from)
                .fold(0.0f64, f64::max),
        );
        if call < refusals {
            return Ok(windows.iter().map(|_| crowded_room()).collect());
        }
        Ok(windows.iter().map(|_| turns.clone()).collect())
    }
}

fn no_placements() -> impl FnMut((f64, f64), &diarize::Anchor) -> Result<Vec<Turn>, String> {
    |_, _: &diarize::Anchor| Ok(vec![])
}

#[test]
fn sec_02_services_2_model_roles_s3_ladder_is_the_shipped_three_rungs_biggest_first() {
    assert_eq!(diarize::ladder(), &[90.0, 45.0, 25.0]);
}

#[test]
fn sec_02_services_2_model_roles_s3_ladder_a_fitting_room_is_asked_about_once_at_the_top_rung() {
    let recorder = Recorder::new();
    let rung = diar_scan::run(
        600.0,
        "sortformer-diar",
        "talk",
        fake(quiet_room(), vec![], &recorder),
        no_placements(),
        |_| (),
    )
    .expect("the top rung fits a two-voice room");

    assert_eq!(recorder.trail(), vec![90], "one ask, at the biggest window");
    assert_eq!(rung.window, 90.0);
    // Pass 1 strides two thirds of the window (`P.machine.diarHopShare`): 600 s is ten 90 s windows.
    assert_eq!(
        rung.scan.len(),
        10,
        "90 s windows over 600 s at a two-thirds stride"
    );
    assert!(
        !rung.turns.is_empty(),
        "the rung's answers are the turns the run gets"
    );
}

#[test]
fn sec_02_services_2_model_roles_s3_ladder_moves_on_past_a_rung_whose_anchor_eats_the_window() {
    let recorder = Recorder::new();
    let rung = diar_scan::run(
        600.0,
        "sortformer-diar",
        "talk",
        fake_by_order(quiet_room(), 1, &recorder),
        no_placements(),
        |_| (),
    )
    .expect("the rung that fits serves after a refusal");

    assert_eq!(
        recorder.trail(),
        vec![90, 45],
        "asked in ladder order, stopping where it served"
    );
    assert_eq!(
        rung.window, 45.0,
        "the rung that planned is the rung that serves"
    );
    assert!(
        !rung.turns.is_empty(),
        "the serving rung's answers are the turns the run gets"
    );
}

#[test]
fn sec_02_services_2_model_roles_s3_ladder_refused_everywhere_names_the_model_and_the_numbers() {
    let recorder = Recorder::new();
    // The plan refuses at every rung the walk tries before failing.
    let why = diar_scan::run(
        600.0,
        "sortformer-diar",
        "talk",
        fake(crowded_room(), vec![], &recorder),
        no_placements(),
        |_| (),
    )
    .expect_err("no rung can hold six voices' anchor");

    assert_eq!(
        recorder.trail(),
        vec![90, 45, 25],
        "every rung was tried before failing"
    );
    assert!(why.contains("sortformer-diar"), "the model is named: {why}");
    assert!(
        why.contains("anchor too long (") && why.ends_with(" s of 25 s window)"),
        "both numbers of the last refusal are in it: {why}"
    );
}

#[test]
fn sec_02_services_2_model_roles_s3_ladder_returns_the_serving_rungs_answers() {
    let recorder = Recorder::new();
    let served = speaks(7, 2.0, 8.0, 6.0, 3);
    let rung: Rung = diar_scan::run(
        600.0,
        "sortformer-diar",
        "talk",
        fake_by_order(served.clone(), 1, &recorder),
        no_placements(),
        |_| (),
    )
    .expect("the next rung holds the anchor the top one could not");

    assert_eq!(
        recorder.trail(),
        vec![90, 45],
        "stopped at the rung that served"
    );

    assert_eq!(rung.window, 45.0, "the 90 s rung refused");
    // One voice (the server's slot 7 is the session's first voice, 0): the rung's windows are linked, not stacked.
    assert!(
        rung.turns.iter().all(|turn| turn.speaker_id == 0),
        "every turn came from the serving rung's answer: {:?}",
        rung.turns
    );
    assert_eq!(
        rung.turns.len(),
        served.len(),
        "the serving rung's answer, once"
    );
}
