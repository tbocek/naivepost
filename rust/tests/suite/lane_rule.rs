//! One lane rule (00 §7): a source's folder is its file name without its extension, cut at the last dot, so a
//! voice split's two halves never share a folder with each other or with the row they came from.

use naivepost::audio_task::source_lane;

#[test]
fn a_lane_is_the_name_without_its_extension() {
    assert_eq!(
        source_lane("sources/2026-11-14 13-19-04.mkv"),
        "2026-11-14 13-19-04"
    );
    assert_eq!(source_lane("project:sources/lecture.mkv"), "lecture");
    assert_eq!(source_lane("talk.v2.mkv"), "talk.v2");
    assert_eq!(source_lane("noext"), "noext");
    assert_eq!(source_lane(".hidden"), ".hidden");
}

#[test]
fn split_halves_get_folders_of_their_own() {
    let lanes = [
        source_lane("sources/lecture.mkv"),
        source_lane("stems/lecture.split-voice.wav"),
        source_lane("stems/lecture.split-novoice.mkv"),
    ];
    assert_eq!(
        lanes,
        ["lecture", "lecture.split-voice", "lecture.split-novoice"]
    );
}
