//! What the window's log pane shows of the run's record (03-shell §1): stage changes, failures, refusals. What
//! repeats per frame or per recording is left out, by four rules and no list of sentences.

/// A longer record only ever appends to what a shorter one showed, so the pane can be painted by appending.
pub fn shown(record: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    // The shapes of the per-recording lines already shown since the last line of another kind.
    let mut seen: Vec<String> = Vec::new();
    let mut after_batch_call = false;
    for line in record {
        if is_command(line) || is_progress(line) {
            continue;
        }
        // A batch step's routine lines about one call, and the preview after them.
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

/// Four spaces, then ffmpeg or ffprobe (by any path), as [`crate::subprocess::log_line`] writes a command.
pub fn is_command(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("    ") else {
        return false;
    };
    let program = rest.split_whitespace().next().unwrap_or("");
    let name = program.rsplit('/').next().unwrap_or(program);
    matches!(name, "ffmpeg" | "ffprobe")
}

/// A step count as the progress bar words it ("extracting frames 3/8"): in the pane it only repeats.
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

/// A `>>> [name] …` line with the name and every number taken out, so the same sentence about the next recording
/// matches; `None` for any other line, warnings included.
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

pub fn stage_line(name: &str, phase: usize, of: usize) -> String {
    format!(">>> {name} \u{2014} stage {phase} of {of}")
}
