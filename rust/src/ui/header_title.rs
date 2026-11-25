//! §03-shell.md §1 badge **4** — the header's project name/path, and how it narrows.

use std::path::Path;

use adw::prelude::*;
use gtk4 as gtk;

/// §1's ladder, one rung per amount of header room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Roomy,
    Tight,
    Tightest,
}

pub const WIDGET_NAME: &str = "project-title";

/// The separator §1's ladder reads with ("path + tab words").
const JOIN: &str = " · ";

pub fn label_for(dir: &Path, tab: &str, fit: Fit) -> String {
    let name = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let path = dir.to_string_lossy().into_owned();
    let head = match fit {
        Fit::Roomy if !path.is_empty() => path,
        _ => name,
    };
    let tail = if fit == Fit::Tightest { "" } else { tab };
    match (head.as_str(), tail) {
        ("", "") => String::new(),
        ("", _) => tail.to_string(),
        (_, "") => head,
        (head, tail) => format!("{head}{JOIN}{tail}"),
    }
}

/// The label's natural ask, in characters (see [`build_label`]).
pub const TITLE_NATURAL_CHARS: i32 = 14;

pub fn install(header: &adw::HeaderBar) -> gtk::Label {
    let label = build_label();
    header.pack_start(&label);
    label
}

/// One construction, so the name, the dimming and the ellipsis cannot be half-done.
fn build_label() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_widget_name(WIDGET_NAME);
    label.add_css_class("dim-label");
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_max_width_chars(-1);
    // Never asks for more than it must: with the title held dead centre (`CenteringPolicy::Strict`) the start
    // group's natural width decides where the centre lands.
    label.set_max_width_chars(TITLE_NATURAL_CHARS);
    label.set_width_chars(1);
    label.set_single_line_mode(true);
    label.set_hexpand(true);
    // Packed after Save, not centred: it gives way from its own end as the bar narrows (§1).
    label.set_halign(gtk::Align::Start);
    label
}

/// Which stage fits: the widest ladder rung whose natural text still fits `width`.
pub fn stage_for(text: &str, width: i32) -> Fit {
    if width <= 0 {
        return Fit::Roomy;
    }
    let natural = text.chars().count() as i32 * APPROX_CHAR_PX;
    if natural <= width {
        Fit::Roomy
    } else if natural / 2 <= width {
        Fit::Tight
    } else {
        Fit::Tightest
    }
}

/// Rough width of one label character, in px.
pub const APPROX_CHAR_PX: i32 = 8;

pub fn paint(label: &gtk::Label, dir: &Path, tab: &str) {
    // An unallocated label (width 0) keeps the widest rung, so an unlaid window still says something true.
    let stage = stage_for(&label_for(dir, tab, Fit::Roomy), natural_room(label));
    label.set_text(&label_for(dir, tab, stage));
}

fn natural_room(label: &gtk::Label) -> i32 {
    match label.width() {
        0 => i32::MAX / 4,
        width => width,
    }
}
