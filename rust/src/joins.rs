//! Repair the joins — spec/04-prepare.md F1.10: the seam where one recording stopped and the next
//! started, and the stumble either side of it that the video has to run over as one piece of speech.

use crate::edges::{self, AlignedWord};
use crate::fix_session::lane_of;
use crate::hand_edit;
use crate::layout::Tree;
use crate::project::{MarkingPass, Project};
use crate::prompt_assembly;
use crate::prompts;
use crate::seam_retries;
use crate::textfmt::{self, Retake};
use crate::tools::textedit::{
    Join, Side, JOIN_REACH_WORDS, SEAM_CEIL, SEAM_MAX_WORDS, SEAM_REACH_WORDS, SEAM_SNAP_WORDS,
};
use crate::word_list::{self, Word};

/// The step name under `cache/llm/<step>/` and in the progress line. Same page F1.7's Describe writes
/// to, because §F1.10 says the join calls land on the run's `…-describe.html`.
pub const STEP: &str = "textedit";

/// Fewer joinable words than this and there is no seam worth asking about: the session is one short
/// take, or less. S1 states the count rather than a ratio for the same reason F1.9 does — with three
/// words any pair is most of the session.
pub const MIN_WORDS: usize = 4;

/// S1: the words this pass may work on, out of the whole session list.
pub fn joinable_words(words: &[Word], narrator: Option<&str>, dropped: &[bool]) -> Vec<Word> {
    words
        .iter()
        .enumerate()
        .filter(|(_, word)| Some(word.source.as_str()) != narrator)
        .filter(|(index, _)| dropped.get(*index).map(|gone| !*gone).unwrap_or(true))
        .map(|(_, word)| word.clone())
        .collect()
}

/// S1: fewer joinable words than [`MIN_WORDS`] means nothing to repair.
pub fn too_few(words: &[Word]) -> bool {
    words.len() < MIN_WORDS
}

pub fn too_few_log(words: usize) -> String {
    format!(">>> text edit: nothing to repair -- {words} joinable words, fewer than {MIN_WORDS}")
}

/// S2: the seams of a word list — every place one recording ends and another begins.
pub fn seams(words: &[Word]) -> Vec<usize> {
    let mut out = Vec::new();
    for index in 1..words.len() {
        if words[index].source != words[index - 1].source {
            out.push(index);
        }
    }
    out
}

/// S2: one recording, so there is no seam and every word stands. The pass says so rather than
/// printing nothing, because silence here reads as "not run" to whoever is watching the log.
pub fn no_seam_log() -> String {
    ">>> text edit: one recording, no seam to repair -- every word stands".to_string()
}

/// The words either side of [`CUT`] the close-up shows.
pub const CLOSE_WORDS: usize = 15;

/// How many of BEFORE's last words the ask prints as BEFORE: the wide view carries the rest. Measured this way
/// on 07-news (2026-10-26); a quote is still matched against the whole window.
pub const BEFORE_WORDS: usize = 25;

/// Where the join is, in every view the ask shows.
pub const CUT: &str = "[CUT]";

/// Where another join is, in the wide view: marked so the model does not take it for its own.
pub const OTHER_TAKE: &str = "[another take starts]";

/// S3: the user message for one join, verbatim as §F1.10 spells it. `refused` is why the previous answer was refused.
pub fn request(
    context: &str,
    k: usize,
    n: usize,
    wide: &str,
    before: &[String],
    after: &[String],
    refused: Option<&str>,
) -> String {
    // Only words that were said are shown and counted: an entry the fixed transcript left empty showed as blank space
    // and took a place in BEFORE's 25 (09-admin join 4: five empty entries at the seam pushed "Über nächstes Mal" out of
    // BEFORE, and the reworded restart was not seen whole). The quote is still matched against the whole window.
    let said = |words: &[String]| -> Vec<String> {
        words
            .iter()
            .filter(|word| !word_list::bare(word).is_empty())
            .cloned()
            .collect()
    };
    let (before, after) = (said(before), said(after));
    let close = format!(
        "{} {CUT} {}",
        before[before.len().saturating_sub(CLOSE_WORDS)..].join(" "),
        after[..after.len().min(CLOSE_WORDS)].join(" ")
    );
    let mut material = format!(
        "JOIN {k} of {n}.\n\nWIDE VIEW (this join is at {CUT}; every {OTHER_TAKE} is another join, not yours):\n{wide}\n\n\
         CLOSE TO THE CUT:\n{close}\n\n\
         BEFORE (the end of the take that was interrupted):\n...{}\n\n\
         AFTER (the whole take that follows, up to where the next one starts):\n{}\n\n\
         Answer {{\"drop_before\":\"...\",\"drop_after\":\"...\"}} and nothing else: the last words of BEFORE and the \
         first words of AFTER that go, copied exactly, or empty.",
        before[before.len().saturating_sub(BEFORE_WORDS)..].join(" "),
        after.join(" "),
    );
    if let Some(reason) = refused {
        material.push_str(&format!(
            "\n\nYour previous answer at this join was refused: {reason}. Answer again."
        ));
    }
    prompt_assembly::user_message(context, "textedit", &material)
}

/// The wide view of one join: up to `reach` standing words either side of `seam`, with [`CUT`] at it and
/// [`OTHER_TAKE`] at every other seam inside the view.
pub fn wide_view(
    words: &[Word],
    kept: &[bool],
    seam: usize,
    seams: &[usize],
    reach: usize,
) -> String {
    let standing = |index: usize| kept.get(index).copied().unwrap_or(true);
    let cut = seam.min(words.len());
    let before: Vec<usize> = (0..cut).filter(|i| standing(*i)).collect();
    let after: Vec<usize> = (cut..words.len()).filter(|i| standing(*i)).collect();
    let mut shown: Vec<&str> = Vec::new();
    for &index in &before[before.len().saturating_sub(reach)..] {
        if seams.contains(&index) {
            shown.push(OTHER_TAKE);
        }
        shown.push(&words[index].written);
    }
    shown.push(CUT);
    for (at, &index) in after.iter().take(reach).enumerate() {
        if at > 0 && seams.contains(&index) {
            shown.push(OTHER_TAKE);
        }
        shown.push(&words[index].written);
    }
    shown.retain(|word| !word.is_empty());
    shown.join(" ")
}

/// Whether this job thinks. Kept as a named question rather than assumed at the call site: §F1.10's
/// diagram says "thinking ON" per seam, and if `prompts::THINKING_ON` ever drops `textedit` the
/// flow should notice rather than quietly get worse.
/// The join ask's temperature: lower than the 1.0 every other thinking job runs at (§09 §1). A join has one right
/// answer and needs no surprising connection, and at 1.0 the same join came back differently from one run to the next
/// (09-account, 2026-11-05: 2 of 3 runs right on a join the prompt answers right). `P.machine.joinTemperature`.
pub const JOIN_TEMPERATURE: f64 = 0.6;

pub fn thinking_on() -> bool {
    prompts::thinking("textedit")
}

/// What one join's answer came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The join is repaired: the words left out, and how many from each side. `leave` is how many of BEFORE's last
    /// words stand after the stretch taken from it: 0 when the stretch runs up to [CUT], more when only the words AFTER
    /// opens with again were taken from inside BEFORE ([`said_again_inside`]).
    Applied {
        before: usize,
        after: usize,
        leave: usize,
    },
    /// `keep_join` — the two takes belong together as they stand. A whole answer, not a refusal:
    /// a speaker who stopped to change a slide did not stumble.
    Kept,
    /// The answer breaks a rule. Nothing is removed at this join and the reason says which rule.
    Refused(String),
    /// The answer goes against one of the person's rules where only a reading can tell what it should be: the later
    /// saying is kept, a word said once stays when the sentence reads well with it. The model is asked once more to
    /// pick one of `choices`, each shown as it reads (`reason`), and its pick stands ([`SECOND_LOOK`]); `choices[0]`
    /// stands when no pick comes. Asked instead to answer the join again with the rule in hand, the model removed a
    /// sentence from both takes at one 11-scaling join and kept a word of the abandoned version at another.
    LookAgain {
        reason: String,
        choices: Vec<Choice>,
    },
}

/// One way a join may end, as [`Outcome::LookAgain`] offers it: what it comes to, and the answer that says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub outcome: Outcome,
    /// `{"drop_before":…,"drop_after":…}`, as the model is shown it and would copy it.
    pub reply: String,
}

impl Outcome {
    /// How many words this outcome takes out. Zero for a kept join and for a refusal.
    pub fn removed(&self) -> usize {
        match self {
            Outcome::Applied { before, after, .. } => before + after,
            _ => 0,
        }
    }

    /// Whether the answer may be cached. Only a usable one may: caching a refusal turns a join that
    /// could be answered tomorrow into a permanent nothing, and the retry would be served straight
    /// back out of the cache it was supposed to escape.
    pub fn usable(&self) -> bool {
        !matches!(self, Outcome::Refused(_) | Outcome::LookAgain { .. })
    }
}

/// The mark a second answer carries in the reply it is judged and cached as: it was given with the reason in hand, so
/// it stands, and a later run reading it from the cache does not ask again.
pub const SECOND_LOOK: &str = "second_look";

/// The reply marked as a second answer ([`SECOND_LOOK`]).
pub fn marked_second_look(reply: &str) -> String {
    if looked_again(reply) {
        return reply.to_string();
    }
    match reply.find('{') {
        Some(at) => format!(
            "{}{{\"{SECOND_LOOK}\":true,{}",
            &reply[..at],
            &reply[at + 1..]
        ),
        None => reply.to_string(),
    }
}

/// Whether this reply is a second answer.
pub fn looked_again(reply: &str) -> bool {
    let (Some(from), Some(to)) = (reply.find('{'), reply.rfind('}')) else {
        return false;
    };
    reply
        .get(from..=to)
        .and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok())
        .and_then(|value| value.get(SECOND_LOOK).and_then(serde_json::Value::as_bool))
        .unwrap_or(false)
}

/// S3: read the words the answer removes and say what that comes to (§02 §3.5).
pub fn answer_join(
    join: &mut Join,
    reply: &str,
    shown_before: &[String],
    shown_after: &[String],
) -> Outcome {
    let Some((quote_before, quote_after)) = parse_quotes(reply) else {
        return Outcome::Refused(
            "no \"drop_before\"/\"drop_after\" in the answer -- answer {\"drop_before\":\"…\",\"drop_after\":\"…\"}"
                .to_string(),
        );
    };
    let second_look = looked_again(reply);
    // BEFORE's last words, or -- only where AFTER opens with those same words again -- a stretch from inside BEFORE:
    // the words said twice go and the rest of BEFORE stands (11-scaling, 2026-11-20: "…für sich. Das passiert
    // außerhalb des Channels. In Lightning steht der Hash in der Rechnung, der Invoice." [CUT] "das passiert außerhalb
    // der channels Alice und Bob…" was answered `drop_before: "Das passiert außerhalb des Channels."` and refused).
    let (drop_before, leave) = match quoted_tail(&quote_before, shown_before) {
        Some(count) => (count, 0),
        None => match said_again_inside(&quote_before, shown_before, shown_after) {
            Some(found) => found,
            None => {
                return Outcome::Refused(format!(
                    "\"{quote_before}\" is not how BEFORE ends -- quote its last words exactly as shown"
                ))
            }
        },
    };
    let Some(drop_after) = quoted_head(&quote_after, shown_after) else {
        return Outcome::Refused(format!(
            "\"{quote_after}\" is not how AFTER starts -- quote its first words exactly as shown"
        ));
    };
    // The prompt's own rule, held to: where AFTER's first words were already said in BEFORE, the removal starts
    // at exactly that point and nothing earlier goes. One word in front of the restart is asked about instead: it
    // stays when the sentence reads well with it ([`one_word_before_restart`]).
    let removed_tail =
        &shown_before[shown_before.len() - leave - drop_before..shown_before.len() - leave];
    let lone_word = (leave == 0 && !second_look)
        .then(|| one_word_before_restart(removed_tail, shown_after))
        .flatten();
    let drop_before = if leave == 0 {
        drop_before - said_once_before_restart(removed_tail, shown_after)
    } else {
        drop_before
    };
    // "BEFORE gives way first", held to as well: words said twice, at the kept end of BEFORE and at the end of what
    // the answer takes from AFTER, go from BEFORE, so the later take keeps them.
    let (drop_before, drop_after) = match (leave == 0)
        .then(|| later_take_keeps_repeat(shown_before, drop_before, shown_after, drop_after))
        .flatten()
    {
        Some(moved) if fits(join, moved) => moved,
        _ => (drop_before, drop_after),
    };
    // The later saying is kept where the words AFTER gives up were said inside BEFORE, not just at its end: whether
    // only those words go or everything from them to [CUT] is a reading, so the model is asked to pick one.
    let earlier_saying = (!second_look && drop_after > 0 && drop_before == 0 && leave == 0)
        .then(|| said_inside_before(shown_before, &shown_after[..drop_after]))
        .flatten();
    if drop_before == 0 && drop_after == 0 {
        // Nothing removed: the two takes belong together as they stand, a whole answer.
        join.keep_join();
        return Outcome::Kept;
    }
    // Hand the counts to the tool and let its ceilings speak. A refusal arrives as an error JSON carrying the
    // tool's own sentence, which is the sentence the log and the retry want.
    let trial = join.clone();
    for (side, count) in [(Side::Before, drop_before), (Side::After, drop_after)] {
        if count > 0 {
            if let Some(reason) = tool_error(&join.drop_words(side, count)) {
                return Outcome::Refused(reason);
            }
        }
    }
    let applied = Outcome::Applied {
        before: join.dropped_count(Side::Before),
        after: join.dropped_count(Side::After),
        leave,
    };
    let offer = |ways: Vec<(usize, usize, usize)>, head: String| -> Option<Outcome> {
        let choices: Vec<Choice> = ways
            .into_iter()
            .filter(|(before, after, _)| fits(&trial, (*before, *after)))
            .map(|(before, after, leave)| Choice {
                outcome: Outcome::Applied {
                    before,
                    after,
                    leave,
                },
                reply: quoted_answer(
                    &shown_before[shown_before.len() - leave - before..shown_before.len() - leave]
                        .join(" "),
                    &shown_after[..after].join(" "),
                ),
            })
            .collect();
        (choices.len() > 1).then(|| Outcome::LookAgain {
            reason: choice_reason(&head, &choices, shown_before, shown_after),
            choices,
        })
    };
    if let Some((start, end)) = earlier_saying {
        let length = shown_before.len();
        let head = later_saying_head(
            &shown_after[..drop_after].join(" "),
            &shown_before[start..end].join(" "),
        );
        // The hand cut first (51:41: from the earlier saying up to [CUT]), then only the words said twice.
        if let Some(asked) = offer(
            vec![(length - start, 0, 0), (end - start, 0, length - end)],
            head,
        ) {
            return asked;
        }
    }
    if let Some((word, restart, entries)) = lone_word {
        let head = lone_word_head(&word, &restart);
        // Kept first: "if the sentence reads well, keep it". Only where nothing above moved the removal.
        if drop_before == removed_tail.len() && entries < drop_before {
            if let Some(asked) = offer(
                vec![
                    (drop_before - entries, drop_after, 0),
                    (drop_before, drop_after, 0),
                ],
                head,
            ) {
                return asked;
            }
        }
    }
    applied
}

/// An answer as the prompt spells it, `drop_before` first.
fn quoted_answer(drop_before: &str, drop_after: &str) -> String {
    let quote = |text: &str| serde_json::to_string(text).unwrap_or_default();
    format!(
        "{{\"drop_before\":{},\"drop_after\":{}}}",
        quote(drop_before),
        quote(drop_after)
    )
}

/// What the model is told when asked to pick: the rule, then each way as its answer and as it would read.
fn choice_reason(head: &str, choices: &[Choice], before: &[String], after: &[String]) -> String {
    let ways: Vec<String> = choices
        .iter()
        .map(|choice| {
            let Outcome::Applied {
                before: off_before,
                after: off_after,
                leave,
            } = choice.outcome
            else {
                return choice.reply.clone();
            };
            format!(
                "{} reads \"{}\"",
                choice.reply,
                reading(before, after, (off_before, off_after, leave))
            )
        })
        .collect();
    format!(
        "{head} {} ways are left: {}. Answer with the one that reads as one piece of speech, copied exactly",
        match ways.len() {
            2 => "Two".to_string(),
            n => n.to_string(),
        },
        ways.join(", or ")
    )
}

/// How the speech runs across the join after one way: a few words before the stretch that goes, what stands of
/// BEFORE after it, and AFTER's first words after its own removal.
fn reading(
    before: &[String],
    after: &[String],
    (off_before, off_after, leave): (usize, usize, usize),
) -> String {
    const AROUND: usize = 10;
    let gone = before.len() - leave - off_before;
    let lead = &before[gone.saturating_sub(AROUND)..gone];
    let stands = &before[before.len() - leave..];
    let next = &after[off_after.min(after.len())..(off_after + AROUND + 2).min(after.len())];
    let words: Vec<&str> = lead
        .iter()
        .chain(stands)
        .chain(next)
        .map(String::as_str)
        .filter(|word| !word_list::bare(word).is_empty())
        .collect();
    format!("\u{2026}{}\u{2026}", words.join(" "))
}

/// The rule an answer that took the later saying out of AFTER is asked about with. 11-scaling's 51:41, asked so with
/// both ways shown, came back once each way: both read as one piece of speech, the first stands.
pub fn later_saying_head(taken: &str, earlier: &str) -> String {
    format!(
        "it removed \"{taken}\" from the start of AFTER, but BEFORE already said that (\"{earlier}\"), and the later \
         saying is the one kept: AFTER stays whole."
    )
}

/// The rule an answer that took one word in front of the restart is asked about with (11-scaling's 30:13 "Und", kept
/// by hand and by the model when asked so; "Alice," in front of "Schauen wir uns nun ein Beispiel an", taken).
pub fn lone_word_head(word: &str, restart: &str) -> String {
    format!(
        "it removed \"{word}\" in front of \"{restart}\", where AFTER starts again; AFTER does not say \"{word}\", so it \
         was said once and stays if the joined sentence reads well with it."
    )
}

/// The words at the END of each recording that the transcript fix took out of the text ([`Word::dropped`]): by
/// index, every recording's unbroken run of them up to its last word. They are not in the text the joins are
/// asked about, so they are not in the cut either.
///
/// 10-news, 2026-11-14: "…on behalf of travelers and its reason to book an agent" [next recording] "Its reasons
/// to book an agent needs…": the fix printed the first up to "travelers", the cut kept its sound to the end.
pub fn fixed_out_tails(words: &[Word]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut ends: Vec<usize> = seams(words);
    ends.push(words.len());
    for end in ends {
        let mut index = end;
        while index > 0
            && words[index - 1].dropped
            && words[index - 1].source == words[end - 1].source
        {
            index -= 1;
            out.push(index);
        }
    }
    out.sort_unstable();
    out
}

pub fn fixed_out_log(words: usize, recordings: usize) -> String {
    format!(
        ">>> text edit: {words} word(s) at the end of {recordings} recording(s) were taken out by the transcript fix -- not in the cut"
    )
}

/// How many words AFTER's start has to share with a place in the removed stretch for that place to be where the
/// speaker started again.
pub const RESTART_MATCH_WORDS: usize = 3;

/// How many entries at the FRONT of the stretch removed from BEFORE were said once and stay: those before the
/// place where AFTER's first [`RESTART_MATCH_WORDS`] words were already said, word for word or in other words
/// ([`reworded_restart`]). 0 when AFTER starts where the removal does, when its first words are not in the stretch (an
/// abandoned tail), or when AFTER is shorter than the match.
///
/// 10-htlc, 2026-11-13: "…ergeben. Und für HTLCs ist die erste Eigenschaft entscheidend. Nur wer den Hash kennt,
/// kann das Secret" [CUT] "Ist die erste Eigenschaft entscheidend…". The speaker picked the sentence up at "ist";
/// the model removed it from "Und", and "Und für HTLCs" was said nowhere in the cut.
pub fn said_once_before_restart(dropped: &[String], after: &[String]) -> usize {
    restart_point(dropped, after)
        // One word before the restart is a filler or the first word of the version given up, not something said
        // once: 09-rest, "…einfacher. Gut, fassen wir zusammen…" [CUT] "Fassen wir zusammen…" kept "Gut," (cut by hand),
        // and "Wie viele APIs dokumentieren nur den Erfolgsfall?" [CUT] "Viele APIs dokumentieren nur den Erfolgsweg."
        // kept "Wie" in front of a statement. Whether it reads well is asked instead ([`one_word_before_restart`]).
        .filter(|at| bare_words(&dropped[..*at]).len() >= SAID_ONCE_MIN_WORDS)
        .unwrap_or(0)
}

/// The one word a removal takes in front of the place AFTER starts again, and the words from that place on, when
/// exactly one word stands in front of it: whether it was said once and stays is a reading ("Und" in front of
/// "Zero-Knowledge-Rollups liefern…" reads well; "Wie" in front of the statement "Viele APIs dokumentieren…" does
/// not), so it is asked about rather than counted.
pub fn one_word_before_restart(
    dropped: &[String],
    after: &[String],
) -> Option<(String, String, usize)> {
    let at = restart_point(dropped, after)?;
    let front = bare_words(&dropped[..at]);
    (front.len() == 1).then(|| (dropped[..at].join(" "), dropped[at..].join(" "), at))
}

/// Where in the removed stretch AFTER's first [`RESTART_MATCH_WORDS`] words were already said, word for word or in
/// other words ([`reworded_restart`]); `None` when AFTER is shorter than the match or they are nowhere in it.
fn restart_point(dropped: &[String], after: &[String]) -> Option<usize> {
    let again: Vec<String> = bare_words(after)
        .into_iter()
        .take(RESTART_MATCH_WORDS)
        .collect();
    if again.len() < RESTART_MATCH_WORDS {
        return None;
    }
    (1..dropped.len())
        .find(|at| {
            // An entry with no word of its own belongs to the one before it: no place to start from.
            !bare_words(&dropped[*at..=*at]).is_empty()
                && bare_words(&dropped[*at..]).starts_with(&again)
        })
        // Not said word for word: a restart in other words is found by its first word and one more of the next two.
        .or_else(|| reworded_restart(dropped, &again))
}

/// How far after AFTER's first word, in words of the removed stretch, its next words are looked for.
pub const RESTART_REACH_WORDS: usize = 8;

/// Where in the removed stretch AFTER starts again in other words: the first entry that opens with AFTER's own first
/// word, exactly, followed within [`RESTART_REACH_WORDS`] by at least one of its next two, in order and compared as the
/// dedupe compares words. Asked only when the first words are nowhere said word for word, so a verbatim restart keeps
/// its place; an entry 0 match means AFTER starts where the removal does.
///
/// 11-scaling, 2026-11-20, two joins set by hand: "…für diese Daten. Und im März 24 kam dann mit dem Ethereum
/// Improvement Proposal das Proto-Danksharding oder Sharding." [CUT] "Kam das Proto-Denk Sharding und das führte Blobs
/// ein…", removed from "Und" (the hand cut kept "Und im März 24"); "…noch nicht aktiv, wobei, wenn ihr Sepolia auf
/// Ethereum verwendet, einige Gruppen verwenden das." [CUT] "Einige Studenten verwenden das dann…", removed from
/// "wobei" (kept by hand up to "einige"). Replayed over the 195 joins of 7 projects that removed from BEFORE, those
/// two changed, no other.
fn reworded_restart(dropped: &[String], again: &[String]) -> Option<usize> {
    let (first, next) = again.split_first()?;
    (0..dropped.len()).find(|at| {
        let words = bare_words(&dropped[*at..]);
        if bare_words(&dropped[*at..=*at]).first() != Some(first) {
            return false;
        }
        let reach = &words[1..words.len().min(1 + RESTART_REACH_WORDS)];
        let mut from = 0;
        let mut found = 1;
        for word in next {
            if let Some(k) = reach[from..]
                .iter()
                .position(|w| crate::prepare_decisions::same_word(w, word))
            {
                found += 1;
                from += k + 1;
            }
        }
        found >= REPEAT_MIN_WORDS
    })
}

/// The fewest words in front of a restart that [`said_once_before_restart`] keeps. Counted, not judged by their
/// meaning, so the rule holds in every language.
pub const SAID_ONCE_MIN_WORDS: usize = 2;

/// The fewest words said twice that count as a repeat rather than a coincidence: one shared word ("und", "the") is
/// how two sentences meet as often as how a speaker starts again.
pub const REPEAT_MIN_WORDS: usize = 2;

/// When the words an answer takes from the start of AFTER end with words the kept end of BEFORE also ends with,
/// the speaker said them twice and the answer kept the older saying: the counts that keep the later one instead,
/// `(from BEFORE, from AFTER)`. `None` when there is no such repeat of [`REPEAT_MIN_WORDS`] or more, or when it
/// cannot be split on whole entries. Words are compared bare ([`word_list::bare`]: letters and digits of any
/// script, lower case), so the rule holds in every language, and loosely, as the dedupe compares them.
///
/// 09-rest, 2026-11-15, three joins set by hand: "…Tiefe und Kosten einer Abfrage begrenzen." [CUT] "einer Abfrage
/// begrenzen. Dazu kommt…" was answered `drop_after: "einer Abfrage begrenzen."` (the person kept the second
/// saying); "…Datenbank rückwärtskompatibel sein." [CUT] "müssen rückwärtskompatibel sein und schließlich…" was
/// answered `drop_after: "müssen rückwärtskompatibel sein"` (the person took "rückwärtskompatibel sein" from
/// BEFORE and only "müssen" from AFTER).
pub fn later_take_keeps_repeat(
    shown_before: &[String],
    drop_before: usize,
    shown_after: &[String],
    drop_after: usize,
) -> Option<(usize, usize)> {
    if drop_after == 0 || drop_before > shown_before.len() || drop_after > shown_after.len() {
        return None;
    }
    let kept_before = &shown_before[..shown_before.len() - drop_before];
    let taken_after = &shown_after[..drop_after];
    let before_words = bare_words(kept_before);
    let after_words = bare_words(taken_after);
    // Loosely, as the text edit's own dedupe and restart rules compare (`prepare_decisions::same_word`): the two
    // sayings are transcribed apart, and one of them may be the fixer's spelling and the other the recogniser's
    // (11-scaling 09-56-09/09-57-50: "…läuft dafür das Protokoll BoLD." [CUT] "läuft dafür das Protokoll bald vorher…",
    // answered `drop_after: "läuft dafür das Protokoll bald"`; compared exactly the run ended at "bold"/"bald" and the
    // older saying stayed, set by hand to the later one).
    let alike = |a: &[String], b: &[String]| {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(x, y)| crate::prepare_decisions::same_word(x, y))
    };
    let longest = (1..=before_words.len().min(after_words.len()))
        .rev()
        .find(|n| {
            alike(
                &before_words[before_words.len() - n..],
                &after_words[after_words.len() - n..],
            )
        })?;
    if longest < REPEAT_MIN_WORDS {
        return None;
    }
    // The repeat in whole entries on both sides: an entry timed as one cannot be cut in two.
    let from_before = (1..=kept_before.len())
        .find(|n| bare_words(&kept_before[kept_before.len() - n..]).len() == longest)?;
    let from_after = (1..=taken_after.len())
        .find(|n| bare_words(&taken_after[taken_after.len() - n..]).len() == longest)?;
    Some((drop_before + from_before, drop_after - from_after))
}

/// The fewest words a stretch said twice -- inside BEFORE and again where AFTER opens -- must hold to count as one.
pub const SAID_TWICE_MIN_WORDS: usize = 3;

/// Whether `words` say again what `opening` says: the same first word, and at most one other word different (the
/// two sayings are transcribed apart: "des Channels" / "der channels", "ihm" / "ihnen"). Compared as the dedupe
/// compares words.
fn says_again(words: &[String], opening: &[String]) -> bool {
    words.len() >= SAID_TWICE_MIN_WORDS
        && words.len() == opening.len()
        && crate::prepare_decisions::same_word(&words[0], &opening[0])
        && words
            .iter()
            .zip(opening)
            .filter(|(a, b)| !crate::prepare_decisions::same_word(a, b))
            .count()
            <= 1
}

/// A `drop_before` quote that is not how BEFORE ends, taken as a stretch from INSIDE BEFORE when AFTER opens with
/// those same words again: `(stretch, leave)`, the stretch's entries and how many of BEFORE's entries stand after it.
/// The occurrence nearest [CUT]. Anything else out of BEFORE's middle stays refused: "der aktuellste Release" quoted
/// out of "…Das ist der aktuellste Release und wurde…" would leave "Das ist und wurde".
pub fn said_again_inside(
    quote: &str,
    shown: &[String],
    after: &[String],
) -> Option<(usize, usize)> {
    let wanted = bare_words(&[quote.to_string()]);
    let opening: Vec<String> = bare_words(after).into_iter().take(wanted.len()).collect();
    if !says_again(&wanted, &opening) {
        return None;
    }
    (1..shown.len()).find_map(|leave| {
        let end = shown.len() - leave;
        (1..=end)
            .find(|n| bare_words(&shown[end - n..end]) == wanted)
            .map(|n| (n, leave))
    })
}

/// Where inside BEFORE, within the last [`BEFORE_WORDS`] entries the request shows, the words the answer took from
/// AFTER's start were already said: `(start, end)` entries of `before`, the occurrence nearest [CUT]. At the very end
/// of BEFORE the repeat is [`later_take_keeps_repeat`]'s and not asked about.
fn said_inside_before(before: &[String], taken_after: &[String]) -> Option<(usize, usize)> {
    let taken = bare_words(taken_after);
    let from = before.len().saturating_sub(BEFORE_WORDS);
    (from..before.len()).rev().find_map(|start| {
        if bare_words(&before[start..=start]).is_empty() {
            return None;
        }
        (start + 1..before.len()).find_map(|end| {
            let words = bare_words(&before[start..end]);
            (words.len() == taken.len() && says_again(&words, &taken)).then_some((start, end))
        })
    })
}

/// Would the join's ceilings take these counts? Asked of a copy, so a refusal leaves the join untouched.
fn fits(join: &Join, (before, after): (usize, usize)) -> bool {
    let mut trial = join.clone();
    [(Side::Before, before), (Side::After, after)]
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .all(|(side, count)| tool_error(&trial.drop_words(side, count)).is_none())
}

/// The two quotes of an answer. A fence or a word around the JSON is tolerated (the object is taken from the
/// first `{` to the last `}`); an object with neither field is no answer.
pub fn parse_quotes(reply: &str) -> Option<(String, String)> {
    let from = reply.find('{')?;
    let to = reply.rfind('}')?;
    let value: serde_json::Value = serde_json::from_str(reply.get(from..=to)?).ok()?;
    let field = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    let (before, after) = (field("drop_before"), field("drop_after"));
    if before.is_none() && after.is_none() {
        return None;
    }
    Some((before.unwrap_or_default(), after.unwrap_or_default()))
}

/// The bare words of some texts, in order: what a quote and a shown run are compared by.
fn bare_words<'a>(texts: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    texts
        .into_iter()
        .flat_map(|text| text.split_whitespace())
        .map(word_list::bare)
        .filter(|word| !word.is_empty())
        .collect()
}

/// How many of BEFORE's last shown words the quote names, or `None` when it is not how BEFORE ends. The fewest
/// that match: a respelling folded onto one word leaves its followers empty, and those belong to the fold, not
/// to the quote's first word.
fn quoted_tail(quote: &str, shown: &[String]) -> Option<usize> {
    let wanted = bare_words(&[quote.to_string()]);
    if wanted.is_empty() {
        return Some(0);
    }
    (1..=shown.len())
        .find(|n| bare_words(&shown[shown.len() - n..]) == wanted)
        // A quote that starts inside an entry holding several words ("that. The" is one entry, timed as one): the
        // entry goes whole, since it cannot be cut in two. 09-news join 13, "The last article is the following
        // here." was refused twice and the sentence stayed in twice; the hand cut took "that. The" out whole.
        .or_else(|| {
            (1..=shown.len()).find(|n| {
                let run = bare_words(&shown[shown.len() - n..]);
                run.len() > wanted.len() && run.ends_with(&wanted)
            })
        })
}

/// How many of AFTER's first shown words the quote names, or `None` when it is not how AFTER starts. The most
/// that match, so a folded word's empty followers go with it.
fn quoted_head(quote: &str, shown: &[String]) -> Option<usize> {
    let wanted = bare_words(&[quote.to_string()]);
    if wanted.is_empty() {
        return Some(0);
    }
    (1..=shown.len())
        .rev()
        .find(|n| bare_words(&shown[..*n]) == wanted)
        // Ending inside an entry of several words: that entry goes whole, as in [`quoted_tail`].
        .or_else(|| {
            (1..=shown.len()).find(|n| {
                let run = bare_words(&shown[..*n]);
                run.len() > wanted.len() && run.starts_with(&wanted)
            })
        })
}

/// The refusal sentence inside a tool reply, if the reply is one.
fn tool_error(reply: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(reply).ok()?;
    value.get("error")?.as_str().map(str::to_string)
}

/// The line for a join asked once more because its answer went against the person's rules ([`Outcome::LookAgain`]).
pub fn look_again_line(k: usize, reason: &str) -> String {
    format!(">>> text edit: join {k}: asking once more -- {reason}")
}

/// The line for a second look that picked none of the ways offered: the first of them stands.
pub fn unpicked_line(k: usize) -> String {
    format!("!!! text edit: join {k}: the second answer picked none of the ways offered -- the first stands")
}

/// S3: the refusal line, exactly as §F1.10 words it — the join numbered, the reason, and the tail
/// that says whether this join gets asked again.
pub fn refusal_line(k: usize, reason: &str, tail: &str) -> String {
    format!("!!! text edit: join {k}: {reason} -- {tail}")
}

/// The session's lanes for F1.11's edge placement, from the project's stored source paths: the word list's `source`
/// is a bare recording name, never a path (first rewrite: it was stat-ed as one, found nothing, and no join edge was
/// ever placed by the sound).
pub fn project_lanes(tree: &Tree, project: &crate::project::Project) -> Vec<crate::edges::Lane> {
    let stored: Vec<String> = project
        .sources
        .iter()
        .map(|source| source.path.clone())
        .collect();
    crate::hand_edit::session_lanes(tree, &stored)
}

/// S5: the dropped runs as marks, their edges placed by the sound.
pub fn marks_for<'a>(
    times: &[(f64, f64)],
    kept: &[bool],
    words: &[AlignedWord],
    edge_of: impl FnMut(f64) -> Option<&'a edges::Edges>,
    spoken: &[(f64, f64)],
) -> (Vec<Retake>, Vec<String>) {
    let raw = hand_edit::marks_from(times, kept);
    edges::place_edges(raw, words, edge_of, spoken)
}

/// S5: the whole-take flag. When the words one join takes out are EVERY word of a recording, the
/// mark names that recording and the person is told rather than the join being refused.
pub fn whole_takes(words: &[Word], dropped: &[bool]) -> Vec<(String, f64, f64)> {
    let mut out: Vec<(String, f64, f64)> = Vec::new();
    for source in distinct_sources(words) {
        let mine: Vec<usize> = words
            .iter()
            .enumerate()
            .filter(|(_, word)| word.source == source)
            .map(|(index, _)| index)
            .collect();
        if mine.is_empty() {
            continue;
        }
        // Every word of the recording gone — and gone BY THIS PASS, not folded away by an earlier
        // one. A recording whose words were already absent before the joins ran is not something a
        // join took out, and flagging it would blame the wrong step.
        if !mine
            .iter()
            .all(|index| dropped.get(*index).copied().unwrap_or(false))
        {
            continue;
        }
        let start = words[mine[0]].start;
        let end = words[*mine.last().expect("non-empty above")].end;
        out.push((source, start, end));
    }
    out
}

/// The recordings a word list touches, in the order they appear, each named once.
fn distinct_sources(words: &[Word]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in words {
        if !out.contains(&word.source) {
            out.push(word.source.clone());
        }
    }
    out
}

/// S5: the whole-take sentence, as §F1.10 words it.
pub fn whole_take_log(base: &str, start: f64, end: f64) -> String {
    format!(
        ">>> text edit: all of {base} goes ({start}-{end}) -- marked yellow on Cut, worth a look",
        start = crate::retakes::m_ss(start),
        end = crate::retakes::m_ss(end),
    )
}

/// S6: write `final.txt` and `retakes.tsv` in ONE step.
pub fn write_pair(
    tree: &Tree,
    sources: &[String],
    words: &[String],
    kept: &[bool],
    whole_bases: &[String],
    marks: &[Retake],
) -> Result<(), String> {
    // Survivors grouped by the recording they came off, in order. A run is one stretch of the film
    // that plays straight through, so its words need no markers inside them.
    let mut runs: Vec<(String, Vec<String>)> = Vec::new();
    for (index, word) in words.iter().enumerate() {
        if !kept.get(index).copied().unwrap_or(true) {
            continue;
        }
        let source = sources.get(index).cloned().unwrap_or_default();
        match runs.last_mut() {
            Some((last, run)) if *last == source => run.push(word.clone()),
            _ => runs.push((source, vec![word.clone()])),
        }
    }
    // One marker per join, counting what went between the survivors on either side of it.
    let counts = join_counts_for(sources, kept);
    // A space either side of the marker: `read_final` recognises a marker only at the start of a
    // token run, so gluing it onto the word before it ("two|cut") makes the reader see a word and
    // not a splice.
    let mut text = String::new();
    for (step, (_, run)) in runs.iter().enumerate() {
        if step > 0 {
            let gone = counts.get(step - 1).copied().unwrap_or(0);
            let whole = whole_bases
                .iter()
                .any(|base| *base == joined_recording(sources, kept, step));
            text.push(' ');
            text.push_str(&textfmt::cut_marker(gone, whole));
            text.push(' ');
        }
        text.push_str(&textfmt::write_final(run, &[]));
    }
    // Nothing was ever heard: no text and no marks, rather than two empty files (§3). A pass that cut every
    // word it had is an answer, and its marks are written below like any other.
    if words.is_empty() {
        crate::textfmt::write_rows_or_none(&tree.final_txt(), "")?;
        return crate::textfmt::write_rows_or_none(&tree.retakes_tsv(), "");
    }
    hand_edit::write_final(tree, &text)?;
    hand_edit::write_marks(tree, marks)
}

/// Which recording begins at the `step`-th join. Walks the source list to the `step`-th change and
/// returns the source on the far side of it; empty when there is no such change.
fn joined_recording(sources: &[String], _kept: &[bool], step: usize) -> String {
    let mut changes = 0usize;
    for index in 1..sources.len() {
        if sources[index] != sources[index - 1] {
            changes += 1;
            if changes == step {
                return sources[index].clone();
            }
        }
    }
    String::new()
}

/// S6: the `|cut N|` counts, one per transition where the RECORDING changes.
pub fn join_counts_for(sources: &[String], kept: &[bool]) -> Vec<usize> {
    let mut counts = Vec::new();
    let mut pending = 0usize;
    for index in 1..sources.len() {
        if sources[index] != sources[index - 1] {
            // The join between the previous recording and this one: everything dropped since the
            // last marker went AT this seam.
            counts.push(pending);
            pending = 0;
        } else if !kept.get(index).copied().unwrap_or(true) {
            pending += 1;
        }
    }
    counts
}

/// S6: the completion line, exactly as §F1.10 words it.
pub fn written_log(removed: usize, total: usize, stretches: usize) -> String {
    format!(">>> text edit: {removed} of {total} words removed in {stretches} stretch(es)")
}

/// The one call the ▶ handler makes for the joins pass.
pub fn press_joins(
    tree: &Tree,
    project: &Project,
    pass: MarkingPass,
    reached: &mut dyn FnMut(f64, &str),
    say: &mut dyn FnMut(&str),
) -> Vec<String> {
    if pass != MarkingPass::Joins {
        return Vec::new();
    }
    // The words come off F1.13's saved session list where one exists, so a join is shown the
    // spellings and the aligned times every other pass works from; `session_words` is the raw
    // fallback for a session that never built the list.
    let (words, times) = session_words_with_list(tree, project);
    let sources: Vec<String> = words.iter().map(|word| word.source.clone()).collect();
    if too_few(&words) {
        // S1: nothing to repair, and both files still owed.
        if let Err(error) = write_pair(tree, &[], &[], &[], &[], &[]) {
            {
                let line = format!("!!! text edit: could not write the text files -- {error}");
                say(&line);
                return vec![line];
            }
        }
        {
            let line = too_few_log(words.len());
            say(&line);
            return vec![line];
        }
    }
    let seams = seams(&words);
    if seams.is_empty() {
        // S2: one recording. Still owe the files: the text is the whole session and there are no
        // marks, which is a real answer and not the same as having skipped.
        let written: Vec<String> = words.iter().map(|word| word.written.clone()).collect();
        let kept: Vec<bool> = vec![true; written.len()];
        if let Err(error) = write_pair(tree, &sources, &written, &kept, &[], &[]) {
            {
                let line = format!("!!! text edit: could not write the text files -- {error}");
                say(&line);
                return vec![line];
            }
        }
        {
            let line = no_seam_log();
            say(&line);
            return vec![line];
        }
    }
    // Seams exist; the answers come from the textedit model, asked here over the wire. The brief
    // line goes first so the person sees the pass start, then each seam's own line: applied, kept,
    // or refused with its reason.
    let brief = brief_log(&words, seams.len());
    say(&brief);
    let pass = crate::join_ask::run_seams_saying(tree, project, &words, &times, reached, say);
    let mut lines = vec![brief];
    let spoke = !pass.logs.is_empty();
    lines.extend(pass.logs);
    if !spoke {
        // Nothing was applied and nothing was refused — every seam had no words left to ask about.
        // S6's own line says that, so the pass does not end on a silence that reads "not run".
        let none = written_log(0, words.len(), 0);
        say(&none);
        lines.push(none);
    }
    lines
}

/// Reads the session's joinable words out of F1.13's saved list — the SAME list the retakes pass
/// marks against — falling back to [`session_words`] when it has not been built yet.
fn session_words_with_list(tree: &Tree, project: &Project) -> (Vec<Word>, Vec<(f64, f64)>) {
    if let Ok(Some(list)) = crate::word_list::load(tree) {
        let words = list.to_vec();
        // A session whose every word is joinable gets its own list; one with a narrator mic gets it
        // stripped out through the S1 rule rather than by hand.
        let joinable = match narrator_of(project) {
            Some(mic) => joinable_words(&words, Some(mic.as_str()), &[]),
            None => words,
        };
        if !joinable.is_empty() {
            let times = joinable.iter().map(|word| (word.start, word.end)).collect();
            return (joinable, times);
        }
    }
    session_words(tree, project)
}

/// The narrator mic's source name, if this project has one: its words are heard and not played, so
/// no seam into them is a seam in the film (S1). Owned rather than borrowed, so the caller can
/// hand it to [`joinable_words`] without tying a lifetime to the project.
fn narrator_of(project: &Project) -> Option<String> {
    project
        .sources
        .iter()
        .find(|source| crate::sources::is_narrator_mic(source))
        .map(lane_of)
}

/// S2/S3 as a log line: the size of the job, in the units the pass counts in.
fn brief_log(words: &[Word], seam_count: usize) -> String {
    format!(
        ">>> text edit: briefing on {} joinable words, {seam_count} seam(s) of {SEAM_REACH_WORDS} \
         words each side",
        words.len()
    )
}

/// The session's joinable words, read off disk: every word the aligner heard, on the session clock,
/// the narrator mic left out.
fn session_words(tree: &Tree, project: &Project) -> (Vec<Word>, Vec<(f64, f64)>) {
    let hz = crate::transcribe::SAMPLE_RATE as f64;
    let mut words: Vec<Word> = Vec::new();
    let mut times: Vec<(f64, f64)> = Vec::new();
    // Where each recording starts on the session clock: the marks are session seconds, as the word list's are.
    let placed = crate::fix_session::placed_sources(project);
    // On the session clock, as the session word list is: BEFORE has to be the earlier recording.
    for source in crate::fix_session::in_clock_order(project) {
        if crate::sources::is_narrator_mic(source) {
            // The narrator mic is heard and not played: no seam into it is a seam in the film.
            continue;
        }
        let lane = lane_of(source);
        let off = placed
            .iter()
            .find(|placed| placed.base == lane)
            .map_or(0.0, |placed| placed.start);
        let Ok(Some(doc)) = crate::requests::read_words(tree, &lane) else {
            continue;
        };
        for word in doc.words {
            if word.word.trim().is_empty() {
                continue;
            }
            let start = off + word.start_sample as f64 / hz;
            let end = off + word.end_sample as f64 / hz;
            words.push(Word {
                source: lane.clone(),
                match_word: word_list::bare(&word.word),
                written: word.word.clone(),
                start,
                end,
                stray: false,
                dropped: false,
            });
            times.push((start, end));
        }
    }
    (words, times)
}

/// The numbers this module's rules count with, exposed so a test can assert the parameter ids rather
/// than retyping them: `P.machine.seamReachWords`, `P.machine.seamSnapWords`, `P.machine.seamMaxWords`,
/// `P.machine.seamCeil`, `P.machine.seamRetries`, and the dedupe reach `P.eng.joinReachWords`.
pub fn bounds() -> (usize, usize, usize, f64, u32, usize) {
    (
        SEAM_REACH_WORDS,
        SEAM_SNAP_WORDS,
        SEAM_MAX_WORDS,
        SEAM_CEIL,
        seam_retries::SEAM_RETRIES,
        JOIN_REACH_WORDS,
    )
}
