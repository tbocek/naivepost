//! §09-llm-and-tools#1-request-contract S4, early end: a stream closing without `[DONE]` keeps what arrived, and
//! the reader reports how it ended (finished or wire died), read through `server_leg::call`.

use crate::suite::sec_09_stream_shared as stream;

use naivepost::llm_request as llm;
use naivepost::requests::{Request, Service};
use naivepost::services::{self, Kind, Server};

#[test]
fn sec_09_llm_and_tools_1_request_contract_s4_a_stream_that_ends_early_keeps_what_arrived() {
    let (_root, tree) = stream::fixture("early-end");
    let llm = stream::stream_llm(stream::truncated_chunks());
    stream::point_at(&llm.url());
    let endpoint = services::llm_endpoint(&stream::conf());
    let base = Request {
        service: Service::Llm,
        model: stream::MODEL.to_string(),
        kind: "chat".to_string(),
        step: "effects".to_string(),
        ..Default::default()
    };
    let body =
        serde_json::json!({"model": stream::MODEL, "messages": [], "stream": true}).to_string();
    let (_row, sent) = server_leg_call(&tree, &base, &endpoint, &body);
    let sent = sent.expect("the fake answered over the wire");
    assert!(
        llm::is_event_stream(&sent.content_type),
        "the fake streamed: {}",
        sent.content_type
    );

    let lines: Vec<&str> = sent.body.lines().collect();
    let got = llm::from_events(&lines);
    assert!(
        !got.reply.answer().is_empty(),
        "EOF keeps what arrived rather than throwing it away: {:?}",
        got.reply.answer()
    );
    // Through the door every chat caller reads with, the partial is the reply a step gets.
    let reply =
        llm::reply_from(&sent.content_type, &sent.body).expect("a partial stream still answers");
    assert_eq!(
        reply.answer(),
        got.reply.answer(),
        "the door and the reader agree on what arrived"
    );
}

/// `server_leg::call` unwrapped from the liveness watch, which §F6.3's own tests cover.
fn server_leg_call(
    tree: &naivepost::layout::Tree,
    base: &Request,
    endpoint: &services::Endpoint,
    body: &str,
) -> (Request, Result<naivepost::server_leg::Sent, String>) {
    naivepost::server_leg::call(
        tree,
        base,
        Server::Llm,
        endpoint,
        Kind::Chat,
        None,
        Some(body),
        &|| false,
    )
}
