//! §03 F0.13 / §09 §9: Fetch models that the server refuses (401 without the key, 404) says the status and the
//! server's words, not "answered with no models". First rewrite: every non-2xx body was read as an empty list.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

use naivepost::services::{self, Endpoint};

fn refusing(status: &'static str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let port = listener.local_addr().expect("an address").port();
    std::thread::spawn(move || {
        let Ok((stream, _)) = listener.accept() else {
            return;
        };
        let mut reader = BufReader::new(stream.try_clone().expect("a second handle"));
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                break;
            }
        }
        let mut out = stream;
        let _ = write!(
            out,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = out.flush();
    });
    format!("http://127.0.0.1:{port}")
}

#[test]
fn f0_13_a_refused_model_list_says_why() {
    let url = refusing("401 Unauthorized", r#"{"error":"invalid api key"}"#);
    let endpoint = Endpoint {
        url: services::server_url(&url).expect("a loopback URL parses"),
        key: String::new(),
    };
    let answer = naivepost::model_list_fetch::models_ask(&endpoint, &None);
    let why = answer.expect_err("a refusal is not a list");
    assert!(why.contains("401"), "{why}");
    assert!(
        why.contains("invalid api key"),
        "the server's own words: {why}"
    );
    assert!(!why.contains("no models"), "{why}");
    // A 2xx body is the list, as before.
    assert_eq!(
        naivepost::model_list::reply_answer(200, "{}"),
        Ok("{}".to_string())
    );
}
