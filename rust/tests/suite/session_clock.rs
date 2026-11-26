//! §01-project-and-files#8-session-clock: placement by file-name stamp, the accepted spellings, unstamped files,
//! the whole-session span and frame names (s1–s6 in the order §8 states them).

use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use naivepost::clock::{clock, frame_name, name_stamp, read_frame};

fn at(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> f64 {
    // Built from a frame name so the tests never repeat the arithmetic they check.
    read_frame(&format!("{y:04}-{mo:02}-{d:02}_{h:02}-{mi:02}-{s:02}.000"))
        .expect("a well-formed frame name")
}

#[test]
fn sec_01_project_and_files_8_session_clock_s1_earliest_stamp_is_zero() {
    let names = [
        "2026-08-08 19-57-15.mp4",
        "2026-08-08 19-55-15.mp4",
        "2026-08-08 20-55-15.mp4",
    ];
    let c = clock(&names);
    assert_eq!(
        c.zero,
        at(2026, 8, 8, 19, 55, 15),
        "zero is the earliest stamp"
    );
    assert_eq!(c.offset(0), 120.0);
    assert_eq!(c.offset(1), 0.0);
    assert_eq!(c.offset(2), 3600.0);

    let c = clock(&[names[2], names[1], names[0]]);
    assert_eq!(c.zero, at(2026, 8, 8, 19, 55, 15));
    assert_eq!(c.offset(0), 3600.0);
    assert_eq!(c.offset(1), 0.0);
    assert_eq!(c.offset(2), 120.0);

    // Only the file's own name names a moment, not its folder.
    let in_folder = clock(&["/home/bocek/Videos/2026-08-08 19-55-15.mp4"]);
    assert_eq!(in_folder.offset(0), 0.0);
    assert_eq!(
        clock(&["2026-08-08 19-55-15/take.mp4"]).offset(0),
        0.0,
        "a stamped folder says when the session was made, not when this file was"
    );
}

#[test]
fn sec_01_project_and_files_8_session_clock_s2_every_accepted_spelling() {
    // OBS.
    assert_eq!(
        name_stamp("2026-08-08 19-55-15.mp4"),
        Some(at(2026, 8, 8, 19, 55, 15))
    );
    // Quest.
    assert_eq!(
        name_stamp("quest-20260808-195900-0.mp4"),
        Some(at(2026, 8, 8, 19, 59, 0))
    );
    // A phone camera.
    assert_eq!(
        name_stamp("VID_20250814_213311.mp4"),
        Some(at(2025, 8, 14, 21, 33, 11))
    );
    // A dashcam.
    assert_eq!(
        name_stamp("20250814213311.mp4"),
        Some(at(2025, 8, 14, 21, 33, 11))
    );
    // ShadowPlay.
    assert_eq!(
        name_stamp("2025.08.14 - 21.33.11.03.mp4"),
        Some(at(2025, 8, 14, 21, 33, 11))
    );
    // QuickTime.
    assert_eq!(
        name_stamp("2026-08-08 at 7.55.15 PM.mp4"),
        Some(at(2026, 8, 8, 19, 55, 15))
    );
    // ISO.
    assert_eq!(
        name_stamp("2026-08-08T19:55:15.mp4"),
        Some(at(2026, 8, 8, 19, 55, 15))
    );

    let c = clock(&["2026-08-08T19:55:15.mp4", "2026-08-08 19-55-15.mov"]);
    assert_eq!(c.offset(0), 0.0);
    assert_eq!(
        c.offset(1),
        0.0,
        "the same moment written twice is the same place"
    );

    assert_eq!(
        name_stamp("1998-03-01 08-00-00.mp4"),
        Some(at(1998, 3, 1, 8, 0, 0))
    );
    assert_eq!(
        frame_name(at(1998, 3, 1, 8, 0, 0)),
        "1998-03-01_08-00-00.000"
    );

    // Midnight under `am` is zero; noon is already twelve.
    assert_eq!(
        name_stamp("2026-08-08 at 12.05.00 AM.mp4"),
        Some(at(2026, 8, 8, 0, 5, 0))
    );
    assert_eq!(
        name_stamp("2026-08-08 at 12.05.00 PM.mp4"),
        Some(at(2026, 8, 8, 12, 5, 0))
    );
    assert_eq!(
        name_stamp("2026-08-08 at 7.55.15 am.mp4"),
        Some(at(2026, 8, 8, 7, 55, 15))
    );

    // Bare unix seconds (an iPhone screen recording); an eleven-digit run is a serial number.
    assert_eq!(
        name_stamp("RPReplay_Final_1500000000.mp4"),
        Some(1_500_000_000.0)
    ); // 2017-07-14: the pin's floor
    assert_eq!(
        name_stamp("RPReplay_Final_1672527599.mp4"),
        Some(1_672_527_599.0)
    ); // 2022-12-31
    assert_eq!(name_stamp("take-1723456789.wav"), Some(1_723_456_789.0));
    // A glued name reads too, once the run is exactly ten digits.
    assert_eq!(
        name_stamp("RPReplay_Final17234567890.mp4"),
        None,
        "eleven digits are a serial number, not a stamp: the bound this engine consumes rather \
         than asserts is what refuses a run longer than ten"
    );

    let c = clock(&["2026-08-08 19-55-15.mp4", "clip-1786399000.wav"]);
    assert_eq!(c.offset(0), 0.0);
    assert!(
        c.offset(1) > 0.0,
        "the unix stamp is later than the OBS one"
    );
}

#[test]
fn sec_01_project_and_files_8_session_clock_s2_impossible_or_day_first_names_are_no_stamp() {
    // Always year first: day/month order is a guess that misplaces by weeks.
    assert_eq!(name_stamp("2026-13-08 19-55-15.mp4"), None, "month 13");
    assert_eq!(name_stamp("2026-08-08 25-55-15.mp4"), None, "hour 25");
    assert_eq!(name_stamp("2026-08-32 19-55-15.mp4"), None, "day 32");
    assert_eq!(
        name_stamp("2026-02-30 19-55-15.mp4"),
        None,
        "a February that never was"
    );
    assert_eq!(
        name_stamp("1899-08-08 19-55-15.mp4"),
        None,
        "the century is pinned to 19/20"
    );

    assert_eq!(name_stamp("14.08.2025 21-33-11.mp4"), None);
    assert_eq!(name_stamp("14-08-2025 21-33-11.mp4"), None);

    // Only ten digits bounded by non-digits, inside the window.
    assert_eq!(
        name_stamp("video-1499999999.mp4"),
        None,
        "2017 is the floor"
    );
    assert_eq!(
        name_stamp("video-2147483647.mp4"),
        None,
        "and 2033 the ceiling"
    );
    assert_eq!(name_stamp("video-1500000000.mp4"), Some(1_500_000_000.0));
    assert_eq!(
        name_stamp("clip-17234567890.mp4"),
        None,
        "eleven digits is a serial"
    );

    // A run that only resembles a date cannot mask the real stamp after it.
    assert_eq!(
        name_stamp("1999-99-99 VID_20250814_213311.mp4"),
        Some(at(2025, 8, 14, 21, 33, 11))
    );
    assert_eq!(
        name_stamp("h264-1920x1080-2026-08-08-19-55-15.mp4"),
        Some(at(2026, 8, 8, 19, 55, 15))
    );

    let c = clock(&["2026-08-08 19-55-15.mp4", "2026-13-08 19-55-15.mp4"]);
    assert_eq!(c.offset(1), 0.0);
    assert!(!c.sources[1].stamped);
}

#[test]
fn sec_01_project_and_files_8_session_clock_s3_unstamped_sits_at_the_session_start_not_its_mtime() {
    let dir = std::env::temp_dir().join(format!("np-clock-{}-s3", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    // No stamp in the name, an mtime years after the session.
    let path: PathBuf = dir.join("mic-recording.wav");
    fs::write(&path, "audio").unwrap();
    // `FileTimes` is the setter's return value, not a handle: build it, then hand it over.
    let times = fs::FileTimes::new()
        .set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(978_307_200));
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(times)
        .unwrap();

    let c = clock(&[
        "2026-08-08 19-55-15.mp4",
        path.file_name().unwrap().to_str().unwrap(),
    ]);
    assert_eq!(c.offset(1), 0.0, "at the session start, not at its mtime");
    assert!(!c.sources[1].stamped, "its row shows a warning");
    assert!(c.sources[0].stamped, "a stamped row does not");

    // Names only, no stat or ffprobe: the same name in another folder places the same.
    let elsewhere = clock(&["2026-08-08 19-55-15.mp4", "mic-recording.wav"]);
    assert_eq!(elsewhere.offset(1), 0.0);

    // A copied file's mtime is when it was copied.
    let stamped_at = c.sources[1].at;
    assert_eq!(stamped_at, c.zero);

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sec_01_project_and_files_8_session_clock_s4_nothing_stamped_starts_at_zero() {
    let names = ["screen.mp4", "mic.wav", "camera.mov"];
    let c = clock(&names);
    assert_eq!(c.zero, 0.0);
    for (i, name) in names.iter().enumerate() {
        assert_eq!(c.offset(i), 0.0);
        assert!(!c.sources[i].stamped, "{name} warns");
    }

    let none = clock(&[]);
    assert_eq!(none.zero, 0.0);
    assert!(none.sources.is_empty());
}

#[test]
fn sec_01_project_and_files_8_session_clock_s5_the_clock_spans_the_whole_session() {
    let first = "2026-08-08 19-55-15.mp4";
    let later = "2026-08-08 20-55-15.mp4";

    let whole = clock(&[first, later]);
    assert_eq!(whole.offset(1), 3600.0);

    // Leave the earliest out and the file moves: why callers hand over every source.
    let subset = clock(&[later]);
    assert_eq!(subset.offset(0), 0.0);
    assert_ne!(whole.offset(1), subset.offset(0));

    let with_unstamped = clock(&[first, "mic.wav", later]);
    assert_eq!(with_unstamped.zero, whole.zero);
    assert_eq!(with_unstamped.offset(2), 3600.0);

    // The list handed over defines the clock, so a source outside the session is placed by the same rule.
    let with_extra = clock(&[first, later, "sting-2026-08-08 19-56-15.wav"]);
    assert_eq!(with_extra.offset(2), 60.0);
    assert_eq!(with_extra.zero, whole.zero, "zero did not move");
}

#[test]
fn sec_01_project_and_files_8_session_clock_s6_frames_are_named_by_their_exact_second() {
    let base = at(2026, 8, 8, 19, 55, 15);
    assert_eq!(frame_name(base), "2026-08-08_19-55-15.000");
    // The 250 ms grid of §1's inputs/frames/<source>/.
    assert_eq!(frame_name(base + 0.25), "2026-08-08_19-55-15.250");
    assert_eq!(frame_name(base + 0.5), "2026-08-08_19-55-15.500");
    assert_eq!(frame_name(base + 0.75), "2026-08-08_19-55-15.750");
    assert_eq!(
        frame_name(base + 1.0),
        "2026-08-08_19-55-16.000",
        "the next second"
    );

    // The name is a function of the instant alone: no index, no collision suffix.
    let forwards: Vec<String> = (0..4).map(|n| frame_name(base + n as f64 * 0.25)).collect();
    let backwards: Vec<String> = (0..4)
        .rev()
        .map(|n| frame_name(base + n as f64 * 0.25))
        .collect();
    assert_eq!(forwards.len(), 4);
    for name in &forwards {
        assert!(backwards.contains(name), "{name} depends on the order");
    }
    let mut sorted = forwards.clone();
    sorted.sort();
    assert_eq!(
        sorted, forwards,
        "the names sort in the order they were made"
    );

    for (n, name) in forwards.iter().enumerate() {
        assert_eq!(read_frame(name), Some(base + n as f64 * 0.25), "{name}");
    }
    assert_eq!(
        read_frame("f000001.jpg"),
        None,
        "a frame from before frames were stamped"
    );
    assert_eq!(
        read_frame("2026-08-08_19-55-15.00"),
        None,
        "three digits of millisecond"
    );

    let stamp = name_stamp("VID_20250814_213311.mp4").unwrap();
    assert_eq!(frame_name(stamp), "2025-08-14_21-33-11.000");

    // The last millisecond, and the rounding that carries into the next second.
    assert_eq!(frame_name(base + 0.999), "2026-08-08_19-55-15.999");
    assert_eq!(frame_name(base + 0.9996), "2026-08-08_19-55-16.000");
}

/// §01 §1: a frame name less the session's zero is its session second; a 1970-dated name already is one.
#[test]
fn sec_01_project_and_files_1_layout_a_frame_name_reads_back_as_a_session_second() {
    let names = ["2026-10-25 10-28-46.mkv", "2026-10-25 10-35-44.mkv"];
    let zero = naivepost::clock::clock(&names).zero;
    // 10-35-44 is 6 min 58 s into the session; its frame 3.25 s in is session second 421.25.
    let real = naivepost::clock::frame_name(zero + 421.25);
    assert_eq!(real, "2026-10-25_10-35-47.250");
    assert_eq!(
        naivepost::clock::frame_session_seconds(&real, zero),
        Some(421.25)
    );
    let first_rewrite = naivepost::clock::frame_name(421.25);
    assert_eq!(first_rewrite, "1970-01-01_00-07-01.250");
    assert_eq!(
        naivepost::clock::frame_session_seconds(&first_rewrite, zero),
        Some(421.25),
        "a 1970 name already counts session seconds"
    );
}
