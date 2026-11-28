//! Plan (prototype, 2026-11-28): the screen of [`crate::plan_proto`] as a tab before Prepare. It is no
//! [`crate::shell::Page`]: the shell's switching passes over a tab it does not know, so the four steps and the
//! run bar are as they were. Two panes: the episode (an overview of its topics, or one topic's script beside what
//! is shown) and the chat, which is about whatever is open or selected. Nothing is saved; no model is asked.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk4 as gtk;

use crate::plan_proto::{self as plan, Episode, Scope, Show};

pub const TAB: &str = "Plan";
pub const TAB_ICON: &str = "x-office-presentation-symbolic";
pub const TIP: &str =
    "Plan (prototype) \u{2014} research, script, slides and B-roll before Prepare; nothing is saved";
/// How long the stand-in "works", so the one-job-at-a-time line and Stop can be seen.
pub const WORK_MS: u64 = 600;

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
    research: bool,
    chat: Vec<Line>,
    queue: VecDeque<(String, Scope)>,
    working: bool,
    stopped: bool,
    /// What is being typed into, so a run of keystrokes is one step of the history.
    typing: Option<String>,
    /// The script the episode was read off, so another project's (or this week's, pasted since) is read anew.
    read_from: String,
}

#[derive(Clone)]
struct View {
    state: Rc<RefCell<State>>,
    main: gtk::Box,
    title: gtk::Label,
    back: gtk::Button,
    undo: gtk::Button,
    about: gtk::Label,
    chat: gtk::Box,
    chat_scroll: gtk::ScrolledWindow,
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
             .plan-slide, textview.plan-slide > text { background-color: #1e2a3a; color: #ffffff; }\n\
             .plan-slide { border-radius: 8px; padding: 10px; }\n\
             .plan-mini { background-color: #1e2a3a; color: #ffffff; border-radius: 4px; padding: 4px 8px; \
             font-size: smaller; }\n\
             .plan-changed, textview.plan-changed > text { background-color: rgba(246, 211, 45, 0.28); }\n\
             .plan-me { background-color: rgba(53, 132, 228, 0.18); border-radius: 10px; padding: 8px; }\n\
             .plan-model { background-color: alpha(currentColor, 0.07); border-radius: 10px; padding: 8px; }\n\
             .plan-notice { padding: 6px 12px; background-color: rgba(246, 211, 45, 0.28); }",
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

        // The key points: how each of the first paragraphs begins.
        for beat in topic.beats.iter().take(3) {
            let point = dim(&format!("\u{2022} {}", plan::first_sentence(&beat.say)));
            point.set_lines(2);
            point.set_ellipsize(gtk::pango::EllipsizeMode::End);
            card.append(&point);
        }
        let shown = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        for beat in &topic.beats {
            let face = match &beat.show {
                Show::Slide(text) => text.lines().next().unwrap_or_default().to_string(),
                Show::Broll(name, seconds) => format!(
                    "\u{25b6} {name} {}",
                    crate::sources::length_face(f64::from(*seconds))
                ),
                Show::Nothing => continue,
            };
            let mini = gtk::Label::new(Some(&face));
            mini.add_css_class("plan-mini");
            shown.append(&mini);
        }
        if shown.first_child().is_some() {
            card.append(&shown);
        }
        // Its links, each a source: where the story is from.
        for source in &topic.sources {
            let link = dim(&source.link);
            link.set_wrap(false);
            link.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            link.add_css_class("caption");
            card.append(&link);
        }
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let face = named(
            dim(&plan::topic_face(topic)),
            &format!("plan-topic-face-{at}"),
        );
        face.add_css_class("caption");
        face.set_hexpand(true);
        foot.append(&face);
        foot.append(&link_adder(view, at));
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
            let at = plan::add_topic(&mut view.state.borrow_mut().episode);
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
    scroll.set_child(Some(&list));
    view.main.append(&scroll);
}

/// "+ Link": a box for one link, put on the topic by hand as a source.
fn link_adder(view: &View, at: usize) -> gtk::MenuButton {
    let button = named(gtk::MenuButton::new(), &format!("plan-add-link-{at}"));
    button.set_label("+ Link");
    button.set_has_frame(false);
    let entry = named(gtk::Entry::new(), &format!("plan-link-{at}"));
    entry.set_width_chars(44);
    entry.set_placeholder_text(Some("https://\u{2026}"));
    let popover = gtk::Popover::new();
    popover.set_child(Some(&entry));
    button.set_popover(Some(&popover));
    let view = view.clone();
    entry.connect_activate(move |entry| {
        let before = view.state.borrow().episode.clone();
        let added = plan::add_link(
            &mut view.state.borrow_mut().episode,
            at,
            entry.text().as_str(),
        );
        if !added {
            return;
        }
        view.state.borrow_mut().history.push(before);
        popover.popdown();
        let view = view.clone();
        // Drawn again once the box has closed, not under it.
        glib::idle_add_local_once(move || redraw(&view));
    });
    button
}

/// The series above the episode: what it is, and every episode of it with its topics, read off the folders
/// beside the open project as they stand.
fn series(view: &View) {
    let (held, live) = {
        let state = view.state.borrow();
        let dir = crate::startup::open_dir_if_set();
        let mut held = dir.as_deref().map(plan::series_of).unwrap_or_default();
        // The open episode as the tab holds it, not as its file had it.
        let live = plan::listed(&state.episode.title, true, &state.episode);
        match held.episodes.iter_mut().find(|listed| listed.open) {
            Some(open) => *open = live.clone(),
            None => held.episodes.push(live.clone()),
        }
        if held.name.is_empty() {
            held.name = "Series".to_string();
        }
        (held, state.episode.series_rules.clone())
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

fn say_about(view: &View) {
    let state = view.state.borrow();
    view.about.set_text(&format!(
        "{} {}",
        plan::ABOUT,
        plan::scope_face(&state.episode, state.scope)
    ));
}

fn detail(view: &View, at: usize) {
    let Some(topic) = view.state.borrow().episode.topics.get(at).cloned() else {
        return;
    };
    let research = view.state.borrow().research;
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    page.set_margin_top(12);
    page.set_margin_bottom(12);
    page.set_margin_start(12);
    page.set_margin_end(12);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let name = named(gtk::Entry::new(), "plan-topic-title");
    name.set_text(&topic.title);
    name.set_hexpand(true);
    {
        let view = view.clone();
        name.connect_changed(move |entry| {
            step(&view, Some("plan-topic-title"));
            if let Some(topic) = view.state.borrow_mut().episode.topics.get_mut(at) {
                topic.title = entry.text().to_string();
            }
        });
    }
    top.append(&name);
    for (label, id, on) in [
        ("Script + slides", "plan-tab-script", false),
        ("Research", "plan-tab-research", true),
    ] {
        let tab = named(gtk::ToggleButton::with_label(label), id);
        tab.set_active(research == on);
        let view = view.clone();
        tab.connect_clicked(move |_| {
            view.state.borrow_mut().research = on;
            redraw(&view);
        });
        top.append(&tab);
    }
    page.append(&top);

    if research {
        page.append(&dim("Notes"));
        let notes = text_box(view, "plan-notes", &topic.notes, move |episode, text| {
            if let Some(topic) = episode.topics.get_mut(at) {
                topic.notes = text.to_string();
            }
        });
        notes.set_size_request(-1, 160);
        let frame = gtk::Frame::new(None);
        frame.set_child(Some(&notes));
        page.append(&frame);
        page.append(&dim("Sources"));
        for (place, source) in topic.sources.iter().enumerate() {
            let used = named(
                gtk::CheckButton::with_label(&source.link),
                &format!("plan-source-{place}"),
            );
            used.set_active(source.used);
            let view = view.clone();
            used.connect_toggled(move |check| {
                step(&view, None);
                if let Some(source) = view
                    .state
                    .borrow_mut()
                    .episode
                    .topics
                    .get_mut(at)
                    .and_then(|topic| topic.sources.get_mut(place))
                {
                    source.used = check.is_active();
                }
            });
            page.append(&used);
        }
        let add = link_adder(view, at);
        add.set_halign(gtk::Align::Start);
        page.append(&add);
        page.append(&dim(
            "Or paste a link into the chat; a file or a repository the same way.",
        ));
    } else {
        // A row a paragraph, each as tall as its text needs at the width it gets.
        let heads = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let say_head = dim("Say");
        say_head.set_hexpand(true);
        heads.append(&say_head);
        let show_head = dim("Show");
        show_head.set_size_request(280, -1);
        heads.append(&show_head);
        page.append(&heads);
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
                    say_about(&view);
                    if let Some(widget) = focus.widget() {
                        widget.remove_css_class("plan-changed");
                    }
                });
            }
            say.add_controller(focus);
            // As tall as its text, within bounds: a text view alone asks for less than its wrapped lines need.
            let fitted = gtk::ScrolledWindow::new();
            fitted.set_hscrollbar_policy(gtk::PolicyType::Never);
            fitted.set_propagate_natural_height(true);
            fitted.set_min_content_height(52);
            fitted.set_max_content_height(260);
            fitted.set_child(Some(&say));
            let frame = gtk::Frame::new(None);
            frame.set_child(Some(&fitted));
            frame.set_hexpand(true);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            row.append(&frame);
            row.append(&show_of(view, at, place, &beat.show));
            page.append(&row);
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
        page.append(&add);
        let seconds = plan::topic_seconds(&topic);
        page.append(&named(
            dim(&format!(
                "{} to say, at {} words a minute",
                crate::sources::length_face(f64::from(seconds)),
                plan::WORDS_A_MINUTE
            )),
            "plan-topic-time",
        ));
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&page));
    view.main.append(&scroll);
}

/// What is on screen from a paragraph on: a slide as its text, a clip, or the two buttons that add one by hand.
fn show_of(view: &View, at: usize, place: usize, show: &Show) -> gtk::Widget {
    let cell = named(
        gtk::Box::new(gtk::Orientation::Vertical, 4),
        &format!("plan-show-{at}-{place}"),
    );
    cell.set_size_request(280, -1);
    cell.set_valign(gtk::Align::Start);
    let put = move |view: &View, show: Show| {
        step(view, None);
        if let Some(beat) = view
            .state
            .borrow_mut()
            .episode
            .topics
            .get_mut(at)
            .and_then(|topic| topic.beats.get_mut(place))
        {
            beat.show = show;
        }
        redraw(view);
    };
    let remove = |cell: &gtk::Box| {
        let gone = icon(
            "window-close-symbolic",
            &format!("plan-show-remove-{at}-{place}"),
            "Take this off the screen",
        );
        gone.set_halign(gtk::Align::End);
        let view = view.clone();
        gone.connect_clicked(move |_| put(&view, Show::Nothing));
        cell.append(&gone);
    };
    match show {
        Show::Slide(text) => {
            let slide = text_box(
                view,
                &format!("plan-slide-{at}-{place}"),
                text,
                move |episode, text| {
                    if let Some(beat) = episode
                        .topics
                        .get_mut(at)
                        .and_then(|topic| topic.beats.get_mut(place))
                    {
                        beat.show = Show::Slide(text.to_string());
                    }
                },
            );
            slide.add_css_class("plan-slide");
            slide.set_tooltip_text(Some("A slide as text: its title, then a line a bullet"));
            cell.append(&slide);
            remove(&cell);
        }
        Show::Broll(name, seconds) => {
            let clip = gtk::Label::new(Some(&format!(
                "\u{25b6} B-roll \u{00b7} {name} \u{00b7} {}",
                crate::sources::length_face(f64::from(*seconds))
            )));
            clip.add_css_class("plan-slide");
            cell.append(&clip);
            remove(&cell);
        }
        Show::Nothing => {
            let add = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            let slide = flat("+ Slide", &format!("plan-add-slide-{at}-{place}"));
            {
                let view = view.clone();
                slide.connect_clicked(move |_| put(&view, Show::Slide("Title\n- ".to_string())));
            }
            let broll = flat("+ B-roll", &format!("plan-add-broll-{at}-{place}"));
            {
                let view = view.clone();
                broll.connect_clicked(move |_| {
                    put(&view, Show::Broll("animation".to_string(), 12));
                });
            }
            add.append(&slide);
            add.append(&broll);
            add.add_css_class("dim-label");
            cell.append(&add);
        }
    }
    cell.upcast()
}

fn chat(view: &View) {
    clear(&view.chat);
    let state = view.state.borrow();
    let depth = state.history.len();
    for (at, line) in state.chat.iter().enumerate() {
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
                said.set_halign(if mine {
                    gtk::Align::End
                } else {
                    gtk::Align::Start
                });
                view.chat.append(&said);
            }
            Line::Change(what, before, topic) => {
                let row = named(
                    gtk::Box::new(gtk::Orientation::Horizontal, 6),
                    &format!("plan-change-{at}"),
                );
                let said = dim(what);
                said.set_max_width_chars(30);
                said.set_hexpand(true);
                row.append(&said);
                // Only the last change can be taken back here; older ones through the history's own button.
                let undo = flat("Undo", &format!("plan-change-undo-{at}"));
                undo.set_sensitive(depth == before + 1);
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
    if state.working {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let spinner = gtk::Spinner::new();
        spinner.start();
        row.append(&spinner);
        let waiting = state.queue.len();
        let said = named(
            dim(&if waiting == 0 {
                "working\u{2026}".to_string()
            } else {
                format!("working\u{2026} {waiting} waiting")
            }),
            "plan-working",
        );
        said.set_hexpand(true);
        row.append(&said);
        let stop = flat("Stop", "plan-stop");
        {
            let view = view.clone();
            stop.connect_clicked(move |_| {
                let mut state = view.state.borrow_mut();
                state.stopped = true;
                state.queue.clear();
            });
        }
        row.append(&stop);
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

fn undo_one(view: &View) {
    {
        let mut state = view.state.borrow_mut();
        let Some(before) = state.history.pop() else {
            return;
        };
        state.episode = before;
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

fn redraw(view: &View) {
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
    say_about(view);
    chat(view);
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
        state.chat.push(Line::Me(text.to_string()));
        state.queue.push_back((text.to_string(), scope));
    }
    if view.state.borrow().working {
        chat(view);
    } else {
        work(view);
    }
}

fn work(view: &View) {
    let Some((asked, scope)) = view.state.borrow_mut().queue.pop_front() else {
        return;
    };
    {
        let mut state = view.state.borrow_mut();
        state.working = true;
        state.stopped = false;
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
                    state.history.push(before);
                    state.chat.push(Line::Change(change, depth, scope.topic()));
                }
            }
        }
        redraw(&view);
        work(&view);
    });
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

/// The episode the tab shows: the script cut into topics; with no script, a sample.
fn episode_of(script: &str) -> Episode {
    if script.trim().is_empty() {
        return plan::sample();
    }
    let title = crate::startup::open_dir_if_set()
        .and_then(|dir| {
            dir.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "Episode".to_string());
    plan::from_script(&title, script)
}

/// The tab's page, and what to do each time it is shown: read the script again where it is another one.
pub fn page(session: &Rc<RefCell<crate::project::Project>>) -> (gtk::Widget, Rc<dyn Fn()>) {
    style();
    let all = named(gtk::Box::new(gtk::Orientation::Vertical, 0), "plan-page");
    let notice = named(gtk::Label::new(Some(plan::NOTICE)), "plan-notice");
    notice.add_css_class("plan-notice");
    notice.set_xalign(0.0);
    all.append(&notice);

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
    right.set_size_request(400, -1);
    right.set_hexpand(false);
    right.set_margin_top(8);
    right.set_margin_bottom(8);
    right.set_margin_start(10);
    right.set_margin_end(10);
    let about = named(gtk::Label::new(None), "plan-about");
    about.add_css_class("dim-label");
    about.set_xalign(0.0);
    about.set_ellipsize(gtk::pango::EllipsizeMode::End);
    about.set_tooltip_text(Some(
        "What the chat is about: what is open, or the paragraph the cursor is in. An answer changes nothing else.",
    ));
    right.append(&about);
    let lines = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let chat_scroll = gtk::ScrolledWindow::new();
    chat_scroll.set_vexpand(true);
    chat_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    chat_scroll.set_child(Some(&lines));
    right.append(&chat_scroll);
    let asks = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    right.append(&asks);
    let entry = named(gtk::Entry::new(), "plan-chat-entry");
    entry.set_placeholder_text(Some("Say what to change, ask, or paste a link"));
    right.append(&entry);
    panes.append(&right);
    all.append(&panes);

    let script = script_of(session);
    let view = View {
        state: Rc::new(RefCell::new(State {
            episode: episode_of(&script),
            history: Vec::new(),
            scope: Scope::Episode,
            open: None,
            series: false,
            research: false,
            chat: Vec::new(),
            queue: VecDeque::new(),
            working: false,
            stopped: false,
            typing: None,
            read_from: script,
        })),
        main,
        title,
        back: back.clone(),
        undo: undo.clone(),
        about,
        chat: lines,
        chat_scroll,
    };
    {
        let view = view.clone();
        back.connect_clicked(move |_| {
            {
                let mut state = view.state.borrow_mut();
                if state.open.is_some() {
                    state.open = None;
                } else {
                    state.series = true;
                }
            }
            redraw(&view);
        });
    }
    {
        let view = view.clone();
        undo.connect_clicked(move |_| undo_one(&view));
    }
    // The usual requests are the same messages, written for the person.
    for ask in plan::ASKS {
        let button = named(gtk::Button::with_label(ask), &format!("plan-ask-{ask}"));
        let view = view.clone();
        button.connect_clicked(move |_| send(&view, ask));
        asks.append(&button);
    }
    {
        let view = view.clone();
        entry.connect_activate(move |entry| {
            send(&view, entry.text().as_str());
            entry.set_text("");
        });
    }
    redraw(&view);

    let session = Rc::clone(session);
    let shown: Rc<dyn Fn()> = Rc::new(move || {
        let script = script_of(&session);
        if view.state.borrow().read_from == script {
            return;
        }
        {
            let mut state = view.state.borrow_mut();
            state.episode = episode_of(&script);
            state.read_from = script;
            state.history.clear();
            state.chat.clear();
            state.open = None;
            state.series = false;
        }
        redraw(&view);
    });
    (all.upcast(), shown)
}

/// The tab among the steps. Showing it leaves the step that was open the shell's own way (through Prepare, whose
/// switch flushes what Cut and Narrate hold), and the run bar's rows, which run a step, are put away while it shows.
pub fn wire_tab(
    stack: &adw::ViewStack,
    shell: &Rc<RefCell<crate::shell::Shell>>,
    shown: Rc<dyn Fn()>,
    run_rows: Vec<gtk::Widget>,
) {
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
        if on_plan {
            if were.borrow().is_none() {
                *were.borrow_mut() = Some(run_rows.iter().map(|row| row.is_visible()).collect());
            }
            for row in &run_rows {
                row.set_visible(false);
            }
            shown();
        } else if let Some(were) = were.borrow_mut().take() {
            for (row, was) in run_rows.iter().zip(were) {
                row.set_visible(was);
            }
        }
    });
}
