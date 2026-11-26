//! §06-effects §3 Flows S1, shared helpers: the per-clip passes keep their tools on the wire, and a plain JSON
//! document instead of a call is unreadable. One scenario per binary: `fixture()` pins process-wide env and cwd.

use crate::suite::captions_wire_harness as harness;

pub use harness::*;

/// The batch: two clips of ten seconds, so a caption at 1..4 sits inside the clip and over the floor.
pub fn clips() -> Vec<(u32, f64)> {
    vec![(1u32, 10.0), (2u32, 10.0)]
}

/// Rows paid for on the wire, one per request answered: the fake's plain-JSON reply to a stream makes every ask
/// two identical requests, so served replies (`Seen::reply`) are counted instead.
pub fn rows_paid(fixture: &Fixture) -> usize {
    read(&fixture.tree.requests_tsv())
        .lines()
        .filter(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            fields.contains(&"captions") && fields.contains(&"chat") && !fields.contains(&"cache")
        })
        .count()
}

/// Whether anything under this step's cache folder holds `needle`.
pub fn kept(fixture: &Fixture, needle: &str) -> bool {
    let mut stack = vec![fixture.root.join("session.naivepost/cache/llm/captions")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if std::fs::read_to_string(&path).is_ok_and(|text| text.contains(needle)) {
                return true;
            }
        }
    }
    false
}

pub fn log_said(says: impl Fn(&str) -> bool) -> bool {
    naivepost::ui::window_logs().iter().any(|line| says(line))
}
