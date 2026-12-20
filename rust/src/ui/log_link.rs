//! Which log lines are clickable, and what clicking one opens: §7's page line, or any path a line names (§1).

use adw::prelude::*;
use gtk4 as gtk;

use crate::exchanges;

pub type Opener = std::rc::Rc<dyn Fn(&str) -> Result<(), String>>;

/// Taken from `exchanges::link_line` so they cannot drift: everything up to the last `: `.
pub fn link_prefix() -> String {
    let sample = exchanges::link_line("");
    match sample.rfind(": ") {
        Some(at) => sample[..at + ": ".len()].to_string(),
        None => sample,
    }
}

/// §7's `llm/<name>.html`, and nothing else.
pub fn page_rel_of(line: &str) -> Option<String> {
    let rel = line.strip_prefix(link_prefix().as_str())?.trim();
    if !rel.starts_with(&format!("{}/", exchanges::LLM_DIR)) || !rel.ends_with(".html") {
        return None;
    }
    Some(rel.to_string())
}

/// §7's link line as an absolute `file://` URI under `session_dir`, resolved at paint time (Save as moves the folder).
pub fn target_of(line: &str, session_dir: &std::path::Path) -> Option<String> {
    let rel = page_rel_of(line)?;
    Some(format!("file://{}", session_dir.join(rel).display()))
}

/// Draw one log line: its message, tagged with its level (§1) and as a link when it names something to open.
/// §7's page line is tagged whole; any other line over the path's own span. The tag is made here if missing.
pub fn paint_line(buffer: &gtk::TextBuffer, line: &str, session_dir: &std::path::Path) {
    let end_before = buffer.end_iter().offset();
    super::log_level::paint(buffer, line);
    if buffer.tag_table().lookup(LINK_TAG).is_none() {
        buffer.create_tag(Some(LINK_TAG), &[("foreground", &LINK_COLOUR)]);
    }
    let drawn = super::log_level::body_of(line);
    if target_of(line, session_dir).is_some() {
        let start = buffer.iter_at_offset(end_before);
        // The link covers the message without its `>>> ` marker: §7 and §1 meet on the message.
        let end = buffer
            .iter_at_line(start.line() + 1)
            .unwrap_or_else(|| buffer.end_iter());
        buffer.apply_tag_by_name(LINK_TAG, &start, &end);
        return;
    }
    for (from, to) in super::log_paths::path_spans(drawn) {
        let start = buffer.iter_at_offset(end_before + from as i32);
        let end = buffer.iter_at_offset(end_before + to as i32);
        buffer.apply_tag_by_name(LINK_TAG, &start, &end);
    }
}

pub fn line_text(buffer: &gtk::TextBuffer, line: i32) -> Option<String> {
    let start = buffer.iter_at_line(line)?;
    let end = buffer
        .iter_at_line(line + 1)
        .unwrap_or_else(|| buffer.end_iter());
    Some(buffer.slice(&start, &end, false).trim_end().to_string())
}

pub fn painted_lines_for_test(buffer: &gtk::TextBuffer) -> Vec<String> {
    let mut lines: Vec<String> = (0..buffer.line_count())
        .filter_map(|line| line_text(buffer, line))
        .collect();
    while lines.last().is_some_and(|last| last.is_empty()) {
        lines.pop();
    }
    lines
}

pub fn paint_lines(buffer: &gtk::TextBuffer, lines: &[String]) {
    let session = crate::startup::open_dir();
    for line in lines {
        paint_line(buffer, line, &session);
    }
}

const LINK_TAG: &str = "exchange-link";

/// GTK cannot paint a `links` span on this build, so the tag carries the link colour itself.
const LINK_COLOUR: &str = "#1c71d8";

pub fn install(view: &gtk::TextView) {
    install_with(view, std::rc::Rc::new(open));
}

/// [`install`] with the opening leg supplied. gtk4-rs exposes no link-activation door on `GtkTextView`, so the
/// link is the tag's own colour and opens from the keyboard, through [`activate_line`].
pub fn install_with(view: &gtk::TextView, open: Opener) {
    let buffer = view.buffer();
    if buffer.tag_table().lookup(LINK_TAG).is_none() {
        buffer.create_tag(Some(LINK_TAG), &[("foreground", &LINK_COLOUR)]);
    }
    view.set_can_focus(true);
    let keys = gtk::EventControllerKey::new();
    let key_view = view.clone();
    let key_opener = std::rc::Rc::clone(&open);
    keys.connect_key_pressed(move |_ctrl, key, _code, _mods| {
        if !matches!(key, gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter) {
            return glib::Propagation::Proceed;
        }
        let buffer = key_view.buffer();
        // The view's own insert mark: a fresh unnamed mark reads offset 0.
        let Some(caret) = buffer.mark("insert") else {
            return glib::Propagation::Proceed;
        };
        let line = buffer.iter_at_mark(&caret).line();
        let held = std::rc::Rc::clone(&key_opener);
        match activate_line(&key_view, line, &|uri| held(uri)) {
            Some(_) => glib::Propagation::Stop,
            None => glib::Propagation::Proceed,
        }
    });
    view.add_controller(keys);
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_PRIMARY);
    let click_view = view.clone();
    click.connect_released(move |gesture, n_press, x, y| {
        if n_press != 1 {
            return;
        }
        let buffer = click_view.buffer();
        if buffer.has_selection() {
            return;
        }
        let (bx, by) =
            click_view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let Some(at) = click_view.iter_at_location(bx, by) else {
            return;
        };
        let held = std::rc::Rc::clone(&open);
        if activate_line(&click_view, at.line(), &|uri| held(uri)).is_some() {
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    view.add_controller(click);
}

pub fn line_point_for_test(view: &gtk::TextView, line: i32) -> Option<(f64, f64)> {
    let iter = view.buffer().iter_at_line(line)?;
    let rect = view.iter_location(&iter);
    let (wx, wy) = view.buffer_to_window_coords(
        gtk::TextWindowType::Widget,
        rect.x() + 2,
        rect.y() + rect.height() / 2,
    );
    Some((f64::from(wx), f64::from(wy)))
}

/// The door every activation goes through: §7's page line opens its `llm/` page, any other line the first path
/// it names (§1). Derived from the current session folder; a failure to open is logged, `Some(uri)` still returned.
pub fn activate_line(
    view: &gtk::TextView,
    line: i32,
    open: &dyn Fn(&str) -> Result<(), String>,
) -> Option<String> {
    let buffer = view.buffer();
    let table = buffer.tag_table();
    let tag = table.lookup(LINK_TAG)?;
    let start = buffer.iter_at_line(line)?;
    let mut toggle = start;
    let linked =
        start.has_tag(&tag) || (toggle.forward_to_tag_toggle(Some(&tag)) && toggle.line() == line);
    if !linked {
        return None;
    }
    // §7's rule is written against the recorded wording, so the drawn line gets its marker back first.
    let drawn = line_text(&buffer, line).unwrap_or_default();
    let marked = restore_mark(&drawn);
    let session = crate::startup::open_dir();
    let uri = match target_of(&marked, &session) {
        Some(page) => page,
        None => {
            // Not §7's page line: whatever path it names; a line with no path stays inert ("h264/vp9").
            let first = super::log_paths::paths_of(&drawn).into_iter().next()?;
            super::log_paths::resolve(&first, &session)
        }
    };
    if let Err(why) = open(&uri) {
        let name = uri.rsplit('/').next().unwrap_or(&uri);
        super::window::log_line(&format!("!!! could not open {name}: {why}"));
    }
    Some(uri)
}

fn restore_mark(drawn: &str) -> String {
    for (mark, level) in [
        (">>> ", super::log_level::Level::Progress),
        ("!!! ", super::log_level::Level::Failure),
        ("    ", super::log_level::Level::Detail),
    ] {
        if super::log_level::level_of(&format!("{mark}{drawn}")) == level {
            return format!("{mark}{drawn}");
        }
    }
    drawn.to_string()
}

static BLOCKED_OPENS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn blocked_opens_for_test() -> usize {
    BLOCKED_OPENS.load(std::sync::atomic::Ordering::SeqCst)
}

/// Cargo puts a test binary in `target/<profile>/deps/` or, in its newer layout, in
/// `target/<profile>/build/<crate>/<hash>/out/`; the app itself is in neither.
fn running_as_test() -> bool {
    std::env::current_exe().is_ok_and(|exe| {
        let above: Vec<_> = exe
            .ancestors()
            .skip(1)
            .take(4)
            .filter_map(|dir| dir.file_name())
            .collect();
        match above.first() {
            Some(dir) if *dir == "deps" => true,
            Some(dir) if *dir == "out" => above.get(3).is_some_and(|dir| *dir == "build"),
            _ => false,
        }
    })
}

/// GTK's launcher first, `xdg-open` as §1's fallback. Never panics into the call that logged the line (§7).
pub fn open(uri: &str) -> Result<(), String> {
    // A test binary opens nothing: the launcher reaches the real desktop whatever display the test is on.
    if running_as_test() {
        BLOCKED_OPENS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        return Ok(());
    }
    if let Ok((path, _)) = glib::filename_from_uri(uri) {
        let owned = uri.to_string();
        gtk::FileLauncher::new(Some(&gio::File::for_path(&path))).launch(
            None as Option<&gtk::Window>,
            None as Option<&gio::Cancellable>,
            move |result| {
                if let Err(why) = result {
                    if let Err(fallback) = open_fallback(&owned) {
                        super::window::log_line(&format!(
                            "!!! could not open {owned}: {why}; {fallback}"
                        ));
                    }
                }
            },
        );
        return Ok(());
    }
    let launcher = gtk::UriLauncher::new(uri);
    // The completion is a no-op (a portal reports late or never). A launcher that cannot start panics out of a
    // callback context, so it is caught and handed to the fallback.
    let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        launcher.launch(
            None as Option<&gtk::Window>,
            None as Option<&gio::Cancellable>,
            {
                let owned = uri.to_string();
                move |result| {
                    if let Err(why) = result {
                        if let Err(fallback) = open_fallback(&owned) {
                            super::window::log_line(&format!(
                                "!!! could not open {owned}: {why}; {fallback}"
                            ));
                        }
                    }
                }
            },
        );
    }));
    if started.is_ok() {
        return Ok(());
    }
    open_fallback(uri)
}

/// Spawned and not waited on: the window thread never waits (§03-shell §1).
fn open_fallback(uri: &str) -> Result<(), String> {
    let decoded = glib::filename_from_uri(uri)
        .map(|(path, _)| path.display().to_string())
        .unwrap_or_else(|_| uri.to_string());
    let path = decoded.as_str();
    super::window::log_line(&crate::subprocess::log_line("xdg-open", &[path]));
    let mut child = std::process::Command::new("xdg-open")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .spawn()
        .map_err(|err| {
            format!(
                "{} failed: {err}",
                crate::subprocess::shown("xdg-open", &[path])
            )
        })?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
