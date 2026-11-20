//! 03-shell §5 (new) "Write the full log to a file": the tick is a setting like the others, and the file
//! holds every line with its time.

use crate::common;
use naivepost::{log_file, settings};

#[test]
fn sec_03_shell_5_the_log_file_tick_is_kept_in_llm_conf() {
    let mut conf = settings::Conf::default();
    assert!(!log_file::is_on(&conf), "off unless asked for");
    assert!(settings::set_key(&mut conf, "LOG_FILE", "on"));
    assert!(log_file::is_on(&conf));
    let text = settings::render(&conf);
    assert!(text.contains("LOG_FILE=\"on\""), "{text}");
    let back = settings::parse(&text).expect("the file reads back");
    assert!(log_file::is_on(&back));
}

#[test]
fn sec_03_shell_5_the_log_file_holds_every_line_with_its_time() {
    let dir = common::temp_dir_created("log-file");
    log_file::append(
        &dir,
        "2026-11-13 12:00:01",
        ">>> frames \u{2014} stage 2 of 6",
    )
    .unwrap();
    let file = log_file::append(
        &dir,
        "2026-11-13 12:00:02",
        "    ffmpeg -ss 0.25 -i a.mkv f.jpg",
    )
    .unwrap();
    assert_eq!(file, dir.join("naivepost.log"));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "2026-11-13 12:00:01 >>> frames \u{2014} stage 2 of 6\n2026-11-13 12:00:02     ffmpeg -ss 0.25 -i a.mkv f.jpg\n"
    );
}
