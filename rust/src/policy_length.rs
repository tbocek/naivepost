//! §12 entry 21 — reading a target length out of the User Context's own words.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// The length in seconds, or [`crate::tools::cutpass::NO_TARGET`] when nothing was understood.
    pub seconds: f64,
    /// Whether the text named a length at all, even an unparsed one; `false` is the ordinary case, not a failure.
    pub mentioned: bool,
}

impl Reading {}

const SPELLED_NUMBERS: [(&str, f64); 20] = [
    ("one", 1.0),
    ("two", 2.0),
    ("three", 3.0),
    ("four", 4.0),
    ("five", 5.0),
    ("six", 6.0),
    ("seven", 7.0),
    ("eight", 8.0),
    ("nine", 9.0),
    ("ten", 10.0),
    ("eleven", 11.0),
    ("twelve", 12.0),
    ("thirteen", 13.0),
    ("fourteen", 14.0),
    ("fifteen", 15.0),
    ("sixteen", 16.0),
    ("seventeen", 17.0),
    ("eighteen", 18.0),
    ("nineteen", 19.0),
    ("twenty", 20.0),
];

const HALF: &str = "half";

/// Unit words, singular (plurals trim an `s`); a number is a length only beside one of these.
const UNITS: [(&str, f64); 5] = [
    ("second", 1.0),
    ("sec", 1.0),
    ("minute", 60.0),
    ("min", 60.0),
    ("hour", 3600.0),
];

/// [`Reading::NONE`] when the text speaks no length; `mentioned` with 0 seconds when it speaks one unread here.
pub fn target_length_of(context: &str) -> Reading {
    let text = context.to_lowercase();
    // Half first: "half an hour" contains "an hour", which would read 3600 for a stated 1800 (§12's example).
    if let Some(seconds) = read_half(&text) {
        return Reading {
            seconds,
            mentioned: true,
        };
    }
    if let Some(seconds) = read_article(&text) {
        return Reading {
            seconds,
            mentioned: true,
        };
    }
    // Before the digit arm, which would read `1h20` as `1 h` and drop the `20`.
    if let Some(seconds) = read_hour_minutes(&text) {
        return Reading {
            seconds,
            mentioned: true,
        };
    }
    if let Some(seconds) = read_spelled(&text) {
        return Reading {
            seconds,
            mentioned: true,
        };
    }
    if let Some(seconds) = read_digits(&text) {
        return Reading {
            seconds,
            mentioned: true,
        };
    }
    // Nothing parseable: still say whether the text tried to name a length ("a while", "short and punchy").
    Reading {
        seconds: crate::tools::cutpass::NO_TARGET,
        mentioned: mentions_length(&text),
    }
}

fn read_half(text: &str) -> Option<f64> {
    if !text.contains(HALF) {
        return None;
    }
    let hour = unit_seconds("hour")?;
    if !text.contains(HALF) {
        return None;
    }
    if text.contains("half an hour") || text.contains("half hour") || text.contains("half-hour") {
        return Some(hour * 0.5);
    }
    if text.contains("hour and a half") || text.contains("hours and a half") {
        return Some(hour * 1.5);
    }
    None
}

/// `1h20`, glued form only: with a space the digit arm reads it.
fn read_hour_minutes(text: &str) -> Option<f64> {
    let bytes: Vec<char> = text.chars().collect();
    for (index, ch) in bytes.iter().enumerate() {
        if *ch != 'h' {
            continue;
        }
        let mut hour_start = index;
        while hour_start > 0 && bytes[hour_start - 1].is_ascii_digit() {
            hour_start -= 1;
        }
        if hour_start == index {
            continue;
        }
        let hours: f64 = bytes[hour_start..index]
            .iter()
            .collect::<String>()
            .parse()
            .ok()?;
        let mut end = index + 1;
        let mut digits = String::new();
        while end < bytes.len() && bytes[end].is_ascii_digit() && digits.len() < 2 {
            digits.push(bytes[end]);
            end += 1;
        }
        if digits.len() != 2 {
            continue;
        }
        let minutes: f64 = digits.parse().ok()?;
        if minutes >= 60.0 {
            continue;
        }
        return Some(hours * 3600.0 + minutes * 60.0);
    }
    None
}

/// The indefinite article as a count of one (`an hour`); the trailing space makes the unit a whole word.
fn read_article(text: &str) -> Option<f64> {
    for unit in ["hour", "minute", "second"] {
        for article in ["an ", "a "] {
            for suffix in ["", "s"] {
                if text.contains(&format!("{article}{unit}{suffix} "))
                    || text.ends_with(&format!("{article}{unit}{suffix}"))
                {
                    return unit_seconds(unit);
                }
            }
        }
    }
    None
}

fn read_spelled(text: &str) -> Option<f64> {
    for (unit, seconds_each) in UNITS {
        for suffix in ["s", ""] {
            let word = format!("{unit}{suffix}");
            let Some(at) = find_word(text, &word) else {
                continue;
            };
            let before = text[..at].trim_end();
            let last_word = before
                .split(|c: char| !c.is_alphabetic())
                .next_back()
                .unwrap_or("");
            if let Some((_, count)) = SPELLED_NUMBERS.iter().find(|(name, _)| *name == last_word) {
                return Some(count * seconds_each);
            }
        }
    }
    None
}

fn read_digits(text: &str) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if !chars[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let mut number = String::new();
        while index < chars.len() && chars[index].is_ascii_digit() {
            number.push(chars[index]);
            index += 1;
        }
        let mut after = index;
        while after < chars.len() && (chars[after] == ' ' || chars[after] == '-') {
            after += 1;
        }
        let tail: String = chars[after..].iter().collect();
        if let Some(seconds_each) = unit_at_start(&tail) {
            let count: f64 = number.parse().ok()?;
            return Some(count * seconds_each);
        }
    }
    None
}

fn unit_at_start(tail: &str) -> Option<f64> {
    for (unit, seconds_each) in UNITS {
        if tail.starts_with(unit) {
            return Some(seconds_each);
        }
    }
    // One-letter abbreviations only as a word, so the `m` of "minutes" does not answer twice.
    let first = tail.chars().next()?;
    match first {
        's' => Some(1.0),
        'm' => Some(60.0),
        'h' => Some(3600.0),
        _ => None,
    }
}

fn mentions_length(text: &str) -> bool {
    for word in [
        "length",
        "duration",
        "runtime",
        "run time",
        "how long",
        "too long",
        "as long as",
    ] {
        if text.contains(word) {
            return true;
        }
    }
    // Phrases, not bare words, so "while editing" is not a mentioned length.
    for phrase in [
        "a while",
        "for ages",
        "a bit long",
        "keep it short",
        "short and",
    ] {
        if text.contains(phrase) {
            return true;
        }
    }
    false
}

fn unit_seconds(unit: &str) -> Option<f64> {
    UNITS
        .iter()
        .find(|(name, _)| *name == unit)
        .map(|(_, seconds)| *seconds)
}

fn find_word(text: &str, word: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(offset) = text[from..].find(word) {
        let at = from + offset;
        let before_ok = at == 0 || !text.as_bytes()[at - 1].is_ascii_alphabetic();
        let after_at = at + word.len();
        let after_ok = after_at >= text.len() || !text.as_bytes()[after_at].is_ascii_alphabetic();
        if before_ok && after_ok {
            return Some(at);
        }
        from = at + word.len();
    }
    None
}
