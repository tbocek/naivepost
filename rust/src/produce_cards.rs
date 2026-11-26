//! §06-effects#5-cards-svg-inserts — the render's CALLER for the card rules [`crate::cut_cards`] decides.

use crate::cut_cards::{self as cards};
use crate::cut_insert;
use crate::produce_details;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card {
    pub file: String,
    /// The document with its arguments applied (holes filled, or redrawn); frame 0 of a still.
    pub drawn: String,
    /// §8's note: "drawn by the built-in <name> card", "filled in", or the no-placeholders sentence.
    pub arrived: String,
    /// The card's own last moving moment; `None`: the insert takes the default length and loops.
    pub length: Option<f64>,
    pub frames: Vec<(String, String)>,
    pub still: Option<String>,
    pub logs: Vec<String>,
}

impl Card {
    pub fn baked(&self) -> bool {
        !self.frames.is_empty()
    }

    /// The card's own stem plus `.frames` (§3), without the source's folders: the frames sit under the clip's scratch.
    pub fn frame_dir(&self) -> String {
        produce_details::animation_frames(&self.file)
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string()
    }

    pub fn still_name(&self) -> String {
        produce_details::card_copy(&self.file)
    }
}

pub fn arrive(raw_path: &str, doc: &str) -> Card {
    let mut card = draw(raw_path, doc);
    bake(&mut card);
    card
}

/// The first half alone — arguments applied and §8's note chosen, no timing or frames — as the Cut page needs it.
pub fn draw(raw_path: &str, doc: &str) -> Card {
    let path = cards::split_path(raw_path);
    draw_split(&path, doc)
}

fn draw_split(path: &cards::Path, doc: &str) -> Card {
    let mut card = Card {
        file: path.file.clone(),
        ..Default::default()
    };

    // §8: asked before drawing; frames are read back from a temporary folder, so only a `data:` href travels.
    if let Some(href) = cards::absolute_href(doc) {
        card.logs.push(refusal(&path.file, &href));
        card.drawn = doc.to_string();
        card.arrived = cards::arrived_at(doc, &path.args);
        card.still = Some(card.still_name());
        return card;
    }
    if cards::uses_font_face(doc) {
        card.logs.push(font_log(&path.file));
    }

    let (drawn, arrived) = match cards::stamped(doc) {
        Some((kind, defaults)) => {
            let args = merge_args(defaults, &path.args);
            let redrawn = redraw(kind, &args);
            let changed = changed_note(defaults, &path.args);
            (redrawn, cards::drawn_by(kind, changed.as_deref()))
        }
        None => (
            cards::fill(doc, &path.args),
            cards::arrived_at(doc, &path.args),
        ),
    };
    card.arrived = arrived;
    card.drawn = drawn;
    card.logs.push(card.arrived.clone());
    card
}

/// The card's own length for the Cut page, read off the file; `None` when nothing moves or it never stops.
pub fn offer_seconds(path: &str) -> Option<f64> {
    let raw = std::fs::read_to_string(cards::split_path(path).file.as_str()).ok()?;
    let card = arrive(path, &raw);
    card.length.filter(|seconds| *seconds > 0.0)
}

struct Bound {
    anim: cards::Anim,
    target: String,
    at: (usize, usize),
}

/// §5's baked frame name, `f%05d.svg`; the caller hands ffmpeg the matching pattern.
pub fn frame_name(index: usize) -> String {
    format!("f{index:05}.svg")
}

/// The bake fps as a whole number: image2 takes an integer rate.
pub fn bake_fps_arg() -> String {
    format!("{}", cards::BAKE_FPS as i64)
}

/// Each `<animate>`/`<set>`/`<animateTransform>` paired with the element it sits inside (SMIL nests it there).
fn bindings(doc: &str) -> Vec<Bound> {
    let mut out = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = doc[from..].find("<animate") {
        let start = from + rel;
        let Some(end_rel) = doc[start..].find('>') else {
            break;
        };
        let end = start + end_rel + 1;
        from = end;
        let Some(anim) = cards::parse_anim(&doc[start..end]) else {
            continue;
        };
        let Some(target) = enclosing_tag(doc, start) else {
            continue;
        };
        out.push(Bound {
            anim,
            target,
            at: (start, end),
        });
    }
    out
}

/// The last unclosed tag before `at`; self-closing tags close themselves, a closing tag pops the one it names.
fn enclosing_tag(doc: &str, at: usize) -> Option<String> {
    let mut stack: Vec<String> = Vec::new();
    let head = &doc[..at];
    let mut from = 0usize;
    while let Some(rel) = head[from..].find('<') {
        let start = from + rel;
        if start >= at {
            break;
        }
        let Some(end_rel) = head[start..].find('>') else {
            break;
        };
        let end = start + end_rel + 1;
        from = end;
        let tag = &head[start..end];
        if tag.starts_with("</") {
            stack.pop();
            continue;
        }
        if tag.ends_with("/>")
            || tag.starts_with("<!--")
            || tag.starts_with("<?")
            || tag.starts_with("<!")
        {
            continue;
        }
        stack.push(tag.to_string());
    }
    stack.pop()
}

fn bake(card: &mut Card) {
    let bounds = bindings(&card.drawn);
    let css = css_rules(&card.drawn);
    // A CSS animation whose @keyframes are missing: drawn as a still, and §8's sentence says why.
    let lost_css = css.iter().any(|rule| rule.property.is_empty());
    if lost_css {
        card.logs.push(no_keyframes(&card.file));
    }

    let timed: Vec<cards::Anim> = bounds.iter().map(|bound| bound.anim.clone()).collect();
    let endless = endless_animation(&timed, &css);
    if endless {
        // §8: an endlessly repeating card has no last frame, so it is one static picture the encode loops (`-t` trims).
        card.length = None;
        card.still = Some(card.still_name());
        return;
    }
    let own = cards::card_length(&timed).or_else(|| css_length(&css));
    if lost_css {
        card.length = None;
        card.still = Some(card.still_name());
        return;
    }
    if own.filter(|t| *t > 0.0).is_none() {
        card.length = None;
        card.still = Some(card.still_name());
        return;
    }
    card.length = own;
    let span = own.unwrap_or(0.0);
    let times = cards::bake_times(span);
    if times.is_empty() {
        card.still = Some(card.still_name());
        return;
    }
    let mut moments = times;
    if let Some(end) = own.filter(|t| *t > 0.0) {
        // `bake_times` stops one frame short of the end, so add the end itself: the settled picture, not mid-ramp.
        if moments.last().copied().unwrap_or(0.0) < end - 1e-9 {
            moments.push(end);
        }
    }
    for (index, t) in moments.iter().enumerate() {
        card.frames
            .push((frame_name(index), frame(card, &bounds, &css, *t)));
    }
}

/// Read off the rules: [`cards::card_length`]'s `None` cannot tell "never ends" from "nothing moves".
fn endless_animation(animations: &[cards::Anim], css: &[CssRule]) -> bool {
    animations.iter().any(|anim| anim.repeat == f64::INFINITY)
        || css
            .iter()
            .any(|rule| rule.keyframes.is_some() && rule.repeat == f64::INFINITY)
}

/// One frame: each animation's value at `t` in its attribute, animation tags removed, CSS laid on as inline styles.
fn frame(card: &Card, bounds: &[Bound], css: &[CssRule], t: f64) -> String {
    // Rewrite back-to-front so the byte ranges collected earlier stay valid.
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    // Drop the stylesheet when a rule was baked, or ffmpeg's renderer would animate the picture again over ours.
    if !css.is_empty() {
        if let Some(at) = style_block(&card.drawn) {
            edits.push((at.0, at.1, String::new()));
        }
    }
    for bound in bounds {
        let Some(value) = cards::value_at(&bound.anim, t) else {
            // Past the end with no freeze: the tag goes and the element shows the file's own value.
            edits.push((bound.at.0, bound.at.1, String::new()));
            continue;
        };
        let base = cards::attribute(&bound.target, &bound.anim.attr).unwrap_or_default();
        let written = if bound.anim.additive {
            add_base(&value, &base)
        } else {
            value
        };
        let tag = put_attribute(&bound.target, &bound.anim.attr, &written);
        edits.push((bound.at.0, bound.at.1, String::new()));
        if let Some(at) = card.drawn.find(&bound.target) {
            edits.push((at, at + bound.target.len(), tag));
        }
    }
    for rule in css {
        let Some(style) = rule.style_at(t) else {
            continue;
        };
        for at in find_selector(&card.drawn, &rule.selector) {
            let tag = &card.drawn[at.0..at.1];
            edits.push((at.0, at.1, add_style(tag, &style)));
        }
    }
    edits.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    let mut out = card.drawn.clone();
    for (start, end, text) in edits {
        out.replace_range(start..end, &text);
    }
    out
}

/// `additive="sum"`: [`cut_cards::number`] leaves the base to the caller; numbers add, transforms add per term.
fn add_base(value: &str, base: &str) -> String {
    let number = |text: &str| text.trim().parse::<f64>();
    if let (Ok(one), Ok(two)) = (number(value), number(base)) {
        return format!("{}", one + two);
    }
    let terms: Vec<&str> = value.split_whitespace().collect();
    let bases: Vec<&str> = base.split_whitespace().collect();
    terms
        .iter()
        .enumerate()
        .map(|(i, term)| {
            match (
                term.parse::<f64>(),
                bases.get(i).and_then(|b| b.parse::<f64>().ok()),
            ) {
                (Ok(v), Some(b)) => format!("{}", v + b),
                _ => (*term).to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Set `key="value"` in a tag; when the name appears twice (a `<g>` around a `<text>`), only the first is written.
fn put_attribute(tag: &str, key: &str, value: &str) -> String {
    let quoted = format!("{key}=\"");
    if let Some(start) = tag.find(&quoted) {
        let from = start + quoted.len();
        if let Some(end) = tag[from..].find('"') {
            let mut out = String::from(&tag[..start]);
            out.push_str(&format!("{key}=\"{}\"", cards::esc(value)));
            out.push_str(&tag[from + end + 1..]);
            return out;
        }
    }
    let close = tag
        .rfind(if tag.ends_with("/>") { "/>" } else { ">" })
        .unwrap_or(0);
    let mut out = String::from(&tag[..close]);
    out.push_str(&format!(" {key}=\"{}\"", cards::esc(value)));
    out.push_str(&tag[close..]);
    out
}

/// Lay a declaration on a tag's own `style`, since an inline style outranks the sheet the animation lived in.
fn add_style(tag: &str, style: &str) -> String {
    let quoted = "style=\"";
    if let Some(start) = tag.find(quoted) {
        let from = start + quoted.len();
        if let Some(end) = tag[from..].find('"') {
            let mut out = String::from(&tag[..start]);
            out.push_str(&format!("style=\"{};{}", &tag[from..from + end], style));
            out.push_str(&tag[from + end..]);
            return out;
        }
    }
    let close = tag
        .rfind(if tag.ends_with("/>") { "/>" } else { ">" })
        .unwrap_or(0);
    let mut out = String::from(&tag[..close]);
    out.push_str(&format!(" style=\"{style}\""));
    out.push_str(&tag[close..]);
    out
}

fn style_block(doc: &str) -> Option<(usize, usize)> {
    let open = doc.find("<style")?;
    let end = doc[open..].find("</style>")? + open + "</style>".len();
    Some((open, end))
}

/// `.class`, `#id` or a bare tag name: §5's simple selectors, matchable without a document tree.
fn find_selector(doc: &str, selector: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for part in selector.split(',').map(str::trim) {
        if part.is_empty() || !cards::selector_simple(part) {
            continue;
        }
        let mut from = 0usize;
        while let Some(rel) = doc[from..].find('<') {
            let start = from + rel;
            let Some(end_rel) = doc[start..].find('>') else {
                break;
            };
            let end = start + end_rel + 1;
            from = end;
            let tag = &doc[start..end];
            let name = tag[1..]
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('/');
            let hit = if let Some(id) = part.strip_prefix('#') {
                cards::attribute(tag, "id").is_some_and(|v| v == id)
            } else if let Some(class) = part.strip_prefix('.') {
                cards::attribute(tag, "class")
                    .is_some_and(|v| v.split_whitespace().any(|word| word == class))
            } else {
                name == part
            };
            if hit {
                out.push((start, end));
            }
        }
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step {
    pub at: f64,
    pub decls: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CssRule {
    pub selector: String,
    pub property: String,
    pub steps: Vec<Step>,
    pub easing: (f64, f64, f64, f64),
    pub begin: f64,
    pub dur: f64,
    pub repeat: f64,
    pub forwards: bool,
    /// `None` when the animation names a set of @keyframes the file does not contain.
    pub keyframes: Option<String>,
}

impl CssRule {
    /// The declaration at `t`, interpolated; `None` before the start, and after the end unless `forwards`.
    pub fn style_at(&self, t: f64) -> Option<String> {
        if self.steps.is_empty() || t < self.begin {
            return None;
        }
        let run = self.dur.max(0.0);
        let elapsed = t - self.begin;
        if self.repeat != f64::INFINITY && run > 0.0 && elapsed > run * self.repeat {
            if !self.forwards {
                return None;
            }
            let last = &self.steps.last()?;
            return Some(format!("{}:{}", self.property, last.decls.first()?.1));
        }
        let clock = if run > 0.0 && self.repeat != f64::INFINITY {
            elapsed % run
        } else {
            elapsed
        };
        let linear = if run <= 0.0 {
            1.0
        } else {
            (clock / run).min(1.0)
        };
        let shaped = ease(self.easing, linear);
        let first = self.steps.first()?;
        if shaped <= first.at {
            return Some(decl_of(self, &first.decls));
        }
        for pair in self.steps.windows(2) {
            let (lo, hi) = (&pair[0], &pair[1]);
            if shaped <= hi.at {
                let span = hi.at - lo.at;
                let at = if span <= 0.0 {
                    1.0
                } else {
                    (shaped - lo.at) / span
                };
                let from = decl_value(self, &lo.decls)?;
                let to = decl_value(self, &hi.decls)?;
                return Some(format!("{}:{}", self.property, mix(from, to, at)));
            }
        }
        Some(decl_of(self, &self.steps.last()?.decls))
    }
}

fn decl_of(rule: &CssRule, decls: &[(String, String)]) -> String {
    decl_value(rule, decls).map_or(String::new(), |v| format!("{}:{}", rule.property, v))
}

fn decl_value(rule: &CssRule, decls: &[(String, String)]) -> Option<String> {
    decls
        .iter()
        .find(|(key, _)| key == &rule.property)
        .map(|(_, value)| value.clone())
}

fn mix(from: String, to: String, at: f64) -> String {
    match (cards::parse_value(&from), cards::parse_value(&to)) {
        (Some(cards::Value::Colour(a)), Some(cards::Value::Colour(b))) => {
            let step = |x: u8, y: u8| {
                (x as f64 + (y as f64 - x as f64) * at)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            format!(
                "#{:02x}{:02x}{:02x}",
                step(a[0], b[0]),
                step(a[1], b[1]),
                step(a[2], b[2])
            )
        }
        _ => {
            // Numbers and lengths ramp in the open; anything else holds the start until the step arrives.
            let unit = to
                .chars()
                .rev()
                .take_while(|c| !c.is_ascii_digit() && *c != '.')
                .collect::<String>();
            let unit = unit.chars().rev().collect::<String>();
            let a = from.trim_end_matches(unit.as_str()).trim().parse::<f64>();
            let b = to.trim_end_matches(unit.as_str()).trim().parse::<f64>();
            match (a, b) {
                (Ok(a), Ok(b)) => format!("{}{}", a + (b - a) * at, unit),
                _ => from,
            }
        }
    }
}

/// A cubic-bezier curve solved for `x` by bisection — enough accuracy for a frame grid and no dependency.
fn ease(curve: (f64, f64, f64, f64), x: f64) -> f64 {
    let (x1, y1, x2, y2) = curve;
    if (x1, y1, x2, y2) == (0.0, 0.0, 1.0, 1.0) || !(0.0..=1.0).contains(&x) {
        return x;
    }
    let poly = |t: f64, a: f64, b: f64| {
        3.0 * t * (1.0 - t) * (1.0 - t) * a + 3.0 * t * t * (1.0 - t) * b + t * t * t
    };
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if poly(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    poly((lo + hi) / 2.0, y1, y2)
}

pub fn css_rules(doc: &str) -> Vec<CssRule> {
    let mut out = Vec::new();
    let mut rest = doc;
    while let Some(open) = rest.find("<style") {
        // After the tag's own `>`, else `>.fade` would head the first selector.
        let Some(tag_end) = rest[open..].find('>') else {
            break;
        };
        let body_from = open + tag_end + 1;
        let Some(close) = rest[body_from..].find("</style>") else {
            break;
        };
        let body = &rest[body_from..body_from + close];
        rest = &rest[body_from + close..];
        let sheets = keyframes_in(body);
        let mut from = 0usize;
        while let Some(rel) = body[from..].find('{') {
            let sel_start = from + rel;
            let selector = body[from..sel_start].trim();
            // The rule's own closing brace, by counting: a `@keyframes` rule opens one per step.
            let bytes = body.as_bytes();
            let mut depth = 1usize;
            let mut at = sel_start + 1;
            while at < bytes.len() && depth > 0 {
                match bytes[at] {
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    break;
                }
                at += 1;
            }
            let decls = &body[sel_start + 1..at.min(body.len())];
            from = (at + 1).min(body.len());
            if selector.is_empty() || selector.starts_with('@') {
                continue;
            }
            if !cards::selector_simple(selector) {
                continue;
            }
            if !cards::css_supported(decls) {
                continue;
            }
            let Some(rule) = animated_rule(selector, decls, &sheets) else {
                continue;
            };
            out.push(rule);
        }
    }
    out
}

/// `@keyframes` blocks by name, `from`/`to` and percentages both; a name listed twice keeps the later block.
fn keyframes_in(body: &str) -> Vec<(String, Vec<Step>)> {
    let mut out: Vec<(String, Vec<Step>)> = Vec::new();
    let mut rest = body;
    while let Some(rel) = rest.find("@keyframes") {
        let after = &rest[rel + "@keyframes".len()..];
        let Some(brace) = after.find('{') else { break };
        let name = after[..brace].trim().trim_matches('"').to_string();
        let mut depth = 1usize;
        let mut i = brace + 1;
        let bytes = after.as_bytes();
        while i < bytes.len() && depth > 0 {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            if depth > 0 {
                i += 1;
            }
        }
        let inner = &after[brace + 1..i.min(after.len())];
        out.push((name, steps_in(inner)));
        rest = &after[i.saturating_add(1).min(after.len())..];
    }
    out
}

fn steps_in(body: &str) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    let mut rest = body;
    while let Some(rel) = rest.find('{') {
        let sel_start = rest[..rel].trim();
        let selector = sel_start.split(',').next().unwrap_or_default().trim();
        let Some(end_rel) = rest[rel..].find('}') else {
            break;
        };
        let decls = &rest[rel + 1..rel + end_rel];
        rest = &rest[rel + end_rel + 1..];
        if selector.is_empty() {
            continue;
        }
        let at = match selector {
            "from" => 0.0,
            "to" => 1.0,
            other => other
                .strip_suffix('%')
                .and_then(|v| v.trim().parse::<f64>().ok())
                .map(|v| v / 100.0)
                .unwrap_or(0.0),
        };
        out.push(Step {
            at,
            decls: cards::css_declares(decls),
        });
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// A rule naming no known @keyframes keeps its name, so the caller can say which card was drawn as a still.
fn animated_rule(selector: &str, decls: &str, sheets: &[(String, Vec<Step>)]) -> Option<CssRule> {
    let declared = cards::css_declares(decls);
    let value = declared
        .iter()
        .find(|(key, _)| key == "animation" || key == "animation-name")
        .map(|(_, value)| value.clone())?;
    let mut rule = CssRule {
        selector: selector.to_string(),
        // From the rule's own declarations when it names one, else from the keyframes it points at.
        property: declared
            .iter()
            .find(|(key, _)| matches!(key.as_str(), "opacity" | "transform" | "fill"))
            .map(|(key, _)| key.clone())
            .unwrap_or_default(),
        easing: cards::easing("linear")?,
        repeat: 1.0,
        ..Default::default()
    };
    for word in value.split_whitespace() {
        if let Some(name) = cards::easing(word) {
            rule.easing = name;
            continue;
        }
        let seconds = |text: &str| text.strip_suffix('s').and_then(|v| v.parse::<f64>().ok());
        if let Some(d) = seconds(word) {
            if rule.dur <= 0.0 {
                rule.dur = d;
            } else if rule.begin <= 0.0 {
                rule.begin = d;
            }
            continue;
        }
        if word.parse::<f64>().is_ok() {
            rule.repeat = word.parse().unwrap_or(1.0);
            continue;
        }
        if word == "infinite" {
            rule.repeat = f64::INFINITY;
            continue;
        }
        if word == "forwards" {
            rule.forwards = true;
            continue;
        }
        if word.contains('(') {
            continue;
        }
        rule.keyframes = Some(word.to_string());
    }
    // The longhand form wins over the shorthand's guess when both are present.
    for (key, value) in &declared {
        match key.as_str() {
            "animation-name" => rule.keyframes = Some(value.clone()),
            "animation-duration" => {
                rule.dur = value.strip_suffix('s')?.trim().parse().unwrap_or(rule.dur)
            }
            "animation-delay" => {
                rule.begin = value
                    .strip_suffix('s')?
                    .trim()
                    .parse()
                    .unwrap_or(rule.begin)
            }
            "animation-timing-function" => {
                rule.easing = cards::easing(value).unwrap_or(rule.easing)
            }
            "animation-iteration-count" => {
                rule.repeat = if value == "infinite" {
                    f64::INFINITY
                } else {
                    value.parse().unwrap_or(1.0)
                }
            }
            "animation-fill-mode" => rule.forwards = value == "forwards" || value == "both",
            _ => {}
        }
    }
    let steps = rule
        .keyframes
        .as_ref()
        .and_then(|name| sheets.iter().find(|(known, _)| known == name))
        .map(|(_, steps)| steps.clone());
    rule.steps = steps.unwrap_or_default();
    if rule.property.is_empty() {
        if let Some((key, _)) = rule.steps.first().and_then(|step| {
            step.decls
                .iter()
                .find(|(key, _)| matches!(key.as_str(), "opacity" | "transform" | "fill"))
        }) {
            rule.property = key.clone();
        }
    }
    Some(rule)
}

fn css_length(rules: &[CssRule]) -> Option<f64> {
    if rules.is_empty() {
        return None;
    }
    let mut last = 0.0f64;
    for rule in rules {
        if rule.keyframes.is_none() || rule.repeat == f64::INFINITY {
            return None;
        }
        last = last.max(rule.begin + rule.dur * rule.repeat);
    }
    Some(last)
}

pub fn refusal(file: &str, href: &str) -> String {
    format!("!!! card {file}: an href pointing at {href} \u{2014} a card has to carry its own images, so it is not baked")
}

pub fn font_log(file: &str) -> String {
    format!(">>> card {file}: it asks for a @font-face the render cannot fetch \u{2014} a machine font is used")
}

pub fn no_keyframes(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    format!("{name}: a CSS animation with no @keyframes in the file \u{2014} drawn as a still")
}

pub fn merge_args(defaults: &str, path: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = cards::split_path(&format!("c?{defaults}")).args;
    for (key, value) in path {
        let lower = key.to_lowercase();
        match out.iter_mut().find(|(known, _)| known == &lower) {
            Some(slot) => slot.1 = value.clone(),
            None => out.push((lower, value.clone())),
        }
    }
    out
}

/// §8's "except that …" half; `None` when the card was drawn exactly as it shipped.
pub fn changed_note(defaults: &str, path: &[(String, String)]) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let base = cards::split_path(&format!("c?{defaults}")).args;
    let changed: Vec<String> = path
        .iter()
        .filter(|(key, value)| {
            let lower = key.to_lowercase();
            base.iter()
                .find(|(known, _)| known == &lower)
                .is_none_or(|(_, known)| known != value)
        })
        .map(|(key, value)| format!("{key} says \"{value}\""))
        .collect();
    (!changed.is_empty()).then(|| changed.join(", "))
}

/// §8: redrawn by the shipped generator the stamp's kind names; an unknown kind is left as the file stands.
pub fn redraw(kind: &str, args: &[(String, String)]) -> String {
    let get = |key: &str| {
        args.iter()
            .find(|(known, _)| known == key)
            .map(|(_, value)| value.clone())
    };
    match kind {
        cards::BADGE => cards::badge_svg(
            get("letter").as_deref().unwrap_or("?"),
            get("caption").as_deref().unwrap_or(""),
        ),
        cards::TIER => {
            let items: Vec<cards::Item> = args
                .iter()
                .flat_map(|(key, value)| cards::parse_items(&format!("{key}|{value}")))
                .collect();
            let arrivals = match get("new") {
                Some(list) => cards::parse_arrivals(&list),
                None => Vec::new(),
            };
            cards::tier_svg(&items, &arrivals)
        }
        _ => String::new(),
    }
}

pub fn is_card(path: &str) -> bool {
    matches!(cut_insert::kind(path), cut_insert::Kind::Svg)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Staged {
    /// `(kind, path)` for [`crate::produce_render::encode_command_with`]: `"card"` a frame folder, `"svg"` one still.
    pub inputs: Vec<(String, String)>,
    pub files: Vec<(std::path::PathBuf, String)>,
    pub logs: Vec<String>,
    /// The baked card has no own length, so ffmpeg loops the frames (`-t` on the output keeps that safe).
    pub loops: bool,
}

pub fn stage(clip: &crate::produce_render::Clip, resolved: Option<&str>) -> Option<Staged> {
    let path = resolved?;
    if !is_card(&clip.source) {
        return None;
    }
    let doc = std::fs::read_to_string(path).ok()?;
    let card = arrive(&clip.source, &doc);
    let mut staged = Staged {
        logs: card.logs.clone(),
        ..Default::default()
    };
    if card.baked() {
        // §8: the frames go into their own folder; ffmpeg reads the pattern, so they must be on disk first.
        let dir = clip.scratch.join(card.frame_dir());
        if std::fs::create_dir_all(&dir).is_err() {
            return None;
        }
        for (name, text) in &card.frames {
            staged.files.push((dir.join(name), text.clone()));
        }
        staged
            .inputs
            .push(("card".to_string(), frame_pattern(&dir)));
        staged.loops = card.length.is_none();
        return Some(staged);
    }
    let out = clip.scratch.join(card.still_name());
    staged.files.push((out.clone(), card.drawn.clone()));
    staged
        .inputs
        .push(("svg".to_string(), out.display().to_string()));
    staged.loops = card.length.is_none();
    Some(staged)
}

pub fn frame_pattern(dir: &std::path::Path) -> String {
    dir.join("f%05d.svg").display().to_string()
}
