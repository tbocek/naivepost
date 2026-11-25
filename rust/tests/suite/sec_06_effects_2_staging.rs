// §06-effects §2 S2: the door the Effect-menu screen stages through returns the app's own rows in
// `fx_lane::MENU_ORDER`'s order. One `#[test]`: these checks mutate process-shared GTK state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::ui;

use crate::common;
use common::settle;

static RAN_MENU_STAGE: AtomicBool = AtomicBool::new(false);

/// A Cut-tab window with no cut seeded, as the snapshot staging steps expect.
fn cut_page(app: &adw::Application) -> adw::ApplicationWindow {
    common::cut_page_empty(app)
}

fn staged_menu_lists_the_app_s_rows(app: &adw::Application) {
    let window = cut_page(app);
    let rows = naivepost::snapshot_effect_menu::stage(&window);
    // The header first, then the six entries, as `stage` reads them off the popover's box.
    assert_eq!(
        rows.len(),
        fx_lane_len() + 1,
        "the staging step read {} rows from the popover (six effects plus the header)",
        rows.len()
    );
    let items: Vec<&str> = rows.iter().skip(1).map(|row| row.as_str()).collect();
    // Each row is `"<widget name>: <label>"`.
    let names: Vec<&str> = items
        .iter()
        .map(|row| row.split(": ").next().unwrap())
        .collect();
    let wanted: Vec<&str> = naivepost::cut_screen::EFFECT_ITEMS
        .iter()
        .map(|item| item.name)
        .collect();
    assert_eq!(
        names, wanted,
        "the staged menu is not in the spec's row order"
    );
    let labels: Vec<String> = items
        .iter()
        .map(|row| row.split(": ").nth(1).unwrap_or_default().to_string())
        .collect();
    assert_eq!(
        labels,
        naivepost::snapshot_effect_menu::labels_in_menu_order(),
        "the staged menu's labels are not the ones fx_lane::MENU_ORDER implies"
    );
    RAN_MENU_STAGE.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn fx_lane_len() -> usize {
    naivepost::fx_lane::MENU_ORDER.len()
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s2_the_staged_menu_lists_the_app_s_own_rows() {
    // Pin cwd to a temp root before anything builds.
    let root = std::env::temp_dir().join(format!("np-s06e2stage-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(staged_menu_lists_the_app_s_rows);
        app.run_with_args::<&str>(&[]);
    });

    assert!(
        RAN_MENU_STAGE.load(Ordering::SeqCst),
        "the menu-staging check never ran"
    );
}
