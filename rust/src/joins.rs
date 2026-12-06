//! F1.10 Repair the joins (`spec/04-prepare.md`): the seam where one recording stopped and the next started, and
//! the stumble either side of it.

use crate::edges::{self, AlignedWord};
use crate::fix_session::lane_of;
use crate::hand_edit;
use crate::layout::Tree;
use crate::project::{MarkingPass, Project};
use crate::prompt_assembly;
use crate::prompts;
use crate::textfmt::{self, Retake};
use crate::tools::textedit::{Join, Side, SEAM_REACH_WORDS};
use crate::word_list::{self, Word};

/// §09 §2: the step name, not the prompt key; on the run's `…-describe.html` page, as §F1.10 says.
pub const STEP: &str = "text edit";

/// Also names the pass's folder under `cache/llm/`.
pub const KEY: &str = "textedit";

/// Under this there is no seam worth asking about; S1 states the count, as F1.9 does.
pub const MIN_WORDS: usize = 4;

pub fn joinable_words(words: &[Word], narrator: Option<&str>, dropped: &[bool]) -> Vec<Word> {
    words
        .iter()
        .enumerate()
        .filter(|(_, word)| Some(word.source.as_str()) != narrator)
        .filter(|(index, _)| dropped.get(*index).map(|gone| !*gone).unwrap_or(true))
        .map(|(_, word)| word.clone())
        .collect()
}

pub fn too_few(words: &[Word]) -> bool {
    words.len() < MIN_WORDS
}

pub fn too_few_log(words: usize) -> String {
    format!(">>> text edit: nothing to repair -- {words} joinable words, fewer than {MIN_WORDS}")
}

pub fn seams(words: &[Word]) -> Vec<usize> {
    let mut out = Vec::new();
    for index in 1..words.len() {
        if words[index].source != words[index - 1].source {
            out.push(index);
        }
    }
    out
}

/// Said rather than silent: silence reads as "not run".
pub fn no_seam_log() -> String {
    ">>> text edit: one recording, no seam to repair -- every word stands".to_string()
}

/// Either side of [`CUT`] in the close-up.
pub const CLOSE_WORDS: usize = 15;

/// BEFORE's last words the ask prints; the wide view carries the rest, and a quote is matched against all of it.
pub const BEFORE_WORDS: usize = 25;

pub const CUT: &str = "[CUT]";

/// P.machine.seamReachBackWords: how far BEFORE looks for an earlier take's start; where one is that close, BEFORE shows this many words with it
/// marked, and [`REACH_NOTE`] is asked (13-news 04:15: the restart two takes back, 8 of 8 asks; in the system
/// prompt the same rule found restarts that were not there, 11-cloud 59:35 and 12-admin 54:09).
pub const BEFORE_REACH_WORDS: usize = 40;

pub const REACH_NOTE: &str = "BEFORE runs back past [another take starts] into the take before. Find where AFTER starts again: look back from [CUT] for AFTER's first words, or nearly them (a plural, a number spelled differently, a word swapped) -- in the interrupted take, and when not there, past [another take starts] in the take before. Where AFTER starts again from there, remove from there through [CUT], all of it, even what AFTER does not say again: the speaker went back to there, and everything said since was given up. drop_before then holds more than one take: copy it without [another take starts].";

/// Marks another join in the wide view, so the model does not take it for its own.
pub const OTHER_TAKE: &str = "[another take starts]";

/// S3: verbatim as §F1.10 spells it; `refused` is why the previous answer was refused.
pub fn request(
    context: &str,
    k: usize,
    n: usize,
    wide: &str,
    before: &[String],
    after: &[String],
    refused: Option<&str>,
) -> String {
    // Only words that were said are shown and counted: an empty entry took a place in BEFORE's 25 as blank space.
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
    // BEFORE reaching back past an earlier take's start shows it, and asks for a restart from the take before.
    let reaching = before_shown(wide, BEFORE_REACH_WORDS);
    let (shown_before, reach_note) = if reaching.contains(OTHER_TAKE) {
        (reaching, format!("{REACH_NOTE}\n\n"))
    } else {
        (before[before.len().saturating_sub(BEFORE_WORDS)..].join(" "), String::new())
    };
    let mut material = format!(
        "JOIN {k} of {n}.\n\nWIDE VIEW (this join is at {CUT}; every {OTHER_TAKE} is another join, not yours):\n{wide}\n\n\
         CLOSE TO THE CUT:\n{close}\n\n\
         BEFORE (the end of the take that was interrupted):\n...{shown_before}\n\n\
         AFTER (the whole take that follows, up to where the next one starts):\n{}\n\n\
         {reach_note}\
         Answer {{\"drop_before\":\"...\",\"drop_after\":\"...\"}} and nothing else: the last words of BEFORE and the \
         first words of AFTER that go, copied exactly, or empty.",
        after.join(" "),
    );
    if let Some(reason) = refused {
        material.push_str(&format!(
            "\n\nYour previous answer at this join was refused: {reason}. Answer again."
        ));
    }
    prompt_assembly::user_message(context, KEY, &material)
}

/// The wide view's last `count` words before [`CUT`], with its [`OTHER_TAKE`] marks (none leading).
fn before_shown(wide: &str, count: usize) -> String {
    let left = wide.split(CUT).next().unwrap_or_default();
    let mut items: Vec<&str> = Vec::new();
    for (at, part) in left.split(OTHER_TAKE).enumerate() {
        if at > 0 {
            items.push(OTHER_TAKE);
        }
        items.extend(part.split_whitespace());
    }
    let mut shown: Vec<&str> = Vec::new();
    let mut words = 0usize;
    for item in items.into_iter().rev() {
        if words == count {
            break;
        }
        words += usize::from(item != OTHER_TAKE);
        shown.push(item);
    }
    while shown.last() == Some(&OTHER_TAKE) {
        shown.pop();
    }
    shown.reverse();
    shown.join(" ")
}

/// Up to `reach` standing words either side, [`CUT`] at `seam` and [`OTHER_TAKE`] at every other seam.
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

/// `P.machine.joinTemperature`: 0, as the transcript fixer, under the 1.0 of other thinking jobs: a join has one right
/// answer, and at 0.6 the same join still came back differently from run to run.
pub const JOIN_TEMPERATURE: f64 = 0.0;

pub fn thinking_on() -> bool {
    prompts::thinking(KEY)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// `leave`: BEFORE's last words standing after the stretch taken from it; 0 when it runs up to [CUT].
    Applied {
        before: usize,
        after: usize,
        leave: usize,
    },
    /// `keep_join`, a whole answer: a speaker who stopped to change a slide did not stumble.
    Kept,
    Refused(String),
    /// Against the person's rules where only a reading can tell: the model picks one of `choices` once more and its
    /// pick stands ([`SECOND_LOOK`]); `choices[0]` stands when no pick comes.
    LookAgain {
        reason: String,
        choices: Vec<Choice>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub outcome: Outcome,
    /// As the model is shown it and would copy it.
    pub reply: String,
}

impl Outcome {
    /// Caching a refusal would make a join answerable tomorrow a permanent nothing, served back to the retry.
    pub fn usable(&self) -> bool {
        !matches!(self, Outcome::Refused(_) | Outcome::LookAgain { .. })
    }
}

/// Marks an answer given with the reason in hand: it stands, and a later run reading it does not ask again.
pub const SECOND_LOOK: &str = "second_look";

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

/// S3: the words the answer removes and what that comes to (§02 §3.5).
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
    // BEFORE's last words, or, only where AFTER opens with those words again, a stretch from inside BEFORE.
    let quote_before = quote_before.replace(OTHER_TAKE, " ");
    let (drop_before, leave) = match quoted_tail(&quote_before, shown_before) {
        Some(count) => (count, 0),
        // Said again inside BEFORE: from there through [CUT], never the middle alone, which would leave what followed
        // the first saying in front of the second (11-cloud 31:23, "Der Begriff stammt von Mike Cohn. Oben wenig").
        None => match said_again_inside(&quote_before, shown_before, shown_after) {
            Some((stretch, leave)) => (stretch + leave, 0),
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
    // Where AFTER's first words were already said in BEFORE, the removal starts exactly there; one word in front of
    // the restart is asked about instead ([`one_word_before_restart`]).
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
    // "BEFORE gives way first": words said at both BEFORE's kept end and AFTER's taken end go from BEFORE.
    let (drop_before, drop_after) = match (leave == 0)
        .then(|| later_take_keeps_repeat(shown_before, drop_before, shown_after, drop_after))
        .flatten()
    {
        Some(moved) if fits(join, moved) => moved,
        _ => (drop_before, drop_after),
    };
    // Words AFTER gives up said inside BEFORE: whether only they go or all up to [CUT] is a reading, so it is asked.
    // AFTER's taken words said already inside what BEFORE keeps (11-cloud 33:51, the Mock sentence said twice).
    let earlier_saying = (!second_look && drop_after > 0 && leave == 0)
        .then(|| {
            said_inside_before(
                &shown_before[..shown_before.len() - drop_before],
                &shown_after[..drop_after],
            )
        })
        .flatten();
    if drop_before == 0 && drop_after == 0 {
        // Nothing removed: the two takes belong together as they stand, a whole answer.
        join.keep_join();
        return Outcome::Kept;
    }
    // The tool's ceilings speak; a refusal carries the tool's own sentence, which the log and the retry want.
    let trial = join.clone();
    // AFTER's first: BEFORE's ceiling looks at AFTER as the join leaves it.
    for (side, count) in [(Side::After, drop_after), (Side::Before, drop_before)] {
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
    // The person's cut every time (11-scaling 51:41, 11-cloud 31:23 and 33:51): from the earlier saying through [CUT],
    // AFTER whole; asked, the model picked that and the words said twice alone about as often.
    if let Some((start, _)) = earlier_saying {
        // One word in front of the earlier saying that opens its sentence ("Und ein Mock") goes with it.
        let opens = |at: usize| at == 0 || crate::suggest::ends_sentence(&shown_before[at - 1]);
        let start = if start > 0 && !opens(start) && opens(start - 1) {
            start - 1
        } else {
            start
        };
        let through = (shown_before.len() - start, 0);
        if fits(&trial, through) {
            let mut moved = trial.clone();
            moved.drop_words(Side::Before, through.0);
            *join = moved;
            return Outcome::Applied {
                before: through.0,
                after: 0,
                leave: 0,
            };
        }
    }
    if let Some((word, restart, entries)) = lone_word {
        let head = lone_word_head(&word, &restart);
        // Kept first: "if the sentence reads well, keep it"; only where nothing above moved the removal.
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
    // Both sayings removed: right where AFTER gives its own up too (11-cloud 107:36 "ein Incident ist kein" / "ein
    // Incident ist nicht ein Entscheidend ist"), the point lost where AFTER finishes it (09-account 13:11, 10-htlc
    // 48:07); which is a reading, so asked, the answer as given first.
    let gone = &shown_before[shown_before.len() - drop_before..];
    let (taken, rest) = shown_after.split_at(drop_after.min(shown_after.len()));
    if leave == 0 && !second_look && both_sayings_gone(gone, taken, rest) {
        if let Some(asked) = offer(
            vec![(drop_before, drop_after, 0), (drop_before, 0, 0)],
            both_sayings_head(&gone.join(" "), &taken.join(" ")),
        ) {
            return asked;
        }
    }
    applied
}

pub fn both_sayings_head(gone: &str, taken: &str) -> String {
    format!(
        "it removed \"{gone}\" from BEFORE and \"{taken}\" from AFTER, the same words said twice, so neither saying \
         stays; AFTER's stays where AFTER finishes it."
    )
}

/// What goes from BEFORE and from AFTER opens with the same [`RESTART_MATCH_WORDS`] words, and AFTER does not say them
/// again within [`FRAGMENT_WORDS`] after its removal ("Ist die erste Eigenschaft entscheidend? Ist die erste
/// Eigenschaft entscheidend: Nur wer …", 10-htlc 28:14).
fn both_sayings_gone(gone: &[String], taken: &[String], rest: &[String]) -> bool {
    let (gone, taken, rest) = (bare_words(gone), bare_words(taken), bare_words(rest));
    let opens = |words: &[String]| {
        taken.len() >= RESTART_MATCH_WORDS
            && words.len() >= RESTART_MATCH_WORDS
            && words
                .iter()
                .zip(&taken)
                .take(RESTART_MATCH_WORDS)
                .all(|(a, b)| crate::prepare_decisions::same_word(a, b))
    };
    opens(&gone) && !(0..rest.len().min(FRAGMENT_WORDS)).any(|at| opens(&rest[at..]))
}

fn quoted_answer(drop_before: &str, drop_after: &str) -> String {
    let quote = |text: &str| serde_json::to_string(text).unwrap_or_default();
    format!(
        "{{\"drop_before\":{},\"drop_after\":{}}}",
        quote(drop_before),
        quote(drop_after)
    )
}

/// The rule, then each way as its answer and as it would read.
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

/// A few words before the stretch that goes, what stands of BEFORE, and AFTER's first words after its removal.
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

pub fn lone_word_head(word: &str, restart: &str) -> String {
    format!(
        "it removed \"{word}\" in front of \"{restart}\", where AFTER starts again; AFTER does not say \"{word}\", so it \
         was said once and stays if the joined sentence reads well with it."
    )
}

/// `P.eng.joinFragmentWords`: a take of at most this many words between two joins is a fragment: a start given up, restarted in the next take.
pub const FRAGMENT_WORDS: usize = 12;

/// Where AFTER stops for the join at `seams[index]`: where the next take starts, or, when the take after this join is
/// a fragment, where the take after that one starts. Only there is the restart to be seen: shown the fragment alone,
/// the join took all of it (11-cloud 102:36, "Und so ein Neustart" of "Und so ein Neustart hat dann zu mehr
/// Problemen verursacht" before "hat dann zu mehr Problemen geführt").
pub fn after_until(words: &[Word], seams: &[usize], index: usize) -> usize {
    let end = |at: usize| seams.get(at).copied().unwrap_or(words.len());
    let fragment = index + 1 < seams.len()
        && words[seams[index]..end(index + 1)]
            .iter()
            .filter(|word| !word.written.trim().is_empty())
            .count()
            <= FRAGMENT_WORDS;
    if fragment {
        end(index + 2)
    } else {
        end(index + 1)
    }
}

/// A word the fix took out of the text ([`Word::dropped`]) beside a stretch this pass removes goes with it: no model
/// saw it, and it is still in the sound (11-cloud 89:59, "…passenden Trace. und" before the dropped "Der Trace").
pub fn drop_beside_removed(words: &[Word], kept: &mut [bool]) {
    let gone: Vec<usize> = (0..kept.len()).filter(|&i| !kept[i]).collect();
    for start in gone {
        for step in [-1i64, 1] {
            let mut at = start as i64 + step;
            while at >= 0
                && (at as usize) < kept.len()
                && kept[at as usize]
                && words[at as usize].dropped
                && words[at as usize].source == words[start].source
            {
                kept[at as usize] = false;
                at += step;
            }
        }
    }
}

/// The fix's removed words ([`Word::dropped`]) at each recording's end, by index; not in the text, so not in the cut.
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

/// Words AFTER's start must share with a place in the removed stretch for the speaker to have started again there.
pub const RESTART_MATCH_WORDS: usize = 3;

/// Entries at the front of the stretch removed from BEFORE that were said once and stay: those before where AFTER's
/// first words were already said ([`restart_point`]); 0 when there is no such place.
pub fn said_once_before_restart(dropped: &[String], after: &[String]) -> usize {
    restart_point(dropped, after)
        // One word before the restart is a filler or the given-up version's first word; whether it reads well is asked.
        .filter(|at| bare_words(&dropped[..*at]).len() >= SAID_ONCE_MIN_WORDS)
        .unwrap_or(0)
}

/// When exactly one word stands in front of the restart: whether it was said once and stays is a reading, so asked.
pub fn one_word_before_restart(
    dropped: &[String],
    after: &[String],
) -> Option<(String, String, usize)> {
    let at = restart_point(dropped, after)?;
    let front = bare_words(&dropped[..at]);
    (front.len() == 1).then(|| (dropped[..at].join(" "), dropped[at..].join(" "), at))
}

/// A removal from BEFORE that opens where AFTER starts again, word for word or in other words ([`reworded_restart`]), is
/// a take given up whole however long it is: AFTER says it again shorter (09-account 9:26, 45 words, "zum Beispiel eine
/// App für ihre Benutzer, welche …" before "zum Beispiel eine App an ihre Benutzer, welche …"; 11-cloud 54:24, 57).
pub fn opens_where_after_starts_again(removed: &[String], after: &[String]) -> bool {
    let again: Vec<String> = bare_words(after)
        .into_iter()
        .take(RESTART_MATCH_WORDS)
        .collect();
    again.len() == RESTART_MATCH_WORDS
        && (bare_words(removed).starts_with(&again) || reworded_restart(removed, &again) == Some(0))
}

/// Word for word, or in other words ([`reworded_restart`]); `None` when AFTER is shorter than the match or absent.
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

pub const RESTART_REACH_WORDS: usize = 8;

/// The first entry opening with AFTER's first word, followed within [`RESTART_REACH_WORDS`] by one of its next two;
/// asked only when there is no verbatim restart.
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

/// Counted, not judged by meaning, so the rule holds in every language.
pub const SAID_ONCE_MIN_WORDS: usize = 2;

/// One shared word ("und", "the") is how two sentences meet as often as how a speaker starts again.
pub const REPEAT_MIN_WORDS: usize = 2;

/// AFTER's taken words ending with words BEFORE's kept end also ends with were said twice: the counts keeping the
/// later saying, `(from BEFORE, from AFTER)`; `None` without a repeat of [`REPEAT_MIN_WORDS`] on whole entries.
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
    // Loosely, as the dedupe compares (`prepare_decisions::same_word`): one saying may be the fixer's spelling.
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

pub const SAID_TWICE_MIN_WORDS: usize = 3;

/// The same first word and at most one other word changed, added or left out: two sayings transcribed apart
/// ("des"/"der"), or said again with a word more ("was passiert ist" / "was genau passiert ist", 11-cloud 95:53).
fn says_again(words: &[String], other: &[String]) -> bool {
    use crate::prepare_decisions::same_word;
    if words.len() < SAID_TWICE_MIN_WORDS || other.is_empty() || !same_word(&words[0], &other[0]) {
        return false;
    }
    let (long, short) = if words.len() >= other.len() { (words, other) } else { (other, words) };
    match long.len() - short.len() {
        0 => long.iter().zip(short).filter(|(a, b)| !same_word(a, b)).count() <= 1,
        1 => (1..long.len()).any(|skip| {
            long[..skip].iter().chain(&long[skip + 1..]).zip(short).all(|(a, b)| same_word(a, b))
        }),
        _ => false,
    }
}

/// A `drop_before` quote from inside BEFORE, taken only when AFTER opens with those words again: `(stretch, leave)`.
/// Anything else out of BEFORE's middle stays refused, or it would leave "Das ist und wurde".
pub fn said_again_inside(
    quote: &str,
    shown: &[String],
    after: &[String],
) -> Option<(usize, usize)> {
    let wanted = bare_words(&[quote.to_string()]);
    let opening = bare_words(after);
    let opens_again = (wanted.len().saturating_sub(1)..=wanted.len() + 1)
        .filter(|n| *n <= opening.len())
        .any(|n| says_again(&wanted, &opening[..n]));
    if !opens_again {
        return None;
    }
    (1..shown.len()).find_map(|leave| {
        let end = shown.len() - leave;
        (1..=end)
            .find(|n| bare_words(&shown[end - n..end]) == wanted)
            .map(|n| (n, leave))
    })
}

/// `(start, end)` within the last [`BEFORE_WORDS`], nearest [CUT]; at the very end it is [`later_take_keeps_repeat`]'s.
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

/// Asked of a copy, so a refusal leaves the join untouched.
fn fits(join: &Join, (before, after): (usize, usize)) -> bool {
    let mut trial = join.clone();
    [(Side::After, after), (Side::Before, before)]
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .all(|(side, count)| tool_error(&trial.drop_words(side, count)).is_none())
}

/// The object is taken from the first `{` to the last `}`; one with neither field is no answer.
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

fn bare_words<'a>(texts: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    texts
        .into_iter()
        .flat_map(|text| text.split_whitespace())
        .map(word_list::bare)
        .filter(|word| !word.is_empty())
        .collect()
}

/// The fewest that match: a fold's empty followers belong to the fold, not to the quote's first word.
fn quoted_tail(quote: &str, shown: &[String]) -> Option<usize> {
    let wanted = bare_words(&[quote.to_string()]);
    if wanted.is_empty() {
        return Some(0);
    }
    (1..=shown.len())
        .find(|n| bare_words(&shown[shown.len() - n..]) == wanted)
        // A quote starting inside an entry of several words takes the entry whole: it is timed as one.
        .or_else(|| {
            (1..=shown.len()).find(|n| {
                let run = bare_words(&shown[shown.len() - n..]);
                run.len() > wanted.len() && run.ends_with(&wanted)
            })
        })
}

/// The most that match, so a folded word's empty followers go with it.
fn quoted_head(quote: &str, shown: &[String]) -> Option<usize> {
    let wanted = bare_words(&[quote.to_string()]);
    if wanted.is_empty() {
        return Some(0);
    }
    (1..=shown.len())
        .rev()
        .find(|n| bare_words(&shown[..*n]) == wanted)
        .or_else(|| {
            (1..=shown.len()).find(|n| {
                let run = bare_words(&shown[..*n]);
                run.len() > wanted.len() && run.starts_with(&wanted)
            })
        })
}

fn tool_error(reply: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(reply).ok()?;
    value.get("error")?.as_str().map(str::to_string)
}

pub fn look_again_line(k: usize, reason: &str) -> String {
    format!(">>> text edit: join {k}: asking once more -- {reason}")
}

pub fn unpicked_line(k: usize) -> String {
    format!("!!! text edit: join {k}: the second answer picked none of the ways offered -- the first stands")
}

pub fn refusal_line(k: usize, reason: &str, tail: &str) -> String {
    format!("!!! text edit: join {k}: {reason} -- {tail}")
}

/// From the project's stored paths: the word list's `source` is a bare recording name, never a path.
pub fn project_lanes(tree: &Tree, project: &crate::project::Project) -> Vec<crate::edges::Lane> {
    crate::hand_edit::session_lanes(tree, &project.talk_paths())
}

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

/// S5: a join that takes every word of a recording names it, and the person is told, rather than refused.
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
        // Gone by this pass, not before it: flagging an already absent recording would blame the wrong step.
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

fn distinct_sources(words: &[Word]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in words {
        if !out.contains(&word.source) {
            out.push(word.source.clone());
        }
    }
    out
}

pub fn whole_take_log(base: &str, start: f64, end: f64) -> String {
    format!(
        ">>> text edit: all of {base} goes ({start}-{end}) -- marked yellow on Cut, worth a look",
        start = crate::retakes::m_ss(start),
        end = crate::retakes::m_ss(end),
    )
}

/// S6: `final.txt` and `retakes.tsv` in one step.
pub fn write_pair(
    tree: &Tree,
    sources: &[String],
    words: &[String],
    kept: &[bool],
    whole_bases: &[String],
    marks: &[Retake],
) -> Result<(), String> {
    // A run plays straight through, so its words need no markers inside.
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
    let counts = join_counts_for(sources, kept);
    // A space either side: `read_final` sees a marker only at a token's start, so "two|cut" would read as a word.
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
    // Nothing heard: no text and no marks, not two empty files (§3); cutting every word is an answer and is written.
    if words.is_empty() {
        crate::textfmt::write_rows_or_none(&tree.final_txt(), "")?;
        return crate::textfmt::write_rows_or_none(&tree.retakes_tsv(), "");
    }
    hand_edit::write_final(tree, &text)?;
    hand_edit::write_marks(tree, marks)
}

/// The source on the far side of the `step`-th change; empty when there is none.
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

/// S6: one `|cut N|` count per change of recording.
pub fn join_counts_for(sources: &[String], kept: &[bool]) -> Vec<usize> {
    let mut counts = Vec::new();
    let mut pending = 0usize;
    for index in 1..sources.len() {
        if sources[index] != sources[index - 1] {
            // Everything dropped since the last marker went at this seam.
            counts.push(pending);
            pending = 0;
        } else if !kept.get(index).copied().unwrap_or(true) {
            pending += 1;
        }
    }
    counts
}

pub fn written_log(removed: usize, total: usize, stretches: usize) -> String {
    format!(">>> text edit: {removed} of {total} words removed in {stretches} stretch(es)")
}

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
    // Off F1.13's saved session list where one exists, so a join sees the spellings and times every pass uses.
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
        // S2: one recording; the files are still owed: no marks is a real answer, not a skip.
        let written = word_list::written(&words);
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
    // The brief line first so the person sees the pass start, then each seam's own line.
    let brief = brief_log(&words, seams.len());
    say(&brief);
    let pass = crate::join_ask::run_seams_saying(tree, project, &words, &times, reached, say);
    let mut lines = vec![brief];
    let spoke = !pass.logs.is_empty();
    lines.extend(pass.logs);
    if !spoke {
        // Every seam had nothing left to ask about: S6's line says so, rather than a silence that reads "not run".
        let none = written_log(0, words.len(), 0);
        say(&none);
        lines.push(none);
    }
    lines
}

/// F1.13's saved list, the one the retakes pass marks against, else [`session_words`].
fn session_words_with_list(tree: &Tree, project: &Project) -> (Vec<Word>, Vec<(f64, f64)>) {
    if let Ok(Some(list)) = crate::word_list::load(tree) {
        let words = list.to_vec();
        // A narrator mic is stripped through the S1 rule.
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

/// Its words are heard, not played, so no seam into them is a seam in the film (S1).
fn narrator_of(project: &Project) -> Option<String> {
    project
        .sources
        .iter()
        .find(|source| crate::sources::is_narrator_mic(source))
        .map(lane_of)
}

fn brief_log(words: &[Word], seam_count: usize) -> String {
    format!(
        ">>> text edit: briefing on {} joinable words, {seam_count} seam(s) of {SEAM_REACH_WORDS} \
         words each side",
        words.len()
    )
}

fn session_words(tree: &Tree, project: &Project) -> (Vec<Word>, Vec<(f64, f64)>) {
    let hz = crate::transcribe::SAMPLE_RATE as f64;
    let mut words: Vec<Word> = Vec::new();
    let mut times: Vec<(f64, f64)> = Vec::new();
    // Marks are session seconds, as the word list's are.
    let placed = crate::fix_session::placed_sources(project);
    // BEFORE has to be the earlier recording.
    for source in crate::fix_session::in_clock_order(project) {
        if crate::sources::is_narrator_mic(source) {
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
