//! F1.8 S4a (new, 2026-11-22): a word the speaker said, written the way their script writes it.
//!
//! The fixer is not shown the script (it rewrote what was said to match it, [`crate::prompt_assembly::without_script`]),
//! so the spellings the script holds never reached the transcript: "defaultwert" for the script's "Default-Wert",
//! "http2" for "HTTP/2", "größe" for the Swiss "Grösse", "10000" for "10'000". This is the program's half: where a word
//! of a fixed line and a word of the script are the same letters, written apart (case, ß/ss, hyphens, slashes, dots,
//! a digit group's apostrophe), the line takes the script's writing. Nothing else changes: a word that sounds like a
//! script word but is written with other letters stays as the fixer wrote it, since that is how it was said — measured
//! on four lectures (10-api, 09-rest, 08-dex, 11-scaling), a word swapped by its sound turned "kleinen" into "keinen",
//! "richtig" into "wichtig" and "Billionen" into "Millionen", and c/k as one letter turned "Funktion" into "Function".

use std::collections::{HashMap, HashSet};

/// What a word's ends shed before it is compared: punctuation and dashes. An apostrophe stays (`gibt's`, `10'000`).
const SHED: &[char] = &[
    '.', ',', ';', ':', '!', '?', '"', '(', ')', '[', ']', '{', '}', '«', '»', '„', '“', '”', '‚',
    '‘', '’', '…', '–', '—', '-',
];

/// The script's writing of each word, by its letters.
#[derive(Debug, Clone, Default)]
pub struct Speller {
    /// [`letters`] of a script word → the script's writing of it (the one it uses most).
    by_letters: HashMap<String, String>,
    /// Every word the script writes, lower case: a line that already writes a word this way keeps it.
    written: HashSet<String>,
    /// Words the script capitalises inside a sentence (a noun, a name), lower case. A capital the script has only at a
    /// sentence's start is not the word's.
    capitalised: HashSet<String>,
}

/// One respelling, for the record beside the fixed lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub heard: String,
    pub written: String,
}

/// The User Context's script: the text between its `SCRIPT START` and `SCRIPT STOP` lines, with the slide markers, the
/// `[click]`s and the source lines (`[… https://…]`) taken out, none of which is spoken. `None` without a script.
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

/// A word without what its ends carry.
fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| SHED.contains(&c))
}

/// A word's letters: lower case, ß as ss, digits kept, an apostrophe kept unless it groups digits, everything else
/// (hyphens, slashes, dots) gone. Two words with the same letters are one word written apart.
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
    /// The speller for a User Context, `None` when it holds no script.
    pub fn from_context(context: &str) -> Option<Speller> {
        Some(Speller::from_script(&script_of(context)?))
    }

    pub fn from_script(script: &str) -> Speller {
        let words: Vec<&str> = script.split_whitespace().collect();
        let mut counts: HashMap<String, HashMap<String, usize>> = HashMap::new();
        let mut speller = Speller::default();
        for (at, raw) in words.iter().enumerate() {
            let word = bare(raw);
            // A word that starts or ends in a symbol is a path or a URL (`/users/42`), not how a spoken word is written.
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
            // The writing the script uses most; ties to the one sorted first, so the choice does not depend on hashing.
            let mut ranked: Vec<(String, usize)> = spellings.into_iter().collect();
            ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            speller.by_letters.insert(key, ranked[0].0.clone());
        }
        speller
    }

    /// `text` with each word the script writes otherwise written its way, and what changed.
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

    /// The script's writing of `word` when it writes the same letters otherwise; `None` when the word is written the
    /// script's way already, differs only in case, or is not the script's.
    fn writing_of(&self, word: &str) -> Option<String> {
        if word.chars().count() < 2 || self.written.contains(&word.to_lowercase()) {
            return None;
        }
        // A number stands as heard and as the fixer wrote it: its separators are its value ("64" is not the script's
        // "6,4", nor "1'000" its "1000").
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

    /// The script's writing, with the capital it gives the word: a term with a capital inside (`HTTP/2`,
    /// `Default-Wert`) as the script writes it; a word the script capitalises only at a sentence's start takes the
    /// line's own first letter, and a word the line capitalises at its sentence's start keeps its capital.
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
