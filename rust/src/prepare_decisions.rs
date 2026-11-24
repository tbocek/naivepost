//! How two heard words compare, for the text edit's dedupe and restart rules and the join pass (`spec/12-decisions.md` §3).

/// Whether two heard words are the same word. Short words are held to exactness because "to" and
/// "two" differ by one edit and are not the same word.
pub(crate) fn same_word(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if a.chars().count() < 3 || b.chars().count() < 3 {
        return false;
    }
    a.starts_with(b) || b.starts_with(a) || one_edit(a, b)
}

fn one_edit(a: &str, b: &str) -> bool {
    let (long, short) = if a.chars().count() >= b.chars().count() {
        (a, b)
    } else {
        (b, a)
    };
    let long: Vec<char> = long.chars().collect();
    let short: Vec<char> = short.chars().collect();
    if long.len() > short.len() + 1 {
        return false;
    }
    let mut i = 0usize;
    let mut j = 0usize;
    let mut seen = false;
    while i < long.len() && j < short.len() {
        if long[i] == short[j] {
            i += 1;
            j += 1;
            continue;
        }
        if seen {
            return false;
        }
        seen = true;
        if long.len() > short.len() {
            i += 1;
        } else {
            i += 1;
            j += 1;
        }
    }
    !(seen && (long.len() - i > 0 || short.len() - j > 0))
}
