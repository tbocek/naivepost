//! The time stepper's rules, without a widget: banded steps, how a time shows itself and how typed time is
//! read back. `spec/06-effects.md` F3.13 (the audio shift's value); the widget is [`crate::ui::ms_stepper`].
//!
//! Copied in behaviour from the user's other project (`numberEntry` with time units): a nudge moves the
//! value's leading digit — 1 ms steps under 10 ms, 10 ms steps to 90 ms, 100 ms steps under a second, whole
//! seconds to 9 s — and zero is a boundary like the rest, so − at 0 is −1 ms and negative values step as the
//! mirror of positive ones.

/// 10^(digits − 1) of a positive whole number: the size of one leading-digit step (1 → 1, 45 → 10, 999 → 100).
pub fn magnitude_of(value: i64) -> i64 {
    let mut step = 1;
    let mut rest = value.max(1);
    while rest >= 10 {
        rest /= 10;
        step *= 10;
    }
    step
}

/// One step up: off-band values round onto the band in the direction pressed, and crossing a boundary lands
/// exactly on it (95 → 100, 100 → 200, −100 → −90).
pub fn banded_up(value: i64) -> i64 {
    if value < 0 {
        return -banded_down(-value);
    }
    if value == 0 {
        return 1;
    }
    let step = magnitude_of(value);
    (value / step + 1) * step
}

/// One step down: down from 100 is 90, not 0; down from 0 is −1.
pub fn banded_down(value: i64) -> i64 {
    if value < 0 {
        return -banded_up(-value);
    }
    if value <= 1 {
        return value - 1;
    }
    let step = magnitude_of((value - 1).max(1));
    // ceil(value / step) − 1, in whole numbers.
    ((value + step - 1) / step - 1) * step
}

/// How a time field shows itself: "20ms" under 100 ms either side of nought, else seconds with at most three
/// decimals and no trailing zeros ("0.12s", "2.5s", "-0.25s", "1s").
pub fn format_ms(ms: i64) -> String {
    if ms.abs() < 100 {
        return format!("{ms}ms");
    }
    let text = format!("{:.3}", ms as f64 / 1000.0);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text}s")
}

/// Typed time read back: "0.2s" → 200, "20ms" → 20, a bare "200" is milliseconds, a comma reads as a point,
/// a leading + or − (also the typographic −) is a sign. `None` for anything else, so a half-typed field keeps
/// the last good value instead of becoming 0.
pub fn parse_ms(text: &str) -> Option<i64> {
    let text = text.trim().replace('\u{2212}', "-");
    let lower = text.to_ascii_lowercase();
    let (number, seconds) = if let Some(head) = lower.strip_suffix("ms") {
        (head.trim_end().to_string(), false)
    } else if let Some(head) = lower.strip_suffix('s') {
        (head.trim_end().to_string(), true)
    } else {
        (lower.clone(), false)
    };
    let number = number.replace(',', ".");
    let unsigned = number
        .strip_prefix('-')
        .or_else(|| number.strip_prefix('+'))
        .unwrap_or(&number);
    // Digits, at most one point, a digit on each side of it: "1.", ".5" and "1e3" are not times.
    let mut parts = unsigned.split('.');
    let whole = parts.next().unwrap_or_default();
    let fraction = parts.next();
    if parts.next().is_some()
        || whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || fraction.is_some_and(|f| f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    let ms = if seconds { value * 1000.0 } else { value };
    ms.is_finite().then(|| ms.round() as i64)
}

/// A value held inside the field's range.
pub fn clamp(value: i64, lower: i64, upper: i64) -> i64 {
    value.clamp(lower, upper)
}

/// What a scroll of `dy` notches does, given the fractions left over from the last one: the steps to take
/// (positive = up, which is a scroll AWAY, negative `dy`) and the fraction kept for next time. A touchpad
/// scrolls in fractions of a notch many times a second, so the fractions add up to whole steps rather than
/// each being one.
pub fn scroll_steps(carried: f64, dy: f64) -> (i32, f64) {
    let mut scrolled = carried + dy;
    let mut steps = 0;
    while scrolled.abs() >= 1.0 {
        if scrolled < 0.0 {
            steps += 1;
            scrolled += 1.0;
        } else {
            steps -= 1;
            scrolled -= 1.0;
        }
    }
    (steps, scrolled)
}
