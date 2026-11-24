//! What the window's log pane shows of the run's record (03-shell §1 "The log shows what matters").
//!
//! Every flow logs what it does, and the record keeps all of it (tests and diagnosis read it). The pane is for
//! a person: a change of stage, a failure, a refusal, something to act on. What repeats per frame or per
//! recording is never read and buries those, so it is left out here, by four rules and no list of sentences.

/// The lines of `record` the pane shows, in order. A longer record only ever adds lines to the end of what a
/// shorter one showed, so the pane can be painted by appending.
pub fn shown(record: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    // The shapes of the per-recording lines already shown since the last line of another kind.
    let mut seen: Vec<String> = Vec::new();
    // Whether the last line left out was a batch call's: its reply preview goes with it.
    let mut after_batch_call = false;
    for line in record {
        if is_command(line) || is_progress(line) {
            continue;
        }
        // A batch step's routine lines about one call (`exchanges::is_batch_call_line`), and the preview after them.
        if crate::exchanges::is_batch_call_line(line)
            || (after_batch_call && line.starts_with(crate::exchanges::REPLY_BEGINS))
        {
            after_batch_call = true;
            continue;
        }
        after_batch_call = false;
        match recording_shape(line) {
            Some(shape) => {
                if seen.contains(&shape) {
                    continue;
                }
                seen.push(shape);
            }
            // A stage's own line, a failure, a summary: the next stretch of recordings starts fresh.
            None => seen.clear(),
        }
        out.push(line.clone());
    }
    out
}

/// A command as [`crate::subprocess::log_line`] writes it: four spaces, then ffmpeg or ffprobe (by any path).
/// One is logged per frame extracted and per frame scaled; a command that fails is named in its error.
pub fn is_command(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("    ") else {
        return false;
    };
    let program = rest.split_whitespace().next().unwrap_or("");
    let name = program.rsplit('/').next().unwrap_or(program);
    matches!(name, "ffmpeg" | "ffprobe")
}

/// A step count as the progress bar words it: a line that is no failure and ends in `N/M` ("extracting frames
/// 3/8"). The bar and the status line carry it; in the pane it only repeats, and it must not start a fresh
/// stretch of recordings either.
pub fn is_progress(line: &str) -> bool {
    if line.starts_with("!!!") {
        return false;
    }
    let Some(last) = line.split_whitespace().next_back() else {
        return false;
    };
    let Some((done, of)) = last.split_once('/') else {
        return false;
    };
    let digits = |part: &str| !part.is_empty() && part.chars().all(|each| each.is_ascii_digit());
    digits(done) && digits(of)
}

/// For a routine line about one recording (`>>> [name] …`): what it says with the name and every number taken
/// out, so the same sentence about the next recording has the same shape. `None` for every other line, and for
/// a warning (`!!! [name] …`), which is always shown.
pub fn recording_shape(line: &str) -> Option<String> {
    let rest = line.strip_prefix(">>> [")?;
    let (_, said) = rest.split_once("] ")?;
    let mut shape = String::new();
    let mut in_number = false;
    for each in said.chars() {
        if each.is_ascii_digit() || (in_number && matches!(each, '.' | ':')) {
            if !in_number {
                shape.push('#');
            }
            in_number = true;
        } else {
            in_number = false;
            shape.push(each);
        }
    }
    Some(shape)
}

/// The line a stage opens with in the log: which stage, and where it is in the run.
pub fn stage_line(name: &str, phase: usize, of: usize) -> String {
    format!(">>> {name} \u{2014} stage {phase} of {of}")
}
