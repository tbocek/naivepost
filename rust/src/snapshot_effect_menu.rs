//! The `06-effect-menu` screen (§06-effects §2): the ✚ Effect dropdown open. A popover is its own surface,
//! absent from the window's render node, so its rows are painted over the window shot.

use std::path::Path;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut::EffectKind;
use crate::fx_lane;

const MENU_SHOT_W: i32 = 180;
/// Gap between the button's bottom and the painted menu's top, as GTK leaves it.
const PANEL_GAP_PX: f32 = 2.0;
const PANEL_PAD_PX: i32 = 8;

pub fn stage(window: &adw::ApplicationWindow) -> Vec<String> {
    let button = menu_button(window, "effect-button");
    button.set_active(true);
    // Pump what the popover needs to lay its rows out before they are read.
    window.present();
    crate::snapshot_face::pump_context(64);
    assert!(
        button.is_active(),
        "snapshot: 06-effect-menu's dropdown would not open"
    );
    let popover = button
        .popover()
        .expect("snapshot: 06-effect-menu's ✚ Effect has no popover");
    let shell = popover
        .child()
        .and_then(|child| child.downcast::<gtk::Box>().ok())
        .expect("snapshot: 06-effect-menu's popover has no box");
    let mut rows: Vec<String> = Vec::new();
    for child in shell
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
    {
        if child.widget_name() == "effect-menu-title" {
            let text = child
                .downcast_ref::<gtk::Label>()
                .map(|label| label.text().to_string())
                .unwrap_or_default();
            rows.push(format!("{}: {}", child.widget_name(), text));
        } else if child.widget_name() == "effect-menu" {
            let list = child.downcast::<gtk::Box>().expect("checked by name");
            rows.extend(
                list.observe_children()
                    .iter::<glib::Object>()
                    .flatten()
                    .filter_map(|row| row.downcast::<gtk::Button>().ok())
                    .map(|row| {
                        format!("{}: {}", row.widget_name(), row.label().unwrap_or_default())
                    }),
            );
        }
    }
    assert_eq!(
        rows.len(),
        fx_lane::MENU_ORDER.len() + 1,
        "snapshot: 06-effect-menu's popover drew {} rows, the menu lists {} effects plus its own header",
        rows.len(),
        fx_lane::MENU_ORDER.len()
    );
    rows
}

pub fn labels_in_menu_order() -> Vec<String> {
    fx_lane::MENU_ORDER
        .iter()
        .map(|kind| {
            let id = effect_id(kind);
            crate::cut_screen::EFFECT_ITEMS
                .iter()
                .find(|item| item.tip == id)
                .unwrap_or_else(|| panic!("{id} has no dropdown entry"))
                .label
                .to_string()
        })
        .collect()
}

fn effect_id(kind: &EffectKind) -> &'static str {
    match kind {
        EffectKind::Zoom => "zoom",
        EffectKind::Speed => "speed",
        EffectKind::Text => "text",
        EffectKind::Svg => "svg",
        EffectKind::Volume => "volume",
        EffectKind::Label => "label",
        EffectKind::AudioShift => "audioshift",
    }
}

/// Paint this screen's shot from the dropdown's own box instead of the window.
pub fn note_shot_sidecar() {
    REQUESTED.with(|flag| flag.set(true));
}

pub fn shot_sidecar_wanted() -> bool {
    REQUESTED.with(|flag| flag.get())
}

pub fn is_menu_subject(_screen: &str) -> bool {
    false
}

thread_local! {
    static REQUESTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`MENU_SHOT_W`]: legible rows, and a compact popup rather than a whole-window sheet.
fn panel_width() -> i32 {
    MENU_SHOT_W
}

fn panel_height(list: &gtk::Widget) -> i32 {
    let rows: i32 = list
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|row| row.downcast::<gtk::Widget>().ok())
        .map(|row| row.measure(gtk::Orientation::Vertical, -1).3)
        .sum();
    let floor = list
        .first_child()
        .map(|row| row.measure(gtk::Orientation::Vertical, -1).3)
        .unwrap_or_default()
        .max(1);
    rows.max(floor) + PANEL_PAD_PX
}

/// GTK points a menu's left edge at the button's centre, clamped inside the window.
pub fn panel_x(button_x: f32, button_w: f32, panel_w: i32, win_w: i32) -> f32 {
    (button_x + button_w / 2.0)
        .max(0.0)
        .min((win_w - panel_w).max(0) as f32)
}

pub fn panel_y(button_y: f32, button_h: f32, panel_h: i32, win_h: i32) -> f32 {
    (button_y + button_h + PANEL_GAP_PX)
        .max(0.0)
        .min((win_h - panel_h).max(0) as f32)
}

pub type MenuShot = (usize, (i32, i32), (i32, i32));

/// Its own top level, shown before the shot so GTK has laid it out ([`SHOT_MENU_NAME`]).
pub struct StagedMenu {
    holder: gtk::Window,
    copy: gtk::Box,
    rows: usize,
    width: i32,
    height: i32,
}

pub const SHOT_MENU_NAME: &str = "effect-shot-menu";

impl StagedMenu {
    pub fn holder(&self) -> gtk::Widget {
        self.holder.clone().upcast()
    }
}

/// Sized from the panel's own measure, never the window's ask.
pub fn stage_open_over_window(window: &adw::ApplicationWindow) -> Result<StagedMenu, String> {
    let button = menu_button(window, "effect-button");
    let (copy, rows) = copied_rows(&button)?;
    install_shot_css();
    copy.add_css_class("effect-shot-menu");
    copy.set_widget_name(SHOT_MENU_NAME);
    let width = panel_width();
    // Filled before it is measured: a `gtk::Box` shrink-wraps to its labels.
    copy.set_halign(gtk::Align::Fill);
    copy.set_hexpand(true);
    let height = panel_height(copy.upcast_ref());
    let holder = gtk::Window::new();
    holder.set_decorated(false);
    holder.set_default_size(width, height);
    holder.set_child(Some(&copy));
    holder.present();
    crate::ui::settle::when(
        "the menu laid out in its holder",
        &holder,
        |holder| holder.width() > 0 && holder.height() > 0,
        |_| {},
    );
    Ok(StagedMenu {
        holder,
        copy,
        rows,
        width,
        height,
    })
}

/// The window first, then the staged menu where the popover would sit; then closes the holder.
pub fn paint_staged(
    window: &adw::ApplicationWindow,
    menu: &StagedMenu,
    out: &Path,
) -> Result<MenuShot, String> {
    let button = menu_button(window, "effect-button");
    let bounds = button
        .compute_bounds(window.upcast_ref::<gtk::Widget>())
        .ok_or("the ✚ Effect button has no box to hang the menu under")?;
    let (asked_w, asked_h) = crate::snapshot_face::asked_shot_wh();
    let (w, h) = (
        if asked_w > 0 { asked_w } else { window.width() },
        if asked_h > 0 {
            asked_h
        } else {
            window.height()
        },
    );
    let (x, y) = (
        panel_x(bounds.x(), bounds.width(), menu.width, w).floor(),
        panel_y(bounds.y(), bounds.height(), menu.height, h).floor(),
    );
    let surface = crate::snapshot_face::render_surface(window.upcast_ref(), w, h)?;
    let cr = cairo::Context::new(&surface).map_err(|err| err.to_string())?;
    let painted =
        crate::snapshot_face::render_surface(menu.copy.upcast_ref(), menu.width, menu.height)
            .and_then(|panel| {
                cr.set_source_surface(&panel, x as f64, y as f64)
                    .map_err(|err| err.to_string())?;
                cr.paint().map_err(|err| err.to_string())
            });
    painted?;
    menu.holder.close();
    let mut file = std::fs::File::create(out).map_err(|err| err.to_string())?;
    surface
        .write_to_png(&mut file)
        .map_err(|err| err.to_string())?;
    Ok((menu.rows, (menu.width, menu.height), (x as i32, y as i32)))
}

fn copied_rows(button: &gtk::MenuButton) -> Result<(gtk::Box, usize), String> {
    let source = button
        .popover()
        .and_then(|popover| popover.child())
        .and_then(|child| child.downcast::<gtk::Box>().ok())
        .ok_or("the ✚ Effect dropdown has no row box to paint")?;
    let mut list: Option<gtk::Box> = None;
    let mut header: Option<String> = None;
    for child in source
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
    {
        if child.widget_name() == "effect-menu" {
            list = child.downcast::<gtk::Box>().ok();
        } else if let Some(label) = child.downcast_ref::<gtk::Label>() {
            header = Some(label.text().to_string());
        }
    }
    let source_rows = list.ok_or("the ✚ Effect popover holds no `effect-menu` box")?;
    let copy = gtk::Box::new(gtk::Orientation::Vertical, 0);
    copy.set_widget_name("effect-menu");
    copy.set_homogeneous(false);
    if let Some(words) = header {
        let head = gtk::Label::new(Some(&words));
        head.set_widget_name("effect-menu-title");
        head.set_halign(gtk::Align::Start);
        head.set_margin_start(8);
        head.set_margin_top(4);
        head.set_margin_bottom(2);
        head.add_css_class("effect-shot-head");
        copy.append(&head);
    }
    let mut entries = 0usize;
    for row in source_rows
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|row| row.downcast::<gtk::Button>().ok())
    {
        let held = gtk::Button::with_label(row.label().unwrap_or_default().as_str());
        held.set_widget_name(row.widget_name().as_str());
        held.set_tooltip_text(row.tooltip_text().as_deref());
        held.set_halign(gtk::Align::Fill);
        let words = row.label().unwrap_or_default().to_string();
        held.set_child(Some(&row_label_left(&words)));
        copy.append(&held);
        entries += 1;
    }
    Ok((copy, entries))
}

fn row_label_left(words: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(words));
    label.set_halign(gtk::Align::Start);
    label.set_hexpand(true);
    label.set_margin_start(10);
    label
}

static SHOT_CSS_LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A snapshotted box gets no theme painting behind it, so spell its ground and ink.
fn install_shot_css() {
    if SHOT_CSS_LOADED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(
        ".effect-shot-menu { background-color: #f6f5f4; color: #1c1c1c; }\n\
         .effect-shot-head { font-weight: bold; color: #1c1c1c; }",
    );
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().expect("a display to style"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn menu_button(window: &adw::ApplicationWindow, name: &str) -> gtk::MenuButton {
    fn walk(node: &gtk::Widget, name: &str, out: &mut Option<gtk::MenuButton>) -> bool {
        if node.widget_name() == name && node.downcast_ref::<gtk::MenuButton>().is_some() {
            out.replace(node.clone().downcast().expect("checked above"));
            return true;
        }
        if let Some(child) = node.first_child() {
            let mut cursor = Some(child);
            while let Some(current) = cursor {
                if walk(&current, name, out) {
                    return true;
                }
                cursor = current.next_sibling();
            }
        }
        false
    }
    let mut found = None;
    walk(window.upcast_ref(), name, &mut found);
    found.unwrap_or_else(|| panic!("snapshot: the Cut page drew no MenuButton named {name}"))
}
