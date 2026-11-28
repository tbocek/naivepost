//! §F0.1–§F0.12 / §05-cut#1-screen / §06-effects#2: each tab's widget tree, the Cut toolbar and effect popover,
//! and Prepare's source list. No rules live here (00 §5).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_hear;
use crate::cut_screen;
use crate::cut_select;
use crate::cut_trim;
use crate::ui::cut_form_frame;
use crate::ui::cut_tracks;

/// The least height a page's scroller offers (§1's draggable divider).
pub(crate) const PAGE_MIN_H: i32 = 360;

/// §1's Prepare split opened at half: (1240 - 48) / 2; a starting position only.
pub(crate) const PREPARE_HALF_PX: i32 = 596;

pub(crate) const SOURCES_MIN_H: i32 = 120;

use crate::project::Project;
use crate::shell::Page;
use crate::sources;
use crate::ui::cut_lane_rows::cut_form_column;
use crate::ui::source_rows;
use crate::ui::window::{press_effect_item, session_reads, STRIP_HEIGHT, STRIP_WIDTH};
use crate::ui::window_bench::bench_box;
use crate::ui::window_doors::find_widget_by_name;
use crate::ui::window_policy::main_window;
use crate::ui::window_project::ADD_LABEL;

/// One page of the window; Prepare hands back its two widgets so `build_window` wires that button.
pub(crate) fn page_box(
    page: &str,
    session: &Rc<RefCell<Project>>,
    status: &gtk::Label,
    window: &adw::ApplicationWindow,
) -> (gtk::Widget, Option<gtk::Button>) {
    let view = adw::ToolbarView::new();

    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let page_scroller = gtk::ScrolledWindow::new();
    page_scroller.set_widget_name(&format!("page-scroll-{page}"));
    page_scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    page_scroller.set_min_content_height(PAGE_MIN_H);
    // §1: the page takes the rest of the height (with both halves expanding, the bottom box painted over it).
    page_scroller.set_vexpand(true);
    page_scroller.set_vexpand_set(true);
    // `Automatic` would make the scroller's minimum width zero and collapse the page into a narrow column.
    page_scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    // Not `propagate_natural_width`: it makes the page's full width the scroller's minimum.
    page_scroller.set_child(Some(&box_));
    box_.set_margin_start(crate::ui::margins::PAGE_EDGE_PX);
    box_.set_margin_end(crate::ui::margins::PAGE_EDGE_PX);
    box_.set_margin_top(crate::ui::margins::PAGE_EDGE_PX);
    box_.set_margin_bottom(crate::ui::margins::PAGE_EDGE_PX);

    // Empty, but `cut_page_layout::arrange`'s insertion anchor; hidden so it costs no row spacing.
    let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    title_row.set_widget_name("page-anchor");
    title_row.set_visible(false);
    box_.append(&title_row);

    let mut prepare: Option<gtk::Button> = None;
    if page == "Prepare" {
        let left = gtk::Box::new(gtk::Orientation::Vertical, 12);
        left.set_widget_name("prepare-left");

        let add_ = gtk::Button::with_label(ADD_LABEL);
        add_.set_widget_name("add-sources-button");
        add_.set_tooltip_text(Some(sources::ADD_TIP));
        let folder = gtk::Button::with_label(sources::ADD_FOLDER_LABEL);
        folder.set_widget_name("add-folder-button");
        folder.set_tooltip_text(Some(sources::ADD_FOLDER_TIP));
        let picks = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let popover = gtk::Popover::new();
        for pick in [&add_, &folder] {
            pick.add_css_class("flat");
            if let Some(label) = pick.child().and_downcast::<gtk::Label>() {
                label.set_xalign(0.0);
            }
            let popover = popover.clone();
            pick.connect_clicked(move |_| popover.popdown());
            picks.append(pick);
        }
        popover.set_child(Some(&picks));
        let menu = gtk::MenuButton::new();
        menu.set_widget_name("add-sources-menu");
        menu.set_label(sources::ADD_MENU_LABEL);
        menu.set_tooltip_text(Some(sources::ADD_MENU_TIP));
        menu.set_popover(Some(&popover));

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.set_widget_name("add-sources-row");
        row.append(&menu);
        // §1 gives the list its own scroller, or a long list pushes the row under it out of the column.
        let (list, bar, keys) = sources_list(session, status);
        // §4's selection bar: on Add's line, which it leaves empty otherwise, so a selection moves nothing.
        row.append(&bar);
        left.append(&row);
        // Its keys reach the list and the bar alike.
        left.add_controller(keys);
        let frame = gtk::Frame::new(None);
        frame.set_child(Some(&list));
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_widget_name("sources-scroll");
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        scroll.set_min_content_height(SOURCES_MIN_H);
        scroll.set_vexpand(true);
        scroll.set_vexpand_set(true);
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_hexpand(true);
        scroll.set_hexpand_set(true);
        scroll.set_child(Some(&frame));
        left.append(&scroll);

        // No stretching filler (it leaves a grey band under the last row): the scroller takes the extra height.
        scroll.set_vexpand_set(true);
        left.set_hexpand(true);
        left.set_hexpand_set(true);

        let (heading, bench_scroller) = bench_box(session, &crate::settings::from_environment());
        let right = gtk::Box::new(gtk::Orientation::Vertical, 6);
        right.set_widget_name("prepare-right");
        right.set_vexpand(true);
        right.set_hexpand(true);
        right.set_hexpand_set(true);
        right.append(&heading);
        right.append(&editor_scroller(&bench_scroller));

        // `shrink_*_child(true)` on BOTH halves keeps the window shrinkable to §1's 1240 px minimum.
        let split = gtk::Paned::new(gtk::Orientation::Horizontal);
        split.set_widget_name("prepare-split");
        split.set_wide_handle(false);
        split.set_shrink_start_child(true);
        split.set_shrink_end_child(true);
        // Without `hexpand` a Paned half keeps its natural width and "opened at half" holds only by accident.
        left.set_hexpand(true);
        right.set_hexpand(true);
        split.set_start_child(Some(&left));
        split.set_end_child(Some(&right));
        box_.append(&split);
        split.set_vexpand(true);
        split.set_position(PREPARE_HALF_PX);

        prepare = Some(add_);
    }

    if page == Page::Narrate.label() {
        let narrate = crate::ui::narrate_page::build();
        narrate.set_vexpand(true);
        box_.append(&narrate);
    }

    if page == Page::Produce.label() {
        let produce = crate::ui::produce_page::build();
        produce.set_vexpand(true);
        box_.append(&produce);
    }

    if page == Page::Cut.label() {
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, cut_screen::TOOLBAR_GAP_PX);
        toolbar.set_widget_name("cut-toolbar");
        // §A's six groups overflow §1's floor by Adwaita's button padding; `cut_screen::TOOLBAR_CSS` thins it.
        install_toolbar_css_once();
        toolbar.set_halign(gtk::Align::Fill);
        toolbar.set_hexpand(true);
        let put_group = { |group: gtk::Box| toolbar.append(&group) };
        box_.insert_child_after(&toolbar, Some(&title_row));
        let mut previous: gtk::Widget = toolbar.clone().upcast();

        let transport = cut_tool_group("transport", &cut_screen::TRANSPORT_BUTTONS, false);
        put_group(transport);

        let volume_group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        volume_group.set_widget_name("group-volume");
        // An expanding group gets an even slice of the slack, scrolling the verbs out of view.
        volume_group.set_hexpand(false);
        volume_group.set_halign(gtk::Align::Start);

        // F2.5 S6: the slider owns no copy of `cut_hear::PreviewVolume` (0..100 here, 0..1 below); no icon (headless).
        let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        volume.set_widget_name("preview-volume");
        volume.set_tooltip_text(Some(cut_hear::VOLUME_TIP));
        volume.set_draw_value(false);
        volume.set_size_request(120, -1);
        volume.set_halign(gtk::Align::Start);
        volume.set_value(cut_hear::VOLUME_DEFAULT * 100.0);
        let volume_icon = gtk::Image::from_icon_name(cut_screen::VOLUME_ICON);
        volume_icon.set_widget_name("preview-volume-icon");
        volume_icon.set_tooltip_text(Some(cut_hear::VOLUME_TIP));
        let volume_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        volume_row.set_valign(gtk::Align::Center);
        volume_row.append(&volume_icon);
        volume_row.append(&volume);
        volume_row.set_halign(gtk::Align::Start);
        volume_row.set_size_request(-1, 24);
        // Do not unparent the slider from this row: `find_widget_by_name("preview-volume")` must find it.
        volume_group.append(&volume_row);
        put_group(volume_group);
        let rule = gtk::Separator::new(gtk::Orientation::Vertical);
        rule.set_widget_name("toolbar-rule");
        rule.set_margin_top(2);
        rule.set_margin_bottom(2);
        toolbar.append(&rule);
        // Handlers go on in `build_window` after `set_content`: one outside the realized tree never fires.

        let surface_group = gtk::Box::new(gtk::Orientation::Vertical, 4);
        surface_group.set_widget_name("selection-row");
        // F2.6 S1: the placeholder drag surface is `Surface::Ruler`, which selects the whole timeline's footage.
        let surface = gtk::DrawingArea::new();
        surface.set_widget_name("select-surface");
        // A `DrawingArea` has no natural size and collapses to 0 px under `halign(Start)` unless asked.
        surface.set_size_request(240, 48);
        surface.set_halign(gtk::Align::Start);
        surface.set_tooltip_text(Some(cut_select::SURFACE_TIP));
        surface_group.append(&surface);

        let clear_ = gtk::Button::with_label(cut_select::CLEAR_LABEL);
        clear_.set_widget_name("clear-selection");
        clear_.set_tooltip_text(Some(cut_select::CLEAR_TIP));
        clear_.set_sensitive(false);
        clear_.set_halign(gtk::Align::Start);
        surface_group.append(&clear_);

        let readout = gtk::Label::new(Some(cut_select::READOUT_NONE));
        readout.set_widget_name("selection-readout");
        readout.set_xalign(0.0);
        readout.add_css_class("dim-label");
        surface_group.append(&readout);

        // Verbs start greyed except Split (it splits at the red line); `refresh_verb_buttons` sets them.
        let verbs = cut_tool_group("verbs", &cut_screen::VERB_BUTTONS, true);
        put_group(verbs);

        let effect_button = gtk::MenuButton::new();
        effect_button.set_widget_name("effect-button");
        effect_button.set_label("\u{271a} Effect");
        effect_button.set_tooltip_text(Some(cut_screen::EFFECT_MENU_TIP));
        let effect_menu = cut_effect_menu(&main_window());
        effect_button.set_popover(Some(&effect_menu));
        let effects = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        effects.set_widget_name("group-effects");
        effects.set_hexpand(false);
        effects.set_halign(gtk::Align::Start);
        effects.append(&effect_button);
        put_group(effects);

        let history = cut_tool_group("history", &cut_screen::HISTORY_BUTTONS, true);
        put_group(history);
        let zoom = cut_tool_group("zoom", &cut_screen::ZOOM_BUTTONS, false);
        put_group(zoom);

        let form = cut_form_frame::frame(&cut_form_column().upcast::<gtk::Widget>());
        box_.insert_child_after(&form, Some(&previous));
        previous = form.upcast();

        // F2.12: the insert form's own box (§A: an open form replaces the readings); live, so no buttons of its own.
        let insert_form = gtk::Box::new(gtk::Orientation::Vertical, 4);
        insert_form.set_widget_name("insert-form");
        insert_form.set_visible(false);
        box_.insert_child_after(&insert_form, Some(&previous));

        let zoom_form = gtk::Box::new(gtk::Orientation::Vertical, 4);
        // Tab-scoped names (as for every `*-form` holder, `fold-badges`, `camera-rows`): `page_box` runs once per tab.
        zoom_form.set_widget_name(&format!("zoom-form-{page}"));
        zoom_form.set_visible(false);
        box_.insert_child_after(&zoom_form, Some(&insert_form.upcast::<gtk::Widget>()));

        let speed_form = gtk::Box::new(gtk::Orientation::Vertical, 4);
        speed_form.set_widget_name(&format!("speed-form-{page}"));
        speed_form.set_visible(false);
        box_.insert_child_after(&speed_form, Some(&zoom_form.upcast::<gtk::Widget>()));

        let text_form = gtk::Box::new(gtk::Orientation::Vertical, 4);
        text_form.set_widget_name(&format!("text-form-{page}"));
        text_form.set_visible(false);
        box_.insert_child_after(&text_form, Some(&speed_form.upcast::<gtk::Widget>()));
        let svg_form = gtk::Box::new(gtk::Orientation::Vertical, 4);
        svg_form.set_widget_name(&format!("svg-form-{page}"));
        svg_form.set_visible(false);
        box_.insert_child_after(&svg_form, Some(&text_form.upcast::<gtk::Widget>()));
        let volume_form = gtk::Box::new(gtk::Orientation::Vertical, 4);
        volume_form.set_widget_name(&format!("volume-form-{page}"));
        volume_form.set_visible(false);
        box_.insert_child_after(&volume_form, Some(&svg_form.upcast::<gtk::Widget>()));
        let label_form = gtk::Box::new(gtk::Orientation::Vertical, 4);
        label_form.set_widget_name(&format!("label-form-{page}"));
        label_form.set_visible(false);
        box_.insert_child_after(&label_form, Some(&volume_form.upcast::<gtk::Widget>()));
        let audio_shift_form = gtk::Box::new(gtk::Orientation::Vertical, 4);
        audio_shift_form.set_widget_name(&format!("audioshift-form-{page}"));
        audio_shift_form.set_visible(false);
        box_.insert_child_after(&audio_shift_form, Some(&label_form.upcast::<gtk::Widget>()));
        previous = audio_shift_form.upcast();

        let strip = gtk::DrawingArea::new();
        strip.set_widget_name("track-strip");
        strip.set_size_request(STRIP_WIDTH, STRIP_HEIGHT);
        strip.set_halign(gtk::Align::Start);
        // Not `set_visible(false)`: the strip keeps its layout box (pixels, gesture allocation) and never draws.
        strip.set_opacity(0.0);
        strip.set_tooltip_text(Some(cut_trim::TRIM_TIP));
        box_.insert_child_after(&surface_group, Some(&previous));
        previous = surface_group.upcast();
        previous = cut_tracks::install(
            window,
            &box_,
            &previous,
            crate::ui::cut_view::band_scene_for,
            || crate::ui::cut_picture::snapshot_frame_tree().or_else(|| session_reads().0),
        )
        .upcast();
        box_.insert_child_after(&strip, Some(&previous));

        // F2.10: a row list under the strip's ruler; `track-strip`'s geometry stays as drawn for its press bands.
        let cam_rows = gtk::Box::new(gtk::Orientation::Vertical, 2);
        cam_rows.set_widget_name("camera-rows");
        cam_rows.set_tooltip_text(Some(
            "one row per camera \u{2014} click its name plate to watch that row in the preview",
        ));
        box_.insert_child_after(&cam_rows, Some(&previous));
        // Not filled here: `build_window` calls `refresh_camera_rows` after `set_content`.

        let _ = crate::ui::cut_preview_panel::install(&box_, &previous);
        crate::ui::cut_page_layout::arrange(&box_, window);
    }

    view.set_content(Some(&page_scroller));
    // The page's half of `main-divider` is this `AdwToolbarView`, so the §1 expand goes here.
    view.set_vexpand(true);
    view.set_vexpand_set(true);
    // Only Prepare hands its widgets back: `find_widget_by_name` would reach an arbitrary page's copy.
    (view.upcast(), prepare)
}

fn install_toolbar_css_once() {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&cut_screen::toolbar_css());
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().expect("a display to style"),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
}

/// One toolbar group, a linked Box named `group-<name>`; `rests_insensitive` starts it greyed.
pub(crate) fn cut_tool_group(
    name: &str,
    tools: &[cut_screen::Tool],
    rests_insensitive: bool,
) -> gtk::Box {
    let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    group.set_widget_name(&format!("group-{name}"));
    // Only `group-zoom` expands and absorbs the slack. The scroller inside must not be `hexpand_set`: GTK sizes
    // a non-expanding scrollable at its parent's allocation, and the Cut page box is as wide as the tape.
    let absorbs_slack = name == "zoom";
    group.set_halign(if absorbs_slack {
        gtk::Align::Fill
    } else {
        gtk::Align::Start
    });
    group.set_hexpand(absorbs_slack);
    // An inner row that scrolls when the bar is narrower; a bare `gtk::Box` would pin the window's width.
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_widget_name(&format!("group-{name}-row"));
    row.add_css_class("linked");
    for tool in tools {
        let button = gtk::Button::with_label(tool.label);
        if let Some(icon) = cut_screen::tool_icon(tool.name) {
            button.set_icon_name(icon);
        }
        button.set_widget_name(tool.name);
        button.set_tooltip_text(Some(tool.tip));
        // A click leaves the focus where it was, or the next Space or Enter presses the button again.
        button.set_focus_on_click(false);
        button.set_sensitive(!rests_insensitive);
        row.append(&button);
    }
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    scroller.set_propagate_natural_width(true);
    // No width floor: the Cut page box is as wide as the tape, so a minimum here moves the window's floor.
    scroller.set_child(Some(&row));
    group.append(&scroller);
    group
}

/// The effects dropdown's six named rows, as a Box of buttons: a menu model cannot be inspected by name.
pub(crate) fn cut_effect_menu(window: &adw::ApplicationWindow) -> gtk::Popover {
    let popover = gtk::Popover::new();
    let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
    shell.set_widget_name("effect-menu-popover");
    let title = gtk::Label::new(Some(cut_screen::EFFECT_MENU_TITLE));
    title.set_widget_name("effect-menu-title");
    title.set_halign(gtk::Align::Start);
    title.set_margin_start(8);
    title.set_margin_top(4);
    title.set_margin_bottom(2);
    shell.append(&title);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.set_widget_name("effect-menu");
    for item in cut_screen::EFFECT_ITEMS {
        let row = gtk::Button::with_label(item.label);
        row.set_widget_name(item.name);
        let tip = cut_screen::effect_item_tip(item.tip);
        row.set_tooltip_text(Some(&tip));
        let owner = window.clone();
        let kind_id = item.tip.to_string();
        row.connect_clicked(move |row| {
            // Close on a pick: left open, the modal popover swallows the drag a picked ⊕ Zoom or ❝ Text waits for.
            if let Some(popover) = row
                .ancestor(gtk::Popover::static_type())
                .and_then(|w| w.downcast::<gtk::Popover>().ok())
            {
                popover.popdown();
            }
            let Some(kind) = cut::EffectKind::parse(&kind_id) else {
                return;
            };
            let say = press_effect_item(&owner, kind);
            // A form the pick opened takes the column under its pinned heading, as an edited one does.
            if crate::ui::window_selection::any_effect_form_open() {
                crate::ui::cut_form_frame::set_pinned(
                    &owner,
                    Some(&format!("new {}", crate::fx_record::label_of(kind))),
                );
            }
            if let Some(status) = find_widget_by_name(owner.upcast_ref(), "status-line")
                .and_then(|w| w.downcast::<gtk::Label>().ok())
            {
                status.set_text(&say);
            }
        });
        list.append(&row);
    }
    shell.append(&list);
    popover.set_child(Some(&shell));
    popover
}

pub(crate) fn sources_list(
    session: &Rc<RefCell<Project>>,
    status: &gtk::Label,
) -> (gtk::Widget, gtk::Box, gtk::EventControllerKey) {
    let list = gtk::ListBox::new();
    list.set_widget_name("sources-list");
    list.add_css_class("boxed-list");
    // Said while the list is empty, not as a tooltip, which every row under the pointer showed.
    let empty = gtk::Label::new(Some(sources::LIST_TIP));
    empty.set_widget_name("sources-empty");
    empty.add_css_class("dim-label");
    empty.set_wrap(true);
    empty.set_margin_top(24);
    empty.set_margin_bottom(24);
    empty.set_margin_start(24);
    empty.set_margin_end(24);
    list.set_placeholder(Some(&empty));
    let rows = source_rows::Rows {
        session: Rc::clone(session),
        status: status.clone(),
        list: list.clone(),
    };
    source_rows::append_all(&rows);
    let (bar, keys) = source_rows::wire_selection(&rows);
    (list.upcast(), bar, keys)
}

fn editor_scroller(scroller: &gtk::ScrolledWindow) -> gtk::Widget {
    // Fill the column (§1) with no height cap; `BENCH_MIN_H` is the only height rule.
    scroller.set_vexpand(true);
    scroller.set_vexpand_set(true);
    // `Automatic` would make the minimum width zero and the bench unreadably thin in a narrow half.
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_hexpand(true);
    scroller.set_hexpand_set(true);
    scroller.clone().upcast::<gtk::Widget>()
}
