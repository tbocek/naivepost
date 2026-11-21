//! §09 §2 S5: only a refusal of the `tools` field is remembered as one; a server that broke (a 5xx) is not, whatever
//! its message mentions. First rewrite: a 500 saying "tool call parse failed" turned the tools off for the session.

use naivepost::degraded::tools_refused;

#[test]
fn f6_1_s5_a_broken_server_is_no_tools_refusal() {
    assert!(!tools_refused(
        "at http://127.0.0.1:8080 answered 500: tool call parse failed"
    ));
    assert!(!tools_refused(
        "at http://127.0.0.1:8080 answered 503: tools backend busy"
    ));
    assert!(tools_refused(
        "at http://127.0.0.1:8080 answered 400: tools are not supported"
    ));
    assert!(tools_refused(
        "at http://127.0.0.1:8080 answered 501: tool calling not implemented"
    ));
}
