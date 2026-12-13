//! Text edit — spec/02-services.md §3.5, one join at a time.

use crate::prepare_decisions;
use serde_json::json;

/// `remove_at_join`'s description and its two arguments', as the model reads them (§3.5).
pub const REMOVE_AT_JOIN_SAYS: &str = "Remove words at the join.";
pub const DROP_BEFORE_SAYS: &str =
    "The LAST words of BEFORE to remove, copied letter for letter as shown; empty to remove nothing.";
pub const DROP_AFTER_SAYS: &str =
    "The FIRST words of AFTER to remove, copied letter for letter as shown; as few as possible, usually empty.";

/// How many words each side of the join is shown at. P.machine.seamReachWords
pub const SEAM_REACH_WORDS: usize = 140;

/// Most words one join may remove. P.machine.seamMaxWords
pub const SEAM_MAX_WORDS: usize = 40;

/// Share of a long BEFORE removal AFTER's opening must say again to pass the 40-word ceiling. P.machine.seamSaidAgain
pub const SEAM_SAID_AGAIN: f64 = 0.55;

/// Most of the words shown that one join may remove. P.machine.seamCeil
pub const SEAM_CEIL: f64 = 0.6;

pub const JOIN_REACH_WORDS: usize = 3;

/// How far back before a cut a restart is looked for, in kept words. P.eng.restartReachWords
pub const RESTART_REACH_WORDS: usize = 60;

/// Fewest words in a row the take after a cut must open with, said already before it. P.eng.restartMinWords
pub const RESTART_MIN_WORDS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Join {
    before: Vec<String>,
    after: Vec<String>,
    dropped: Vec<(Side, usize)>,
}

impl Join {
    pub fn new(before: &[&str], after: &[&str]) -> Join {
        Join {
            before: before.iter().map(|word| word.to_string()).collect(),
            after: after.iter().map(|word| word.to_string()).collect(),
            dropped: Vec::new(),
        }
    }

    pub fn shown(&self, side: Side) -> &[String] {
        let words = self.all(side);
        let kept = SEAM_REACH_WORDS.min(words.len());
        match side {
            // The tail is what touches the join, so the cap keeps the end.
            Side::Before => &words[words.len() - kept..],
            Side::After => &words[..kept],
        }
    }

    pub fn shown_count(&self, side: Side) -> usize {
        self.shown(side).len()
    }

    pub fn drop_words(&mut self, side: Side, count: usize) -> String {
        // Zero words is a stretch away from the seam: refused, since a model meaning keep_join should say so.
        if count == 0 {
            return crate::tools::error(
                "no words were named -- an empty stretch is not at the join; send keep_join \
                 when the two takes belong together as they stand",
            );
        }
        let shown = self.shown_count(side);
        if count > shown {
            return crate::tools::error(&format!(
                "{count} words were asked from the {} side and only {shown} were shown",
                name(side)
            ));
        }
        // Ceilings count what already went too: two 30-word drops are 60 words.
        let already = self.dropped_count(side);
        // Only words that were said count: an entry the fixed transcript left empty is not a word.
        let asked = already + count;
        let total =
            spoken(&self.get_words(side, asked)) + asked.saturating_sub(self.all(side).len());
        // A BEFORE removal that AFTER says again is a take abandoned whole: the ceiling is for removals that are not.
        // Said again in other words, it opens where AFTER, past what goes from it, starts again.
        let said_again = side == Side::Before && {
            let removed = self.get_words(side, asked);
            let after = &self.after[self.dropped_count(Side::After).min(self.after.len())..];
            said_again_share(&removed, &self.after) >= SEAM_SAID_AGAIN
                || crate::joins::opens_where_after_starts_again(&removed, after)
        };
        if total > SEAM_MAX_WORDS && !said_again {
            return crate::tools::error(&format!(
                "that is {total} words from the {} side -- one join removes at most \
                 {SEAM_MAX_WORDS}",
                name(side)
            ));
        }
        let shown_total = spoken(self.shown(Side::Before)) + spoken(self.shown(Side::After));
        if shown_total > 0 && total as f64 > SEAM_CEIL * shown_total as f64 {
            return crate::tools::error(&format!(
                "{total} of {shown_total} words shown is over the {:.0}% a join may remove -- \
                 these are two takes, not one",
                SEAM_CEIL * 100.0
            ));
        }

        self.dropped.push((side, count));
        let going = self.words_taken(side);
        crate::tools::ok(&json!({
            "side": name(side),
            "count": total,
            // The exact words in spoken order, so the model sees it dropped only what it meant.
            "words": going,
            "across_the_join": self.sentence(),
        }))
    }

    pub fn keep_join(&mut self) -> String {
        self.dropped.clear();
        crate::tools::ok(&json!({"kept": true, "removed": 0}))
    }

    pub fn get_words(&self, side: Side, count: usize) -> Vec<String> {
        let words = self.all(side);
        let kept = count.min(words.len());
        match side {
            Side::Before => words[words.len() - kept..].to_vec(),
            Side::After => words[..kept].to_vec(),
        }
    }

    pub fn dropped_count(&self, side: Side) -> usize {
        self.dropped
            .iter()
            .filter(|(at, _)| *at == side)
            .map(|(_, count)| count)
            .sum()
    }

    pub fn words_taken(&self, side: Side) -> Vec<String> {
        let count = self.dropped_count(side);
        if count == 0 {
            return Vec::new();
        }
        self.get_words(side, count)
    }

    pub fn sentence(&self) -> String {
        let before_all = self.all(Side::Before);
        let after_all = self.all(Side::After);
        let mut out: Vec<&str> = before_all
            .iter()
            .map(String::as_str)
            .take(
                before_all
                    .len()
                    .saturating_sub(self.dropped_count(Side::Before)),
            )
            .collect();
        out.extend(
            after_all
                .iter()
                .map(String::as_str)
                .skip(self.dropped_count(Side::After).min(after_all.len())),
        );
        out.join(" ")
    }

    fn all(&self, side: Side) -> &[String] {
        match side {
            Side::Before => &self.before,
            Side::After => &self.after,
        }
    }
}

/// The share of `removed`'s content words that `after`'s opening (twice the removal plus 20 words) holds in order.
pub fn said_again_share(removed: &[String], after: &[String]) -> f64 {
    let content = |words: &[String]| -> Vec<String> {
        words
            .iter()
            .flat_map(|word| word.split_whitespace())
            .map(crate::word_list::bare)
            .filter(|word| word.chars().count() >= 3)
            .collect()
    };
    let gone = content(removed);
    if gone.is_empty() {
        return 0.0;
    }
    let reach = removed.len() * 2 + 20;
    let opening = content(&after[..reach.min(after.len())]);
    // The longest common subsequence: a restart says the same things in the same order.
    let mut previous = vec![0usize; opening.len() + 1];
    for word in &gone {
        let mut row = vec![0usize; opening.len() + 1];
        for (at, other) in opening.iter().enumerate() {
            row[at + 1] = if word == other {
                previous[at] + 1
            } else {
                previous[at + 1].max(row[at])
            };
        }
        previous = row;
    }
    previous[opening.len()] as f64 / gone.len() as f64
}

fn spoken(words: &[String]) -> usize {
    words
        .iter()
        .filter(|word| !crate::word_list::bare(word).is_empty())
        .count()
}

pub fn joins_repaired_log(repaired: usize, cached: usize) -> String {
    format!(">>> text edit: {repaired} join(s) repaired, {cached} from the cache")
}

/// Two written words as the dedupe and restart rules compare them: the fixer's punctuation and capitals are its
/// guess, not what was said, so `"— Anthropic"` and `"Anthropic"` are one word (14-news 4:55: the dash glued to the
/// word hid "Anthropic and OpenAI" said on both sides of the cut).
fn same_spoken(a: &str, b: &str) -> bool {
    let (bare_a, bare_b) = (crate::word_list::bare(a), crate::word_list::bare(b));
    // A mark with no letters ("—", an emptied filler) is compared as written, as before.
    if bare_a.is_empty() || bare_b.is_empty() {
        return prepare_decisions::same_word(a, b);
    }
    prepare_decisions::same_word(&bare_a, &bare_b)
}

pub fn dedupe_note(seconds: f64, text: &str) -> String {
    format!("{seconds}: {text:?} said again straight after the cut -- the earlier one goes")
}

pub fn dedupe_log_head(note: &str) -> String {
    format!("{} {note}", crate::join_ask::JOIN_PREFIX)
}

/// Every join left, `(first dropped word, first kept word after it)`: a run of dropped words with kept words on both
/// sides, and a change of recording (`seams`) where nothing went, `(seam, seam)`. Found before anything is removed.
fn joins_left(kept: &[bool], seams: &[usize]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    // From 1: index 0 has nothing before it, so it can never be the head of a doubled saying.
    for j in 1..kept.len() {
        if kept[j] && kept[j - 1] {
            if seams.contains(&j) {
                out.push((j, j));
            }
            continue;
        }
        if kept[j] || !kept[j - 1] {
            continue; // not the first dropped word of a run
        }
        let mut k = j;
        while k < kept.len() && !kept[k] {
            k += 1;
        }
        if k >= kept.len() {
            break; // the drop runs to the end: no far side to duplicate
        }
        out.push((j, k));
    }
    out
}

pub fn dedupe_joins(
    words: &[String],
    times: &[(f64, f64)],
    kept: &mut [bool],
    seams: &[usize],
) -> Vec<String> {
    let mut notes = Vec::new();
    for (j, k) in joins_left(kept, seams) {
        // The kept words nearest the join on each side, at most the reach, stopping at the first dropped one.
        let mut before: Vec<usize> = Vec::new();
        let mut i = j - 1;
        loop {
            if kept[i] {
                before.insert(0, i);
                if before.len() == JOIN_REACH_WORDS {
                    break;
                }
            }
            if i == 0 {
                break;
            }
            i -= 1;
        }
        let mut after: Vec<usize> = Vec::new();
        let mut i = k;
        while i < words.len() && kept[i] && after.len() < JOIN_REACH_WORDS {
            after.push(i);
            i += 1;
        }

        // Longest first, so the later copy stays whole rather than half the earlier one.
        for n in (1..=before.len().min(after.len())).rev() {
            let same = (0..n).all(|x| {
                same_spoken(&words[before[before.len() - n + x]], &words[after[x]])
            });
            if !same {
                continue;
            }
            let go = &before[before.len() - n..];
            for &idx in go {
                kept[idx] = false;
            }
            let text = go
                .iter()
                .map(|&idx| words[idx].as_str())
                .collect::<Vec<_>>()
                .join(" ");
            notes.push(dedupe_note(times[go[0]].0, &text));
            break; // one fix per join, the longest match only
        }
    }
    notes
}

pub fn restart_note(seconds: f64, text: &str) -> String {
    format!("{seconds}: {text:?} started over after the cut -- the first attempt goes")
}

/// A restart across a cut: the take after opens with [`RESTART_MIN_WORDS`]+ words said in the last
/// [`RESTART_REACH_WORDS`] kept ones, a repeat [`dedupe_joins`] misses; from their first saying to the cut goes.
pub fn restart_joins(
    words: &[String],
    times: &[(f64, f64)],
    kept: &mut [bool],
    seams: &[usize],
) -> Vec<String> {
    let mut notes = Vec::new();
    for (j, k) in joins_left(kept, seams) {
        let mut before: Vec<usize> = (0..j)
            .rev()
            .filter(|&i| kept[i])
            .take(RESTART_REACH_WORDS)
            .collect();
        before.reverse();
        let after: Vec<usize> = (k..words.len())
            .take_while(|&i| kept[i])
            .take(RESTART_REACH_WORDS)
            .collect();
        // The earliest start of the longest opening said again: the whole first attempt goes, not half of it.
        let mut best: Option<(usize, usize)> = None;
        for from in 0..before.len() {
            let n = (0..after.len().min(before.len() - from))
                .take_while(|&x| {
                    same_spoken(&words[before[from + x]], &words[after[x]])
                })
                .count();
            if n >= RESTART_MIN_WORDS && best.is_none_or(|(_, longest)| n > longest) {
                best = Some((from, n));
            }
        }
        let Some((from, _)) = best else { continue };
        let go = &before[from..];
        for &idx in go {
            kept[idx] = false;
        }
        let text = go
            .iter()
            .map(|&idx| words[idx].as_str())
            .collect::<Vec<_>>()
            .join(" ");
        notes.push(restart_note(times[go[0]].0, &text));
    }
    notes
}

fn name(side: Side) -> &'static str {
    match side {
        Side::Before => "before",
        Side::After => "after",
    }
}
