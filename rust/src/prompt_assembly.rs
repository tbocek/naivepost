//! Prompt assembly (`spec/09-llm-and-tools.md` §8): the system message cut to the sections a job can use, plus its
//! prompt, addenda and precedence rule; the user message with the User Context, speech rule and material.

use crate::narrate_pass;

/// Blocks on blank lines; the jobs list's body arrives as its own `None`-head block, folded in by [`cut_system`].
fn split_blocks(text: &str) -> Vec<String> {
    let mut blocks: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                blocks.push(current.join("\n"));
                current.clear();
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current.join("\n"));
    }
    blocks
}

pub fn is_job_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    JOB_LABEL.iter().any(|(_, l)| trimmed.starts_with(l))
}

pub const JOBS_HEAD: &str = "WHAT EACH JOB IS GIVEN";

/// Longest-first where one head prefixes another (`head_of` walks in order).
pub const KNOWN_HEADS: [&str; 8] = [
    "WHAT EACH JOB IS GIVEN",
    "THE FOUR STEPS",
    "NEVER INVENT",
    "THE MATERIAL",
    "THE ANSWER",
    "THE CLOCKS",
    "THE CUT",
    "TOOLS",
];

/// `None` means no row: `system` and `policy` get the whole prompt (§8). `speed` lacks NEVER INVENT: it answers rates.
pub fn sections_for(key: &str) -> Option<&'static [&'static str]> {
    match key {
        // Prepare's three write the lines every later job reads: material and clocks, not the downstream steps.
        "describe" | "fix" | "retake" => Some(&[
            "THE ANSWER",
            "THE MATERIAL",
            "THE CLOCKS",
            JOBS_HEAD,
            "NEVER INVENT",
        ]),
        "textedit" | "translate" => Some(&["THE ANSWER", JOBS_HEAD, "NEVER INVENT"]),
        // The jobs that write over clips already chosen: they need THE CUT but not THE FOUR STEPS.
        "captions" | "effects" => Some(&[
            "THE ANSWER",
            "THE MATERIAL",
            "THE CLOCKS",
            "THE CUT",
            JOBS_HEAD,
            "NEVER INVENT",
        ]),
        "cut" => Some(&[
            "THE ANSWER",
            "THE MATERIAL",
            "THE CLOCKS",
            "THE FOUR STEPS",
            "THE CUT",
            JOBS_HEAD,
            "TOOLS",
            "NEVER INVENT",
        ]),
        "narrate" | "youtube" => Some(&[
            "THE ANSWER",
            "THE MATERIAL",
            "THE CLOCKS",
            "THE FOUR STEPS",
            JOBS_HEAD,
            "TOOLS",
            "NEVER INVENT",
        ]),
        "speed" => Some(&["THE ANSWER", "THE CUT", JOBS_HEAD]),
        _ => None,
    }
}

/// `fix` is "transcript:" and `youtube` is "upload text:": the list speaks of the job, not the prompt file.
pub const JOB_LABEL: [(&str, &str); 11] = [
    ("describe", "describe:"),
    ("fix", "transcript:"),
    ("retake", "retake:"),
    ("textedit", "textedit:"),
    ("cut", "cut:"),
    ("captions", "captions:"),
    ("speed", "speed:"),
    ("effects", "effects:"),
    ("narrate", "narrate:"),
    ("translate", "translate:"),
    ("youtube", "upload text:"),
];

pub fn job_label(key: &str) -> Option<&'static str> {
    JOB_LABEL.iter().find(|(k, _)| *k == key).map(|(_, l)| *l)
}

/// Prefix, not equality: the jobs-list heading runs on into prose; `Some("")` for an unknown upper-case heading.
fn known_head(first_line: &str) -> Option<&'static str> {
    let line = first_line.trim();
    KNOWN_HEADS
        .iter()
        .find(|head| line.starts_with(**head))
        .copied()
}

/// Upper-case words on their own line, so an unknown section added to the system box still reaches every job (§8).
pub fn is_heading(first_line: &str) -> bool {
    if known_head(first_line).is_some() {
        return true;
    }
    let line = first_line.trim();
    if line.is_empty() || line.ends_with('.') {
        return false;
    }
    !line.is_empty()
        && line == line.to_uppercase()
        && line
            .chars()
            .all(|c| matches!(c, 'A'..='Z' | ' ' | ',' | '-'))
}

pub fn head_of(block: &str) -> Option<&'static str> {
    let first_line = block.lines().next().unwrap_or("");
    if let Some(head) = known_head(first_line) {
        return Some(head);
    }
    if is_heading(first_line) {
        return Some("?");
    }
    None
}

/// Keeps a block whose head [`sections_for`] wants, a preamble, or an unknown heading; inside the jobs list only this
/// job's line and examples survive (§8), and the heading goes with them.
pub fn cut_system(system: &str, key: &str) -> String {
    let want = sections_for(key);
    // Fold the jobs list into one block: a `None` block whose first line is a job line belongs to the list above it.
    let mut blocks: Vec<String> = Vec::new();
    for block in split_blocks(system) {
        if head_of(&block).is_none() && block.lines().next().map(is_job_line).unwrap_or(false) {
            if let Some(last) = blocks.last_mut() {
                last.push('\n');
                last.push_str(&block);
                continue;
            }
        }
        blocks.push(block);
    }

    let mut out: Vec<String> = Vec::new();
    let mut seen_heading = false;

    for block in &blocks {
        let head = head_of(block);
        if head.is_some() {
            seen_heading = true;
        }
        let keep = match head {
            None => !seen_heading,
            Some("?") => true,
            Some(head) => match want {
                None => true,
                Some(rows) => rows.contains(&head),
            },
        };
        if !keep {
            continue;
        }
        if head != Some(JOBS_HEAD) {
            if !block.trim().is_empty() {
                out.push(block.clone());
            }
            continue;
        }
        // The jobs list: whole-prompt keys keep it as written; others get the heading and their own lines.
        if want.is_none() {
            out.push(block.clone());
            continue;
        }
        let heading_line = block.lines().next().unwrap_or("").to_string();
        let mine = own_lines_in_jobs_block(block, key);
        if mine.is_empty() {
            continue;
        }
        let mut rebuilt = vec![heading_line];
        rebuilt.extend(mine);
        out.push(rebuilt.join("\n"));
    }

    out.join("\n\n")
}

pub fn own_lines_in_jobs_block(block: &str, key: &str) -> Vec<String> {
    let label: &str = match job_label(key) {
        Some(label) => label,
        None => return Vec::new(),
    };
    let mut out: Vec<String> = Vec::new();
    let mut mine = false;
    for line in block.lines() {
        if is_heading(line) {
            continue;
        }
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            if mine {
                out.push(String::new());
            }
            continue;
        }
        // Job lines are two-space indented like examples elsewhere, so a job line is known by its label.
        if JOB_LABEL.iter().any(|(_, l)| trimmed.starts_with(l)) {
            mine = trimmed.starts_with(label);
        }
        if mine {
            out.push(line.to_string());
        }
    }
    out
}

/// The second half of the precedence rule: a context talking about something another job makes.
pub const PRECEDENCE_OTHER_JOBS: &str = "The context is written once for the whole session and every job is given the same copy, so it carries instructions for jobs that are not yours: a title, a description, a thumbnail, what the transcript should spell, how long the video should be. An instruction that names a step or a thing another job makes is that job's. Where you meet one, it is not an instruction to you and it does not change what your answer is: answer your own question, in your own shape, and leave it alone.";

/// Assembled here rather than in each prompt file so every wording carries it, a project's edited copy included.
pub fn precedence_rule() -> String {
    format!("{}\n\n{}", narrate_pass::CTX_INTRO, PRECEDENCE_OTHER_JOBS)
}

/// The cut system prompt, the job's prompt, the narrate-only addenda and the precedence rule; empty pieces add nothing.
pub fn system_message(
    system: &str,
    key: &str,
    job_prompt: &str,
    context: &str,
    speech: bool,
    captions_only: bool,
) -> String {
    let job = if key == "narrate" {
        narrate_pass::system(job_prompt, speech, captions_only)
    } else {
        job_prompt.to_string()
    };

    let mut pieces: Vec<String> = Vec::new();
    let cut = cut_system(system, key);
    if !cut.trim().is_empty() {
        pieces.push(cut);
    }
    if !job.trim().is_empty() {
        pieces.push(job);
    }
    if !context.trim().is_empty() {
        pieces.push(precedence_rule());
    }
    pieces.join("\n\n")
}

pub fn carries_speech_rule(key: &str) -> bool {
    matches!(key, "cut" | "narrate")
}

/// The User Context without its `SCRIPT START`..`SCRIPT STOP` block, for the transcript fixer: with the script in
/// view the model rewrites what was said to match it. A context with no such block is unchanged.
pub fn without_script(context: &str) -> String {
    let Ok(block) = regex::Regex::new(r"(?s)\*+\s*SCRIPT START\s*\*+.*?\*+\s*SCRIPT STOP\s*\*+")
    else {
        return context.to_string();
    };
    block.replace_all(context, "").into_owned()
}

pub fn user_message(context: &str, key: &str, material: &str) -> String {
    let mut pieces: Vec<String> = Vec::new();
    if !context.trim().is_empty() {
        pieces.push(format!("{}\n\n{}", narrate_pass::CTX_INTRO, context.trim()));
        if carries_speech_rule(key) {
            pieces.push(narrate_pass::CTX_SPEECH.to_string());
        }
    }
    if !material.trim().is_empty() {
        pieces.push(material.trim().to_string());
    }
    pieces.join("\n\n")
}
