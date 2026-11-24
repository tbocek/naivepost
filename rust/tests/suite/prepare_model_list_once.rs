//! Review Prepare #11: a Prepare asks the audio server for its model list once a stretch, not once a recording, and
//! says a refusal every recording would repeat once (first rewrite: 132 model-list requests in one Prepare of 10-api,
//! 2026-11-22, and the aligner warning once per recording).

use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[test]
fn f1_5_the_model_list_answers_every_recording_of_a_stretch() {
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let url = format!("http://{}", listener.local_addr().expect("an address"));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut reader = std::io::BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
                    break;
                }
            }
            if line.contains("/v1/models") {
                counted.fetch_add(1, Ordering::SeqCst);
            }
            let payload = r#"{"data":[{"id":"qwen3-asr","task":"asr"},{"id":"qwen3-aligner","task":"align"}]}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{payload}",
                payload.len()
            );
        }
    });
    let root = crate::common::temp_dir_tagged("model-list-once");
    let paths = naivepost::settings::Paths {
        config_dir: root.join("config/naivepost"),
        data_dir: root.join("data/naivepost"),
    };
    let mut conf = naivepost::settings::Conf::default();
    conf.audio_server = url;
    naivepost::settings::save(&paths, &conf).expect("the settings");
    std::env::remove_var("AUDIOCPP_SERVER");
    for _recording in 0..3 {
        let models =
            naivepost::audio_task::catalog_for_run(&None, &paths, "align").expect("the model list");
        assert!(models.iter().any(|model| model.id == "qwen3-aligner"));
    }
    assert_eq!(
        asked.load(Ordering::SeqCst),
        1,
        "three recordings, one model-list request"
    );

    let refusal = "!!! align: http://x does not serve \"y\" for alignment -- cut points come off the waveform (test)";
    assert!(
        naivepost::audio_task::first_saying(refusal),
        "said the first time"
    );
    assert!(
        !naivepost::audio_task::first_saying(refusal),
        "not again for the next recording"
    );
    let _ = std::fs::remove_dir_all(&root);
}
