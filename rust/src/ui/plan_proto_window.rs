//! Plan: the screen of [`crate::plan_proto`] as a tab before Prepare. It is no [`crate::shell::Page`]: the
//! shell's switching passes over a tab it does not know, so the four steps and the run bar are as they were. Two
//! panes: the episode (an overview of its topics, or one topic's research, outline and script) and the chat, which
//! is about whatever is open or selected. Research, Outline and Script ask the model ([`crate::plan_ask`]) on a
//! thread of their own; the plan is kept in the project's `plan.json`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use gtk4 as gtk;

use crate::plan_proto::{self as plan, Episode, Scope, Step};

pub const TAB: &str = "Plan";
pub const TAB_ICON: &str = "x-office-presentation-symbolic";
pub const TIP: &str = "Plan \u{2014} research, outline and script before Prepare";
/// How long the app's own answer takes to show, so the one-job-at-a-time line can be seen.
pub const WORK_MS: u64 = 600;
/// How often the window looks for what a running ask has said.
const POLL_MS: u64 = 200;
pub const NO_PROFILE: &str = "(no profile)";

/// What a running ask sends back to the window.
enum Told {
    Line(String),
    Done(Result<crate::plan_ask::Done, String>),
}

enum Line {
    Me(String),
    Model(String),
    /// What the app counted as changed, the history's depth before it, and the topic to show.
    Change(String, usize, Option<usize>),
}

struct State {
    episode: Episode,
    /// One history for every change, a person's and an answer's alike.
    history: Vec<Episode>,
    scope: Scope,
    /// The topic whose detail is open; `None` is the overview.
    open: Option<usize>,
    /// Above the episode: the series it is of, every episode with its topics.
    series: bool,
    /// What the running ask did last ("read …"), beside the spinner.
    progress: String,
    /// Raised by Stop: the running ask sees it at its next wait.
    stop: Arc<AtomicBool>,
    /// The project folder the plan is kept in.
    dir: std::path::PathBuf,
    /// Changed since it was last written.
    dirty: bool,
    chat: Vec<Line>,
    /// What waits its turn: the words asked, what they were about, and the topic by its id ([`plan::Topic::id`]).
    queue: VecDeque<(String, Scope, Option<u64>)>,
    working: bool,
    stopped: bool,
    /// What is being typed into, so a run of keystrokes is one step of the history.
    typing: Option<String>,
    /// The script the episode was read off, so another project's (or this week's, pasted since) is read anew.
    read_from: String,
    /// What the profile's Script field held as the plan last put it there (or as the plan was read from it): the
    /// plan writes over the field only while it still holds that.
    handed: String,
    /// The chat has said that the field holds a script of the person's own, which the plan leaves alone.
    told_apart: bool,
    /// Its window closed ([`close`]): what still runs is stopped and reaches nothing of the next project.
    closed: bool,
    /// The series as its folders were last read, off the window's thread ([`read_series`]); `None` until then.
    series_read: Option<plan::Series>,
    /// A read of the series under way.
    series_asked: bool,
}

#[derive(Clone)]
struct View {
    state: Rc<RefCell<State>>,
    session: Rc<RefCell<crate::project::Project>>,
    profile: gtk::DropDown,
    painting: Rc<std::cell::Cell<bool>>,
    main: gtk::Box,
    title: gtk::Label,
    back: gtk::Button,
    undo: gtk::Button,
    /// The upper right: the script of what is open.
    script: gtk::Box,
    chat: gtk::Box,
    chat_scroll: gtk::ScrolledWindow,
    /// How many of the chat's lines are already on screen: a line once said stays as it is.
    chat_built: Rc<std::cell::Cell<usize>>,
    /// The episode's whole script as the upper right shows it (its head line and its text), while it shows it.
    script_whole: Rc<RefCell<Option<(String, String)>>>,
}

fn named<W: IsA<gtk::Widget>>(widget: W, name: &str) -> W {
    widget.set_widget_name(name);
    widget
}

fn flat(label: &str, name: &str) -> gtk::Button {
    let button = named(gtk::Button::with_label(label), name);
    button.add_css_class("flat");
    button
}

fn icon(icon: &str, name: &str, tip: &str) -> gtk::Button {
    let button = named(gtk::Button::from_icon_name(icon), name);
    button.add_css_class("flat");
    button.set_tooltip_text(Some(tip));
    button
}

fn dim(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("dim-label");
    label.set_xalign(0.0);
    label.set_wrap(true);
    label
}

fn style() {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        let provider = gtk::CssProvider::new();
        provider.load_from_string(
            ".plan-card { padding: 12px; }\n\
             .plan-broll { padding: 6px; border-radius: 6px; background-color: rgba(53, 132, 228, 0.12); }\n\
             .plan-changed, textview.plan-changed > text { background-color: rgba(246, 211, 45, 0.28); }\n\
             .plan-me { background-color: rgba(53, 132, 228, 0.18); border-radius: 10px; padding: 8px; }\n\
             .plan-model { background-color: alpha(currentColor, 0.07); border-radius: 10px; padding: 8px; }",
        );
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
}

/// A step of the history before a change by hand; a run of typing into one box is one step.
fn step(view: &View, typing: Option<&str>) {
    let mut state = view.state.borrow_mut();
    // Every keystroke is a change to keep, also those after the first of a run (2026-12-03: only a run's first
    // keystroke marked the plan changed, so what was typed after it was never written, and was lost on close).
    state.dirty = true;
    if typing.is_some() && state.typing.as_deref() == typing {
        return;
    }
    state.typing = typing.map(str::to_string);
    let held = state.episode.clone();
    state.history.push(held);
    drop(state);
    view.undo.set_sensitive(true);
}

fn clear(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

/// A box of text that writes into the episode as it is typed in, with no redraw under the cursor.
fn text_box(
    view: &View,
    name: &str,
    text: &str,
    write: impl Fn(&mut Episode, &str) + 'static,
) -> gtk::TextView {
    let text_view = named(gtk::TextView::new(), name);
    text_view.set_wrap_mode(gtk::WrapMode::WordChar);
    text_view.set_top_margin(6);
    text_view.set_bottom_margin(6);
    text_view.set_left_margin(8);
    text_view.set_right_margin(8);
    text_view.buffer().set_text(text);
    let (view, name) = (view.clone(), name.to_string());
    text_view.buffer().connect_changed(move |buffer| {
        step(&view, Some(&name));
        let (from, to) = buffer.bounds();
        write(
            &mut view.state.borrow_mut().episode,
            buffer.text(&from, &to, false).as_str(),
        );
    });
    text_view
}

fn overview(view: &View) {
    let episode = view.state.borrow().episode.clone();
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    list.set_margin_top(12);
    list.set_margin_bottom(12);
    list.set_margin_start(12);
    list.set_margin_end(12);
    for (at, topic) in episode.topics.iter().enumerate() {
        let card = named(
            gtk::Box::new(gtk::Orientation::Vertical, 6),
            &format!("plan-topic-{at}"),
        );
        card.add_css_class("card");
        card.add_css_class("plan-card");

        let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let open = flat(&plan::topic_name(&episode, at), &format!("plan-open-{at}"));
        open.add_css_class("heading");
        if plan::number(&episode, at).is_none() {
            // The few words every episode opens and closes with are no topic of it.
            open.add_css_class("dim-label");
        }
        {
            let view = view.clone();
            open.connect_clicked(move |_| show_topic(&view, at));
        }
        top.append(&open);
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        top.append(&spacer);
        for (glyph, name, tip, act) in [
            ("go-up-symbolic", "up", "Move up", 0),
            ("go-down-symbolic", "down", "Move down", 1),
            ("user-trash-symbolic", "remove", "Remove this topic", 2),
        ] {
            let button = icon(glyph, &format!("plan-{name}-{at}"), tip);
            let view = view.clone();
            button.connect_clicked(move |_| {
                step(&view, None);
                {
                    let mut state = view.state.borrow_mut();
                    match act {
                        0 => plan::move_topic(&mut state.episode, at, false),
                        1 => plan::move_topic(&mut state.episode, at, true),
                        _ => plan::remove_topic(&mut state.episode, at),
                    };
                }
                redraw(&view);
            });
            top.append(&button);
        }
        card.append(&top);

        // The person's own words, one line: what the topic is about. The script is at the upper right.
        let words = plan::brief_words(&topic.brief);
        if !words.is_empty() {
            let input = named(dim(&words), &format!("plan-topic-input-{at}"));
            input.set_lines(1);
            input.set_wrap(false);
            input.set_ellipsize(gtk::pango::EllipsizeMode::End);
            input.remove_css_class("dim-label");
            card.append(&input);
        }
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let face = named(
            dim(&plan::topic_face(topic)),
            &format!("plan-topic-face-{at}"),
        );
        face.add_css_class("caption");
        face.set_hexpand(true);
        foot.append(&face);
        card.append(&foot);

        // Anywhere on the card opens it; its buttons keep their own clicks.
        let click = gtk::GestureClick::new();
        {
            let view = view.clone();
            click.connect_released(move |_, _, _, _| show_topic(&view, at));
        }
        card.add_controller(click);
        list.append(&card);
    }
    let add = flat("+ Topic", "plan-add-topic");
    add.set_halign(gtk::Align::Start);
    {
        let view = view.clone();
        add.connect_clicked(move |_| {
            step(&view, None);
            let at = {
                let mut state = view.state.borrow_mut();
                let at = plan::add_topic(&mut state.episode);
                plan::tell_apart(&mut state.episode);
                at
            };
            show_topic(&view, at);
        });
    }
    list.append(&add);
    list.append(&named(dim(&plan::totals(&episode)), "plan-totals"));
    // What "remember …" kept: the chat scrolls away, these are sent with every later request.
    for (at, rule) in episode.rules.iter().enumerate() {
        list.append(&named(
            dim(&format!("Rule: {rule}")),
            &format!("plan-rule-{at}"),
        ));
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    // The page is as wide as its pane and no wider: what does not fit wraps or is cut, never scrolled to.
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_child(Some(&list));
    view.main.append(&scroll);
}

/// The series above the episode: what it is, and every episode of it with its topics, read off the folders
/// beside the open project as they stand.
/// The series read off the folders beside the project on a thread of its own, and the page drawn again when it
/// is in, where it still shows (first build: read on the window's thread as the page was drawn, a project file
/// opened for every episode).
fn read_series(view: &View) {
    if view.state.borrow().series_asked {
        return;
    }
    view.state.borrow_mut().series_asked = true;
    let dir = crate::startup::open_dir_if_set();
    let (tell, told) = std::sync::mpsc::channel::<plan::Series>();
    std::thread::spawn(move || {
        let _ = tell.send(dir.as_deref().map(plan::series_of).unwrap_or_default());
    });
    let view = view.clone();
    glib::timeout_add_local(Duration::from_millis(50), move || match told.try_recv() {
        Ok(read) => {
            let again = {
                let mut state = view.state.borrow_mut();
                state.series_read = Some(read);
                state.series_asked = false;
                state.series && !state.closed
            };
            if again {
                redraw(&view);
            }
            glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            view.state.borrow_mut().series_asked = false;
            glib::ControlFlow::Break
        }
    });
}

fn series(view: &View) {
    let read = view.state.borrow().series_read.clone();
    let Some(mut held) = read else {
        view.title.set_text("Series");
        view.main.append(&named(dim("Reading the series\u{2026}"), "plan-series-reading"));
        read_series(view);
        return;
    };
    let (held, live) = {
        let state = view.state.borrow();
        // The open episode as the tab holds it, not as its file had it.
        let live = plan::listed(&state.episode.title, true, &state.episode);
        match held.episodes.iter_mut().find(|listed| listed.open) {
            Some(open) => *open = live.clone(),
            None => held.episodes.push(live.clone()),
        }
        if held.name.is_empty() {
            held.name = "Series".to_string();
        }
        // This episode's rules of the series as the tab holds them, then those its other episodes keep.
        let mut rules = state.episode.series_rules.clone();
        for rule in &held.rules {
            if !rules.contains(rule) {
                rules.push(rule.clone());
            }
        }
        (held, rules)
    };
    view.title.set_text(&held.name);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    list.set_margin_top(12);
    list.set_margin_bottom(12);
    list.set_margin_start(12);
    list.set_margin_end(12);

    list.append(&dim("Context of the series"));
    let context = named(
        gtk::Label::new(Some(if held.context.is_empty() {
            "No profile says what this series is yet."
        } else {
            &held.context
        })),
        "plan-series-context",
    );
    context.set_wrap(true);
    context.set_xalign(0.0);
    context.set_selectable(true);
    context.add_css_class("card");
    context.add_css_class("plan-card");
    list.append(&context);
    for (at, rule) in live.iter().enumerate() {
        list.append(&named(
            dim(&format!("Rule: {rule}")),
            &format!("plan-series-rule-{at}"),
        ));
    }

    let topics: usize = held.episodes.iter().map(|each| each.topics.len()).sum();
    list.append(&named(
        dim(&format!(
            "{} episode(s) \u{00b7} {topics} topic(s)",
            held.episodes.len()
        )),
        "plan-series-totals",
    ));
    // The newest first: what was said last week is what this week leans on.
    for (at, listed) in held.episodes.iter().enumerate().rev() {
        let card = named(
            gtk::Box::new(gtk::Orientation::Vertical, 4),
            &format!("plan-episode-{at}"),
        );
        card.add_css_class("card");
        card.add_css_class("plan-card");
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let name = gtk::Label::new(Some(&listed.name));
        name.add_css_class("heading");
        top.append(&name);
        let mut parts = vec![format!("{} topic(s)", listed.topics.len())];
        if listed.seconds > 0 {
            parts.push(crate::sources::length_face(f64::from(listed.seconds)));
        }
        if listed.links > 0 {
            parts.push(format!("{} link(s)", listed.links));
        }
        let face = dim(&if listed.topics.is_empty() {
            "no script".to_string()
        } else {
            parts.join(" \u{00b7} ")
        });
        face.set_hexpand(true);
        top.append(&face);
        if listed.open {
            let open = flat("Open", "plan-episode-open");
            let view = view.clone();
            open.connect_clicked(move |_| {
                view.state.borrow_mut().series = false;
                redraw(&view);
            });
            top.append(&open);
        }
        card.append(&top);
        for topic in &listed.topics {
            let line = dim(topic);
            line.set_wrap(false);
            line.set_ellipsize(gtk::pango::EllipsizeMode::End);
            card.append(&line);
        }
        list.append(&card);
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    // The page is as wide as its pane and no wider: what does not fit wraps or is cut, never scrolled to.
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_child(Some(&list));
    view.main.append(&scroll);
}

fn show_topic(view: &View, topic: usize) {
    {
        let mut state = view.state.borrow_mut();
        state.series = false;
        state.open = Some(topic);
        state.scope = Scope::Topic(topic);
        }
    redraw(view);
}

/// A topic: its name, the person's input (words and links together), the outline, and what was read. The
/// script it leads to is at the upper right.
fn detail(view: &View, at: usize) {
    let Some(topic) = view.state.borrow().episode.topics.get(at).cloned() else {
        return;
    };
    let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page.set_margin_top(12);
    page.set_margin_bottom(12);
    page.set_margin_start(12);
    page.set_margin_end(12);

    let name = named(gtk::Entry::new(), "plan-topic-title");
    name.set_text(&topic.title);
    {
        let view = view.clone();
        name.connect_changed(move |entry| {
            step(&view, Some("plan-topic-title"));
            if let Some(topic) = view.state.borrow_mut().episode.topics.get_mut(at) {
                topic.title = entry.text().to_string();
            }
        });
    }
    page.append(&name);

    page.append(&dim("Input"));
    let brief = text_box(view, "plan-brief", &topic.brief, move |episode, text| {
        if let Some(topic) = episode.topics.get_mut(at) {
            topic.brief = text.to_string();
            // A link written here is a source; one taken out is none any more.
            plan::sync_links(topic);
        }
    });
    brief.set_tooltip_text(Some(
        "What the topic is about, what you think of it, and its links. Your words outrank the links.",
    ));
    brief.set_size_request(-1, 160);
    let frame = gtk::Frame::new(None);
    frame.set_child(Some(&brief));
    page.append(&frame);

    page.append(&dim("Outline"));
    let outline = text_box(
        view,
        "plan-outline",
        &plan::outline_text(&topic.outline),
        move |episode, text| {
            if let Some(topic) = episode.topics.get_mut(at) {
                topic.outline = plan::outline_from(text);
            }
        },
    );
    outline.set_tooltip_text(Some(
        "A line a bullet, a sub-bullet two spaces in. Clear it and \u{25b6} writes it, and the script, anew.",
    ));
    outline.set_size_request(-1, 160);
    let frame = gtk::Frame::new(None);
    frame.set_child(Some(&outline));
    page.append(&frame);

    // What research read, folded: a source with its facts, a tick to leave it out of the outline and the script.
    let read: Vec<&plan::Source> = topic
        .sources
        .iter()
        .filter(|source| !source.facts.is_empty())
        .collect();
    if !read.is_empty() {
        let facts: usize = read.iter().map(|source| source.facts.len()).sum();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
        for (place, source) in read.iter().enumerate() {
            // A long link is cut in its middle: at its full width it made the whole page scroll sideways.
            let used = named(gtk::CheckButton::new(), &format!("plan-source-{place}"));
            let link = gtk::Label::new(Some(&source.link));
            link.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            link.set_xalign(0.0);
            link.set_hexpand(true);
            link.set_tooltip_text(Some(&source.link));
            used.set_child(Some(&link));
            used.set_active(source.used);
            used.set_tooltip_text(Some("Untick to leave it out of the outline and the script"));
            let view = view.clone();
            let of = source.link.clone();
            used.connect_toggled(move |check| {
                step(&view, None);
                if let Some(source) = view
                    .state
                    .borrow_mut()
                    .episode
                    .topics
                    .get_mut(at)
                    .and_then(|topic| topic.sources.iter_mut().find(|held| held.link == of))
                {
                    source.used = check.is_active();
                }
            });
            list.append(&used);
            let mut kept = vec![source.title.clone()];
            kept.extend(source.facts.iter().map(|fact| format!("\u{2022} {fact}")));
            let facts = named(dim(&kept.join("\n")), &format!("plan-facts-{place}"));
            facts.set_selectable(true);
            facts.set_margin_start(28);
            facts.add_css_class("caption");
            list.append(&facts);
        }
        let expander = named(
            gtk::Expander::new(Some(&format!(
                "Read \u{00b7} {} sources \u{00b7} {facts} facts",
                read.len()
            ))),
            "plan-read",
        );
        expander.set_child(Some(&list));
        page.append(&expander);
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    // The page is as wide as its pane and no wider: what does not fit wraps or is cut, never scrolled to.
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_child(Some(&page));
    view.main.append(&scroll);
}

/// The upper right: the script of what is open. A topic's is written there, paragraph by paragraph; the
/// episode's is every topic's in a row, as the profile's Script field holds it.
fn script_pane(view: &View) {
    let (episode, open, above) = {
        let state = view.state.borrow();
        (state.episode.clone(), state.open, state.series)
    };
    if above {
        clear(&view.script);
        *view.script_whole.borrow_mut() = None;
        return;
    }
    let Some((at, topic)) = open.and_then(|at| episode.topics.get(at).map(|topic| (at, topic))) else {
        let whole = plan::script_text(&episode);
        let seconds: u32 = episode.topics.iter().map(plan::topic_seconds).sum();
        // The words said, as a topic counts them: a B-ROLL mark is not read out.
        let words: usize = episode
            .topics
            .iter()
            .flat_map(|topic| &topic.beats)
            .map(|beat| beat.say.split_whitespace().count())
            .sum();
        let head = format!(
            "Script \u{00b7} {words} words \u{00b7} {}",
            crate::sources::length_face(f64::from(seconds))
        );
        // The whole script is one long text, and laying it out is what a redraw of the overview costs most
        // (25 ms a thousand words on the machine it was measured on): while it reads the same it is left as it
        // is, where it is scrolled to, whatever else on the page was drawn again.
        let shown = Some((head.clone(), whole.clone()));
        if *view.script_whole.borrow() == shown {
            return;
        }
        clear(&view.script);
        *view.script_whole.borrow_mut() = shown;
        view.script
            .append(&named(dim(&head), "plan-script-head"));
        let text = named(
            gtk::Label::new(Some(if whole.trim().is_empty() {
                "No topic has a script yet."
            } else {
                &whole
            })),
            "plan-script-whole",
        );
        text.set_wrap(true);
        text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        text.set_xalign(0.0);
        text.set_selectable(true);
        if whole.trim().is_empty() {
            text.add_css_class("dim-label");
        }
        view.script.append(&text);
        return;
    };
    clear(&view.script);
    *view.script_whole.borrow_mut() = None;
    let words: usize = topic
        .beats
        .iter()
        .map(|beat| beat.say.split_whitespace().count())
        .sum();
    view.script.append(&named(
        dim(&format!(
            "Script \u{00b7} {words} words \u{00b7} {}",
            crate::sources::length_face(f64::from(plan::topic_seconds(topic)))
        )),
        "plan-script-head",
    ));
    let paragraphs = topic.beats.len();
    let brolls_at = |after: usize| {
        topic
            .brolls
            .iter()
            .enumerate()
            .filter(move |(_, broll)| broll.after.min(paragraphs) == after)
            .map(|(place, broll)| broll_block(view, at, place, broll))
            .collect::<Vec<_>>()
    };
    for block in brolls_at(0) {
        view.script.append(&block);
    }
    for (place, beat) in topic.beats.iter().enumerate() {
        let say = text_box(
            view,
            &format!("plan-say-{at}-{place}"),
            &beat.say,
            move |episode, text| {
                if let Some(beat) = episode
                    .topics
                    .get_mut(at)
                    .and_then(|topic| topic.beats.get_mut(place))
                {
                    beat.say = text.to_string();
                }
            },
        );
        say.set_hexpand(true);
        if beat.changed {
            say.add_css_class("plan-changed");
        }
        // The paragraph the cursor is in is what the chat is about, and what an answer may change.
        let focus = gtk::EventControllerFocus::new();
        {
            let view = view.clone();
            focus.connect_enter(move |focus| {
                view.state.borrow_mut().scope = Scope::Beat(at, place);
                if let Some(widget) = focus.widget() {
                    widget.remove_css_class("plan-changed");
                }
            });
        }
        say.add_controller(focus);
        let frame = gtk::Frame::new(None);
        frame.set_child(Some(&say));
        // One click puts a piece of B-roll after this paragraph.
        let mark = icon(
            "insert-image-symbolic",
            &format!("plan-add-broll-{place}"),
            "Add B-roll after this paragraph",
        );
        mark.set_valign(gtk::Align::Start);
        {
            let view = view.clone();
            mark.connect_clicked(move |_| {
                step(&view, None);
                if let Some(topic) = view.state.borrow_mut().episode.topics.get_mut(at) {
                    topic.brolls.push(plan::Broll {
                        after: place + 1,
                        ..Default::default()
                    });
                }
                redraw(&view);
            });
        }
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        frame.set_hexpand(true);
        row.append(&frame);
        row.append(&mark);
        view.script.append(&row);
        for block in brolls_at(place + 1) {
            view.script.append(&block);
        }
    }
    let add = flat("+ Paragraph", "plan-add-paragraph");
    add.set_halign(gtk::Align::Start);
    {
        let view = view.clone();
        add.connect_clicked(move |_| {
            step(&view, None);
            if let Some(topic) = view.state.borrow_mut().episode.topics.get_mut(at) {
                topic.beats.push(plan::Beat::default());
            }
            redraw(&view);
        });
    }
    view.script.append(&add);
}

thread_local! {
    /// Each card's still, by its file and when that was written: drawn once, not at every redraw of the page.
    static STILLS: RefCell<std::collections::HashMap<(std::path::PathBuf, Option<std::time::SystemTime>), gtk::gdk::Texture>> =
        RefCell::new(std::collections::HashMap::new());
}

/// A card as its file shows it when nothing plays it, small; rendered once per file as it is on disk (first
/// build: rendered from the file at every redraw, on the window's thread).
fn still_of(path: &std::path::Path) -> Option<gtk::gdk::Texture> {
    let key = (
        path.to_path_buf(),
        std::fs::metadata(path).and_then(|held| held.modified()).ok(),
    );
    if let Some(held) = STILLS.with(|stills| stills.borrow().get(&key).cloned()) {
        return Some(held);
    }
    let still = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 128, 72, true).ok()?;
    let texture = gtk::gdk::Texture::for_pixbuf(&still);
    STILLS.with(|stills| stills.borrow_mut().insert(key, texture.clone()));
    Some(texture)
}

/// A piece of B-roll where it stands in the script: what it shows, in the person's words, and the card once drawn.
fn broll_block(view: &View, at: usize, place: usize, broll: &plan::Broll) -> gtk::Widget {
    let block = named(
        gtk::Box::new(gtk::Orientation::Horizontal, 8),
        &format!("plan-broll-{place}"),
    );
    block.add_css_class("plan-broll");
    let mark = gtk::Label::new(Some("B-ROLL"));
    mark.add_css_class("caption-heading");
    mark.set_valign(gtk::Align::Start);
    block.append(&mark);
    let about = text_box(
        view,
        &format!("plan-broll-about-{place}"),
        &broll.about,
        move |episode, text| {
            if let Some(broll) = episode
                .topics
                .get_mut(at)
                .and_then(|topic| topic.brolls.get_mut(place))
            {
                broll.about = text.to_string();
                // Described anew, it is drawn anew.
                broll.file.clear();
                broll.seconds = 0.0;
            }
        },
    );
    about.set_tooltip_text(Some("What it shows. \u{25b6} draws it as an animated card."));
    about.set_hexpand(true);
    about.set_valign(gtk::Align::Start);
    block.append(&about);
    if !broll.file.is_empty() {
        // The card as it ends, which is what its file shows when nothing plays it.
        let path = plan::card_path(&view.state.borrow().dir, &broll.file);
        if let Some(still) = still_of(&path) {
            let picture = gtk::Picture::for_paintable(&still);
            picture.set_size_request(128, 72);
            picture.set_can_shrink(false);
            picture.set_valign(gtk::Align::Start);
            picture.set_tooltip_text(Some(&format!(
                "{} \u{00b7} {}",
                broll.file,
                crate::sources::length_face(broll.seconds)
            )));
            block.append(&picture);
        }
    }
    let gone = icon(
        "user-trash-symbolic",
        &format!("plan-broll-remove-{place}"),
        "Take it out of the script; a drawn card stays in the assets folder",
    );
    gone.set_valign(gtk::Align::Start);
    {
        let view = view.clone();
        gone.connect_clicked(move |_| {
            step(&view, None);
            if let Some(topic) = view.state.borrow_mut().episode.topics.get_mut(at) {
                if place < topic.brolls.len() {
                    topic.brolls.remove(place);
                }
            }
            redraw(&view);
        });
    }
    block.append(&gone);
    block.upcast()
}

/// The chat as it stands: what was said since it was last drawn is added below what is there, and the rest is
/// left as it is (2026-12-20: every line was built and laid out again at each message, each step's start and
/// each answer, so a long chat held the window's thread longer with every line; a line now costs what one line
/// costs, and a line being read keeps its selection).
fn chat(view: &View) {
    let state = view.state.borrow();
    let mut built = view.chat_built.get();
    if built > state.chat.len() {
        // Another project's chat: from its first line.
        clear(&view.chat);
        built = 0;
    }
    // The working line is the last one: taken out here, and put back below what is new.
    if let Some(row) = named_in(view.chat.upcast_ref(), "plan-working-row") {
        view.chat.remove(&row);
    }
    for (at, line) in state.chat.iter().enumerate().skip(built) {
        match line {
            Line::Me(text) | Line::Model(text) => {
                let mine = matches!(line, Line::Me(_));
                let said = gtk::Label::new(Some(text));
                said.set_wrap(true);
                said.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                said.set_max_width_chars(36);
                said.set_xalign(0.0);
                said.set_selectable(true);
                said.add_css_class(if mine { "plan-me" } else { "plan-model" });
                said.set_widget_name(&format!("plan-said-{at}"));
                said.set_halign(if mine {
                    gtk::Align::End
                } else {
                    gtk::Align::Start
                });
                view.chat.append(&said);
            }
            Line::Change(what, _, topic) => {
                let row = named(
                    gtk::Box::new(gtk::Orientation::Horizontal, 6),
                    &format!("plan-change-{at}"),
                );
                let said = dim(what);
                said.set_max_width_chars(30);
                said.set_hexpand(true);
                row.append(&said);
                let undo = flat("Undo", &format!("plan-change-undo-{at}"));
                {
                    let view = view.clone();
                    undo.connect_clicked(move |_| undo_one(&view));
                }
                row.append(&undo);
                if let Some(topic) = *topic {
                    let show = flat("Show", &format!("plan-change-show-{at}"));
                    let view = view.clone();
                    show.connect_clicked(move |_| show_topic(&view, topic));
                    row.append(&show);
                }
                view.chat.append(&row);
            }
        }
    }
    view.chat_built.set(state.chat.len());
    // Only the last change can be taken back here; older ones through the history's own button. Which one that
    // is moves with every change, so each line's Undo is set again.
    let depth = state.history.len();
    let mut row = view.chat.first_child();
    while let Some(each) = row {
        let at = each
            .widget_name()
            .strip_prefix("plan-change-")
            .and_then(|at| at.parse::<usize>().ok());
        if let Some(Line::Change(_, before, _)) = at.and_then(|at| state.chat.get(at)) {
            if let Some(undo) = named_in(&each, &format!("plan-change-undo-{}", at.unwrap_or(0))) {
                undo.set_sensitive(depth == before + 1);
            }
        }
        row = each.next_sibling();
    }
    if state.working {
        let row = named(
            gtk::Box::new(gtk::Orientation::Horizontal, 6),
            "plan-working-row",
        );
        let spinner = gtk::Spinner::new();
        spinner.start();
        row.append(&spinner);
        let said = named(dim(&working_line(&state)), "plan-working");
        said.set_max_width_chars(30);
        said.set_hexpand(true);
        row.append(&said);
        view.chat.append(&row);
    }
    drop(state);
    // The newest line is the one to read.
    let scroll = view.chat_scroll.clone();
    glib::idle_add_local_once(move || {
        let adjustment = scroll.vadjustment();
        adjustment.set_value(adjustment.upper());
    });
}

/// What a running step is doing, and how many wait behind it.
fn working_line(state: &State) -> String {
    let doing = if state.progress.is_empty() {
        "working\u{2026}".to_string()
    } else {
        state.progress.clone()
    };
    match state.queue.len() {
        0 => doing,
        waiting => format!("{doing} \u{00b7} {waiting} waiting"),
    }
}

/// The working line said anew, the rest of the chat as it is: it can be scrolled back and read while a step runs
/// (first build: the whole chat was built again every 200 ms, scrolled to its end and its selection lost).
fn paint_working(view: &View) {
    let line = working_line(&view.state.borrow());
    match named_in(view.chat.upcast_ref(), "plan-working").and_then(|said| said.downcast::<gtk::Label>().ok()) {
        Some(said) => said.set_text(&line),
        None => chat(view),
    }
}

fn undo_one(view: &View) {
    {
        let mut state = view.state.borrow_mut();
        let Some(before) = state.history.pop() else {
            return;
        };
        state.episode = before;
        state.dirty = true;
        if state
            .open
            .is_some_and(|topic| topic >= state.episode.topics.len())
        {
            state.open = None;
            state.scope = Scope::Episode;
        }
    }
    redraw(view);
}

/// The box being typed in on the page, by its name, and where its cursor is: what [`redraw`] puts back.
fn typed_in(view: &View) -> Option<(String, i32)> {
    let mut at = view.main.root()?.focus()?;
    loop {
        let name = at.widget_name();
        if name.starts_with("plan-") && (at.is_ancestor(&view.main) || at.is_ancestor(&view.script)) {
            if let Some(text) = at.downcast_ref::<gtk::TextView>() {
                return Some((name.to_string(), text.buffer().cursor_position()));
            }
            if let Some(entry) = at.downcast_ref::<gtk::Entry>() {
                return Some((name.to_string(), entry.position()));
            }
        }
        at = at.parent()?;
    }
}

fn named_in(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if node.widget_name() == name {
        return Some(node.clone());
    }
    let mut child = node.first_child();
    while let Some(each) = child {
        if let Some(found) = named_in(&each, name) {
            return Some(found);
        }
        child = each.next_sibling();
    }
    None
}

/// The box typed in before a redraw, typed in again: focus and cursor where they were (first build: an answer
/// landing redrew the page under the person's fingers, and the cursor was gone mid-word).
fn type_on(view: &View, name: &str, cursor: i32) {
    let Some(found) = named_in(view.main.upcast_ref(), name).or_else(|| named_in(view.script.upcast_ref(), name))
    else {
        return;
    };
    if let Some(text) = found.downcast_ref::<gtk::TextView>() {
        let buffer = text.buffer();
        let place = buffer.iter_at_offset(cursor.min(buffer.char_count()));
        buffer.place_cursor(&place);
        text.grab_focus();
    } else if let Some(entry) = found.downcast_ref::<gtk::Entry>() {
        entry.grab_focus_without_selecting();
        entry.set_position(cursor);
    }
}

fn redraw(view: &View) {
    let typing = typed_in(view);
    clear(&view.main);
    let (open, above) = {
        let mut state = view.state.borrow_mut();
        state.typing = None;
        if state
            .open
            .is_some_and(|topic| topic >= state.episode.topics.len())
        {
            state.open = None;
        }
        if state.series {
            state.open = None;
            state.scope = Scope::Series;
        } else if state.open.is_none() {
            state.scope = Scope::Episode;
        }
        (state.open, state.series)
    };
    {
        let state = view.state.borrow();
        view.title.set_text(&match open {
            Some(topic) => format!(
                "{} \u{25b8} {}",
                state.episode.title,
                plan::scope_face(&state.episode, Scope::Topic(topic))
            ),
            None => state.episode.title.clone(),
        });
        view.undo.set_sensitive(!state.history.is_empty());
    }
    // One level up each time: a topic's detail, the episode's overview, the series.
    view.back.set_visible(!above);
    // The profile is the episode's: chosen on its overview, not from inside one of its topics or the series.
    view.profile.set_visible(!above && open.is_none());
    view.back.set_label(if open.is_some() {
        "\u{2190} Overview"
    } else {
        "\u{2190} Series"
    });
    match (above, open) {
        (true, _) => series(view),
        (false, Some(topic)) => detail(view, topic),
        (false, None) => overview(view),
    }
    script_pane(view);
    chat(view);
    if let Some((name, cursor)) = typing {
        type_on(view, &name, cursor);
    }
}

/// One job at a time, as one local model allows: a message waits its turn, and says so.
fn send(view: &View, text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    {
        let mut state = view.state.borrow_mut();
        let scope = state.scope;
        let id = scope
            .topic()
            .and_then(|at| state.episode.topics.get(at))
            .map(|topic| topic.id);
        state.chat.push(Line::Me(text.to_string()));
        state.queue.push_back((text.to_string(), scope, id));
    }
    if view.state.borrow().working {
        chat(view);
    } else {
        work(view);
    }
}

fn work(view: &View) {
    let Some((asked, scope, id)) = view.state.borrow_mut().queue.pop_front() else {
        return;
    };
    // A job for a topic finds it by what it is, not where it was: topics may have moved since it was queued, and
    // one removed takes its jobs with it.
    let scope = match id {
        None => scope,
        Some(id) => {
            let now = view
                .state
                .borrow()
                .episode
                .topics
                .iter()
                .position(|topic| topic.id == id);
            match (now, scope) {
                (None, _) => return work(view),
                (Some(at), Scope::Beat(_, beat)) => Scope::Beat(at, beat),
                (Some(at), _) => Scope::Topic(at),
            }
        }
    };
    {
        let mut state = view.state.borrow_mut();
        state.working = true;
        state.stopped = false;
        state.progress.clear();
        state.stop = Arc::new(AtomicBool::new(false));
    }
    // Inside a topic, a step's name or a change in the person's words is the model's; the rest is the app's own.
    let job = scope
        .topic()
        .and_then(|topic| plan::step_of(&asked).map(|step| (topic, step)));
    if let Some((topic, step)) = job {
        ask_model(view, scope, topic, step);
        return;
    }
    chat(view);
    let view = view.clone();
    glib::timeout_add_local_once(Duration::from_millis(WORK_MS), move || {
        {
            let mut state = view.state.borrow_mut();
            state.working = false;
            if state.stopped {
                state.chat.push(Line::Model("Stopped.".to_string()));
            } else {
                let before = state.episode.clone();
                let depth = state.history.len();
                let reply = plan::answer(&mut state.episode, scope, &asked);
                state.chat.push(Line::Model(reply.said));
                if let Some(change) = reply.change {
                    state.dirty = true;
                    state.history.push(before);
                    state.chat.push(Line::Change(change, depth, scope.topic()));
                }
            }
        }
        redraw(&view);
        work(&view);
    });
}

/// The steps still queued for a topic, dropped: one that could not run leaves the next nothing to work from.
fn drop_rest(view: &View, id: u64) {
    view.state
        .borrow_mut()
        .queue
        .retain(|(_, _, held)| *held != Some(id));
}

/// A line of the chat from the app, and the next job.
fn finish_job(view: &View, said: Option<String>) {
    {
        let mut state = view.state.borrow_mut();
        state.working = false;
        state.progress.clear();
        if let Some(said) = said {
            say_status(&said);
            state.chat.push(Line::Model(said));
        }
    }
    redraw(view);
    paint_bar();
    work(view);
}

/// One step of a topic asked of the model, on a thread of its own; the window looks for what it says.
fn ask_model(view: &View, scope: Scope, at: usize, step: Step) {
    let (episode, dir, stop) = {
        let state = view.state.borrow();
        (state.episode.clone(), state.dir.clone(), state.stop.clone())
    };
    let Some(topic) = episode.topics.get(at).cloned() else {
        return finish_job(view, None);
    };
    let id = topic.id;
    if let Some(why) = plan::not_ready(&topic, &step) {
        drop_rest(view, id);
        return finish_job(view, Some(why.to_string()));
    }
    let conf = crate::settings::from_environment()
        .and_then(|paths| crate::settings::read(&paths).ok())
        .unwrap_or_default();
    let context = plan::context_without_script(&view.session.borrow().context);
    // A change asked with the cursor in a paragraph is about that paragraph.
    let step = match (step, scope) {
        (Step::Revise(asked), Scope::Beat(_, beat)) => {
            Step::Revise(format!("(about paragraph {} of the script) {asked}", beat + 1))
        }
        (step, _) => step,
    };
    let doing = format!(
        "{} \u{00b7} {}\u{2026}",
        step.name(),
        plan::topic_name(&episode, at)
    );
    say_status(&doing);
    view.state.borrow_mut().progress = doing;
    chat(view);
    paint_bar();
    let (tell, told) = std::sync::mpsc::channel::<Told>();
    {
        let mut episode = episode.clone();
        std::thread::spawn(move || {
            let style = plan::style_of(&dir);
            // A rule of the series said in another episode of it holds here too.
            for rule in plan::series_of(&dir).rules {
                if !episode.series_rules.contains(&rule) {
                    episode.series_rules.push(rule);
                }
            }
            let ask = crate::plan_ask::Ask {
                episode: &episode,
                at,
                step: &step,
                context: &context,
                style: &style,
            };
            let lines = tell.clone();
            let done = crate::plan_ask::run(
                &dir,
                &conf,
                &ask,
                &|| stop.load(Ordering::Relaxed),
                &|line| {
                    let _ = lines.send(Told::Line(line.to_string()));
                },
            );
            let _ = tell.send(Told::Done(done));
        });
    }
    let view = view.clone();
    glib::timeout_add_local(Duration::from_millis(POLL_MS), move || {
        // Its window closed: the step was stopped; it ends here, the next window's bar and status untouched.
        if view.state.borrow().closed {
            let over = matches!(
                told.try_recv(),
                Ok(Told::Done(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected)
            );
            if over {
                view.state.borrow_mut().working = false;
                return glib::ControlFlow::Break;
            }
            return glib::ControlFlow::Continue;
        }
        let mut ended = None;
        let mut gone = false;
        let mut heard = false;
        loop {
            let said = match told.try_recv() {
                Ok(said) => said,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    gone = true;
                    break;
                }
            };
            match said {
                Told::Line(line) => {
                    // ">>> plan: read https://…" is shown as "read https://…".
                    let line = line
                        .trim_start_matches(">>> ")
                        .trim_start_matches(crate::plan_ask::STEP)
                        .trim_start_matches(": ")
                        .to_string();
                    // In the window's log and on its status line, as every step's web reads are.
                    crate::ui::window::log_line(&format!(">>> {}: {line}", crate::plan_ask::STEP));
                    say_status(&line);
                    view.state.borrow_mut().progress = line;
                    heard = true;
                }
                Told::Done(done) => ended = Some(done),
            }
        }
        // The ask's thread ended without an answer (it panicked): said, rather than "working…" for ever.
        if ended.is_none() && gone {
            ended = Some(Err("the step stopped without an answer".to_string()));
        }
        let Some(done) = ended else {
            if heard {
                paint_working(&view);
            }
            return glib::ControlFlow::Continue;
        };
        let stopped = view.state.borrow().stopped;
        let said = match done {
            _ if stopped => Some("Stopped.".to_string()),
            Err(why) => {
                drop_rest(&view, id);
                Some(format!("That did not work: {why}"))
            }
            Ok(done) => {
                let mut state = view.state.borrow_mut();
                // The topic the step was asked of, wherever it is now: moved or renamed meanwhile, it is still
                // the one (first build: a topic moved sent the answer to another, one renamed lost it); removed,
                // it is gone. What the step wrote is put on the topic as it is NOW, so what was typed while it
                // ran stays.
                let now = state.episode.topics.iter().position(|held| held.id == id);
                let merged = now.map(|now| {
                    let mut merged = state.episode.topics[now].clone();
                    plan::take_answer(&mut merged, &topic, &done.topic);
                    (now, merged)
                });
                let change = merged.as_ref().and_then(|(now, merged)| {
                    crate::plan_ask::change(&state.episode.topics[*now], merged)
                });
                match (change, merged) {
                    (Some(change), Some((now, merged))) => {
                        let before = state.episode.clone();
                        let depth = state.history.len();
                        state.history.push(before);
                        state.episode.topics[now] = merged;
                        state.dirty = true;
                        if !done.said.is_empty() {
                            state.chat.push(Line::Model(done.said));
                        }
                        say_status(&change);
                        state.chat.push(Line::Change(change, depth, Some(now)));
                        None
                    }
                    _ if done.said.is_empty() => Some("Nothing was changed.".to_string()),
                    _ => Some(done.said),
                }
            }
        };
        keep(&view);
        finish_job(&view, said);
        glib::ControlFlow::Break
    });
}

/// F0.10: a renaming Save moved the project to `dir`. The plan is kept there from now on, what was typed and not
/// written yet with it, and the tab shown again does not read the moved plan over what is on screen (first
/// build: the plan kept its old folder, so typing after the Save made that folder anew and was gone from the
/// project).
pub fn rehome(dir: &std::path::Path) {
    let Some(view) = view_shown() else {
        return;
    };
    let script = script_of(&view.session);
    let mut state = view.state.borrow_mut();
    state.dir = dir.to_path_buf();
    state.read_from = read_key(dir, &script);
}

/// The window closing, on quit and before Open or New build the next one: the plan is written into its own
/// folder, a step still asked is stopped and nothing waits, and nothing of it reaches the next project's window
/// (first build: the closed window's step ran on out of ⏹'s reach, its answer could be written into the next
/// project's Script field, its lines took the next window's status line, and its timer ran for ever).
pub fn close() {
    let Some(view) = view_shown() else {
        return;
    };
    keep(&view);
    let mut state = view.state.borrow_mut();
    state.closed = true;
    state.stopped = true;
    state.stop.store(true, Ordering::Relaxed);
    state.queue.clear();
}

/// Whatever is changed and not written yet, written now: the tab left.
pub fn flush() {
    if let Some(view) = view_shown() {
        keep(&view);
    }
}

/// The plan written into the project, where it changed.
fn keep(view: &View) {
    let mut state = view.state.borrow_mut();
    if !state.dirty {
        return;
    }
    state.dirty = false;
    let dir = state.dir.clone();
    match plan::save(&dir, &state.episode) {
        // From here the plan is what the tab reads, so it is not read anew over what is on screen.
        Ok(()) => {
            state.read_from = dir.display().to_string();
            drop(state);
            follow_into_profile(view);
        }
        Err(why) => state
            .chat
            .push(Line::Model(format!("The plan could not be saved: {why}"))),
    }
}

/// The profiles to choose from, and the project's own shown as chosen.
fn paint_profile(view: &View) {
    view.painting.set(true);
    let names = crate::ui::profile_form::names();
    let mut faces: Vec<&str> = vec![NO_PROFILE];
    faces.extend(names.iter().map(String::as_str));
    view.profile
        .set_model(Some(&gtk::StringList::new(&faces)));
    let chosen = crate::ui::profile_form::chosen();
    let at = chosen
        .and_then(|name| names.iter().position(|held| *held == name))
        .map_or(0, |at| at + 1);
    view.profile.set_selected(at as u32);
    view.painting.set(false);
}

/// What the chat says, once, where the Script field holds a script the person put there, which the plan leaves.
pub const LEFT_APART: &str =
    "The Script field on Prepare holds a script written there: Plan leaves it, and keeps its own.";

/// The plan's script in the profile's Script field, where Prepare and Cut read it, whenever it changes: there is
/// no step to hand it on. A plan with no script yet leaves a pasted one alone, and so does a plan whose script the
/// field no longer holds: a script put there since, on Prepare, is the person's, and the chat says once that the
/// plan leaves it (first build: the plan wrote over it at its next change). A profile with no Script field, or
/// none, has nowhere to take it.
fn follow_into_profile(view: &View) {
    if view.state.borrow().closed {
        return;
    }
    let script = plan::script_text(&view.state.borrow().episode);
    if script.trim().is_empty() {
        return;
    }
    let held = script_of(&view.session);
    let mut state = view.state.borrow_mut();
    if held == script {
        state.handed = script;
        state.told_apart = false;
        return;
    }
    if !held.trim().is_empty() && held != state.handed {
        if !state.told_apart {
            state.told_apart = true;
            state.chat.push(Line::Model(LEFT_APART.to_string()));
            drop(state);
            chat(view);
        }
        return;
    }
    drop(state);
    if crate::ui::profile_form::put_value("script", script.clone()).is_ok() {
        view.state.borrow_mut().handed = script;
    }
}

/// What the Script field holds as the plan put it there: the plan's own script where the project keeps a plan,
/// else the script the episode was just read from.
fn handed_of(dir: &std::path::Path, script: &str, episode: &Episode) -> String {
    if dir.join(plan::PLAN_FILE).exists() {
        plan::script_text(episode)
    } else {
        script.to_string()
    }
}

/// The open project's script, as it is pasted into the profile's Script field today.
fn script_of(session: &RefCell<crate::project::Project>) -> String {
    session
        .borrow()
        .profile
        .as_ref()
        .and_then(|profile| profile.values.get("script").cloned())
        .unwrap_or_default()
}

/// The episode the tab shows: the project's plan; with none, its script cut into topics.
fn episode_of(dir: &std::path::Path, script: &str) -> Episode {
    let mut episode = plan::load(dir).unwrap_or_else(|| {
        let title = dir
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Episode".to_string());
        plan::from_script(&title, script)
    });
    plan::tell_apart(&mut episode);
    episode
}

/// What the episode on screen was read from: another project, or a script pasted since with no plan kept, is
/// read anew.
fn read_key(dir: &std::path::Path, script: &str) -> String {
    if dir.join(plan::PLAN_FILE).exists() {
        dir.display().to_string()
    } else {
        format!("{}\n{script}", dir.display())
    }
}

thread_local! {
    /// The page's view: the window's ▶ and ⏹ reach it here, and a snapshot opens a topic on it.
    static SHOWN: RefCell<Option<View>> = const { RefCell::new(None) };
    /// The window's run bar, as [`wire_tab`] was handed it.
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
    static ON_PLAN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The window's run bar as Plan uses it while its tab shows.
pub struct Bar {
    pub play: gtk::Button,
    pub stop: gtk::Button,
    pub status: gtk::Label,
    /// A step of another tab under way: one model serves both, so Plan's ▶ waits for it.
    pub running: Rc<dyn Fn() -> bool>,
}

fn other_running() -> bool {
    BAR.with(|bar| bar.borrow().as_ref().is_some_and(|bar| (bar.running)()))
}

pub const RUN_TIP: &str = "Run what the open topic still needs; on the overview, every topic's";
pub const BUSY_ELSEWHERE: &str = "Plan is still working \u{2014} stop it on its tab first (\u{23f9})";
pub const NOTHING_TO_RUN: &str = "nothing to run \u{2014} clear an outline to have it and its script written anew";

fn view_shown() -> Option<View> {
    SHOWN.with(|shown| shown.borrow().clone())
}

fn say_status(text: &str) {
    BAR.with(|bar| {
        if let Some(bar) = bar.borrow().as_ref() {
            bar.status.set_text(text);
        }
    });
}

/// The run bar as Plan draws it while its tab shows: ▶ starts a step, ⏹ is live while one runs.
fn paint_bar() {
    if !ON_PLAN.with(std::cell::Cell::get) {
        return;
    }
    let working = view_shown().is_some_and(|view| view.state.borrow().working);
    let other = other_running();
    BAR.with(|bar| {
        if let Some(bar) = bar.borrow().as_ref() {
            bar.play.set_icon_name(crate::run::PLAY_ICON);
            bar.play.set_tooltip_text(Some(RUN_TIP));
            bar.play.set_sensitive(!working && !other);
            // ⏹ stops what runs: Plan's step, or the other tab's run (first build: on Plan ⏹ was Plan's alone).
            bar.stop.set_sensitive(working || other);
            // ↺ Reset takes a step's files away: none of them are Plan's, so it rests here.
            if let Some(reset) = bar.stop.next_sibling() {
                reset.set_sensitive(false);
            }
        }
    });
}

/// The window's ▶, asked first: on Plan it runs Plan's step and the shell's own press is not made; on another
/// tab it is refused while Plan still works, since one model serves both.
pub fn takes_run() -> bool {
    let Some(view) = view_shown() else {
        return false;
    };
    if !ON_PLAN.with(std::cell::Cell::get) {
        let busy = view.state.borrow().working;
        if busy {
            say_status(BUSY_ELSEWHERE);
        }
        return busy;
    }
    // A step of another tab still runs: Plan's waits, as theirs waits for Plan's (first build: one way only).
    if other_running() {
        say_status(crate::add_sources::RUN_REFUSAL);
        return true;
    }
    press_run(&view);
    true
}

/// The window's ⏹, asked first: on Plan it stops Plan's step; with none, the run of another tab, as ⏹ does there.
pub fn takes_stop() -> bool {
    let Some(view) = view_shown() else {
        return false;
    };
    if !ON_PLAN.with(std::cell::Cell::get) || !view.state.borrow().working {
        return false;
    }
    {
        let mut state = view.state.borrow_mut();
        state.stopped = true;
        state.stop.store(true, Ordering::Relaxed);
        state.queue.clear();
    }
    say_status("stopping\u{2026}");
    true
}

/// ▶ on Plan: research, outline and script, and the B-roll described, for the topic that is open; on the
/// overview for every topic, in their order. Only what is still to do ([`plan::steps_to_run`]).
fn press_run(view: &View) {
    let jobs: Vec<(usize, Step)> = {
        let state = view.state.borrow();
        if state.working {
            return;
        }
        let topics: Vec<usize> = match state.open {
            Some(at) => vec![at],
            None => (0..state.episode.topics.len())
                .filter(|at| state.episode.topics[*at].part == plan::Part::Topic)
                .collect(),
        };
        topics
            .into_iter()
            .flat_map(|at| {
                plan::steps_to_run(&state.episode.topics[at])
                    .into_iter()
                    .map(move |step| (at, step))
            })
            .collect()
    };
    if jobs.is_empty() {
        say_status(NOTHING_TO_RUN);
        return;
    }
    {
        let mut state = view.state.borrow_mut();
        for (at, step) in jobs {
            // A piece of B-roll is asked for by its place: "B-roll 2".
            let asked = match step {
                Step::Broll(place) => format!("{} {}", step.name(), place + 1),
                _ => step.name().to_string(),
            };
            let id = state.episode.topics[at].id;
            state.queue.push_back((asked, Scope::Topic(at), Some(id)));
        }
    }
    work(view);
}

/// A snapshot's staging: a topic opened.
pub fn stage_for_shot(topic: usize) {
    let Some(view) = SHOWN.with(|shown| shown.borrow().clone()) else {
        return;
    };
    show_topic(&view, topic);
}

/// The tab's page, and what to do each time it is shown: read the script again where it is another one.
pub fn page(session: &Rc<RefCell<crate::project::Project>>) -> (gtk::Widget, Rc<dyn Fn()>) {
    style();
    let all = named(gtk::Box::new(gtk::Orientation::Vertical, 0), "plan-page");

    let panes = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    panes.set_vexpand(true);

    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.set_hexpand(true);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.set_margin_top(8);
    bar.set_margin_start(12);
    bar.set_margin_end(12);
    let back = named(gtk::Button::with_label("\u{2190} Overview"), "plan-back");
    bar.append(&back);
    let title = named(gtk::Label::new(None), "plan-title");
    title.add_css_class("title-4");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    bar.append(&title);
    let profile = named(gtk::DropDown::from_strings(&[NO_PROFILE]), "plan-profile");
    profile.set_tooltip_text(Some(
        "The profile this episode is made with: who watches, how it is said, how numbers are written. The same \
         choice as on Prepare.",
    ));
    bar.append(&profile);
    let undo = icon(
        "edit-undo-symbolic",
        "plan-undo",
        "Undo the last change, yours or an answer's",
    );
    bar.append(&undo);
    left.append(&bar);
    let main = named(gtk::Box::new(gtk::Orientation::Vertical, 0), "plan-main");
    main.set_vexpand(true);
    left.append(&main);
    panes.append(&left);
    panes.append(&gtk::Separator::new(gtk::Orientation::Vertical));

    let right = named(gtk::Box::new(gtk::Orientation::Vertical, 6), "plan-chat");
    // A width of its own: the lines in it must not take the episode's room as they arrive.
    right.set_size_request(460, -1);
    right.set_hexpand(false);
    right.set_margin_top(8);
    right.set_margin_bottom(8);
    right.set_margin_start(10);
    right.set_margin_end(10);
    // The upper half is the script, the product of what is worked on at the left; the lower half the chat.
    let script_box = named(gtk::Box::new(gtk::Orientation::Vertical, 6), "plan-script");
    let script_scroll = gtk::ScrolledWindow::new();
    script_scroll.set_vexpand(true);
    script_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    script_scroll.set_child(Some(&script_box));
    right.append(&script_scroll);
    right.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let lines = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let chat_scroll = gtk::ScrolledWindow::new();
    chat_scroll.set_vexpand(true);
    chat_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    chat_scroll.set_child(Some(&lines));
    right.append(&chat_scroll);
    let entry = named(gtk::Entry::new(), "plan-chat-entry");
    entry.set_placeholder_text(Some("Say what to change in what is open"));
    right.append(&entry);
    panes.append(&right);
    all.append(&panes);

    let script = script_of(session);
    let dir = crate::startup::open_dir();
    let episode = episode_of(&dir, &script);
    let view = View {
        session: Rc::clone(session),
        profile: profile.clone(),
        painting: Rc::new(std::cell::Cell::new(false)),
        state: Rc::new(RefCell::new(State {
            handed: handed_of(&dir, &script, &episode),
            told_apart: false,
            closed: false,
            series_read: None,
            series_asked: false,
            episode,
            history: Vec::new(),
            scope: Scope::Episode,
            open: None,
            series: false,
            progress: String::new(),
            stop: Arc::new(AtomicBool::new(false)),
            dirty: false,
            chat: Vec::new(),
            queue: VecDeque::new(),
            working: false,
            stopped: false,
            typing: None,
            read_from: read_key(&dir, &script),
            dir,
        })),
        main,
        title,
        back: back.clone(),
        undo: undo.clone(),
        script: script_box,
        chat: lines,
        chat_scroll,
        chat_built: Rc::new(std::cell::Cell::new(0)),
        script_whole: Rc::new(RefCell::new(None)),
    };
    {
        let view = view.clone();
        back.connect_clicked(move |_| {
            {
                let mut state = view.state.borrow_mut();
                if state.open.is_some() {
                    state.open = None;
                } else {
                    // Up to the series: its folders read anew, as they stand now.
                    state.series = true;
                    state.series_read = None;
                }
            }
            redraw(&view);
        });
    }
    {
        let view = view.clone();
        undo.connect_clicked(move |_| undo_one(&view));
    }
    {
        let view = view.clone();
        profile.connect_selected_notify(move |picker| {
            if view.painting.get() {
                return;
            }
            let at = picker.selected() as usize;
            let name = (at > 0)
                .then(|| crate::ui::profile_form::names().get(at - 1).cloned())
                .flatten();
            if name != crate::ui::profile_form::chosen() {
                crate::ui::profile_form::choose_named(name.as_deref());
            }
        });
    }
    paint_profile(&view);
    // What was typed is written a moment later, not at every key.
    {
        let view = view.clone();
        glib::timeout_add_seconds_local(1, move || {
            keep(&view);
            if view.state.borrow().closed {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }
    {
        let view = view.clone();
        entry.connect_activate(move |entry| {
            send(&view, entry.text().as_str());
            entry.set_text("");
        });
    }
    redraw(&view);
    SHOWN.with(|shown| *shown.borrow_mut() = Some(view.clone()));

    let session = Rc::clone(session);
    let shown: Rc<dyn Fn()> = Rc::new(move || {
        paint_profile(&view);
        let script = script_of(&session);
        let dir = crate::startup::open_dir();
        let key = read_key(&dir, &script);
        if view.state.borrow().read_from == key {
            return;
        }
        keep(&view);
        {
            let mut state = view.state.borrow_mut();
            state.episode = episode_of(&dir, &script);
            state.handed = handed_of(&dir, &script, &state.episode);
            state.told_apart = false;
            state.read_from = key;
            state.dir = dir;
            state.history.clear();
            state.chat.clear();
            // Another plan's lines, though as many, are other lines: none of the old ones stays on screen.
            clear(&view.chat);
            view.chat_built.set(0);
            state.open = None;
            state.series = false;
        }
        redraw(&view);
    });
    (all.upcast(), shown)
}

/// The tab among the steps. Showing it leaves the step that was open the shell's own way (through Prepare, whose
/// switch flushes what Cut and Narrate hold). The run bar stays: its ▶ and ⏹ are Plan's while the tab shows
/// ([`takes_run`], [`takes_stop`]); only the readouts, which count a step's files, are put away.
pub fn wire_tab(
    stack: &adw::ViewStack,
    shell: &Rc<RefCell<crate::shell::Shell>>,
    shown: Rc<dyn Fn()>,
    readouts: Vec<gtk::Widget>,
    bar: Bar,
) {
    let play = bar.play.clone();
    BAR.with(|held| *held.borrow_mut() = Some(bar));
    ON_PLAN.with(|on| on.set(false));
    let shell = Rc::clone(shell);
    let leaving = Rc::new(std::cell::Cell::new(false));
    let were: Rc<RefCell<Option<Vec<bool>>>> = Rc::new(RefCell::new(None));
    stack.connect_visible_child_name_notify(move |stack| {
        let on_plan = stack.visible_child_name().as_deref() == Some(TAB);
        if on_plan && !leaving.get() && shell.borrow().page != crate::shell::Page::START {
            leaving.set(true);
            stack.set_visible_child_name(crate::shell::Page::START.label());
            stack.set_visible_child_name(TAB);
            leaving.set(false);
            return;
        }
        ON_PLAN.with(|on| on.set(on_plan));
        if on_plan {
            if were.borrow().is_none() {
                *were.borrow_mut() = Some(readouts.iter().map(|row| row.is_visible()).collect());
            }
            for row in &readouts {
                row.set_visible(false);
            }
            shown();
            paint_bar();
        } else if let Some(were) = were.borrow_mut().take() {
            flush();
            for (row, was) in readouts.iter().zip(were) {
                row.set_visible(was);
            }
            // The bar is the step's again, drawn its own way.
            play.set_sensitive(true);
            crate::ui::window_bench::repaint_run_bar(&crate::ui::window::main_window());
        }
    });
}
