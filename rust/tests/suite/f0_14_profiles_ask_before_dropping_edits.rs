//! §03 Profiles: unsaved edits in the Profiles window are not dropped without asking. Picking another profile or
//! closing the window with changes not saved asks "Discard your changes to ‹name›?", Keep editing the default. First
//! rewrite: the edits were dropped without a word.

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::profile;

use crate::common;

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn find_in(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if node.widget_name() == name {
        return Some(node.clone());
    }
    let mut child = node.first_child();
    while let Some(widget) = child {
        if let Some(found) = find_in(&widget, name) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

#[test]
fn f0_14_unsaved_profile_edits_are_asked_about_before_they_go() {
    use naivepost::ui::profiles_dialog as dialog;
    common::pin_private_cwd();
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    profile::save(&paths, "Lecture", "A lecture.").expect("a profile");
    profile::save(&paths, "News", "A news segment.").expect("a profile");
    common::one_app_round(move |_app| {
        let window = dialog::open_edit(None, Some("Lecture"));
        common::settle();
        let editor = find_in(window.upcast_ref(), "profile-template")
            .and_then(|w| w.downcast::<gtk::TextView>().ok())
            .expect("the template box");
        let picker = find_in(window.upcast_ref(), "profiles-list")
            .and_then(|w| w.downcast::<gtk::DropDown>().ok())
            .expect("the profile dropdown");
        // Nothing typed: another profile opens without a question.
        assert!(dialog::discard_question_for_test().is_none());
        editor.buffer().set_text("A lecture, edited and not saved.");
        common::settle();
        // Pick News (row 2: New, Lecture, News).
        picker.set_selected(2);
        common::settle();
        let question =
            dialog::discard_question_for_test().expect("the window asks before dropping the edits");
        assert!(
            question.heading().unwrap_or_default().contains("Lecture"),
            "{:?}",
            question.heading()
        );
        question.response("keep");
        common::settle();
        let text = editor.buffer().text(
            &editor.buffer().start_iter(),
            &editor.buffer().end_iter(),
            false,
        );
        assert!(
            text.contains("edited and not saved"),
            "Keep editing keeps the text: {text}"
        );
        assert_eq!(
            dialog::edit_state_for_test().unwrap().0,
            Some("Lecture".into()),
            "and the profile being edited"
        );
        // Closing asks too; Discard closes.
        window.close();
        common::settle();
        assert!(
            window.is_visible(),
            "the window stays open until the question is answered"
        );
        dialog::discard_question_for_test()
            .expect("closing asks")
            .response("discard");
        common::settle();
        assert!(!window.is_visible(), "Discard closes it");
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the window round never ran"
    );
}
