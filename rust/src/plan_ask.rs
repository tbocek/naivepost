//! Plan's asks (02 §3.14): one topic of an episode goes through research, outline and script, each one ask of the
//! main model started by the person, and a change in their own words is a fourth. The model reads the sources
//! itself (`read_source`, `web_search`) and answers through `note_source`, `set_outline` and `set_script`; what
//! changed is counted by the app from the topic before and after, never taken from the model's word.

use serde_json::Value;

use crate::exchanges::{Message, Mode, Part, ToolCall};
use crate::plan_proto::{self as plan, Beat, Bullet, Episode, Source, Step, Topic};
use crate::tools::Tool;

pub const STEP: &str = "plan";

pub const PROMPT: &str = "You help one person plan a video before it is recorded. You work on ONE topic of the \
episode, in steps the person starts one by one and checks in between: research (read the sources, keep the \
facts), outline (bullets and sub-bullets), script (the words read from the teleprompter).

- Only what the sources say or the person wrote. A number, a name, a date or a quote is copied as the source \
gives it; where two sources disagree, keep both and say which says what. Never fill a gap from memory.
- The person's input outranks the sources for what the topic is about and what they think of it.
- Answer by calling the tools you are offered. A sentence of plain text is only for what you could not do.";

pub const READ_SOURCE_SAYS: &str = "Read one source by its link: the page's story as text.";
pub const NOTE_SOURCE_SAYS: &str =
    "Keep what one source says. Call it once for every source you read, with the source's own link.";
pub const FACTS_SAY: &str = "The facts worth saying in the video, 5 to 12 of them, each one short sentence with \
its numbers, names and dates as the page gives them.";
pub const SET_OUTLINE_SAYS: &str =
    "The topic as bullets in the order they will be said. It replaces the outline there is.";
pub const SUB_SAYS: &str = "The facts or examples said under this bullet, at most three.";
pub const SET_SCRIPT_SAYS: &str =
    "The words to read from the teleprompter, one paragraph an item. It replaces the script there is.";
pub const WRITE_CARD_SAYS: &str =
    "The card as one whole SVG file. It is checked as it is kept: a refusal says what to fix.";

/// B-roll's own prompt; the card contract ([`crate::cut_insert::CARD_GUIDE`]) follows it.
pub const BROLL_PROMPT: &str = "You draw ONE animated card for a video: a piece of B-roll, shown full screen while \
the person goes on talking. The person says what it shows; you write it as one SVG file that follows the contract \
below.

- The viewer is listening at the same time: few words, large. A heading and at most five short lines, numbers or \
simple shapes. Nothing that has to be read as a paragraph.
- Write the card's own words into it. No {{placeholders}} and no Input comments: this card is used once.
- Only what the person, the script or the research says. A number or a name is copied, never made up.
- It moves: things arrive one after another, 6 to 12 seconds in all, the last two of them still.
- The file as written, with nothing playing it, is the FINISHED card: every element has its final look as its \
plain attributes, and only the animation's first values hide it. Never opacity=\"0\", display=\"none\" or an \
off-screen transform as a plain attribute.
- Answer by calling write_card with the whole file. If it is refused, fix what the refusal says and call it \
again. Then call finish.";

/// A card shorter than this has no time to be read, and one longer is no B-roll any more.
pub const CARD_SECONDS: (f64, f64) = (3.0, 30.0);

/// The style sample is the last script's first words: enough for the voice, not a second episode to read.
pub const STYLE_WORDS: usize = 900;

pub struct Ask<'a> {
    pub episode: &'a Episode,
    pub at: usize,
    pub step: &'a Step,
    /// The profile's User Context as it is sent, without the script.
    pub context: &'a str,
    /// The last episode's script, for the voice and the length.
    pub style: &'a str,
}

pub fn system(step: &Step, context: &str) -> String {
    if matches!(step, Step::Broll(_)) {
        return format!(
            "{BROLL_PROMPT}\n\nTHE CONTRACT\n\n{}",
            crate::cut_insert::CARD_GUIDE
        );
    }
    if context.trim().is_empty() {
        return PROMPT.to_string();
    }
    format!(
        "{PROMPT}\n\nUSER CONTEXT -- written by the person, about this series. It says who watches, how it is \
         said and how numbers are written:\n{}",
        context.trim()
    )
}

fn research(topic: &Topic) -> String {
    topic
        .sources
        .iter()
        .filter(|source| source.used && !source.facts.is_empty())
        .map(|source| {
            let facts: Vec<String> = source
                .facts
                .iter()
                .map(|fact| format!("- {fact}"))
                .collect();
            format!(
                "SOURCE {}\n{}\n{}",
                source.link,
                source.title,
                facts.join("\n")
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn script(topic: &Topic) -> String {
    topic
        .beats
        .iter()
        .map(|beat| beat.say.trim())
        .filter(|say| !say.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn first_words(text: &str, words: usize) -> String {
    let mut left = words;
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        let count = line.split_whitespace().count();
        if count > left {
            break;
        }
        left -= count;
        out.push(line);
    }
    out.join("\n").trim().to_string()
}

/// What the step is asked to do, as the request's last words.
pub fn step_text(step: &Step, words: usize) -> String {
    let ceiling = words + words / 5;
    match step {
        Step::Research => "STEP: research. Read every source with read_source and keep its facts with \
note_source, one call a source. web_search only for a fact the sources leave open; a page it finds is read and kept \
the same way. Then call finish."
            .to_string(),
        Step::Outline => format!(
            "STEP: outline. Call set_outline: 3 to 5 bullets in the order they will be said, each with at most \
three sub-bullets. The script will be about {words} words, so keep what is said in that time and leave the rest in \
the research. The person's own view is the last bullet where their input gives one; where it gives none there is no \
such bullet -- never put an opinion in their mouth."
        ),
        Step::Script => format!(
            "STEP: script. Call set_script: this topic's paragraphs, following the outline, in the person's \
voice. About {words} words in all, never more than {ceiling}: say less of each bullet, not all of it faster. \
\"I\" is the person: an opinion is theirs only where their input or the outline gives it."
        ),
        Step::Broll(_) => "STEP: b-roll. Call write_card with the card for WHAT IT SHOWS, then finish."
            .to_string(),
        Step::Revise(asked) => format!(
            "THE PERSON ASKS: {asked}\n\nChange only what they ask for, with the tools. What a tool sets replaces \
what was there, so give it whole. A script stays at about {words} words unless they ask for another length. Then \
call finish."
        ),
    }
}

pub fn user(ask: &Ask) -> String {
    let Some(topic) = ask.episode.topics.get(ask.at) else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    let others: Vec<String> = ask
        .episode
        .topics
        .iter()
        .enumerate()
        .filter(|(place, other)| *place != ask.at && other.part == plan::Part::Topic)
        .map(|(_, other)| format!("- {}", other.title))
        .collect();
    if !others.is_empty() {
        parts.push(format!(
            "THE EPISODE'S OTHER TOPICS -- not yours, so nothing of them is said here:\n{}",
            others.join("\n")
        ));
    }
    let rules: Vec<String> = ask
        .episode
        .series_rules
        .iter()
        .chain(&ask.episode.rules)
        .map(|rule| format!("- {rule}"))
        .collect();
    if !rules.is_empty() {
        parts.push(format!(
            "RULES the person asked to be remembered:\n{}",
            rules.join("\n")
        ));
    }
    let brief = topic.brief.trim();
    let links: Vec<String> = topic
        .sources
        .iter()
        .filter(|source| source.used)
        .map(|source| format!("- {}", source.link))
        .collect();
    parts.push(format!(
        "TOPIC: {}\n\nTHE PERSON'S INPUT:\n{}\n\nSOURCES:\n{}",
        topic.title,
        if brief.is_empty() { "(none)" } else { brief },
        if links.is_empty() {
            "(none)".to_string()
        } else {
            links.join("\n")
        }
    ));
    // Each step is given what the steps before it left, and research starts from the links alone.
    let after_research = !matches!(ask.step, Step::Research);
    let found = research(topic);
    if after_research && !found.is_empty() {
        parts.push(format!("RESEARCH\n{found}"));
    }
    let after_outline = matches!(ask.step, Step::Script | Step::Revise(_) | Step::Broll(_));
    if after_outline && !topic.outline.is_empty() {
        parts.push(format!(
            "OUTLINE\n{}",
            plan::outline_text(&topic.outline).trim_end()
        ));
    }
    let written = script(topic);
    if matches!(ask.step, Step::Revise(_)) && !written.is_empty() {
        parts.push(format!("SCRIPT\n{written}"));
    }
    if let Step::Broll(place) = ask.step {
        // The card is drawn for the script it plays over, so it is given that instead of the person's voice.
        if !written.is_empty() {
            parts.push(format!("SCRIPT -- what is said while it shows\n{written}"));
        }
        let about = topic
            .brolls
            .get(*place)
            .map(|broll| broll.about.trim())
            .unwrap_or_default();
        parts.push(format!("WHAT IT SHOWS -- the person's own description\n{about}"));
    }
    let style = first_words(ask.style, STYLE_WORDS);
    if matches!(ask.step, Step::Script | Step::Revise(_)) && !style.is_empty() {
        parts.push(format!(
            "HOW THE PERSON WRITES -- the start of the last episode's script, for its voice only, never for its \
             content:\n{style}"
        ));
    }
    parts.push(step_text(
        ask.step,
        plan::target_words(ask.episode, ask.at, ask.style),
    ));
    parts.join("\n\n")
}

fn texts(list: Vec<Value>) -> Vec<String> {
    list.iter()
        .filter_map(Value::as_str)
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .collect()
}

fn same_link(a: &str, b: &str) -> bool {
    a.trim().trim_end_matches('/') == b.trim().trim_end_matches('/')
}

/// One of the three answering calls put on the topic, and what the model hears back; `None` for any other tool.
/// An empty answer is refused and changes nothing.
pub fn apply(topic: &mut Topic, call: &ToolCall) -> Option<String> {
    let args: Value = serde_json::from_str(&call.args).unwrap_or(Value::Null);
    let list = |name: &str| crate::llm_request::list_argument(&args, name);
    let word = |name: &str| {
        args.get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    if call.name == Tool::NoteSource.name() {
        let (link, facts) = (word("link"), texts(list("facts")));
        if link.is_empty() || facts.is_empty() {
            return Some(crate::tools::error(
                "note_source: give the source's link and its facts as a list of sentences",
            ));
        }
        let count = facts.len();
        let source = match topic
            .sources
            .iter()
            .position(|held| same_link(&held.link, &link))
        {
            Some(at) => &mut topic.sources[at],
            None => {
                // A page the search found: it becomes one of the topic's sources.
                topic.sources.push(Source {
                    kept: true,
                    ..Source::of(link)
                });
                topic.sources.last_mut().expect("just pushed")
            }
        };
        source.title = word("title");
        source.facts = facts;
        return Some(format!("kept: {count} facts"));
    }
    if call.name == Tool::SetOutline.name() {
        let outline: Vec<Bullet> = list("bullets")
            .iter()
            .map(|bullet| Bullet {
                text: bullet
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                sub: texts(crate::llm_request::list_argument(bullet, "sub")),
            })
            .filter(|bullet| !bullet.text.is_empty())
            .collect();
        if outline.is_empty() {
            return Some(crate::tools::error(
                "set_outline: give the bullets as a list, each with its text",
            ));
        }
        let count = outline.len();
        topic.outline = outline;
        return Some(format!("kept: {count} bullets"));
    }
    if call.name == Tool::SetScript.name() {
        let paragraphs = texts(list("paragraphs"));
        if paragraphs.is_empty() {
            return Some(crate::tools::error(
                "set_script: give the paragraphs as a list of texts",
            ));
        }
        let count = paragraphs.len();
        topic.beats = paragraphs
            .into_iter()
            .map(|say| Beat { say, changed: true })
            .collect();
        // A piece of B-roll stays where it was, as far as the new script reaches.
        let paragraphs = topic.beats.len();
        for broll in &mut topic.brolls {
            broll.after = broll.after.min(paragraphs);
        }
        return Some(format!("kept: {count} paragraphs"));
    }
    None
}

/// A card as the model wrote it, checked before it is kept: its length in seconds, or what to fix, in words the
/// model can act on. The contract is [`crate::cut_insert::CARD_GUIDE`]'s.
pub fn check_card(doc: &str) -> Result<f64, String> {
    let doc = doc.trim();
    if !doc.contains("<svg") || !doc.ends_with("</svg>") {
        return Err("write_card: give the whole file, from <svg ...> to </svg>".to_string());
    }
    if !doc.contains("viewBox=\"0 0 1920 1080\"") {
        return Err("write_card: the canvas is always viewBox=\"0 0 1920 1080\"".to_string());
    }
    if let Some(href) = crate::cut_cards::absolute_href(doc) {
        return Err(format!(
            "write_card: the file must be self-contained, and it refers to {href}"
        ));
    }
    if crate::cut_cards::uses_font_face(doc) {
        return Err("write_card: no @font-face; name the machine's fonts as a family list".to_string());
    }
    if doc.contains("{{") {
        return Err("write_card: no {{placeholders}}; write the card's own words into it".to_string());
    }
    // Outside its animations the file is the finished card: what is hidden there stays hidden wherever nothing
    // plays it (the first card drawn was an empty background in every preview).
    let plain = without_animations(doc);
    for hidden in [" opacity=\"0\"", " display=\"none\"", " visibility=\"hidden\"", "opacity:0;", "opacity: 0;"] {
        if plain.contains(hidden) {
            return Err(format!(
                "write_card: the file as written must be the finished card, and it has{hidden} as a plain \
                 attribute, which hides that element wherever nothing plays the animation -- give it its final \
                 look (opacity 1) and let the animation's values begin at 0 instead"
            ));
        }
    }
    let (least, most) = CARD_SECONDS;
    match crate::produce_cards::arrive("card.svg", doc).length {
        None => Err(
            "write_card: nothing in it moves as the contract reads it -- one <animate> per attribute, inside the \
             element it animates, beginning at 0, with dur, values, keyTimes and fill=\"freeze\""
                .to_string(),
        ),
        Some(seconds) if seconds < least || seconds > most => Err(format!(
            "write_card: it runs {seconds:.1} s; a piece of B-roll runs 6 to 12 s"
        )),
        Some(seconds) => Ok(seconds),
    }
}

/// The document with its `<animate…>`, `<set…>` and `<animateTransform…>` tags left out: what stands when
/// nothing plays it.
fn without_animations(doc: &str) -> String {
    let mut out = String::new();
    let mut rest = doc;
    while let Some(at) = ["<animate", "<set "]
        .iter()
        .filter_map(|tag| rest.find(tag))
        .min()
    {
        out.push_str(&rest[..at]);
        match rest[at..].find('>') {
            Some(end) => rest = &rest[at + end + 1..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The file a topic's piece of B-roll is kept as, in the assets folder: the project, the topic and its place, in
/// letters a path takes.
pub fn card_file(project: &str, topic: &str, place: usize) -> String {
    let slug = |text: &str, words: usize| -> String {
        text.to_lowercase()
            .split(|each: char| !each.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .take(words)
            .collect::<Vec<_>>()
            .join("-")
    };
    format!("{}-{}-{}.svg", slug(project, 4), slug(topic, 4), place + 1)
}

/// `doc` written as a card of its own in `folder`: under the first of its names ([`card_file`], counting on from
/// its place) that is not taken, so a card already there is never written over (first build: the name was the
/// episode's title and the piece's place, so a piece taken out and another drawn, two topics still called "New
/// topic", or next week's episode under the same title, wrote over a card a cut may use).
pub fn write_new_card(
    folder: &std::path::Path,
    project: &str,
    topic: &str,
    place: usize,
    doc: &str,
) -> Result<std::path::PathBuf, String> {
    use std::io::Write;
    let mut place = place;
    loop {
        let file = folder.join(card_file(project, topic, place));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&file) {
            Ok(mut out) => {
                out.write_all(doc.as_bytes())
                    .map_err(|why| format!("{}: {why}", file.display()))?;
                return Ok(file);
            }
            Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => place += 1,
            Err(why) => return Err(format!("{}: {why}", file.display())),
        }
    }
}

/// `finish` refused while a source that was read has no facts kept: the model hears which, and goes on.
pub fn unkept(topic: &Topic, unread: &[String]) -> Option<String> {
    let left: Vec<&str> = topic
        .sources
        .iter()
        .filter(|source| source.used && source.facts.is_empty())
        .filter(|source| !unread.iter().any(|link| same_link(link, &source.link)))
        .map(|source| source.link.as_str())
        .collect();
    (!left.is_empty()).then(|| {
        crate::tools::error(&format!(
            "finish: no note_source yet for {} -- read it and keep its facts, then finish",
            left.join(", ")
        ))
    })
}

/// What a script longer than a fifth over its length is answered with; `None` when it fits.
pub fn too_long(topic: &Topic, target: usize) -> Option<String> {
    let (written, ceiling) = (words(topic), target + target / 5);
    (written > ceiling).then(|| {
        format!(
            "The script is {written} words and the topic has room for about {target}, at most {ceiling}. Say less: \
             keep the points that matter most, drop the rest, and call set_script again."
        )
    })
}

fn words(topic: &Topic) -> usize {
    topic
        .beats
        .iter()
        .map(|beat| beat.say.split_whitespace().count())
        .sum()
}

/// What an ask changed on the topic, counted by the app; `None` when nothing did.
pub fn change(before: &Topic, after: &Topic) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let read = after
        .sources
        .iter()
        .filter(|source| {
            !source.facts.is_empty()
                && before
                    .sources
                    .iter()
                    .find(|held| held.link == source.link)
                    .is_none_or(|held| held.facts != source.facts)
        })
        .count();
    if read > 0 {
        let facts: usize = after.sources.iter().map(|source| source.facts.len()).sum();
        parts.push(format!(
            "Research: {read} source(s) read, {facts} facts kept"
        ));
    }
    if before.outline != after.outline {
        parts.push(format!("Outline: {} bullets", after.outline.len()));
    }
    let said = |topic: &Topic| -> Vec<String> {
        topic.beats.iter().map(|beat| beat.say.clone()).collect()
    };
    if said(before) != said(after) {
        parts.push(format!(
            "Script: {} paragraphs, {} words, {} to say",
            after.beats.len(),
            words(after),
            crate::sources::length_face(f64::from(plan::topic_seconds(after)))
        ));
    }
    for (drawn, was) in after
        .brolls
        .iter()
        .zip(before.brolls.iter().map(Some).chain(std::iter::repeat(None)))
    {
        if !drawn.file.is_empty() && was != Some(drawn) {
            let name = drawn.file.rsplit('/').next().unwrap_or_default();
            parts.push(format!(
                "B-roll: {name}, {}",
                crate::sources::length_face(drawn.seconds)
            ));
        }
    }
    (!parts.is_empty()).then(|| parts.join(" \u{00b7} "))
}

/// The request's body: the thinking model, the step's tools, the answer streamed.
pub fn body(model: &str, messages: &[Message], tools: Option<&[Tool]>) -> Result<Value, String> {
    crate::llm_request::body(STEP, model, messages, Mode::Thinking, tools, true)
}

/// A card that passes [`check_card`] written into the project's assets folder, where Cut's insert opens (first
/// build: the folder beside the project, which Insert never shows), and noted on the topic's piece.
fn keep_card(dir: &std::path::Path, topic: &mut Topic, place: usize, args: &str) -> Result<String, String> {
    let args: Value = serde_json::from_str(args).unwrap_or(Value::Null);
    let doc = args.get("svg").and_then(Value::as_str).unwrap_or_default().trim();
    let seconds = check_card(doc)?;
    if place >= topic.brolls.len() {
        return Err("no such piece of B-roll".to_string());
    }
    let folder = crate::layout::assets_dir(dir);
    std::fs::create_dir_all(&folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    let project = dir
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file = write_new_card(&folder, &project, &topic.title, place, doc)?;
    let broll = topic.brolls.get_mut(place).ok_or("no such piece of B-roll")?;
    broll.file = plan::card_kept_as(dir, &file);
    broll.seconds = seconds;
    Ok(format!("kept: it runs {seconds:.1} s"))
}

pub struct Done {
    pub topic: Topic,
    /// What the model said in plain words, if anything: why it could not do something.
    pub said: String,
}

/// The live ask: the tool loop against the main model, the web through the app's browser. `say` gets a line a
/// round and a page read, for the chat to show that it works.
pub fn run(
    dir: &std::path::Path,
    conf: &crate::settings::Conf,
    ask: &Ask,
    cancelled: &dyn Fn() -> bool,
    say: &dyn Fn(&str),
) -> Result<Done, String> {
    let Some(topic) = ask.episode.topics.get(ask.at) else {
        return Err("no such topic".to_string());
    };
    let tree = crate::layout::Tree::new(dir)?;
    let model = conf.model.trim().to_string();
    let endpoint = crate::services::llm_endpoint(conf);
    let mut row =
        crate::server_leg::base_row(crate::services::Server::Llm, &model, "POST", "", STEP, STEP);
    row.job = STEP.to_string();
    let offered = crate::tools::plan_tools(ask.step);
    // An outline and a script are one call; research and a change go on until `finish`.
    let one_call = matches!(ask.step, Step::Outline | Step::Script);
    let working = std::cell::RefCell::new(topic.clone());
    let said = std::cell::RefCell::new(String::new());
    let unread: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());

    let mut dial = |messages: &[Message], tools: &[Tool]| -> Result<crate::tool_loop::Turn, String> {
        let sent = crate::llm_tool_refusal_leg::dial_honouring_refusal(
            STEP,
            &endpoint.url,
            Some(tools),
            &|tools| Ok(body(&model, messages, tools)?.to_string()),
            &|body| {
                crate::llm_retry_leg::chat(STEP, &tree, &row, &endpoint, body, cancelled, &|_| {})
            },
            &|_| {},
        )
        .map_err(|why| format!("the call to {model} failed: {why}"))?;
        if !sent.ok() {
            return Err(format!(
                "{model} answered {}: {}",
                sent.status,
                sent.body.trim()
            ));
        }
        let reply = crate::llm_request::reply_from(&sent.content_type, &sent.body)?;
        if !reply.answer().trim().is_empty() {
            *said.borrow_mut() = reply.answer().trim().to_string();
        }
        Ok(crate::tool_loop::Turn {
            content: reply.answer().to_string(),
            finish: one_call,
            calls: reply.tool_calls,
        })
    };
    let mut call = |asked: &ToolCall| -> String {
        if let Some(heard) = apply(&mut working.borrow_mut(), asked) {
            return heard;
        }
        if let (Step::Broll(place), true) = (ask.step, asked.name == Tool::WriteCard.name()) {
            return match keep_card(dir, &mut working.borrow_mut(), *place, &asked.args) {
                Ok(heard) => heard,
                Err(why) => crate::tools::error(&why),
            };
        }
        if asked.name == Tool::Finish.name() {
            // Research is done when every source that could be read has its facts: one was left out of 5 once.
            return match unkept(&working.borrow(), &unread.borrow()) {
                Some(refusal) if matches!(ask.step, Step::Research) => refusal,
                _ => "ok".to_string(),
            };
        }
        match crate::web_browser::run_tool(STEP, &conf.firefox, asked) {
            Some((answer, line)) => {
                if let Some(line) = line {
                    say(&line);
                }
                if answer.starts_with("web_read failed") {
                    if let Ok(url) = crate::web_tools::read_url(&asked.args) {
                        unread.borrow_mut().push(url);
                    }
                }
                answer
            }
            None => crate::tools::error(&format!("{}: no such tool here", asked.name)),
        }
    };
    let messages = vec![
        Message {
            role: "system".to_string(),
            parts: vec![Part::Text(system(ask.step, ask.context))],
        },
        Message {
            role: "user".to_string(),
            parts: vec![Part::Text(user(ask))],
        },
    ];
    let mut done = crate::tool_loop::run(STEP, messages, &offered, &mut dial, &mut call);
    // A script over its length is asked for once more, shorter: it came at twice the length it was asked for.
    let target = plan::target_words(ask.episode, ask.at, ask.style);
    let long = too_long(&working.borrow(), target);
    if let (Step::Script, Some(shorter), false) = (ask.step, long, cancelled()) {
        say(&format!(">>> {STEP}: {shorter}"));
        let mut messages = std::mem::take(&mut done.messages);
        messages.push(Message {
            role: "user".to_string(),
            parts: vec![Part::Text(shorter)],
        });
        done = crate::tool_loop::run(STEP, messages, &offered, &mut dial, &mut call);
    }
    if let crate::tool_loop::Outcome::Failed(why) = done.outcome {
        return Err(why);
    }
    // A link research could not read is marked so, and one it read is not: ▶ leaves the first be.
    if matches!(ask.step, Step::Research) {
        let unread = unread.borrow();
        let failed = |link: &str| {
            unread
                .iter()
                .any(|url| url.trim().trim_end_matches('/') == link.trim().trim_end_matches('/'))
        };
        for source in working.borrow_mut().sources.iter_mut().filter(|source| source.used) {
            source.unread = source.facts.is_empty() && failed(&source.link);
        }
    }
    Ok(Done {
        topic: working.into_inner(),
        said: said.into_inner(),
    })
}
