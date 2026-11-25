//! The session §12 §4's live walk-back checks dial: two recordings, each with words under its own lane, split by a
//! seam-short gap that `words_cut` leaves open and `close_holes` shuts. Numbers are set against `src/suggest.rs`.

use naivepost::layout::Tree;
use naivepost::project::Project;
use naivepost::timeline::Recording;
use naivepost::wave::Wave;

use crate::suite::_f2_14_press_fixture::Fixture;

/// 5 Hz: every peak covers 0.2 s, so the silence edges land on exact buckets (`wave::encode` keeps whole hertz).
const HZ: f64 = 5.0;
const LOUD: u8 = 200;
/// No hand shift and no offset, so a file second is a session second.
pub const SCENE_GAP_START: f64 = 6.0;
/// Over `SILENCE_MIN_SECONDS` (0.4 s) so it is a place to cut, under `SEAM_MAX_SECONDS` (1.5 s) so the walk may
/// close it, and under `DEAD_AIR_MAX_SECONDS` (8 s) so `remove_dead_air` leaves it to the walk.
pub const GAP_SECONDS: f64 = 1.0;
/// Just before the scene stops at 5.0 (`runs_of` keeps `t < span.1`); with the 0.4 s trim reach the run stops at 4.9.
pub const FIRST_LAST: f64 = 4.5;
/// Lands at 6.1, 1.2 s after the first trimmed run: under `SEAM_MAX_SECONDS`, over the 0.4 s silence floor.
pub fn second_first_local() -> f64 {
    0.1
}
pub fn first_word() -> f64 {
    1.0
}

/// Stamped at the session's zero, five seconds long.
pub const LANE_A: &str = "2026-05-01 10-00-00";
/// Stamped at session second 6.0 (`SCENE_GAP_START`), 24 seconds long.
pub const LANE_B: &str = "2026-05-01 10-00-06";

/// Separate spans: [`timeline::filmed_runs`] merges touching ones, and `close_holes` needs two separated runs.
pub fn tape() -> Vec<Recording> {
    vec![
        Recording {
            base: LANE_A.to_string(),
            start: 0.0,
            end: SCENE_GAP_START - GAP_SECONDS,
        },
        Recording {
            base: LANE_B.to_string(),
            start: SCENE_GAP_START,
            end: 30.0,
        },
    ]
}

/// Called right before a words cut reads the tape: the window publishes its own from the project it was built with.
pub fn publish_tape() {
    naivepost::ui::set_session_recordings(&tape());
}

/// The same two spans as the tape, so the page's base and the words' recordings agree.
pub fn base_cut() -> naivepost::cut::Cut {
    naivepost::cut::Cut {
        segs: vec![
            naivepost::cut::Seg {
                s: 0.0,
                e: SCENE_GAP_START - GAP_SECONDS,
                cam: 0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: SCENE_GAP_START,
                e: 30.0,
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// `cam0` words for the trim, one mark outside both trimmed spans (§1's fourth row wants a materialisation), and a
/// wave cache whose envelope measures the gap as silence.
pub fn words_fixture(tag: &str) -> Fixture {
    let mut f = Fixture::fresh(tag)
        .with_timeline()
        .with_words_on(LANE_A, &[("hello", first_word()), ("there", FIRST_LAST)])
        // B's file seconds on the session clock: `second_first_local` → 6.1 and 3.0 → 9.0.
        .with_words_on(LANE_B, &[("half", second_first_local()), ("end", 3.0)])
        .with_marks(&[crate::suite::_f2_14_press_fixture::retake(25.0, 26.0)]);
    f.project = write_recordings(&f.tree, &f.project);
    f
}

/// Both recordings as files, sound throughout, their envelopes written by the program's own writer, and the
/// project's footage rows naming them. Returns the project as rewritten.
fn write_recordings(tree: &Tree, project: &Project) -> Project {
    std::fs::create_dir_all(tree.sources_dir()).expect("sources folder");
    let mut next = project.clone();
    next.sources = Vec::new();
    for recording in tape() {
        let name = format!("{}.mkv", recording.base);
        let path = tree.sources_dir().join(&name);
        std::fs::write(&path, [7u8; 4_096]).expect("recording file");
        let meta = std::fs::metadata(&path).expect("recording stats");
        let mtime = meta
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let wave = Wave {
            hz: HZ,
            chans: vec![vec![
                LOUD;
                ((recording.end - recording.start) * HZ) as usize
            ]],
        };
        naivepost::wave::write(tree, &recording.base, &wave, meta.len() as i64, mtime)
            .expect("write the wave cache");
        next.sources.push(naivepost::project::Source {
            path: format!("project:sources/{name}"),
            footage: true,
            ..Default::default()
        });
    }
    let json = serde_json::to_string_pretty(&next).expect("project serialises");
    std::fs::write(tree.dir().join(naivepost::project::PROJECT_FILE), json)
        .expect("rewrite naivepost.json with the footage rows");
    next
}
