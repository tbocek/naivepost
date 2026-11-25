// §06-effects §2 S1, the wire: the ✚ Effect dropdown really opens, and its rows are the six the spec's picture
// shows, in order, mapped. One `#[test]`: these checks mutate process-shared GTK state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut_screen::EFFECT_ITEMS;
use naivepost::fx_lane;
use naivepost::ui;

use crate::common;
use common::settle;

static RAN_MENU: AtomicBool = AtomicBool::new(false);

/// The trigger is a `MenuButton`, not a plain Button, so it needs its own lookup.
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
    found.expect("the Cut page drew a MenuButton named effect-button")
}

use common::cut_page_empty as cut_page;

fn menu_shows_the_rows(app: &adw::Application) {
    let window = cut_page(app);
    let button = menu_button(&window, "effect-button");

    // Closed to begin with, or "the toggle opened it" could not fail.
    assert!(!button.is_active(), "the Effect dropdown starts closed");
    // GTK 4.22 opens a MenuButton on a later iteration, and headless (no grab) may close it a few after; each side
    // is waited for as a condition, so a dropdown that cannot stay open fails by name instead of racing.
    button.set_active(true);
    common::wait_until(
        "the Effect dropdown opened when the toolkit toggled it",
        || button.is_active() && button.popover().is_some_and(|popover| popover.is_visible()),
    );
    // An ungrabbed popup goes away again, so the rows are read now, while the wait above proved it open.
    assert!(
        button.is_active(),
        "the Effect dropdown opened when the toolkit toggled it"
    );
    assert!(
        button.popover().is_some_and(|popover| popover.is_visible()),
        "an open dropdown shows its popover"
    );

    let popover = button.popover().expect("the Effect dropdown has a popover");
    // The popover's child is a header label plus the `effect-menu` box; the rows are read from that box by name.
    let shell = popover
        .child()
        .and_then(|child| child.downcast::<gtk::Box>().ok())
        .expect("the Effect popover holds a Box");
    let list = shell
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .find(|child| child.widget_name() == "effect-menu")
        .and_then(|child| child.downcast::<gtk::Box>().ok())
        .expect("the Effect popover holds the `effect-menu` box of rows");
    let rows: Vec<gtk::Button> = list
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|row| row.downcast::<gtk::Button>().ok())
        .collect();

    let wanted: Vec<(&str, &str)> = EFFECT_ITEMS
        .iter()
        .map(|item| (item.name, item.label))
        .collect();
    assert_eq!(
        wanted.len(),
        fx_lane::MENU_ORDER.len(),
        "the dropdown table and `fx_lane::MENU_ORDER` disagree about how many effects there are"
    );
    assert_eq!(
        rows.len(),
        wanted.len(),
        "the popover drew the six effect rows"
    );
    for (index, (name, label)) in wanted.iter().enumerate() {
        let row = &rows[index];
        assert_eq!(
            row.widget_name(),
            *name,
            "row {} of the open menu is not `{name}` -- the order on screen is not the spec's",
            index + 1
        );
        assert_eq!(
            row.label().unwrap_or_default().as_str(),
            *label,
            "row `{name}` does not read as the label the spec's picture gives it"
        );
        assert!(row.is_visible(), "`{name}` is hidden inside an open menu");
    }

    // Mapped, not just visible; the popover has its own surface, so each widget is asked for itself.
    for (name, _) in wanted.iter() {
        let row = rows
            .iter()
            .find(|row| row.widget_name() == *name)
            .expect("row found above");
        assert!(
            row.is_mapped(),
            "`{name}` is visible but never drawn -- a popover that did not map"
        );
    }

    // The spec's order is `fx_lane::MENU_ORDER`, read back rather than restated.
    let spec_order: Vec<String> = rows
        .iter()
        .map(|row| row.label().unwrap_or_default().to_string())
        .collect();
    assert_eq!(
        spec_order,
        naivepost::snapshot_effect_menu::labels_in_menu_order(),
        "the open menu's rows are not in fx_lane::MENU_ORDER"
    );

    button.set_active(false);
    settle();
    assert!(
        !button.is_active(),
        "and it closes again, so the check proved a toggle both ways"
    );

    RAN_MENU.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_menu_shot_is_the_page_it_opens_on() {
    // §06 answer 3(b): the menu is painted over the Cut page, so this screen claims no subject of its own.
    assert!(
        !naivepost::snapshot_effect_menu::is_menu_subject("06-effect-menu"),
        "the menu is painted OVER the page shot now, so no subject takes this screen's name"
    );
    for other in ["06-lane", "05-cut"] {
        assert!(
            !naivepost::snapshot_effect_menu::is_menu_subject(other),
            "{other}'s picture is a page, so its `<name>.png` must stay the page"
        );
    }
    // No subject takes this screen's asked name, and no sidecar is renamed over it.
    assert!(
        !naivepost::snapshot_subjects::subject_takes_the_name("06-effect-menu"),
        "nothing may push this screen's page shot aside for a subject file"
    );
    assert_eq!(
        naivepost::snapshot_subjects::subject_sidecar("06-effect-menu"),
        None,
        "no sidecar is renamed over this screen's asked name"
    );
}

/// `gio` refuses a second `run_with_args`, so every check here is a step of one activation.
fn run_the_menu_once() {
    if RAN_MENU.load(Ordering::SeqCst) {
        return;
    }
    let root = std::env::temp_dir().join(format!("np-s06e2menu-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            menu_shows_the_rows(app);
        });
        app.run_with_args::<&str>(&[]);
    });
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s1_the_effect_menu_shows_the_six_rows_in_its_order() {
    run_the_menu_once();

    assert!(
        RAN_MENU.load(Ordering::SeqCst),
        "the open-the-menu check never ran"
    );
}
