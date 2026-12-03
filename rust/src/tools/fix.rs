//! Fix — spec/02-services.md §3.3, one block of transcript lines at a time.

use serde_json::json;

pub const FIX_CONTEXT_SECONDS: f64 = 5.0;

/// `fix_line`'s description and its two arguments', as the model reads them (§3.3).
pub const FIX_LINE_SAYS: &str =
    "Write one line's cleaned text. Call it once for every line, in order.";
pub const LINE_NUMBER_SAYS: &str = "The line's number, as given.";
pub const LINE_TEXT_SAYS: &str = "That line's cleaned text, and only that line's.";

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Its 1-based position in this block, as the model is shown and sends back.
    pub n: u32,
    /// Not an argument of `fix_line`: a fix cannot move a line in time.
    pub start: f64,
    pub end: f64,
    /// Nor this: a fix cannot change who spoke.
    pub speaker: String,
    pub text: String,
}

impl Line {}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    lines: Vec<Line>,
    fixed: Vec<(u32, String)>,
}

impl Block {
    pub fn new(lines: Vec<Line>) -> Block {
        Block {
            lines,
            fixed: Vec::new(),
        }
    }

    /// An error when `n` is not in this block or the text has a tab.
    pub fn fix_line(&mut self, n: u32, text: &str) -> String {
        if !self.lines.iter().any(|line| line.n == n) {
            let (first, last) = match (self.lines.first(), self.lines.last()) {
                (Some(first), Some(last)) => (first.n, last.n),
                // No lines at all: nothing to name, and the model needs to hear that.
                _ => return crate::tools::error("this block has no lines to fix"),
            };
            return crate::tools::error(&format!(
                "line {n} is not in this block -- it runs {first}..={last}"
            ));
        }
        if text.contains('\t') {
            return crate::tools::error(&format!(
                "line {n} has a tab in it -- a tab separates the fields of transcript.txt, \
                 so it would be read as two lines"
            ));
        }
        match self.fixed.iter_mut().find(|(at, _)| *at == n) {
            Some(entry) => entry.1 = text.to_string(),
            None => self.fixed.push((n, text.to_string())),
        }
        crate::tools::ok(&json!({"line": n, "text": text}))
    }

    pub fn fixes(&self) -> &[(u32, String)] {
        &self.fixed
    }

    pub fn apply(&self) -> Vec<Line> {
        self.lines
            .iter()
            .map(|line| {
                let mut fixed = line.clone();
                if let Some((_, text)) = self.fixed.iter().find(|(n, _)| *n == line.n) {
                    fixed.text = text.clone();
                }
                fixed
            })
            .collect()
    }
}
