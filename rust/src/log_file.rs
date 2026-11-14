//! §5's "Write the full log to a file": every line of the run's record, with its time, appended to
//! `naivepost.log` in the open project folder while the Settings tick is on. The pane shows what matters
//! ([`crate::log_shown`]); this file is the whole record, for looking into a run afterwards.

use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const FILE_NAME: &str = "naivepost.log";
/// How long the tick's answer is trusted before `llm.conf` is read again: a line must not cost a file read.
const RECHECK: Duration = Duration::from_secs(2);

thread_local! {
    static ASKED: RefCell<Option<(Instant, bool)>> = const { RefCell::new(None) };
}

/// Whether the settings say to write the file.
pub fn is_on(conf: &crate::settings::Conf) -> bool {
    conf.log_file == "on"
}

/// One line as the file holds it.
pub fn stamped(time: &str, line: &str) -> String {
    format!("{time} {line}\n")
}

/// Append `line` to `dir`'s log file. A folder that is not there yet is not made for it.
pub fn append(dir: &Path, time: &str, line: &str) -> std::io::Result<PathBuf> {
    let file = dir.join(FILE_NAME);
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)?;
    out.write_all(stamped(time, line).as_bytes())?;
    Ok(file)
}

fn on_now() -> bool {
    ASKED.with(|asked| {
        if let Some((at, on)) = *asked.borrow() {
            if at.elapsed() < RECHECK {
                return on;
            }
        }
        let on = crate::settings::from_environment()
            .and_then(|paths| crate::settings::read(&paths).ok())
            .is_some_and(|conf| is_on(&conf));
        *asked.borrow_mut() = Some((Instant::now(), on));
        on
    })
}

/// The tick was just pressed: the next line asks the settings again instead of waiting out [`RECHECK`].
pub fn forget() {
    ASKED.with(|asked| *asked.borrow_mut() = None);
}

/// The log's own door: called with every line the window records. Says nothing and fails quietly: a log that
/// cannot be written must not stop the run it describes.
pub fn note(line: &str) {
    if !on_now() {
        return;
    }
    let Some(dir) = crate::startup::open_dir_if_set().filter(|dir| dir.is_dir()) else {
        return;
    };
    let time = glib::DateTime::now_local()
        .ok()
        .and_then(|now| now.format("%Y-%m-%d %H:%M:%S").ok())
        .map(|text| text.to_string())
        .unwrap_or_default();
    let _ = append(&dir, &time, line);
}
