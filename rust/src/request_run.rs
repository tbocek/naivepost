//! The sentence a run ends with — `spec/09-llm-and-tools.md` §10's last paragraph.

use std::cell::Cell;

use crate::request_timing::{self, ServiceTally};
use crate::requests::{self, Request};

thread_local! {
    /// `requests.tsv`'s row count when this thread's run started; zero with no project open.
    static RUN_MARK: Cell<usize> = const { Cell::new(0) };
}

pub fn note_run_begins() {
    RUN_MARK.with(|mark| mark.set(rows_written()));
}

pub fn run_rows() -> Option<Vec<Request>> {
    let tree = crate::web_request_log::session_tree()?;
    let all = requests::read(&tree).ok()?;
    let mark = RUN_MARK.with(|mark| mark.get());
    Some(all.into_iter().skip(mark).collect())
}

pub fn closing_line() -> Option<String> {
    let rows = run_rows()?;
    let tallies: Vec<ServiceTally> = request_timing::tally(&rows);
    Some(request_timing::summary_line(&tallies))
}

pub fn log_closing_line() {
    let line = match closing_line() {
        Some(line) => line,
        // §10 still wants the sentence; `none` is the truth about what this run can show.
        None => request_timing::summary_line(&[]),
    };
    crate::ui::window::log_line(&line);
}

/// The header is not a row ([`requests::read`]'s rule).
fn rows_written() -> usize {
    match crate::web_request_log::session_tree() {
        Some(tree) => requests::read(&tree)
            .map(|rows| rows.len())
            .unwrap_or_default(),
        None => 0,
    }
}
