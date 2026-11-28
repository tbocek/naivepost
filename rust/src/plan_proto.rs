//! Plan (prototype, 2026-11-28): what a person plans before Prepare — an episode as topics, each with research, the
//! script read from the teleprompter and what is shown while it is read. A prototype of the screen: nothing is
//! saved, and no model is asked; [`answer`] stands in for one, so the way a change arrives can be seen.

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Episode {
    pub title: String,
    pub topics: Vec<Topic>,
    /// What "remember …" in the chat kept: the chat scrolls away, a rule stays.
    pub rules: Vec<String>,
    /// The rules kept while the chat was about the series: they hold for every episode of it.
    pub series_rules: Vec<String>,
}

/// What a stretch of the script is: the few words every episode opens and closes with are no topic of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    Opening,
    #[default]
    Topic,
    Closing,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Topic {
    pub part: Part,
    pub title: String,
    pub notes: String,
    pub sources: Vec<Source>,
    pub beats: Vec<Beat>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub link: String,
    pub used: bool,
}

/// A paragraph to say, and what is on screen from there on.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Beat {
    pub say: String,
    pub show: Show,
    /// Changed by the last answer and not looked at yet.
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Show {
    #[default]
    Nothing,
    /// A slide as text: its title, then a line a bullet ("- …").
    Slide(String),
    /// An animation, by name, with its length in seconds.
    Broll(String, u32),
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

pub const NOTICE: &str =
    "Prototype \u{2014} nothing is saved and no model is asked; the answers show how a change would arrive.";
pub const ABOUT: &str = "about:";
pub const WORDS_A_MINUTE: f64 = 150.0;
/// A first or last stretch of at most this many words is the opening or the closing, not a topic (the news
/// episodes open on 34 words and close on 11; their shortest topic is 52).
pub const ASIDE_WORDS: usize = 40;
pub const ASKS: [&str; 4] = ["Research", "Draft", "Slides", "B-roll"];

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
                    .map(|link| Source { link, used: true })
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

/// What the window opens on with no script to read: three topics at three stages of work.
pub fn sample() -> Episode {
    let mut episode = from_script(
        "Blockchain #9 \u{00b7} Lecture \u{00b7} DAO",
        "A DAO is an organisation whose rules are a smart contract. Nobody can change them alone.\n\n\
         Members hold tokens, and the tokens are the membership.\n\
         =====\n\
         Members vote with their tokens. A proposal needs a quorum before it counts.\n\n\
         Compound asks for four percent of all tokens: https://compound.finance/governance\n\
         =====\n",
    );
    episode.topics[0].title = "What is a DAO".into();
    episode.topics[1].title = "Voting".into();
    episode.topics[0].beats[0].show =
        Show::Slide("What is a DAO?\n- Rules are code\n- Nobody decides alone".into());
    episode.topics[0].notes = "A DAO's rules are enforced by a contract, not by a board.".into();
    episode.topics.push(Topic {
        title: "The 2016 hack".into(),
        ..Default::default()
    });
    episode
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

fn slides(topic: &Topic) -> usize {
    topic
        .beats
        .iter()
        .filter(|beat| matches!(beat.show, Show::Slide(_)))
        .count()
}

fn brolls(topic: &Topic) -> usize {
    topic
        .beats
        .iter()
        .filter(|beat| matches!(beat.show, Show::Broll(..)))
        .count()
}

/// What a topic holds, on its card: only what is there, and "empty" for a topic that is a name so far.
pub fn topic_face(topic: &Topic) -> String {
    let seconds = topic_seconds(topic);
    let parts: Vec<String> = [
        (seconds > 0).then(|| crate::sources::length_face(f64::from(seconds))),
        counted(slides(topic), "slide"),
        (brolls(topic) > 0).then(|| format!("{} B-roll", brolls(topic))),
        counted(topic.sources.len(), "source"),
        (!topic.notes.trim().is_empty()).then(|| "notes".to_string()),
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
    let slides: usize = episode.topics.iter().map(slides).sum();
    let brolls: usize = episode.topics.iter().map(brolls).sum();
    let mut parts = vec![
        counted(topic_count(episode), "topic").unwrap_or_else(|| "no topics".to_string()),
        crate::sources::length_face(f64::from(seconds)),
    ];
    parts.extend(counted(slides, "slide"));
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
        for link in pasted {
            if !topic.sources.iter().any(|held| held.link == link) {
                topic.sources.push(Source { link, used: true });
            }
        }
        let added = topic.sources.len() - before;
        return Reply {
            said: "Added to this topic's sources. A model would read it now.".to_string(),
            change: Some(format!("Research: {added} source(s) added")),
        };
    }
    match lower.as_str() {
        "research" => {
            let Some(topic) = scope.topic().and_then(|at| episode.topics.get_mut(at)) else {
                return no_topic("Research");
            };
            topic.notes = format!(
                "(prototype) Notes on \"{}\" would stand here: what the sources say, each fact with its source.",
                topic.title
            );
            if topic.sources.is_empty() {
                topic.sources.push(Source {
                    link: "https://example.org/a-source-the-model-read".to_string(),
                    used: true,
                });
            }
            Reply {
                said: "Read the sources and wrote notes.".to_string(),
                change: Some(format!(
                    "Research: notes written, {} source(s)",
                    topic.sources.len()
                )),
            }
        }
        "draft" => {
            let Some(topic) = scope.topic().and_then(|at| episode.topics.get_mut(at)) else {
                return no_topic("A draft");
            };
            if !topic.beats.is_empty() {
                return Reply {
                    said: "This topic has a script. Say what to change in it.".to_string(),
                    change: None,
                };
            }
            topic.beats = [
                format!("(prototype) An opening paragraph on \"{}\".", topic.title),
                "(prototype) The main point, from the notes.".to_string(),
                "(prototype) A closing sentence that leads to the next topic.".to_string(),
            ]
            .into_iter()
            .map(|say| Beat {
                say,
                changed: true,
                ..Default::default()
            })
            .collect();
            Reply {
                said: "Drafted from the notes and the series context.".to_string(),
                change: Some("Script: 3 paragraphs added".to_string()),
            }
        }
        "slides" => {
            let Some(topic) = scope.topic().and_then(|at| episode.topics.get_mut(at)) else {
                return no_topic("Slides");
            };
            let bullets: Vec<String> = topic
                .beats
                .iter()
                .take(4)
                .map(|beat| {
                    let words: Vec<&str> = beat.say.split_whitespace().take(5).collect();
                    format!("- {}", words.join(" ").trim_end_matches(['.', ',']))
                })
                .collect();
            let Some(first) = topic.beats.first_mut() else {
                return Reply {
                    said: "No script to make slides from yet.".to_string(),
                    change: None,
                };
            };
            first.show = Show::Slide(format!("{}\n{}", topic.title, bullets.join("\n")));
            first.changed = true;
            Reply {
                said: "One slide, a bullet a paragraph.".to_string(),
                change: Some("Slides: 1 written".to_string()),
            }
        }
        "b-roll" => {
            let Some(topic) = scope.topic().and_then(|at| episode.topics.get_mut(at)) else {
                return no_topic("B-roll");
            };
            // Over the paragraph the cursor is in, else the first one with nothing shown yet.
            let beat = match scope {
                Scope::Beat(_, beat) => beat,
                _ => topic
                    .beats
                    .iter()
                    .position(|beat| beat.show == Show::Nothing)
                    .unwrap_or(0),
            };
            let Some(beat) = topic.beats.get_mut(beat) else {
                return Reply {
                    said: "No paragraph to show it over yet.".to_string(),
                    change: None,
                };
            };
            beat.show = Show::Broll("animation".to_string(), 12);
            beat.changed = true;
            Reply {
                said: "An animation for this paragraph, 12 seconds.".to_string(),
                change: Some("B-roll: 1 clip added".to_string()),
            }
        }
        _ if ["short", "k\u{00fc}rz", "cut"]
            .iter()
            .any(|word| lower.contains(word)) =>
        {
            let before: u32 = episode.topics.iter().map(topic_seconds).sum();
            let within = |topic: usize, beat: usize| match scope {
                Scope::Series => false,
                Scope::Episode => true,
                Scope::Topic(held) => held == topic,
                Scope::Beat(held, at) => held == topic && at == beat,
            };
            let mut touched = 0;
            for (at, topic) in episode.topics.iter_mut().enumerate() {
                for (place, beat) in topic.beats.iter_mut().enumerate() {
                    let shorter = first_sentence(&beat.say);
                    if within(at, place) && shorter != beat.say {
                        beat.say = shorter;
                        beat.changed = true;
                        touched += 1;
                    }
                }
            }
            let after: u32 = episode.topics.iter().map(topic_seconds).sum();
            if touched == 0 {
                return Reply {
                    said: "Nothing here to shorten.".to_string(),
                    change: None,
                };
            }
            Reply {
                said: "Kept the first sentence of each paragraph.".to_string(),
                change: Some(format!(
                    "Script: {touched} paragraph(s) shortened, {} shorter",
                    crate::sources::length_face(f64::from(before.saturating_sub(after)))
                )),
            }
        }
        _ => Reply {
            said: format!(
                "(prototype) A model would answer this about {}. Try \"shorter\", \"remember \u{2026}\", a link, or \
                 the buttons below.",
                scope_face(episode, scope)
            ),
            change: None,
        },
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

/// By hand: a link put on a topic as one of its sources; `false` for what is no link, or one it has.
pub fn add_link(episode: &mut Episode, topic: usize, typed: &str) -> bool {
    let (Some(link), Some(topic)) = (
        links(typed).into_iter().next(),
        episode.topics.get_mut(topic),
    ) else {
        return false;
    };
    if topic.sources.iter().any(|held| held.link == link) {
        return false;
    }
    topic.sources.push(Source { link, used: true });
    true
}

/// The series an episode is of, as the folders beside it say today: its context, and every episode with its
/// topics, so what was covered in which week is in one place.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Series {
    pub name: String,
    pub context: String,
    pub episodes: Vec<Listed>,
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
pub fn series_of(open: &std::path::Path) -> Series {
    let script_and_profile = |dir: &std::path::Path| -> (String, String, String) {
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
    };
    let folder = |dir: &std::path::Path| {
        dir.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let name = folder(open);
    let (_, profile, template) = script_and_profile(open);
    let Some(kind) = kind_of(&name) else {
        return Series {
            name: profile,
            context: context_of(&template),
            episodes: Vec::new(),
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
    }
}
