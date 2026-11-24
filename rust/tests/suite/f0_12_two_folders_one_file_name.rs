// F0.12 S2: two recordings with one file name from different folders (two cameras' GX010001.MP4, two recorders'
// ZOOM0001.WAV) are two copies in sources/, the second under a free name. First rewrite: the copy target was
// `sources/<file name>` whatever folder the file came from, so the second overwrote the first or, at the same size,
// was skipped as already in.

use naivepost::add_sources;
use naivepost::project::Project;

fn write(path: &std::path::Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn f0_12_s2_the_same_name_from_two_folders_is_two_recordings() {
    let root = crate::common::temp_dir("two-folders");
    let dir = root.join("session.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (
        root.join("CAM_A/GX010001.MP4"),
        root.join("CAM_B/GX010001.MP4"),
    );
    // The same size, so size alone cannot tell them apart.
    write(&a, b"camera A bytes!!");
    write(&b, b"camera B bytes!!");
    let mut project = Project::default();
    let added =
        crate::common::add_sources(&mut project, &root, &dir, &[a.clone(), b.clone()], true)
            .expect("added");
    assert_eq!(added.added, 2, "two rows: {:?}", project.sources);
    let sources = dir.join("sources");
    assert_eq!(
        std::fs::read(sources.join("GX010001.MP4")).unwrap(),
        b"camera A bytes!!"
    );
    assert_eq!(
        std::fs::read(sources.join("GX010001-2.MP4")).unwrap(),
        b"camera B bytes!!",
        "the second keeps its own bytes"
    );
    assert_eq!(
        add_sources::renamed_line(&b, &sources.join("GX010001-2.MP4")).as_deref(),
        Some(">>> GX010001.MP4 is copied as GX010001-2.MP4 -- sources/ already holds a different GX010001.MP4")
    );
    // Adding B again is the same recording: no third row, no third copy.
    let again =
        crate::common::add_sources(&mut project, &root, &dir, std::slice::from_ref(&b), true)
            .expect("added again");
    assert_eq!(again.added, 0, "{:?}", project.sources);
    assert!(!sources.join("GX010001-3.MP4").exists());
}

#[test]
fn f0_12_s2_a_copy_from_before_the_origins_is_still_the_same_file() {
    let root = crate::common::temp_dir("legacy-copy");
    let dir = root.join("session.naivepost");
    let a = root.join("CAM_A/GX010001.MP4");
    write(&a, b"camera A bytes!!");
    // A copy an older version made: no origins file beside it.
    write(&dir.join("sources/GX010001.MP4"), b"camera A bytes!!");
    assert_eq!(
        add_sources::copy_target(&a, &dir.join("sources")),
        dir.join("sources/GX010001.MP4")
    );
    // A different, longer file of that name gets its own.
    let b = root.join("CAM_B/GX010001.MP4");
    write(&b, b"camera B, a longer recording");
    assert_eq!(
        add_sources::copy_target(&b, &dir.join("sources")),
        dir.join("sources/GX010001-2.MP4")
    );
}
