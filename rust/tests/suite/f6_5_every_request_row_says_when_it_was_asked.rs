//! §09 §5 requests.tsv: every row says when it was asked, a retry its own moment. First rewrite: rows built without
//! the stamp went out with `started` empty, and every try of a retried request carried the first try's time.

use naivepost::layout::Tree;
use naivepost::requests::{self, Request};
use naivepost::server_leg;
use naivepost::services::{Kind, Server};

#[test]
fn f6_5_every_request_row_says_when_it_was_asked() {
    let root = std::env::temp_dir().join(format!("np-started-{}.naivepost", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a project folder");
    let tree = Tree::new(&root).expect("a project folder");
    requests::record(
        &tree,
        &Request {
            step: "describe".into(),
            ..Default::default()
        },
    )
    .expect("filed");
    let rows = requests::read(&tree).expect("read back");
    assert!(
        !rows[0].started.is_empty(),
        "a row filed without a stamp is stamped: {:?}",
        rows[0]
    );

    // Two dials on one base row, a second apart: two moments.
    let base = server_leg::base_row(Server::Llm, "m", "chat", "", "cut", "");
    let dead = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let endpoint = naivepost::services::Endpoint {
        url: naivepost::services::server_url(&format!("http://127.0.0.1:{dead}")).unwrap(),
        key: String::new(),
    };
    let dial = |attempt: u32| {
        server_leg::call_dialed(
            &tree,
            &base,
            &server_leg::Dial {
                server: Server::Llm,
                endpoint: &endpoint,
                kind: Kind::Chat,
                job: None,
                body: Some(b"{}"),
                filename: None,
                cancelled: &|| false,
                liveness: None,
                waited_ms: 0,
                delta: None,
                budget: None,
                attempt,
            },
        )
        .0
    };
    let first = dial(1);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let second = dial(2);
    assert_ne!(first.started, second.started, "each try its own moment");
}
