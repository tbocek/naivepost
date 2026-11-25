//! §03 F0.13: the video server's Test asks with the key typed in the box, as every other row's Test asks with what
//! is typed. First rewrite: the key the settings file held, so a new key could not be tried before saving.

#[test]
fn f0_13_the_video_test_asks_with_the_typed_key() {
    let root = std::env::temp_dir().join(format!("np-video-key-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    let mut saved = naivepost::settings::Conf::default();
    saved.video_key = "saved-key".into();
    naivepost::settings::save(&paths, &saved).expect("saved");

    let video = crate::common::Fake::start(vec![r#"{"jobs":[],"problems":[]}"#]);
    let mut typed = saved.clone();
    typed.video_key = "typed-key".into();
    let provider = naivepost::settings_probe::live_provider();
    let answer = naivepost::settings_probe::with_typed(typed, || provider("video", &video.url()));
    assert!(answer.is_ok(), "{answer:?}");
    let asked = video.next_seen();
    let auth = asked.header("authorization").unwrap_or_default();
    assert!(auth.contains("typed-key"), "the typed key was sent: {auth}");
}
