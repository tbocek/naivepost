//! F1.8 S4a: a word of a fixed line written the way the User Context's script writes it, where both are the same
//! letters written apart (case, ß/ss, hyphens, slashes, dots, a digit group's apostrophe); sound-alikes stay.

use std::collections::{HashMap, HashSet};

/// Punctuation and dashes; an apostrophe stays (`gibt's`, `10'000`).
const SHED: &[char] = &[
    '.', ',', ';', ':', '!', '?', '"', '(', ')', '[', ']', '{', '}', '«', '»', '„', '“', '”', '‚',
    '‘', '’', '…', '–', '—', '-',
];

#[derive(Debug, Clone, Default)]
pub struct Speller {
    /// [`letters`] → the script's most used writing of it.
    by_letters: HashMap<String, String>,
    /// Lower case: a line that already writes a word this way keeps it.
    written: HashSet<String>,
    /// Words the script capitalises inside a sentence, lower case.
    capitalised: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub heard: String,
    pub written: String,
}

/// Between `SCRIPT START` and `SCRIPT STOP`, without slide markers, `[click]`s and source lines; none is spoken.
pub fn script_of(context: &str) -> Option<String> {
    let block =
        regex::Regex::new(r"(?s)\*+\s*SCRIPT START\s*\*+(.*?)\*+\s*SCRIPT STOP\s*\*+").ok()?;
    let inner = block.captures(context)?.get(1)?.as_str();
    let spoken: Vec<&str> = inner
        .lines()
        .filter(|line| {
            let line = line.trim();
            !line.starts_with("***") && !(line.starts_with('[') && line.contains("://"))
        })
        .collect();
    let text = spoken.join("\n").replace("[click]", " ");
    (!text.trim().is_empty()).then_some(text)
}

fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| SHED.contains(&c))
}

/// Lower case, ß as ss, digits kept, an apostrophe only where it does not group digits; hyphens, slashes, dots gone.
pub fn letters(word: &str) -> String {
    let lower = word.to_lowercase().replace('ß', "ss");
    let chars: Vec<char> = lower.chars().collect();
    let mut out = String::new();
    for (at, c) in chars.iter().enumerate() {
        if c.is_alphanumeric() {
            out.push(*c);
        } else if *c == '\'' {
            let digits = at > 0
                && chars[at - 1].is_ascii_digit()
                && chars.get(at + 1).is_some_and(char::is_ascii_digit);
            if !digits {
                out.push('\'');
            }
        }
    }
    out
}

impl Speller {
    /// `None` when the context holds no script.
    pub fn from_context(context: &str) -> Option<Speller> {
        Some(Speller::from_script(&script_of(context)?))
    }

    pub fn from_script(script: &str) -> Speller {
        let words: Vec<&str> = script.split_whitespace().collect();
        let mut counts: HashMap<String, HashMap<String, usize>> = HashMap::new();
        let mut speller = Speller::default();
        for (at, raw) in words.iter().enumerate() {
            let word = bare(raw);
            // A word that starts or ends in a symbol is a path or a URL (`/users/42`), not a spoken word.
            let (Some(first), Some(last)) = (word.chars().next(), word.chars().last()) else {
                continue;
            };
            if !first.is_alphanumeric() || !last.is_alphanumeric() {
                continue;
            }
            speller.written.insert(word.to_lowercase());
            let starts_sentence = at == 0
                || words[at - 1]
                    .trim_end_matches(['"', '»', '“', '”', ')'])
                    .ends_with(['.', '?', '!', ':']);
            if first.is_uppercase() && !starts_sentence {
                speller.capitalised.insert(word.to_lowercase());
            }
            *counts
                .entry(letters(word))
                .or_default()
                .entry(word.to_string())
                .or_default() += 1;
        }
        for (key, spellings) in counts {
            if key.chars().count() < 2 {
                continue;
            }
            // Ties go to the one sorted first, so the choice does not depend on hashing.
            let mut ranked: Vec<(String, usize)> = spellings.into_iter().collect();
            ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            speller.by_letters.insert(key, ranked[0].0.clone());
        }
        speller
    }

    pub fn respell(&self, text: &str) -> (String, Vec<Change>) {
        let mut changes = Vec::new();
        let words: Vec<String> = text
            .split(' ')
            .map(|token| {
                let word = bare(token);
                let Some(written) = self.writing_of(word) else {
                    return token.to_string();
                };
                changes.push(Change {
                    heard: word.to_string(),
                    written: written.clone(),
                });
                let start = token.find(word).unwrap_or(0);
                format!(
                    "{}{written}{}",
                    &token[..start],
                    &token[start + word.len()..]
                )
            })
            .collect();
        (words.join(" "), changes)
    }

    /// `None` when the word is already the script's way, differs only in case, or is not the script's.
    fn writing_of(&self, word: &str) -> Option<String> {
        if word.chars().count() < 2 || self.written.contains(&word.to_lowercase()) {
            return None;
        }
        // A number stands as heard: its separators are its value ("64" is not "6,4").
        if !word.chars().any(char::is_alphabetic) {
            return None;
        }
        let script = self.by_letters.get(&letters(word))?;
        if script.to_lowercase() == word.to_lowercase() {
            return None;
        }
        let written = self.cased(word, script);
        (written != word).then_some(written)
    }

    /// A term with an inner capital as the script writes it; otherwise the line's own first letter decides.
    fn cased(&self, heard: &str, script: &str) -> String {
        let mut chars = script.chars();
        let Some(first) = chars.next() else {
            return script.to_string();
        };
        let inner_capital = chars.clone().any(char::is_uppercase);
        let heard_first = heard.chars().next().unwrap_or(first);
        // A capital the line gives a lower-case word starts its sentence, and stays.
        if !first.is_uppercase() {
            if heard_first.is_uppercase() && !inner_capital {
                return format!("{}{}", first.to_uppercase(), chars.as_str());
            }
            return script.to_string();
        }
        if inner_capital || self.capitalised.contains(&script.to_lowercase()) {
            return script.to_string();
        }
        let first: String = if heard_first.is_uppercase() {
            first.to_uppercase().collect()
        } else {
            first.to_lowercase().collect()
        };
        format!("{first}{}", chars.as_str())
    }
}
