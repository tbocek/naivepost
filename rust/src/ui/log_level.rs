//! §03-shell.md §1: the log's level comes off the line and shows as a colour, not as a prefix.

use adw::prelude::*;
use gtk4 as gtk;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Progress,
    Failure,
    Detail,
    Plain,
}

impl Level {
    /// `None` for progress and unmarked lines: they take the view's own foreground, readable in a dark theme.
    pub fn tag(self) -> Option<&'static str> {
        match self {
            Self::Failure => Some(FAILURE_TAG),
            Self::Detail => Some(DETAIL_TAG),
            Self::Progress | Self::Plain => None,
        }
    }
}

pub const FAILURE_COLOUR: &str = "#c01c28";
/// A detail's foreground, 45 % towards the log's background: GTK's `GtkTextTag` has no `fade-alpha`.
pub const DETAIL_COLOUR: &str = "#6f6f6f";

pub const FAILURE_TAG: &str = "log-failure";
pub const DETAIL_TAG: &str = "log-detail";

/// The progress and failure markers, as §7 spells them.
const PROGRESS_MARK: &str = ">>> ";
const FAILURE_MARK: &str = "!!! ";
const DETAIL_MARK: &str = "    ";

pub fn level_of(line: &str) -> Level {
    if line.starts_with(PROGRESS_MARK) {
        Level::Progress
    } else if line.starts_with(FAILURE_MARK) {
        Level::Failure
    } else if line.starts_with(DETAIL_MARK) {
        Level::Detail
    } else {
        Level::Plain
    }
}

/// The line without its four-character marker (a detail's indent trimmed).
pub fn body_of(line: &str) -> &str {
    match level_of(line) {
        Level::Progress => &line[PROGRESS_MARK.len()..],
        Level::Failure => &line[FAILURE_MARK.len()..],
        Level::Detail => line.trim_start(),
        Level::Plain => line,
    }
}

/// Idempotent; called before any tag is applied, so a line is never drawn plain for lack of them.
pub fn install_tags(buffer: &gtk::TextBuffer) {
    if buffer.tag_table().lookup(FAILURE_TAG).is_none() {
        buffer.create_tag(Some(FAILURE_TAG), &[("foreground", &FAILURE_COLOUR)]);
    }
    if buffer.tag_table().lookup(DETAIL_TAG).is_none() {
        buffer.create_tag(Some(DETAIL_TAG), &[("foreground", &DETAIL_COLOUR)]);
    }
}

pub fn paint(buffer: &gtk::TextBuffer, line: &str) {
    install_tags(buffer);
    let level = level_of(line);
    let start = buffer.end_iter().offset();
    buffer.insert(&mut buffer.end_iter(), body_of(line));
    buffer.insert(&mut buffer.end_iter(), "\n");
    if let Some(tag) = level.tag() {
        let from = buffer.iter_at_offset(start);
        // A log line never contains a newline of its own, so the tag covers one buffer line.
        let to = buffer
            .iter_at_line(from.line() + 1)
            .unwrap_or_else(|| buffer.end_iter());
        buffer.apply_tag_by_name(tag, &from, &to);
    }
}
