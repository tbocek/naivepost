//! 03 F0.6: a project opens on the tab it was last worked on, Plan among them, and every switch is kept in the
//! project; a tab that cannot be entered bounces as it does under a click.

use adw::prelude::*;
use naivepost::project::Project;

use crate::common;

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[test]
fn f0_6_the_tab_is_part_of_the_project_file() {
    let dir = common::temp_dir_created("tab-kept");
    let project = Project {
        tab: "Plan".to_string(),
        ..Default::default()
    };
    naivepost::project::save(&project, &dir).expect("saved");
    assert_eq!(naivepost::project::load(&dir).expect("read").tab, "Plan");
    // A project that never left its first tab says nothing of it, so an old file reads as it did.
    let plain = serde_json::to_string(&Project::default()).unwrap();
    assert!(!plain.contains("\"tab\""), "{plain}");
}

#[test]
fn f0_6_a_project_opens_on_the_tab_it_was_last_worked_on() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        let shown = |window: &adw::ApplicationWindow| -> String {
            naivepost::ui::view_stack(window)
                .and_then(|stack| stack.visible_child_name())
                .map(|name| name.to_string())
                .unwrap_or_default()
        };
        let open = |tab: &str| {
            let project = Project {
                tab: tab.to_string(),
                ..Default::default()
            };
            let window = naivepost::ui::build_window(app, &project, "");
            window.present();
            common::settle();
            window
        };

        // Never worked on: Prepare, as ever.
        let window = open("");
        assert_eq!(shown(&window), "Prepare");
        // Every switch is kept in the project, Plan's too.
        let stack = naivepost::ui::view_stack(&window).unwrap();
        stack.set_visible_child_name("Plan");
        common::settle();
        assert_eq!(naivepost::ui::session_handle().borrow().tab, "Plan");
        stack.set_visible_child_name("Produce");
        common::settle();
        assert_eq!(naivepost::ui::session_handle().borrow().tab, "Produce");
        window.close();

        // Left on Plan: opened on Plan, its own way, so the run bar's \u{25b6} is Plan's as under a click.
        let window = open("Plan");
        assert_eq!(shown(&window), "Plan");
        assert_eq!(
            common::find_named(&window, "play-button").unwrap().tooltip_text().as_deref(),
            Some(naivepost::ui::plan_proto_window::RUN_TIP)
        );
        window.close();

        for tab in ["Narrate", "Produce"] {
            let window = open(tab);
            assert_eq!(shown(&window), tab);
            assert_eq!(naivepost::ui::state(&window).page.label(), tab);
            window.close();
        }

        // Cut with no footage cannot be entered: back on Prepare, and that is what the project holds.
        let window = open("Cut");
        assert_eq!(shown(&window), "Prepare");
        assert_eq!(naivepost::ui::session_handle().borrow().tab, "Prepare");
        // A tab the app does not have is no tab.
        window.close();
        let window = open("Publish");
        assert_eq!(shown(&window), "Prepare");
        window.close();
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(RAN.load(std::sync::atomic::Ordering::SeqCst), "the round never ran");
}
