//! §06-effects §3 Flows S1, the tool-call scenario: `add_caption` calls closed by `finish` are the answer, one
//! request, no repair. Helpers: `sec_06_effects_3_flows_s1_shared.rs`.

use crate::suite::sec_06_effects_3_flows_s1_shared as shared;

use naivepost::captions_ask;
use naivepost::cut_captions::{self, Reply};
use shared::{add_captions_json, clips, fixture, kept, point_at, rows_paid, FakeLlm};

#[test]
fn sec_06_effects_3_flows_s1_captions_tool_call_answer_places_the_caption() {
    let fixture = fixture("s1-calls");
    let llm = FakeLlm::start(vec![add_captions_json(&[(
        1,
        1.0,
        4.0,
        "The network is live",
    )])]);
    point_at(&llm.url());

    let answer = captions_ask::ask(
        &fixture.tree,
        "Caption every spoken line.",
        &clips(),
        &[],
        1,
        &|| false,
    );
    assert!(
        !answer.failed,
        "the call answer is the answer: {:?}",
        answer.reason
    );
    assert_eq!(
        answer.calls.len(),
        1,
        "one caption was asked for: {:?}",
        answer.calls
    );
    assert_eq!(
        answer.calls[0].text, "The network is live",
        "with the words the call carried"
    );
    assert_eq!(rows_paid(&fixture), 1, "one request, no repair spent");
    let _ = llm.next_seen();

    // The call lands through §3.7's `add_caption`; the clips sit one after the other from second 0.
    let mut at = 0.0;
    let placed_clips: Vec<(u32, f64, f64)> = clips()
        .iter()
        .map(|(n, length)| {
            let start = at;
            at += length;
            (*n, start, *length)
        })
        .collect();
    match cut_captions::place(&placed_clips, &answer.calls) {
        Reply::Accepted(fx) => {
            assert_eq!(fx.len(), 1, "the caption placed");
            assert_eq!(
                fx[0].kind, "text",
                "a caption is a text record, proposed or typed"
            );
        }
        Reply::Rejected(reason) => {
            panic!("a caption inside the clip and over the floor must place: {reason}")
        }
    }
    assert!(
        kept(&fixture, "add_caption"),
        "§6: the round that answered is what got cached, so the next identical ask costs no socket"
    );
}
