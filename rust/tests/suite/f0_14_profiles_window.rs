//! F0.14 S1/S2 (§03-shell §5b): the Profiles window's New, Save as…, Load…, 🗑 and ⓘ.

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::profile;

use crate::common;
use crate::common::find_in;

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[test]
fn f0_14_s1_s2_the_profiles_window_new_load_save_as_trash_and_syntax() {
    use naivepost::ui::profiles_dialog as dialog;
    common::pin_private_cwd();
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    profile::save(&paths, "Lecture", "A lecture.").expect("a profile on this machine");
    let outside = common::temp_dir_tagged("profiles-outside");
    std::fs::create_dir_all(&outside).unwrap();
    common::one_app_round(move |_app| {
        let window = dialog::open_edit(None, None);
        common::settle();
        assert_eq!(
            dialog::edit_state_for_test(),
            Some((None, false, false)),
            "New: no Save, no 🗑"
        );
        let syntax = find_in(window.upcast_ref(), "profile-syntax-text")
            .and_then(|w| w.downcast::<gtk::Label>().ok())
            .expect("ⓘ carries the syntax");
        assert!(syntax.text().contains("choice+") && syntax.text().contains("{{name}}"));
        assert!(find_in(window.upcast_ref(), "profile-delete")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .is_some_and(|b| b.icon_name().as_deref() == Some("user-trash-symbolic")));

        let said = dialog::save_as_to(&profile::dir(&paths).join("News.txt"));
        assert!(said.starts_with("profile News saved"), "{said}");
        assert_eq!(
            dialog::edit_state_for_test(),
            Some((Some("News".into()), true, true))
        );
        assert!(
            profile::list(&paths).contains(&"News".to_string()),
            "News is a profile now"
        );
        let shared = outside.join("shared.txt");
        assert_eq!(
            dialog::save_as_to(&shared),
            format!("written to {}", shared.display())
        );
        assert!(std::fs::read_to_string(&shared)
            .unwrap()
            .contains("{{title}}"));
        assert_eq!(
            dialog::edit_state_for_test().unwrap().0,
            Some("News".into())
        );

        std::fs::write(outside.join("other.txt"), "Someone else's context.").unwrap();
        assert!(dialog::load_from(&outside.join("other.txt")).starts_with("loaded from"));
        assert_eq!(dialog::edit_state_for_test(), Some((None, false, false)));
        dialog::load_from(&profile::dir(&paths).join("Lecture.txt"));
        assert_eq!(
            dialog::edit_state_for_test(),
            Some((Some("Lecture".into()), true, true))
        );

        dialog::delete_for_test();
        assert!(
            !profile::list(&paths).contains(&"Lecture".to_string()),
            "Lecture is gone"
        );
        assert_eq!(dialog::edit_state_for_test(), Some((None, false, false)));
        window.close();
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the window round never ran"
    );
}
