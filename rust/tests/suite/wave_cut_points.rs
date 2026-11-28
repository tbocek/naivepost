//! §02-services §4.1, no aligner: the Cut page's cut points come off the waveform — the envelope read off
//! `cache/waves`, the row a band belongs to, and the settings question that picks the mode.

use naivepost::cut_wave_edges as wave_edges;
use naivepost::wave::{self, Wave};

/// A real file, so the cache's stamps come from the recording, never from the cache being checked.
fn recording(tree: &naivepost::layout::Tree, name: &str) -> std::path::PathBuf {
    let path = tree.sources_dir().join(name);
    std::fs::create_dir_all(tree.sources_dir()).unwrap();
    std::fs::write(&path, [7u8; 4_096]).unwrap();
    path
}

fn source(path: &str, footage: bool) -> naivepost::project::Source {
    naivepost::project::Source {
        path: path.to_string(),
        footage,
        ..Default::default()
    }
}

const HZ: f64 = 5.0;
/// 0.6 s of silence at 5 Hz, over `SILENCE_MIN_SECONDS`, so each run is a silence one may cut in.
const RUN_BUCKETS: usize = 3;
/// Kept well over `TOLERANCE_SECONDS`, so the refusal case cannot land in reach by accident.
const NOISE_SECONDS: f64 = 20.0;
const LOUD: u8 = 200;
/// `dbfs(0)` is minus infinity: the only byte under the −35 dB floor (a byte of 1 is already 0 dB).
const QUIET: u8 = 0;

/// The mode's private `dbfs`: the byte is its own amplitude, `20·log10(peak)`.
fn dbfs(peak: u8) -> f64 {
    if peak == 0 {
        return f64::NEG_INFINITY;
    }
    20.0 * f64::from(peak).ln() / 10.0_f64.ln()
}

fn envelope_wave() -> Wave {
    let mut peaks = vec![QUIET; RUN_BUCKETS];
    peaks.extend(std::iter::repeat_n(LOUD, (NOISE_SECONDS * HZ) as usize));
    peaks.extend(vec![QUIET; RUN_BUCKETS]);
    Wave {
        hz: HZ,
        chans: vec![peaks],
    }
}

const BUCKET: f64 = 1.0 / HZ;
fn noise_start(at: f64) -> f64 {
    at + RUN_BUCKETS as f64 * BUCKET
}
/// Inside the second silent run, where the wave still has peaks to answer from.
fn near_tail(at: f64) -> f64 {
    noise_end(at) + RUN_BUCKETS as f64 * BUCKET / 2.0
}
fn noise_end(at: f64) -> f64 {
    noise_start(at) + NOISE_SECONDS
}

fn tree_with_cache(
    tag: &str,
    lane: &str,
    at: f64,
) -> (std::path::PathBuf, naivepost::layout::Tree) {
    let root =
        std::env::temp_dir().join(format!("naivepost-wave-edges-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    let tree = naivepost::layout::Tree::new(&dir).unwrap();
    let file = recording(&tree, "lecture.mkv");
    let meta = std::fs::metadata(&file).unwrap();
    let mtime = meta
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    // The cache is stamped against this file; a test wanting a later `at` shifts the expected seconds instead.
    let _ = at;
    wave::write(&tree, lane, &envelope_wave(), meta.len() as i64, mtime).unwrap();
    (root, tree)
}

fn sources() -> naivepost::project::Project {
    naivepost::project::Project {
        sources: vec![source("project:sources/lecture.mkv", true)],
        ..Default::default()
    }
}

#[test]
fn sec_02_services_4_degraded_modes_s15_an_envelope_off_the_cache_gives_the_band_its_silences() {
    // The fixture proves itself first, or this would test a wave that is all silence.
    assert!(
        dbfs(QUIET) <= wave_edges::SILENCE_THRESHOLD_DB,
        "{} dB",
        dbfs(QUIET)
    );
    assert!(dbfs(LOUD) > wave_edges::SILENCE_THRESHOLD_DB);
    assert!(
        RUN_BUCKETS as f64 / HZ >= wave_edges::SILENCE_MIN_SECONDS,
        "each quiet run must reach the minimum"
    );
    const {
        assert!(
            NOISE_SECONDS > wave_edges::TOLERANCE_SECONDS,
            "the noise outstretches the reach"
        )
    };

    let (_root, tree) = tree_with_cache("read", "lecture", 0.0);
    let envs = wave_edges::read_lanes(&tree, &sources(), &Default::default());
    assert_eq!(envs.len(), 1, "the footage lane is read");
    assert_eq!(envs[0].lane, "lecture", "the key drops the extension");
    assert_eq!(envs[0].hz, HZ);

    let silences = wave_edges::silences_of(&envs[0]);
    assert_eq!(
        silences.len(),
        2,
        "{silences:?}: a quiet run before and after the noise"
    );
    // Each run is three buckets at 5 Hz = 0.6 s; a span's ends are multiples of a bucket, hence the slack.
    for (from, to) in &silences {
        assert!(
            (to - from - RUN_BUCKETS as f64 / HZ).abs() < BUCKET,
            "{from}..{to} is not a silence one may cut in"
        );
        assert!(
            to - from >= wave_edges::SILENCE_MIN_SECONDS,
            "{from}..{to} is a gap, not a silence"
        );
    }
    // An edge inside a silence stays put; the far end, past the last peak, is the refusal §4.1 asks for.
    let inside = silences[0].0 + 0.05;
    let past = noise_end(0.0) + RUN_BUCKETS as f64 * BUCKET + 60.0;
    let (start, end) = wave_edges::band_edges(&envs, "lecture", inside, past);
    assert_eq!(start, Some(inside), "inside a silence: stays put");
    assert_eq!(
        end, None,
        "beyond the recording there is no silence to cut in: refused"
    );

    // An edge one bucket into the noise is pulled back onto the first silence's end; `near` stays put.
    let near = near_tail(0.0);
    let (start, end) = wave_edges::band_edges(&envs, "lecture", noise_start(0.0), near);
    assert_eq!(
        start,
        Some(silences[0].1),
        "one bucket off: pulled back onto the silence's end"
    );
    assert_eq!(
        end,
        Some(near),
        "inside the second silence, so it stays where it was drawn"
    );

    // One bucket outside the second silence's start moves onto it; a point inside a silence scores zero.
    let near_second = silences[1].0 - BUCKET;
    let (one, _) = wave_edges::band_edges(&envs, "lecture", near_second, near);
    assert_eq!(
        one,
        Some(silences[1].0),
        "{near_second} s is one bucket out: onto the silence's start"
    );
    let inside_second = silences[1].0 + BUCKET;
    let (stays, _) = wave_edges::band_edges(&envs, "lecture", inside_second, near);
    assert_eq!(
        stays,
        Some(inside_second),
        "inside a silence: stays where it was drawn"
    );
}

#[test]
fn sec_02_services_4_degraded_modes_s15_no_envelope_means_no_cut_points_rather_than_invented_ones()
{
    let root =
        std::env::temp_dir().join(format!("naivepost-wave-edges-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    let tree = naivepost::layout::Tree::new(&dir).unwrap();
    recording(&tree, "lecture.mkv");
    // No cache file at all: not an error, and not a guess either.
    assert!(wave_edges::read_lanes(&tree, &sources(), &Default::default()).is_empty());
    let (start, end) = wave_edges::band_edges(&[], "lecture", 12.0, 30.0);
    assert_eq!(
        (start, end),
        (None, None),
        "\"unable to cut between two words of one breath\""
    );

    // A cache made against a different recording is a miss too.
    let wave = Wave {
        hz: HZ,
        chans: vec![vec![QUIET; 8]],
    };
    wave::write(&tree, "lecture", &wave, 1, 1).unwrap();
    assert!(
        wave_edges::read_lanes(&tree, &sources(), &Default::default()).is_empty(),
        "a cache stamped against another file is not this recording's envelope"
    );
}

#[test]
fn sec_02_services_4_degraded_modes_s15_a_bands_lane_is_the_row_it_was_dragged_on() {
    let all = vec![
        source("project:sources/cam-a.mkv", true),
        source("project:sources/mic.wav", false),
        source("project:sources/cam-b.mkv", true),
    ];
    assert_eq!(wave_edges::lane_for_row(&all, 0).as_deref(), Some("cam-a"));
    assert_eq!(
        wave_edges::lane_for_row(&all, 1).as_deref(),
        Some("cam-b"),
        "the sound row is not a footage row, so row 1 is the second camera"
    );
    assert_eq!(
        wave_edges::lane_for_row(&all, 2),
        None,
        "no third footage row"
    );
}

#[test]
fn sec_02_services_4_degraded_modes_s16_the_settings_box_decides_where_cut_points_come_from() {
    // §4.1: the empty box (the default) is waveform mode; a name that survives trimming is word timings.
    assert!(wave_edges::waveform_mode(""));
    assert!(wave_edges::waveform_mode("   "));
    assert!(!wave_edges::waveform_mode("qwen3-aligner"));

    let root =
        std::env::temp_dir().join(format!("naivepost-wave-edges-conf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let paths = naivepost::settings::Paths {
        config_dir: root.join("config"),
        data_dir: root.join("data"),
    };
    std::fs::create_dir_all(&paths.config_dir).unwrap();
    let conf = naivepost::settings::read(&paths).unwrap();
    assert!(
        conf.align_model.is_empty(),
        "a fresh machine names no aligner"
    );
    assert!(wave_edges::waveform_mode(&conf.align_model));

    let mut named = conf.clone();
    named.align_model = "qwen3-aligner".to_string();
    naivepost::settings::save(&paths, &named).unwrap();
    let read = naivepost::settings::read(&paths).unwrap();
    assert_eq!(read.align_model, "qwen3-aligner");
    assert!(
        !wave_edges::waveform_mode(&read.align_model),
        "with word timings, word edges"
    );
}

#[test]
fn sec_02_services_4_degraded_modes_s15_a_band_higher_than_the_cameras_offers_keeps_its_ends() {
    // Row 3 with two footage rows has no lane, so `snap_end` leaves both ends where they were drawn.
    let all = vec![source("project:sources/cam-a.mkv", true)];
    assert_eq!(wave_edges::lane_for_row(&all, 3), None);
    assert_eq!(
        cut_verbs_snap(10.0, &[60.0, 90.0]),
        (10.0, 10.0),
        "points too far away move nothing: the reach is one snap's worth"
    );
}

/// With no envelope, `snap_end` answers the asked second back: the mode refuses, it does not guess (§4.1).
fn cut_verbs_snap(band_end: f64, points: &[f64]) -> (f64, f64) {
    use naivepost::cut_verbs;
    (
        cut_verbs::snap_end(band_end, &[]),
        cut_verbs::snap_end(band_end, points),
    )
}
