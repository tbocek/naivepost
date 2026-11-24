//! §03 F0.13 / §1: the settings file is written whole, through a sibling that takes its name in one step, at its own
//! mode from the first byte. First rewrite: written in place, so a crash mid-write left half a file.

use std::os::unix::fs::PermissionsExt;

#[test]
fn f0_13_settings_are_written_whole() {
    let root = std::env::temp_dir().join(format!("np-settings-whole-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    let mut conf = naivepost::settings::Conf::default();
    conf.key = "secret-key".into();
    naivepost::settings::save(&paths, &conf).expect("saved");
    conf.model = "another".into();
    naivepost::settings::save(&paths, &conf).expect("saved again");
    let path = paths.conf_path();
    let read = naivepost::settings::read(&paths).expect("reads back");
    assert_eq!(read.model, "another");
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "the key's file is private");
    let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty(), "no half-written sibling stays behind");
}
