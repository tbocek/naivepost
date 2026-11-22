//! §03 F0.13: the video server's Test asks with the key typed in the box, as every other row's Test asks with what
//! is typed. First rewrite: the key the settings file held, so a new key could not be tried before saving.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc;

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

    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().unwrap().port();
    let (tell, heard) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let Ok((stream, _)) = listener.accept() else {
            return;
        };
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut auth = String::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                break;
            }
            if line.to_ascii_lowercase().starts_with("authorization:") {
                auth = line.trim().to_string();
            }
        }
        let _ = tell.send(auth);
        let body = r#"{"jobs":[],"problems":[]}"#;
        let mut out = stream;
        let _ = write!(
            out,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    });
    let mut typed = saved.clone();
    typed.video_key = "typed-key".into();
    let provider = naivepost::settings_probe::live_provider();
    let answer = naivepost::settings_probe::with_typed(typed, || {
        provider("video", &format!("http://127.0.0.1:{port}"))
    });
    assert!(answer.is_ok(), "{answer:?}");
    let auth = heard
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the request arrived");
    assert!(auth.contains("typed-key"), "the typed key was sent: {auth}");
}
