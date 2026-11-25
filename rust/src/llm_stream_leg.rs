//! §7's live page: a streamed reply's words as they arrive (`choices[0].delta.content`). A line that cannot be read
//! costs nothing; the step still gets its answer from `server_leg`'s copy.

#[derive(Default)]
pub struct Delta {
    /// A line the socket cut in half, kept until its newline lands (bounded by [`MAX_PENDING_BYTES`]).
    pending: String,
}

/// A whole base64 image on one SSE line would exceed it; a text delta never does.
const MAX_PENDING_BYTES: usize = 1 << 20;

impl Delta {
    /// The new words these bytes complete, in arrival order; empty when no line completed.
    pub fn push(&mut self, bytes: &[u8]) -> String {
        let mut text = String::new();
        // Bytes, not chars: a socket cuts UTF-8 sequences in half; lossy conversion runs per whole line.
        let mut start = 0usize;
        for (at, byte) in bytes.iter().enumerate() {
            if *byte != b'\n' {
                continue;
            }
            self.pending
                .push_str(&String::from_utf8_lossy(&bytes[start..at]));
            text.push_str(&self.take_line());
            start = at + 1;
        }
        if start < bytes.len() {
            self.pending
                .push_str(&String::from_utf8_lossy(&bytes[start..]));
            if self.pending.len() > MAX_PENDING_BYTES {
                self.pending.clear();
            }
        }
        text
    }

    fn take_line(&mut self) -> String {
        let line = std::mem::take(&mut self.pending);
        content_of(&line)
    }
}

/// `data: {…}` → `choices[0].delta.content`; anything else (keep-alive, `[DONE]`, malformed) answers empty.
fn content_of(line: &str) -> String {
    let Some(payload) = line.trim().strip_prefix("data:") else {
        return String::new();
    };
    let payload = payload.trim();
    if payload.is_empty() || payload == crate::llm_request::DONE {
        return String::new();
    }
    let Ok(chunk) = serde_json::from_str::<serde_json::Value>(payload) else {
        return String::new();
    };
    chunk
        .get("choices")
        .and_then(|choices| choices.get(0))
        .and_then(|choice| choice.get("delta"))
        .and_then(|delta| delta.get("content"))
        .and_then(|content| content.as_str())
        .unwrap_or_default()
        .to_string()
}
