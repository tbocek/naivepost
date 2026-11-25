//! P.machine.seamRetries (`spec/10-parameters.md`, default 1): how many times the text-edit pass asks a refused
//! join again, each ask in its own cache slot.

pub const SEAM_RETRIES: u32 = 1;

const ASKING_ONCE_MORE: &str = "asking once more";
const NOTHING_REMOVED: &str = "nothing removed there";

/// A refusal on the last leaves the join untouched.
pub fn attempts(retries: u32) -> u32 {
    retries + 1
}

pub fn more_coming(attempt: u32, retries: u32) -> bool {
    attempt < retries
}

pub fn log_tail(attempt: u32, retries: u32) -> &'static str {
    if more_coming(attempt, retries) {
        ASKING_ONCE_MORE
    } else {
        NOTHING_REMOVED
    }
}

/// Each retry carries ` try N`, else `crate::llm_cache` would serve back the refused reply.
pub fn ask_slot(base: &str, attempt: u32) -> String {
    if attempt == 0 {
        base.to_string()
    } else {
        format!("{base}|try {}", attempt + 1)
    }
}

/// Per join, so one join's refusals never spend another's retries; a transport error is not a refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asking {
    pub attempt: u32,
    pub retries: u32,
}

impl Asking {
    pub fn start(retries: u32) -> Asking {
        Asking {
            attempt: 0,
            retries,
        }
    }

    pub fn spent_all(&self) -> bool {
        self.attempt >= attempts(self.retries)
    }

    /// The refusal line's tail, or `None` once every ask is used up.
    pub fn refused(&mut self) -> Option<&'static str> {
        if self.attempt >= attempts(self.retries) {
            return None;
        }
        let tail = log_tail(self.attempt, self.retries);
        self.attempt += 1;
        Some(tail)
    }
}
