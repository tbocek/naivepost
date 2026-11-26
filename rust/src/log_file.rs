//! §5's "Write the full log to a file": every line of the run's record, timed, appended to the project's
//! `naivepost.log` while the Settings tick is on.

use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const FILE_NAME: &str = "naivepost.log";
/// How long the tick's answer is trusted: a line must not cost a file read.
const RECHECK: Duration = Duration::from_secs(2);

thread_local! {
    static ASKED: RefCell<Option<(Instant, bool)>> = const { RefCell::new(None) };
}

pub fn is_on(conf: &crate::settings::Conf) -> bool {
    conf.log_file == "on"
}

pub fn stamped(time: &str, line: &str) -> String {
    format!("{time} {line}\n")
}

/// A folder that is not there yet is not made for it.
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

/// Called with every line the window records; fails quietly, as a log must not stop the run it describes.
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
