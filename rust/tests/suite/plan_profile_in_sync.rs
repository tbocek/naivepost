//! 03-shell Plan, "The profile": Plan's picker and Prepare's are one choice. Chosen on either, the other shows
//! it and the project holds it.

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::profile;

use crate::common;

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[test]
fn sec_03_shell_plan_s2_the_profile_is_one_choice_on_plan_and_on_prepare() {
    common::pin_private_cwd();
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    profile::save(&paths, "Lecture", "A lecture.").expect("a profile");
    profile::save(&paths, "News", "A news segment.").expect("a profile");
    common::one_app_round(move |app| {
        let window =
            naivepost::ui::build_window(app, &naivepost::project::Project::default(), "");
        window.present();
        common::settle();
        let picker = |name: &str| -> gtk::DropDown {
            common::find_named(&window, name)
                .unwrap_or_else(|| panic!("the window has {name}"))
                .downcast()
                .unwrap()
        };
        let shown = |name: &str| -> String {
            picker(name)
                .selected_item()
                .and_then(|item| item.downcast::<gtk::StringObject>().ok())
                .map(|item| item.string().to_string())
                .unwrap_or_default()
        };
        let stack: adw::ViewStack = common::find_named(&window, "plan-page")
            .and_then(|page| page.ancestor(adw::ViewStack::static_type()))
            .and_then(|stack| stack.downcast().ok())
            .expect("Plan is a tab of the window");
        let session = naivepost::ui::session_handle();
        let held_name = || session.borrow().profile.as_ref().map(|used| used.name.clone());

        stack.set_visible_child_name(naivepost::ui::plan_proto_window::TAB);
        common::settle();
        assert_eq!(shown("plan-profile"), naivepost::ui::plan_proto_window::NO_PROFILE);

        // Chosen on Plan: the project holds it, and Prepare's picker shows it.
        picker("plan-profile").set_selected(2);
        common::settle();
        assert_eq!(shown("plan-profile"), "News");
        assert_eq!(held_name().as_deref(), Some("News"));
        assert_eq!(shown("profile-picker"), "News");

        // Chosen on Prepare: Plan shows it the next time it is looked at.
        stack.set_visible_child_name("Prepare");
        common::settle();
        picker("profile-picker").set_selected(1);
        common::settle();
        assert_eq!(held_name().as_deref(), Some("Lecture"));
        stack.set_visible_child_name(naivepost::ui::plan_proto_window::TAB);
        common::settle();
        assert_eq!(shown("plan-profile"), "Lecture");

        // The plan's script is in the profile's Script field as it is written: no step hands it on.
        profile::save(
            &paths,
            "News",
            "---\nscript: textarea \"Script\"\n---\nA news segment.\n{{script}}",
        )
        .expect("a profile with a script field");
        picker("plan-profile").set_selected(2);
        common::settle();
        let dir = naivepost::startup::open_dir();
        let mut episode = naivepost::plan_proto::from_script("13-news", "Said first.\n\nSaid second.");
        episode.topics[0].brolls.push(naivepost::plan_proto::Broll {
            after: 1,
            about: "A timeline.".to_string(),
            ..Default::default()
        });
        naivepost::plan_proto::save(&dir, &episode).unwrap();
        stack.set_visible_child_name("Prepare");
        common::settle();
        stack.set_visible_child_name(naivepost::ui::plan_proto_window::TAB);
        common::settle();
        // An edit, and the timer's write.
        let say: gtk::TextView = common::find_named(&window, "plan-script")
            .and_then(|_| {
                common::find_named(&window, "plan-open-0")
                    .and_then(|open| open.downcast::<gtk::Button>().ok())
                    .map(|open| open.emit_clicked())
                    .and_then(|_| common::find_named(&window, "plan-say-0-1"))
            })
            .expect("the second paragraph")
            .downcast()
            .unwrap();
        say.buffer().set_text("Said second, again.");
        common::real_input::drain(std::time::Duration::from_millis(1500), std::time::Duration::from_secs(5));
        let held = session
            .borrow()
            .profile
            .as_ref()
            .and_then(|used| used.values.get("script").cloned());
        assert_eq!(
            held.as_deref(),
            Some("Said first.\n\n[B-ROLL: A timeline.]\n\nSaid second, again.")
        );
        assert!(session.borrow().context.contains("[B-ROLL: A timeline.]"), "Prepare's context has it");

        // A script put into the field on Prepare since is the person's: the plan's next change leaves it, and the
        // chat says so (first build: the plan wrote over it).
        session
            .borrow_mut()
            .profile
            .as_mut()
            .expect("a profile is chosen")
            .values
            .insert("script".to_string(), "Pasted on Prepare.".to_string());
        say.buffer().set_text("Said second, a third time.");
        common::real_input::drain(std::time::Duration::from_millis(1500), std::time::Duration::from_secs(5));
        let held = session
            .borrow()
            .profile
            .as_ref()
            .and_then(|used| used.values.get("script").cloned());
        assert_eq!(held.as_deref(), Some("Pasted on Prepare."), "the pasted script stays");
        let told = (0..40).any(|at| {
            common::find_named(&window, &format!("plan-said-{at}"))
                .and_then(|said| said.downcast::<gtk::Label>().ok())
                .is_some_and(|said| said.text() == naivepost::ui::plan_proto_window::LEFT_APART)
        });
        assert!(told, "the chat says the plan leaves it");

        // And back to none, from Plan.
        picker("plan-profile").set_selected(0);
        common::settle();
        assert_eq!(held_name(), None);
        assert_eq!(shown("profile-picker"), naivepost::ui::profile_form::NONE);

        // A second window, as File → Open builds one beside the first: its Plan chooses for its own project,
        // not the first one's (first build: Plan always reached the first window's form).
        let second = naivepost::ui::build_window(app, &naivepost::project::Project::default(), "");
        second.present();
        common::settle();
        let opened = naivepost::ui::session_handle();
        assert!(!std::rc::Rc::ptr_eq(&opened, &session), "the second window has a project of its own");
        let second_stack: adw::ViewStack = common::find_named(&second, "plan-page")
            .and_then(|page| page.ancestor(adw::ViewStack::static_type()))
            .and_then(|stack| stack.downcast().ok())
            .expect("Plan is a tab of the second window");
        second_stack.set_visible_child_name(naivepost::ui::plan_proto_window::TAB);
        common::settle();
        let second_picker: gtk::DropDown = common::find_named(&second, "plan-profile")
            .expect("the second window's Plan has its picker")
            .downcast()
            .unwrap();
        second_picker.set_selected(1);
        common::settle();
        assert_eq!(
            opened.borrow().profile.as_ref().map(|used| used.name.clone()).as_deref(),
            Some("Lecture"),
            "the open project holds the choice"
        );
        assert_eq!(held_name(), None, "the first window's project is left alone");
        second.close();
        window.close();
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(RAN.load(std::sync::atomic::Ordering::SeqCst), "the round never ran");
}
