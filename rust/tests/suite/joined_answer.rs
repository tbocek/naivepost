//! The fake textedit replies, built with serde_json so no hand-escaped JSON literals are needed.

use serde_json::json;

/// Wrap one reply body in the chat envelope a real server answers with.
pub fn envelope(body: &str) -> String {
    json!({ "choices": [ { "message": { "content": body } } ] }).to_string()
}

/// One textedit answer served over the wire: the words that go, quoted (§3.5), in the chat envelope.
pub fn chat(drop_before: &str, drop_after: &str) -> String {
    envelope(&answer(drop_before, drop_after))
}

/// The same answer as the call the ask offers (§3.5): `remove_at_join` with its two quotes, and no content.
pub fn called(drop_before: &str, drop_after: &str) -> String {
    json!({ "choices": [ { "message": { "content": "", "tool_calls": [ { "id": "call_1", "type": "function",
        "function": { "name": "remove_at_join", "arguments": answer(drop_before, drop_after) } } ] } } ] })
    .to_string()
}

/// A reply whose content is not the quoted answer, for a refusal.
pub fn raw(content: &str) -> String {
    envelope(content)
}

/// One textedit answer handed to `joins::answer_join` directly: the bare quote object, no envelope.
pub fn answer(drop_before: &str, drop_after: &str) -> String {
    json!({ "drop_before": drop_before, "drop_after": drop_after }).to_string()
}
