//! Review Cut logic #8: dead air is the seconds none of the running recordings has sound in; a quiet camera beside a
//! recorder hearing the speaker is not dead air.

use naivepost::project::{Project, Source};
use naivepost::wave::Wave;

const HZ: f64 = 10.0;

/// A recording on disk and its cached wave: `sound(t)` says whether second `t` of it has sound.
fn recording(
    tree: &naivepost::layout::Tree,
    name: &str,
    seconds: f64,
    sound: impl Fn(f64) -> bool,
) {
    std::fs::create_dir_all(tree.sources_dir()).expect("sources folder");
    let path = tree.sources_dir().join(name);
    std::fs::write(&path, [7u8; 4_096]).expect("recording file");
    let meta = std::fs::metadata(&path).expect("recording stats");
    let mtime = meta
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let peaks: Vec<u8> = (0..(seconds * HZ) as usize)
        .map(|bucket| if sound(bucket as f64 / HZ) { 200 } else { 0 })
        .collect();
    let lane = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    naivepost::wave::write(
        tree,
        lane,
        &Wave {
            hz: HZ,
            chans: vec![peaks],
        },
        meta.len() as i64,
        mtime,
    )
    .expect("the wave cache");
}

#[test]
fn f2_14_dead_air_is_silence_in_every_recording_running_then() {
    let root = crate::common::temp_dir_tagged("dead-air");
    let dir = root.join("interview.naivepost");
    std::fs::create_dir_all(&dir).expect("the project folder");
    let tree = naivepost::layout::Tree::new(&dir).expect("a tree");
    // The camera from 0 s, quiet from 10 s to 20 s; the recorder from 5 s, hearing the speaker from 12 s to 15 s.
    recording(&tree, "2026-11-05 10-00-00.mkv", 30.0, |t| {
        !(10.0..20.0).contains(&t)
    });
    recording(&tree, "2026-11-05 10-00-05.wav", 20.0, |t| {
        (7.0..10.0).contains(&t)
    });
    let project = Project {
        sources: vec![
            Source {
                path: "project:sources/2026-11-05 10-00-00.mkv".into(),
                footage: true,
                ..Default::default()
            },
            // In a group no video is in, so nobody hears it and the camera plays its own sound (04 F1.15).
            Source {
                path: "project:sources/2026-11-05 10-00-05.wav".into(),
                groups: vec!["recorder".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let dead = naivepost::cut_suggest_words_run::silences_of(&tree, &project);
    let near = |a: f64, b: f64| (a - b).abs() < 0.15;
    assert_eq!(dead.len(), 2, "two stretches nobody is heard in: {dead:?}");
    assert!(near(dead[0].0, 10.0) && near(dead[0].1, 12.0), "{dead:?}");
    assert!(near(dead[1].0, 15.0) && near(dead[1].1, 20.0), "{dead:?}");

    // Both in no group: the camera hears the recorder, so its own sound is not the talk; only the recorder's counts.
    let mut heard = project.clone();
    heard.sources[1].groups.clear();
    let dead = naivepost::cut_suggest_words_run::silences_of(&tree, &heard);
    assert_eq!(dead.len(), 2, "{dead:?}");
    assert!(near(dead[0].0, 5.0) && near(dead[0].1, 12.0), "{dead:?}");
    assert!(near(dead[1].0, 15.0) && near(dead[1].1, 25.0), "{dead:?}");
    let _ = std::fs::remove_dir_all(&root);
}
