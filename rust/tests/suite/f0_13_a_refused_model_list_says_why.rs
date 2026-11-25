//! §03 F0.13 / §09 §9: Fetch models that the server refuses (401 without the key, 404) says the status and the
//! server's words, not "answered with no models". First rewrite: every non-2xx body was read as an empty list.

use crate::common::{Fake, Reply};
use naivepost::services::{self, Endpoint};

#[test]
fn f0_13_a_refused_model_list_says_why() {
    let url = Fake::start(vec![Reply::status(401, r#"{"error":"invalid api key"}"#)]).url();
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
