//! Plan: what a person plans before Prepare — an episode as topics, each with its sources and what they say, an
//! outline, the script read from the teleprompter and what is shown while it is read. The plan is kept in the
//! project's `plan.json`; research, outline and script are asked of the model by [`crate::plan_ask`], and
//! B-roll is drawn there too, as an animated card; [`answer`] is the app's own part of the chat (a rule kept, a
//! link added).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Episode {
    pub title: String,
    pub topics: Vec<Topic>,
    /// What "remember …" in the chat kept: the chat scrolls away, a rule stays.
    pub rules: Vec<String>,
    /// The rules kept while the chat was about the series: they hold for every episode of it.
    pub series_rules: Vec<String>,
}

/// What a stretch of the script is: the few words every episode opens and closes with are no topic of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Part {
    Opening,
    #[default]
    Topic,
    Closing,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Topic {
    /// Which topic it is while the window holds it, whatever its place or its title: a step's answer lands on the
    /// topic it was asked of, though topics were moved, removed or renamed meanwhile ([`tell_apart`]). Not kept in
    /// the file.
    #[serde(skip)]
    pub id: u64,
    pub part: Part,
    pub title: String,
    /// The person's own input: what the topic is about, what they think of it, and its links, all in one text.
    /// It outranks what the links say.
    pub brief: String,
    pub sources: Vec<Source>,
    /// The points in the order they will be said.
    pub outline: Vec<Bullet>,
    pub beats: Vec<Beat>,
    pub brolls: Vec<Broll>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub link: String,
    pub used: bool,
    /// Not one of the input's links: a page research found, or a link the script held. It stays when the input
    /// is edited.
    pub kept: bool,
    /// What research read there: the page's own title and the facts kept from it.
    pub title: String,
    pub facts: Vec<String>,
    /// Research tried it and could not read it: ▶ does not try again, nor write the outline and the script anew for
    /// it, until it is read (first build: one dead link made every ▶ rewrite both). Typing "Research" tries again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unread: bool,
}

impl Source {
    pub fn of(link: String) -> Source {
        Source {
            link,
            used: true,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bullet {
    pub text: String,
    pub sub: Vec<String>,
}

/// A paragraph to say.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Beat {
    pub say: String,
    /// Changed by the last answer and not looked at yet.
    #[serde(skip)]
    pub changed: bool,
}

/// A piece of B-roll, placed in the script: what the person says it shows, and the animated card drawn from that.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Broll {
    /// How many of the script's paragraphs come before it: it shows from there on.
    pub after: usize,
    pub about: String,
    /// The card's file in the project's assets folder, where Cut's insert finds it, by the one path rule
    /// (`project:assets/…`, [`card_path`]); empty until it is drawn.
    pub file: String,
    /// The card's own length, its last moving moment; 0 for one that does not move.
    pub seconds: f64,
}

/// What the chat is about: it follows what is selected, and an answer changes nothing outside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Series,
    Episode,
    Topic(usize),
    Beat(usize, usize),
}

impl Scope {
    pub fn topic(self) -> Option<usize> {
        match self {
            Scope::Series | Scope::Episode => None,
            Scope::Topic(topic) | Scope::Beat(topic, _) => Some(topic),
        }
    }
}

pub const WORDS_A_MINUTE: f64 = 150.0;
/// A first or last stretch of at most this many words is the opening or the closing, not a topic (the news
/// episodes open on 34 words and close on 11; their shortest topic is 52).
pub const ASIDE_WORDS: usize = 40;
/// A topic of the script with nothing to measure it by is asked for at this length.
pub const TOPIC_WORDS: usize = 200;
pub const PLAN_FILE: &str = "plan.json";
/// The line between two topics in the script a profile's Script field holds.
pub const DIVIDER: &str = "================";

/// What is asked of the model for a topic: research, the outline and the script, which ▶ runs in that order where
/// they are still to do ([`steps_to_run`]); a piece of B-roll; and a change in the person's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Research,
    Outline,
    Script,
    /// One piece of B-roll, by its place among the topic's.
    Broll(usize),
    Revise(String),
}

impl Step {
    pub fn name(&self) -> &'static str {
        match self {
            Step::Research => "Research",
            Step::Outline => "Outline",
            Step::Script => "Script",
            Step::Broll(_) => "B-roll",
            Step::Revise(_) => "Change",
        }
    }
}

/// What a chat message asks of the model, inside a topic: one of the three steps by its name, else a change in
/// the person's words. `None` for what the app does itself ([`answer`]).
pub fn step_of(asked: &str) -> Option<Step> {
    let asked = asked.trim();
    let lower = asked.to_lowercase();
    let pasted = links(asked);
    let own = lower.starts_with("remember")
        || asked.is_empty()
        || (!pasted.is_empty() && pasted.len() == asked.split_whitespace().count());
    if own {
        return None;
    }
    // "B-roll 2" is the second piece; "B-roll" alone the first. "B-roll a bit shorter" is a change in the
    // person's words (first build: any message opening on "B-roll" drew the first piece).
    if let Some(place) = lower.strip_prefix("b-roll").map(str::trim) {
        let place = if place.is_empty() { Some(1) } else { place.parse::<usize>().ok() };
        if let Some(place) = place {
            return Some(Step::Broll(place.saturating_sub(1)));
        }
    }
    Some(
        [Step::Research, Step::Outline, Step::Script]
            .into_iter()
            .find(|step| step.name().to_lowercase() == lower)
            .unwrap_or_else(|| Step::Revise(asked.to_string())),
    )
}

/// Why a step cannot start on this topic yet, in the words the chat says; `None` when it can.
pub fn not_ready(topic: &Topic, step: &Step) -> Option<&'static str> {
    let facts = topic.sources.iter().any(|source| !source.facts.is_empty());
    match step {
        Step::Research if !topic.sources.iter().any(|source| source.used) => {
            Some("Research reads the links in your input: paste a link there first.")
        }
        Step::Outline if !facts && brief_words(&topic.brief).is_empty() => {
            Some("An outline is made from the research or your input: run Research or write the input first.")
        }
        Step::Script if topic.outline.is_empty() => {
            Some("The script follows the outline: run Outline first.")
        }
        Step::Broll(place)
            if topic
                .brolls
                .get(*place)
                .is_none_or(|broll| broll.about.trim().is_empty()) =>
        {
            Some("A piece of B-roll is drawn from its description: write what it shows first.")
        }
        _ => None,
    }
}

/// What a step answered (`answered`, the topic as it was asked `asked` and then worked on) put on the topic as it
/// is now (`held`): only what the step writes, and only where it changed it. The input, the title and the ticks
/// are the person's and stay as they are now, typed while the step ran or not.
pub fn take_answer(held: &mut Topic, asked: &Topic, answered: &Topic) {
    for source in &answered.sources {
        let was = asked.sources.iter().find(|old| old.link == source.link);
        if was == Some(source) {
            continue;
        }
        match held.sources.iter_mut().find(|now| now.link == source.link) {
            Some(now) => {
                now.title = source.title.clone();
                now.facts = source.facts.clone();
                now.unread = source.unread;
            }
            // A page research found; a link taken out of the input meanwhile is not brought back.
            None if source.kept => held.sources.push(source.clone()),
            None => {}
        }
    }
    if answered.outline != asked.outline {
        held.outline = answered.outline.clone();
    }
    if answered.beats != asked.beats {
        held.beats = answered.beats.clone();
    }
    for (place, broll) in answered.brolls.iter().enumerate() {
        let Some(was) = asked.brolls.get(place).filter(|was| *was != broll) else {
            continue;
        };
        // The piece drawn is found by its words, not its place: one taken out or put in meanwhile moves the rest
        // (first build: the card went to whichever piece was at its place by then). One described anew waits to
        // be drawn from its new words.
        if let Some(now) = held
            .brolls
            .iter_mut()
            .find(|now| now.about == was.about && now.file == was.file)
        {
            now.file = broll.file.clone();
            now.seconds = broll.seconds;
        }
    }
}

/// The outline as text a person edits: a line a bullet ("- "), a sub-bullet two spaces in.
pub fn outline_text(outline: &[Bullet]) -> String {
    let mut out = String::new();
    for bullet in outline {
        out.push_str(&format!("- {}\n", bullet.text));
        for sub in &bullet.sub {
            out.push_str(&format!("  - {sub}\n"));
        }
    }
    out
}

pub fn outline_from(text: &str) -> Vec<Bullet> {
    let mut outline: Vec<Bullet> = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let indented = line.starts_with([' ', '\t']);
        let words = line.trim().trim_start_matches(['-', '*']).trim().to_string();
        match outline.last_mut() {
            Some(bullet) if indented => bullet.sub.push(words),
            _ => outline.push(Bullet {
                text: words,
                sub: Vec::new(),
            }),
        }
    }
    outline
}

fn words_of(topic: &Topic) -> usize {
    topic
        .beats
        .iter()
        .map(|beat| beat.say.split_whitespace().count())
        .sum()
}

/// How long a topic's script is asked for: as long as the episode's other topics are, to the ten; with none
/// written, as long as the topics of `style` (the last episode's script); else [`TOPIC_WORDS`].
pub fn target_words(episode: &Episode, at: usize, style: &str) -> usize {
    let mean = |topics: Vec<usize>| {
        let written: Vec<usize> = topics.into_iter().filter(|words| *words > 0).collect();
        (!written.is_empty()).then(|| written.iter().sum::<usize>() / written.len())
    };
    let of = |episode: &Episode, but: Option<usize>| {
        mean(
            episode
                .topics
                .iter()
                .enumerate()
                .filter(|(place, topic)| Some(*place) != but && topic.part == Part::Topic)
                .map(|(_, topic)| words_of(topic))
                .collect(),
        )
    };
    let words = of(episode, Some(at))
        .or_else(|| of(&from_script("", style), None))
        .unwrap_or(TOPIC_WORDS);
    (words + 5) / 10 * 10
}

/// A piece of B-roll as the script marks it, as the person marks a screencast ("[SCREENCAST]").
pub fn broll_mark(broll: &Broll) -> String {
    let about = broll.about.split_whitespace().collect::<Vec<_>>().join(" ");
    if about.is_empty() {
        "[B-ROLL]".to_string()
    } else {
        format!("[B-ROLL: {about}]")
    }
}

/// A topic's script as it is read: its paragraphs an empty line apart, each piece of B-roll marked where it is.
pub fn topic_script(topic: &Topic) -> String {
    let mut parts: Vec<String> = Vec::new();
    let marks = |after: usize, parts: &mut Vec<String>| {
        for broll in topic.brolls.iter().filter(|broll| broll.after.min(topic.beats.len()) == after) {
            parts.push(broll_mark(broll));
        }
    };
    marks(0, &mut parts);
    for (place, beat) in topic.beats.iter().enumerate() {
        if !beat.say.trim().is_empty() {
            parts.push(beat.say.trim().to_string());
        }
        marks(place + 1, &mut parts);
    }
    parts.join("\n\n")
}

/// The episode as the script a profile's Script field holds: the topics a [`DIVIDER`] apart, as [`from_script`]
/// reads it back.
pub fn script_text(episode: &Episode) -> String {
    episode
        .topics
        .iter()
        .filter(|topic| !topic.beats.is_empty())
        .map(topic_script)
        .collect::<Vec<_>>()
        .join(&format!("\n{DIVIDER}\n"))
}

/// What ▶ does for a topic, in order: research while a link of the input is not read yet (one research could not
/// read waits), the outline while there is none, the script while there is none (or the outline is written
/// anew), then every piece of B-roll described and not drawn. Empty when there is nothing left to do.
pub fn steps_to_run(topic: &Topic) -> Vec<Step> {
    let mut steps = Vec::new();
    if topic
        .sources
        .iter()
        .any(|source| source.used && !source.kept && source.facts.is_empty() && !source.unread)
    {
        steps.push(Step::Research);
    }
    if !steps.is_empty() || topic.outline.is_empty() {
        steps.push(Step::Outline);
    }
    if !steps.is_empty() || topic.beats.iter().all(|beat| beat.say.trim().is_empty()) {
        steps.push(Step::Script);
    }
    for (place, broll) in topic.brolls.iter().enumerate() {
        if broll.file.is_empty() && !broll.about.trim().is_empty() {
            steps.push(Step::Broll(place));
        }
    }
    steps
}

/// A card's file as a piece keeps it: by the one path rule, so inside the project `project:assets/…`, which goes
/// where the project goes (first build: its absolute path, lost when a Save renamed the folder).
pub fn card_kept_as(dir: &std::path::Path, file: &std::path::Path) -> String {
    crate::layout::write_path(dir.parent().unwrap_or(dir), dir, file)
}

/// Where a piece's card is on disk: its file as kept ([`Broll::file`], `project:assets/…`, or absolute as a plan
/// before 2026-12-06 kept it) read by the one path rule against the project's folder.
pub fn card_path(dir: &std::path::Path, file: &str) -> std::path::PathBuf {
    crate::layout::resolve(dir.parent().unwrap_or(dir), dir, file)
}

/// Every topic told apart ([`Topic::id`]): one with no id yet gets the next number free.
pub fn tell_apart(episode: &mut Episode) {
    let mut next = episode.topics.iter().map(|topic| topic.id).max().unwrap_or(0);
    for topic in episode.topics.iter_mut().filter(|topic| topic.id == 0) {
        next += 1;
        topic.id = next;
    }
}

/// The plan kept in the project; `None` where the project has none (or one that cannot be read).
pub fn load(dir: &std::path::Path) -> Option<Episode> {
    let mut episode: Episode =
        serde_json::from_str(&std::fs::read_to_string(dir.join(PLAN_FILE)).ok()?).ok()?;
    // A plan from the day links had a box of their own (2026-12-03): each link moves into the input, where the
    // sources are read from now, or the first word typed there would drop it.
    for topic in &mut episode.topics {
        let apart: Vec<String> = topic
            .sources
            .iter()
            .filter(|source| !source.kept && !topic.brief.contains(&source.link))
            .map(|source| source.link.clone())
            .collect();
        for link in apart {
            if !topic.brief.is_empty() && !topic.brief.ends_with('\n') {
                topic.brief.push('\n');
            }
            topic.brief.push_str(&link);
        }
    }
    Some(episode)
}

pub fn save(dir: &std::path::Path, episode: &Episode) -> Result<(), String> {
    let file = dir.join(PLAN_FILE);
    let text = serde_json::to_string_pretty(episode).map_err(|why| why.to_string())?;
    // A session not saved yet has no folder: the plan is the first thing in it.
    std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    std::fs::write(&file, text).map_err(|why| format!("{}: {why}", file.display()))
}

/// A line of five or more `=` and nothing else: where a script of several topics is divided.
fn divides(line: &str) -> bool {
    let line = line.trim();
    line.len() >= 5 && line.chars().all(|each| each == '=')
}

fn links(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|word| word.starts_with("http://") || word.starts_with("https://"))
        .map(|word| word.trim_end_matches([',', '.', ')', ';']).to_string())
        .collect()
}

/// A topic's name, where the script gives none: its first words.
fn named_after(text: &str) -> String {
    let sentence = first_sentence(text.lines().next().unwrap_or_default());
    let words: Vec<&str> = sentence.split_whitespace().take(6).collect();
    words
        .join(" ")
        .trim_end_matches(['.', ',', ':'])
        .to_string()
}

/// An episode read off a script as it is pasted today: topics divided by lines of `=`, paragraphs by empty lines.
pub fn from_script(title: &str, script: &str) -> Episode {
    let mut chunks: Vec<String> = vec![String::new()];
    for line in script.lines() {
        if divides(line) {
            chunks.push(String::new());
        } else if let Some(chunk) = chunks.last_mut() {
            chunk.push_str(line);
            chunk.push('\n');
        }
    }
    let mut topics: Vec<Topic> = chunks
        .iter()
        .filter(|chunk| !chunk.trim().is_empty())
        .map(|chunk| {
            let beats: Vec<Beat> = chunk
                .split("\n\n")
                .map(str::trim)
                .filter(|paragraph| !paragraph.is_empty())
                .map(|paragraph| Beat {
                    say: paragraph.to_string(),
                    ..Default::default()
                })
                .collect();
            Topic {
                title: named_after(chunk.trim()),
                sources: links(chunk)
                    .into_iter()
                    .map(|link| Source {
                        kept: true,
                        ..Source::of(link)
                    })
                    .collect(),
                beats,
                ..Default::default()
            }
        })
        .collect();
    if topics.len() >= 3 {
        let last = topics.len() - 1;
        for (at, part, name) in [
            (0, Part::Opening, "Opening"),
            (last, Part::Closing, "Closing"),
        ] {
            let words: usize = topics[at]
                .beats
                .iter()
                .map(|beat| beat.say.split_whitespace().count())
                .sum();
            if words <= ASIDE_WORDS {
                topics[at].part = part;
                topics[at].title = name.to_string();
            }
        }
    }
    Episode {
        title: title.to_string(),
        topics,
        ..Default::default()
    }
}

/// A topic's number among the topics, from 1; none for the opening and the closing.
pub fn number(episode: &Episode, at: usize) -> Option<usize> {
    (episode.topics.get(at)?.part == Part::Topic).then(|| {
        episode.topics[..=at]
            .iter()
            .filter(|topic| topic.part == Part::Topic)
            .count()
    })
}

/// "2 Voting", or "Opening" for a stretch that is no topic.
pub fn topic_name(episode: &Episode, at: usize) -> String {
    let Some(topic) = episode.topics.get(at) else {
        return String::new();
    };
    match number(episode, at) {
        Some(number) => format!("{number} {}", topic.title),
        None => topic.title.clone(),
    }
}

fn topic_count(episode: &Episode) -> usize {
    episode
        .topics
        .iter()
        .filter(|topic| topic.part == Part::Topic)
        .count()
}

pub fn speaking_seconds(text: &str) -> u32 {
    (text.split_whitespace().count() as f64 / WORDS_A_MINUTE * 60.0).round() as u32
}

pub fn topic_seconds(topic: &Topic) -> u32 {
    topic
        .beats
        .iter()
        .map(|beat| speaking_seconds(&beat.say))
        .sum()
}

fn counted(count: usize, one: &str) -> Option<String> {
    (count > 0).then(|| format!("{count} {one}{}", if count == 1 { "" } else { "s" }))
}

/// What a topic holds, on its card: only what is there, and "empty" for a topic that is a name so far.
pub fn topic_face(topic: &Topic) -> String {
    let seconds = topic_seconds(topic);
    let parts: Vec<String> = [
        (seconds > 0).then(|| crate::sources::length_face(f64::from(seconds))),
        (!topic.brolls.is_empty()).then(|| format!("{} B-roll", topic.brolls.len())),
        counted(topic.sources.len(), "source"),
        counted(
            topic.sources.iter().map(|source| source.facts.len()).sum(),
            "fact",
        ),
        counted(topic.outline.len(), "bullet"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        "empty".to_string()
    } else {
        parts.join(" \u{00b7} ")
    }
}

pub fn totals(episode: &Episode) -> String {
    let seconds: u32 = episode.topics.iter().map(topic_seconds).sum();
    let brolls: usize = episode.topics.iter().map(|topic| topic.brolls.len()).sum();
    let mut parts = vec![
        counted(topic_count(episode), "topic").unwrap_or_else(|| "no topics".to_string()),
        crate::sources::length_face(f64::from(seconds)),
    ];
    if brolls > 0 {
        parts.push(format!("{brolls} B-roll"));
    }
    parts.extend(counted(episode.rules.len(), "rule"));
    parts.join(" \u{00b7} ")
}

pub fn scope_face(episode: &Episode, scope: Scope) -> String {
    let name = |topic: usize| topic_name(episode, topic);
    match scope {
        Scope::Series => "the series".to_string(),
        Scope::Episode => "the episode".to_string(),
        Scope::Topic(topic) => name(topic),
        Scope::Beat(topic, beat) => format!("{} \u{00b7} paragraph {}", name(topic), beat + 1),
    }
}

/// What the stand-in for a model answered: its words, and the change the app itself counted (a model's word that
/// it changed something is never taken for it).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reply {
    pub said: String,
    pub change: Option<String>,
}

/// Up to the first full stop, question or exclamation mark that ends a word: the dot inside a link ends nothing.
pub fn first_sentence(text: &str) -> String {
    let text = text.trim();
    let mut marks = text.char_indices().peekable();
    while let Some((at, mark)) = marks.next() {
        let ends = marks.peek().is_none_or(|(_, next)| next.is_whitespace());
        if matches!(mark, '.' | '?' | '!') && ends {
            return text[..at + mark.len_utf8()].to_string();
        }
    }
    text.to_string()
}

fn no_topic(what: &str) -> Reply {
    Reply {
        said: format!("{what} is a topic's: open one first."),
        change: None,
    }
}

/// The prototype's stand-in for a model: what a message does to the episode, inside `scope` and nowhere else.
pub fn answer(episode: &mut Episode, scope: Scope, asked: &str) -> Reply {
    let asked = asked.trim();
    let lower = asked.to_lowercase();
    for topic in &mut episode.topics {
        for beat in &mut topic.beats {
            beat.changed = false;
        }
    }
    if let Some(rule) = lower
        .strip_prefix("remember")
        .map(|_| asked["remember".len()..].trim_start_matches([':', ' ']))
    {
        if rule.is_empty() {
            return Reply {
                said: "Remember what? Write the rule after the word.".to_string(),
                change: None,
            };
        }
        if scope == Scope::Series {
            episode.series_rules.push(rule.to_string());
            return Reply {
                said: "Kept as a rule of the series, for every episode of it.".to_string(),
                change: Some(format!(
                    "Series context: 1 rule added ({})",
                    episode.series_rules.len()
                )),
            };
        }
        episode.rules.push(rule.to_string());
        return Reply {
            said: "Kept as a rule of this episode, for every later answer.".to_string(),
            change: Some(format!("Context: 1 rule added ({})", episode.rules.len())),
        };
    }
    let pasted = links(asked);
    if !pasted.is_empty() && pasted.len() == asked.split_whitespace().count() {
        let Some(topic) = scope.topic().and_then(|at| episode.topics.get_mut(at)) else {
            return no_topic("A source");
        };
        let before = topic.sources.len();
        // Into the input, where every link of the topic stands.
        for link in pasted {
            if !topic.brief.contains(&link) {
                if !topic.brief.is_empty() && !topic.brief.ends_with('\n') {
                    topic.brief.push('\n');
                }
                topic.brief.push_str(&link);
            }
        }
        sync_links(topic);
        let added = topic.sources.len() - before;
        return Reply {
            said: "Added to this topic's input. Research reads it.".to_string(),
            change: Some(format!("Research: {added} source(s) added")),
        };
    }
    Reply {
        said: format!(
            "Open a topic to ask for a change in {}: Research, Outline, Script and B-roll work on one topic.",
            scope_face(episode, scope)
        ),
        change: None,
    }
}

/// By hand, never through a model: a topic added at the end, taken out, or moved one place.
pub fn add_topic(episode: &mut Episode) -> usize {
    // Before the closing, where there is one: a topic never follows the goodbye.
    let at = episode
        .topics
        .iter()
        .position(|topic| topic.part == Part::Closing)
        .unwrap_or(episode.topics.len());
    episode.topics.insert(
        at,
        Topic {
            title: "New topic".to_string(),
            ..Default::default()
        },
    );
    at
}

pub fn remove_topic(episode: &mut Episode, topic: usize) -> bool {
    if topic >= episode.topics.len() {
        return false;
    }
    episode.topics.remove(topic);
    true
}

pub fn move_topic(episode: &mut Episode, topic: usize, down: bool) -> bool {
    let to = if down {
        topic + 1
    } else {
        topic.wrapping_sub(1)
    };
    if topic >= episode.topics.len() || to >= episode.topics.len() {
        return false;
    }
    episode.topics.swap(topic, to);
    true
}

/// The input's own words, its links left out: what a card shows, and what an outline can be made from alone.
pub fn brief_words(brief: &str) -> String {
    brief
        .split_whitespace()
        .filter(|word| !word.starts_with("http://") && !word.starts_with("https://"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The topic's sources follow the links in its input: a link written there is a source, one taken out is none
/// any more (and what was read from it goes with it); a page research found stays.
pub fn sync_links(topic: &mut Topic) {
    let written = links(&topic.brief);
    topic
        .sources
        .retain(|source| source.kept || written.contains(&source.link));
    for link in written {
        if !topic.sources.iter().any(|held| held.link == link) {
            topic.sources.push(Source::of(link));
        }
    }
}

/// The series an episode is of, as the folders beside it say today: its context, and every episode with its
/// topics, so what was covered in which week is in one place.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Series {
    pub name: String,
    pub context: String,
    pub episodes: Vec<Listed>,
    /// What "remember …" kept about the series in its other episodes, each once: a rule of the series holds for
    /// every episode of it, though it is kept in the one it was said in.
    pub rules: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Listed {
    pub name: String,
    /// The episode that is open: the one the tab plans.
    pub open: bool,
    pub topics: Vec<String>,
    pub seconds: u32,
    pub links: usize,
}

/// What a project folder is an episode of, by its name: "12-news.naivepost" is of "news".
pub fn kind_of(folder: &str) -> Option<&str> {
    let (number, kind) = folder.strip_suffix(".naivepost")?.split_once('-')?;
    (!number.is_empty() && number.chars().all(|each| each.is_ascii_digit()) && !kind.is_empty())
        .then_some(kind)
}

/// The words of a profile that say what the series is: after its field block, up to the script or the first
/// step's section.
pub fn context_of(template: &str) -> String {
    let mut lines = template.lines().peekable();
    if lines.peek().is_some_and(|line| line.trim() == "---") {
        lines.next();
        for line in lines.by_ref() {
            if line.trim() == "---" {
                break;
            }
        }
    }
    lines
        .take_while(|line| !line.starts_with("## ") && !line.contains("SCRIPT START"))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// A User Context as it is sent, without the script it carries: Plan writes the script, it does not read last
/// week's as this week's.
pub fn context_without_script(context: &str) -> String {
    context
        .lines()
        .take_while(|line| !line.contains("SCRIPT START"))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

pub fn listed(name: &str, open: bool, episode: &Episode) -> Listed {
    Listed {
        name: name.to_string(),
        open,
        topics: (0..episode.topics.len())
            .filter(|&at| number(episode, at).is_some())
            .map(|at| topic_name(episode, at))
            .collect(),
        seconds: episode.topics.iter().map(topic_seconds).sum(),
        links: episode.topics.iter().map(|topic| topic.sources.len()).sum(),
    }
}

/// Read off the folders beside the open project, each project's file as it stands and nothing written: the
/// projects of the same kind by their names, in their order.
fn script_and_profile(dir: &std::path::Path) -> (String, String, String) {
    let read = std::fs::read_to_string(dir.join(crate::project::PROJECT_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    let profile = read.as_ref().map(|held| &held["profile"]);
    let text = |held: Option<&serde_json::Value>| {
        held.and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    (
        text(profile.map(|profile| &profile["values"]["script"])),
        text(profile.map(|profile| &profile["name"])),
        text(profile.map(|profile| &profile["template"])),
    )
}

fn folder(dir: &std::path::Path) -> String {
    dir.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// How the person writes: the script of the last episode of the same kind before this one, read off the folders
/// beside it. Empty where there is none.
pub fn style_of(open: &std::path::Path) -> String {
    let name = folder(open);
    let Some(kind) = kind_of(&name) else {
        return String::new();
    };
    let mut beside: Vec<std::path::PathBuf> = open
        .parent()
        .and_then(|parent| std::fs::read_dir(parent).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path != open && kind_of(&folder(path)) == Some(kind))
        .collect();
    beside.sort();
    let scripts: Vec<(bool, String)> = beside
        .iter()
        .map(|dir| (dir.as_path() < open, script_and_profile(dir).0))
        .filter(|(_, script)| !script.trim().is_empty())
        .collect();
    // The one just before this episode; an episode with none before it takes the nearest after.
    scripts
        .iter()
        .rev()
        .find(|(before, _)| *before)
        .or_else(|| scripts.first())
        .map(|(_, script)| script.clone())
        .unwrap_or_default()
}

pub fn series_of(open: &std::path::Path) -> Series {
    let name = folder(open);
    let (_, profile, template) = script_and_profile(open);
    let Some(kind) = kind_of(&name) else {
        return Series {
            name: profile,
            context: context_of(&template),
            ..Default::default()
        };
    };
    let mut beside: Vec<std::path::PathBuf> = open
        .parent()
        .and_then(|parent| std::fs::read_dir(parent).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| kind_of(&folder(path)) == Some(kind))
        .collect();
    beside.sort();
    let mut rules: Vec<String> = Vec::new();
    for rule in beside
        .iter()
        .filter(|dir| dir.as_path() != open)
        .filter_map(|dir| load(dir))
        .flat_map(|episode| episode.series_rules)
    {
        if !rules.contains(&rule) {
            rules.push(rule);
        }
    }
    Series {
        name: if profile.is_empty() {
            kind.to_string()
        } else {
            profile
        },
        context: context_of(&template),
        episodes: beside
            .iter()
            .map(|dir| {
                let stem = folder(dir).trim_end_matches(".naivepost").to_string();
                let (script, _, _) = script_and_profile(dir);
                listed(&stem, dir == open, &from_script(&stem, &script))
            })
            .collect(),
        rules,
    }
}
