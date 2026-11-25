//! §1: "every path the log names is a link to it" — which words of a log message name a file. A path is
//! absolute, `project:`-rooted, or starts under one of [`ROOTS`]; a known first segment keeps `h264/vp9` plain.

/// The project's own folder names (`01-project-and-files.md` §3).
pub const ROOTS: [&str; 10] = [
    "llm", "prepare", "cut", "narrate", "produce", "sources", "stems", "cache", "inputs", "assets",
];

/// The one project file that may appear root-relative with no folder in front (§09 §10's request log).
pub const LOOSE_FILE: &str = "requests.tsv";

/// Whitespace plus the punctuation sentences put around a path; not `:`, which would break `project:` paths.
fn is_delimiter(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            ',' | '(' | ')' | '[' | ']' | '"' | '\u{201c}' | '\u{201d}' | '\u{2014}' | ';'
        )
}

pub fn looks_like_path(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    if token.starts_with('/') || token.starts_with("project:") {
        // Needs a second `/` segment: a bare "/health" or "/v1/models" is a server endpoint, not a project file.
        let tail = token.strip_prefix("project:").unwrap_or(token);
        let body = tail.trim_matches('/');
        return !body.is_empty() && body.contains('/');
    }
    if token == LOOSE_FILE {
        return true;
    }
    let mut parts = token.split('/');
    let Some(first) = parts.next() else {
        return false;
    };
    // `produce/` alone is a folder with no file, `cache` alone a word.
    ROOTS.contains(&first) && parts.next().is_some()
}

/// The path tokens a log message names (marker already off), in order, de-duplicated.
pub fn paths_of(message: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for token in split_tokens(message) {
        if looks_like_path(token) && !found.iter().any(|seen| seen == token) {
            found.push(token.to_string());
        }
    }
    found
}

pub fn split_tokens(message: &str) -> Vec<&str> {
    message
        .split(is_delimiter)
        .map(|piece| piece.trim_matches('`'))
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// Byte offsets `(start, end)` of each named path, the spans `paint_line` tags (a token may repeat in a line).
pub fn path_spans(message: &str) -> Vec<(usize, usize)> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    // `split` drops each delimiter, so a piece begins one byte past it; offsets come from the raw pieces.
    let mut at = 0usize;
    for (index, piece) in message.split(is_delimiter).enumerate() {
        let lead = if index == 0 { 0 } else { 1 };
        let open = piece.len() - piece.trim_start_matches(['`', '\u{201c}']).len();
        let word = piece
            .trim_start_matches(['`', '\u{201c}'])
            .trim_end_matches(['`', '\u{201d}']);
        let start = at + lead + open;
        if looks_like_path(word) && !spans.iter().any(|(from, _)| *from == start) {
            spans.push((start, start + word.len()));
        }
        at += lead + piece.len();
    }
    spans.sort_by_key(|(from, _)| *from);
    spans
}

/// `project:x/y` and root-relative tokens under the session folder, absolute ones as they stand. Nothing touches
/// the disk: a line may name a file a failed step never wrote.
pub fn resolve(token: &str, session_dir: &std::path::Path) -> String {
    let path = if let Some(rel) = token.strip_prefix("project:") {
        session_dir.join(rel.trim_start_matches('/'))
    } else if token.starts_with('/') {
        std::path::PathBuf::from(token)
    } else {
        session_dir.join(token)
    };
    format!("file://{}", path.display())
}
