//! §06-effects#5-cards-svg-inserts — cards: SVG files that carry their own picture and ask for their words.

use crate::cut_insert;

/// S1: escapes only `% & = ?`, which would be read as structure; a title keeps its spaces, commas and colons.
pub fn esc(value: &str) -> String {
    // `%` first: escaping it after the others would rewrite the `%25` they produced.
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '%' => out.push_str("%25"),
            '&' => out.push_str("%26"),
            '=' => out.push_str("%3D"),
            '?' => out.push_str("%3F"),
            other => out.push(other),
        }
    }
    out
}

/// The inverse of [`esc`], per value: decoding before splitting would let a value smuggle in an argument.
pub fn unesc(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let rest = value;
    let mut i = 0usize;
    while i < rest.len() {
        let tail = &rest[i..];
        if tail.starts_with('%') {
            if let Some(hex) = tail.get(1..3) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    if let Some(c) = char::from_u32(byte as u32) {
                        out.push(c);
                        i += 3;
                        continue;
                    }
                }
            }
            // A `%` that opens nothing is a percent sign: keep the file's bytes.
        }
        let step = tail[1..].find('%').map(|at| at + 1).unwrap_or(tail.len());
        out.push_str(&tail[..step]);
        i += step;
    }
    out
}

/// An insert path and its arguments, in order (S1: order matters; a form lists fields as the card asked).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    pub file: String,
    pub args: Vec<(String, String)>,
}

/// S1: split `file.svg?key=value&…` at the first `?`; a bare `key` has an empty value, duplicates stay in order.
pub fn split_path(raw: &str) -> Path {
    let (file, query) = match raw.split_once('?') {
        Some((f, q)) => (f, Some(q)),
        None => (raw, None),
    };
    let args = query
        .unwrap_or_default()
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (unesc(key), unesc(value))
        })
        .collect();
    Path {
        file: file.to_string(),
        args,
    }
}

pub fn join_path(path: &Path) -> String {
    if path.args.is_empty() {
        return path.file.clone();
    }
    let query: Vec<String> = path
        .args
        .iter()
        .map(|(key, value)| format!("{}={}", esc(key), esc(value)))
        .collect();
    format!("{}?{}", path.file, query.join("&"))
}

/// The characters that change what a document means; quotes are left, as holes sit in text and quoted attributes.
pub fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}

pub fn card_words(doc: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = doc;
    while let Some(open) = rest.find("<text") {
        let Some(tag_end) = rest[open..].find('>') else {
            break;
        };
        let tag = &rest[open..open + tag_end];
        let body_from = open + tag_end + 1;
        if !tag.trim_end().ends_with('/') {
            let Some(close) = rest[body_from..].find("</text>") else {
                break;
            };
            let words: String = rest[body_from..body_from + close]
                .chars()
                .map(|c| match c {
                    '\n' | '\t' => ' ',
                    other => other,
                })
                .collect();
            let collapsed = words.split_whitespace().collect::<Vec<_>>().join(" ");
            let said = unesc(&xml_unescape(&collapsed));
            if !said.is_empty() {
                out.push(said);
            }
        }
        rest = &rest[body_from..];
    }
    out
}

fn xml_unescape(value: &str) -> String {
    value
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

/// S3: write the scope into the document, XML-escaped; no answer and no fallback writes nothing.
pub fn fill(doc: &str, scope: &[(String, String)]) -> String {
    let mut out = String::with_capacity(doc.len());
    let mut pos = 0usize;
    for (hole, (start, end)) in find_holes(doc) {
        out.push_str(&doc[pos..start]);
        let answer = scope
            .iter()
            .find(|(key, _)| *key == hole.name)
            .map(|(_, value)| value.as_str())
            .filter(|value| !value.is_empty())
            .or(hole.fallback.as_deref());
        if let Some(value) = answer {
            out.push_str(&xml_escape(value));
        }
        pos = end;
    }
    out.push_str(&doc[pos..]);
    out
}

/// Each `<!-- … -->` blanked to spaces byte for byte, so offsets match and a hole only a comment names is none (§5).
fn blank_comments(doc: &str) -> String {
    let bytes = doc.as_bytes();
    let mut out = bytes.to_vec();
    let text = std::str::from_utf8(bytes).unwrap_or(doc);
    let mut from = 0usize;
    while let Some(rel) = text[from..].find("<!--") {
        let start = from + rel;
        let after = start + 4;
        let Some(rel_end) = text[after..].find("-->") else {
            break;
        };
        let end = after + rel_end + 3;
        for byte in out.iter_mut().take(end).skip(start) {
            *byte = b' ';
        }
        from = end;
    }
    // Only the ASCII bytes of `<!--`/`-->` are replaced, so no UTF-8 sequence is split.
    String::from_utf8(out).expect("blanking comments keeps valid UTF-8")
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hole {
    pub name: String,
    pub fallback: Option<String>,
}

pub fn holes(doc: &str) -> Vec<Hole> {
    find_holes(doc).into_iter().map(|(hole, _)| hole).collect()
}

fn find_holes(doc: &str) -> Vec<(Hole, (usize, usize))> {
    let blanked = blank_comments(doc);
    let mut out = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = blanked[from..].find("{{") {
        let start = from + rel;
        let Some(rel_end) = blanked[start..].find("}}") else {
            break;
        };
        let end = start + rel_end + 2;
        // Read the name out of the ORIGINAL text; the blanked copy only says where braces really are.
        let body = doc[start + 2..end - 2].trim();
        from = end;
        if body.is_empty() || body.contains('{') || body.contains('\n') {
            continue;
        }
        let (name, fallback) = match body.split_once('|') {
            Some((n, f)) => (n.trim().to_lowercase(), Some(f.to_string())),
            None => (body.to_lowercase(), None),
        };
        out.push((Hole { name, fallback }, (start, end)));
    }
    out
}

/// S6: the render's landscape frame; a smaller card would be scaled and lose its crispness.
pub const CANVAS: (i32, i32) = (1920, 1080);

/// S6: §5 says only "dark"; near-black with a hair of blue.
pub const BACKGROUND: &str = "#0d1117";

/// S4 (`2.2 s stillness at the end`): how long a shipped card holds its finished picture after the last thing moves.
pub const STILLNESS_SECONDS: f64 = 2.2;

pub const BADGE: &str = "badge";
pub const TIER: &str = "tier";

pub const TIER_ROWS: [&str; 6] = ["S", "A", "B", "C", "D", "F"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub name: String,
    pub logo: Option<String>,
}

pub fn parse_items(list: &str) -> Vec<Item> {
    list.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| match entry.split_once('|') {
            Some((name, logo)) => Item {
                name: name.trim().to_string(),
                logo: Some(logo.trim().to_string()),
            },
            None => Item {
                name: entry.to_string(),
                logo: None,
            },
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Arrival {
    pub label: String,
    pub delay: Option<f64>,
    pub logo: Option<String>,
}

/// S4: `A[1.2s]: a.svg, B: b.svg`; an unreadable timing is dropped, not the item.
pub fn parse_arrivals(list: &str) -> Vec<Arrival> {
    list.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let (head, logo) = match entry.split_once(':') {
                Some((h, l)) => (h.trim(), Some(l.trim().to_string())),
                None => (entry.trim(), None),
            };
            let (label, delay) = match head.split_once('[') {
                Some((l, rest)) => (
                    l.trim().to_string(),
                    parse_delay(rest.trim_end_matches(']')),
                ),
                None => (head.to_string(), None),
            };
            Arrival { label, delay, logo }
        })
        .collect()
}

pub fn parse_delay(text: &str) -> Option<f64> {
    text.trim().trim_end_matches('s').trim().parse::<f64>().ok()
}

/// S4: one big letter with a caption; keyTimes start at 0, so the file opened in a browser is the finished badge.
pub fn badge_svg(letter: &str, caption: &str) -> String {
    let (w, h) = CANVAS;
    let cx = w / 2;
    let letter_y = h * 3 / 4;
    let args = format!("letter={}&caption={}", esc(letter), esc(caption));
    let end = 1.0 + STILLNESS_SECONDS;
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" data-naivepost=\"{BADGE}\" data-naivepost-args=\"{args}\">\
         <rect width=\"{w}\" height=\"{h}\" fill=\"{BACKGROUND}\"/>\
         <g transform=\"translate(0,0)\"><text x=\"{cx}\" y=\"{letter_y}\" font-size=\"640\" text-anchor=\"middle\" fill=\"#ffffff\">{letter}</text>\
         <animateTransform attributeName=\"transform\" type=\"translate\" values=\"0 40;0 0;0 0\" keyTimes=\"0;{landed};1\" dur=\"{end}s\" fill=\"freeze\" additive=\"sum\"/></g>\
         <text x=\"{cx}\" y=\"{caption_y}\" font-size=\"72\" text-anchor=\"middle\" fill=\"#c9d1d9\">{caption}</text></svg>",
        letter = xml_escape(letter),
        caption = xml_escape(caption),
        caption_y = h - 80,
        landed = 1.0 / end,
    )
}

/// S4: a board of rows, every tier drawn even when empty; arrivals default to one a second after the board settles.
pub fn tier_svg(rows: &[Item], new: &[Arrival]) -> String {
    let (w, h) = CANVAS;
    // The board's defaults as a path would spell them; a path's arguments merge over these (§8).
    let mut defaults: Vec<String> = TIER_ROWS
        .iter()
        .filter_map(|row| {
            rows.iter()
                .find(|item| item.name.eq_ignore_ascii_case(row))
                .map(|item| format!("{row}={}", item.name))
        })
        .collect();
    if !new.is_empty() {
        let list: Vec<String> = new
            .iter()
            .map(|arrival| match (&arrival.logo, arrival.delay) {
                (Some(logo), Some(delay)) => format!("{}[{delay}s]: {logo}", arrival.label),
                (Some(logo), None) => format!("{}: {logo}", arrival.label),
                (None, Some(delay)) => format!("{}[{delay}s]", arrival.label),
                (None, None) => arrival.label.clone(),
            })
            .collect();
        defaults.push(format!("new={}", list.join(", ")));
    }
    let args = defaults.join("&");
    let mut body = String::new();
    for (n, row) in TIER_ROWS.iter().enumerate() {
        let y = 160 + n as i32 * 140;
        let items: Vec<String> = rows
            .iter()
            .filter(|item| item.name.eq_ignore_ascii_case(row))
            .map(|item| xml_escape(&item.name))
            .collect();
        body.push_str(&format!(
            "<text x=\"120\" y=\"{y}\" font-size=\"96\" fill=\"#ffffff\">{row}</text>\
             <text x=\"320\" y=\"{y}\" font-size=\"56\" fill=\"#c9d1d9\">{}</text>",
            items.join(", ")
        ));
    }
    let delays: Vec<f64> = (0..new.len())
        .map(|n| new[n].delay.unwrap_or(1.0 + n as f64))
        .collect();
    let end = delays.iter().fold(0.0_f64, |last, d| last.max(d + 0.5)) + STILLNESS_SECONDS;
    for (n, (arrival, delay)) in new.iter().zip(&delays).enumerate() {
        body.push_str(&format!(
            "<text x=\"{}\" y=\"900\" font-size=\"56\" fill=\"#ffffff\">{}\
             <animate attributeName=\"opacity\" values=\"0;0;1;1\" keyTimes=\"0;{};{};1\" dur=\"{end}s\" fill=\"freeze\"/></text>",
            320 + n as i32 * 240,
            xml_escape(&arrival.label),
            delay / end,
            (delay + 0.5) / end,
        ));
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" data-naivepost=\"{TIER}\" data-naivepost-args=\"{args}\">\
         <rect width=\"{w}\" height=\"{h}\" fill=\"{BACKGROUND}\"/>{body}</svg>"
    )
}

/// S5's seeds in §8's order: badges, the board (which embeds them as logos), then the guide.
pub fn seeds() -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = TIER_ROWS
        .iter()
        .map(|row| {
            let name: &'static str =
                Box::leak(format!("{}.svg", row.to_lowercase()).into_boxed_str());
            let body: &'static str =
                Box::leak(badge_svg(row, &format!("{row} tier")).into_boxed_str());
            (name, body)
        })
        .collect();
    out.push(("tier.svg", Box::leak(tier_svg(&[], &[]).into_boxed_str())));
    out.push((cut_insert::CARD_GUIDE_FILE, cut_insert::CARD_GUIDE));
    out
}

/// S7: §10's "bake 25 fps"; the preview runs slower ([`crate::cut_insert::PREVIEW_FPS`]) to keep up.
pub const BAKE_FPS: f64 = 25.0;

pub fn bake_times(length: f64) -> Vec<f64> {
    cut_insert::frame_times(length, BAKE_FPS)
}

/// One SMIL animation; `repeat` is [`f64::INFINITY`] for `indefinite`, which has no last frame ([`card_length`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Anim {
    pub attr: String,
    pub values: Vec<String>,
    pub key_times: Vec<f64>,
    pub begin: f64,
    pub dur: f64,
    pub repeat: f64,
    pub freeze: bool,
    pub additive: bool,
}

pub fn parse_anim(tag: &str) -> Option<Anim> {
    let name = tag
        .trim_start_matches('<')
        .split_whitespace()
        .next()?
        .trim_end_matches("/>");
    if !matches!(name, "animate" | "set" | "animateTransform") {
        return None;
    }
    let get = |key: &str| attribute(tag, key);
    let values: Vec<String> = match get("values") {
        Some(list) => list.split(';').map(String::from).collect(),
        None => match get("to") {
            Some(one) => vec![one],
            None => Vec::new(),
        },
    };
    let key_times = match get("keyTimes") {
        Some(list) => list
            .split(';')
            .filter_map(|v| v.trim().parse::<f64>().ok())
            .collect(),
        None => {
            // Evenly spaced; a single value has no ramp, so no key times, and [`value_at`] holds it.
            let n = values.len();
            if n < 2 {
                Vec::new()
            } else {
                (0..n).map(|i| i as f64 / (n - 1) as f64).collect()
            }
        }
    };
    Some(Anim {
        attr: get("attributeName").unwrap_or_default(),
        values,
        key_times,
        begin: parse_seconds(get("begin").as_deref().unwrap_or("0")),
        dur: parse_seconds(get("dur").as_deref().unwrap_or("0")),
        repeat: match get("repeatCount").as_deref() {
            Some("indefinite") => f64::INFINITY,
            Some(other) => other.parse::<f64>().unwrap_or(1.0),
            None => 1.0,
        },
        freeze: get("fill").as_deref() == Some("freeze"),
        additive: get("additive").as_deref() == Some("sum"),
    })
}

pub fn attribute(tag: &str, key: &str) -> Option<String> {
    let start = tag.find(&format!("{key}=\""))? + key.len() + 2;
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn parse_seconds(text: &str) -> f64 {
    let text = text.trim();
    if let Some(ms) = text.strip_suffix("ms") {
        return ms.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
    }
    text.trim_end_matches('s')
        .trim()
        .parse::<f64>()
        .unwrap_or(0.0)
}

/// S7: the three kinds of value the bake interpolates (§5); anything else passes through [`value_at`] unchanged.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Length(f64, String),
    Colour([u8; 3]),
}

pub fn parse_value(raw: &str) -> Option<Value> {
    let raw = raw.trim();
    if let Some(hex) = raw.strip_prefix('#') {
        return parse_hex(hex).map(Value::Colour);
    }
    for unit in ["px", "%", "em", "pt"] {
        if let Some(number) = raw.strip_suffix(unit) {
            return number
                .trim()
                .parse::<f64>()
                .ok()
                .map(|v| Value::Length(v, unit.to_string()));
        }
    }
    raw.parse::<f64>().ok().map(Value::Number)
}

fn parse_hex(hex: &str) -> Option<[u8; 3]> {
    let byte = |a: char, b: char| u8::from_str_radix(&format!("{a}{b}"), 16).ok();
    let chars: Vec<char> = hex.chars().collect();
    match chars.len() {
        3 => Some([
            byte(chars[0], chars[0])?,
            byte(chars[1], chars[1])?,
            byte(chars[2], chars[2])?,
        ]),
        6 => Some([
            byte(chars[0], chars[1])?,
            byte(chars[2], chars[3])?,
            byte(chars[4], chars[5])?,
        ]),
        _ => None,
    }
}

pub fn value_at(anim: &Anim, t: f64) -> Option<String> {
    if anim.values.is_empty() || t < anim.begin {
        return None;
    }
    // A one-value animation with no `dur` (a bare `set`) holds from its begin while shown.
    let run = if anim.dur <= 0.0 && anim.values.len() == 1 {
        f64::INFINITY
    } else {
        anim.dur.max(0.0)
    };
    let elapsed = t - anim.begin;
    let mut clock = elapsed;
    if anim.repeat != f64::INFINITY {
        // `>=`: at the end of the last run it has finished, so a baked strip's last frame is the finished card.
        if elapsed >= run * anim.repeat {
            // Over: `freeze` holds the last value, anything else lets go and the attribute returns to the file's own.
            return anim.freeze.then(|| anim.values.last().cloned()).flatten();
        }
        if run > 0.0 {
            clock = elapsed % run;
        }
    }
    let progress = if run == 0.0 {
        1.0
    } else {
        (clock / run).min(1.0)
    };
    // The fraction is read against the keyTimes pair it falls between.
    let keys = &anim.key_times;
    if anim.values.len() == 1 || (keys.len() != anim.values.len() && anim.dur <= 0.0) {
        return Some(anim.values.first()?.clone());
    }
    if keys.len() != anim.values.len() || keys.is_empty() {
        // Values with no clock to place them on cannot be interpolated; hold the first rather than guess.
        return anim.values.first().cloned();
    }
    if progress <= keys[0] {
        return interpolate(&anim.values[0], &anim.values[0], 0.0, anim.additive);
    }
    for window in keys.windows(2) {
        let (lo, hi) = (window[0], window[1]);
        if progress <= hi {
            let span = hi - lo;
            let at = if span <= 0.0 {
                1.0
            } else {
                (progress - lo) / span
            };
            let index = keys.iter().position(|k| *k == lo)?;
            return interpolate(
                &anim.values[index],
                anim.values.get(index + 1).unwrap_or(&anim.values[index]),
                at,
                anim.additive,
            );
        }
    }
    Some(anim.values.last()?.clone())
}

fn interpolate(from: &str, to: &str, at: f64, additive: bool) -> Option<String> {
    let base = parse_value(from)?;
    let target = parse_value(to)?;
    // A length pair keeps the start's unit: `40px` to `0` is a move in pixels, not a change of measurement.
    if let (Value::Length(a, unit), Value::Length(b, _)) = (&base, &target) {
        return Some(format!("{}{}", number(a + (b - a) * at, additive), unit));
    }
    match (base, target) {
        (Value::Number(a), Value::Number(b)) => Some(number(a + (b - a) * at, additive)),
        (Value::Colour(a), Value::Colour(b)) => {
            let mix = |x: u8, y: u8| {
                (x as f64 + (y as f64 - x as f64) * at)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            Some(format!(
                "#{:02x}{:02x}{:02x}",
                mix(a[0], b[0]),
                mix(a[1], b[1]),
                mix(a[2], b[2])
            ))
        }
        // Mismatched kinds have no honest middle: hold the start until the animation reaches the end.
        (Value::Number(a), _) => Some(number(a, additive)),
        _ => Some(from.to_string()),
    }
}

fn number(v: f64, _additive: bool) -> String {
    if v == v.trunc() {
        return format!("{}", v as i64);
    }
    format!("{v}")
}

pub fn css_declares(decls: &str) -> Vec<(String, String)> {
    decls
        .split(';')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .filter_map(|d| {
            let (key, value) = d.split_once(':')?;
            Some((key.trim().to_lowercase(), value.trim().to_string()))
        })
        .collect()
}

/// The properties §5 grants the bake; anything else is refused rather than drawn differently from the file.
pub fn css_supported(decls: &str) -> bool {
    const PROPS: [&str; 12] = [
        "opacity",
        "transform",
        "fill",
        "animation",
        "animation-name",
        "animation-duration",
        "animation-timing-function",
        "animation-delay",
        "animation-fill-mode",
        "animation-iteration-count",
        "animation-direction",
        "animation-play-state",
    ];
    let list = css_declares(decls);
    !list.is_empty() && list.iter().all(|(key, _)| PROPS.contains(&key.as_str()))
}

pub fn selector_simple(selector: &str) -> bool {
    let parts: Vec<&str> = selector.split(',').map(str::trim).collect();
    !parts.is_empty()
        && parts.iter().all(|part| {
            !part.is_empty()
                && !part.contains([' ', '>', '+', '~', ':', '['])
                && part
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '.' | '#' | '-' | '_'))
        })
}

/// The standard easings as cubic-bezier `(x1, y1, x2, y2)`; `steps()` and a hand-written `cubic-bezier()` are `None`.
pub fn easing(name: &str) -> Option<(f64, f64, f64, f64)> {
    match name.trim() {
        "linear" => Some((0.0, 0.0, 1.0, 1.0)),
        "ease" => Some((0.25, 0.1, 0.25, 1.0)),
        "ease-in" => Some((0.42, 0.0, 1.0, 1.0)),
        "ease-out" => Some((0.0, 0.0, 0.58, 1.0)),
        "ease-in-out" => Some((0.42, 0.0, 0.58, 1.0)),
        _ => None,
    }
}

pub fn card_length(animations: &[Anim]) -> Option<f64> {
    if animations.is_empty() {
        return None;
    }
    let mut last = 0.0_f64;
    for anim in animations {
        if anim.repeat == f64::INFINITY {
            return None;
        }
        last = last.max(anim.begin + anim.dur * anim.repeat);
    }
    Some(last)
}

pub const STAMP: &str = "data-naivepost";

pub const STAMP_ARGS: &str = "data-naivepost-args";

/// The root tag's `data-naivepost` and `data-naivepost-args` (both or no stamp); an empty value is still a value.
pub fn stamped(doc: &str) -> Option<(&str, &str)> {
    let open = doc.find("<svg")?;
    let close = doc[open..].find('>')? + open;
    let root = &doc[open..close];
    let kind = stamp_value(root, STAMP)?;
    let args = stamp_value(root, STAMP_ARGS)?;
    Some((kind, args))
}

fn stamp_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let key = format!("{name}={quote}");
        if let Some(at) = tag.find(&key) {
            let from = at + key.len();
            let end = tag[from..].find(quote)?;
            return Some(&tag[from..from + end]);
        }
    }
    None
}

pub const FILLED_IN: &str = "filled in";

/// §8 verbatim, doubled braces included: they are a hole's own syntax, quoted.
pub const IGNORED: &str =
    "has no {{placeholders}} and was not drawn by a card, so its parameters were ignored";

/// §8: a stamped file redrawn from its generator; `except` names the arguments the person changed.
pub fn drawn_by(name: &str, except: Option<&str>) -> String {
    match except {
        Some(note) => format!("drawn by the built-in {name} card, except that {note}"),
        None => format!("drawn by the built-in {name} card"),
    }
}

pub fn arrived_at(doc: &str, args: &[(String, String)]) -> String {
    if let Some((kind, _)) = stamped(doc) {
        return drawn_by(kind, None);
    }
    if !holes(doc).is_empty() {
        return FILLED_IN.to_string();
    }
    if args.is_empty() {
        return FILLED_IN.to_string();
    }
    IGNORED.to_string()
}

pub fn absolute_href(doc: &str) -> Option<String> {
    let mut rest = doc;
    while let Some(at) = rest.find("href=\"") {
        let from = at + "href=\"".len();
        let value = &rest[from..];
        let end = value.find('"')?;
        let value = &value[..end];
        if !value.is_empty() && !value.starts_with("data:") {
            return Some(value.to_string());
        }
        rest = &rest[from + end..];
    }
    None
}

/// §8: machine fonts as a family list, no @font-face; the render has no network for a webfont.
pub fn uses_font_face(doc: &str) -> bool {
    doc.contains("@font-face")
}
