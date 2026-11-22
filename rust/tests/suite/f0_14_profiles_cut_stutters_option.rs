//! The profile's `Cut stutters` option (2026-11-22): a checkbox in the Profiles window, kept in the file as its
//! `## options` section, never shown as text in the template box. Its own file: `one_app_round` runs one round per
//! process.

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
    while let Some(current) = child {
        if let Some(found) = find_in(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

#[test]
fn f0_14_the_profiles_window_sets_cut_stutters_with_a_checkbox() {
    use naivepost::ui::profiles_dialog as dialog;
    common::pin_private_cwd();
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    common::one_app_round(move |_app| {
        let window = dialog::open_edit(None, None);
        common::settle();
        let stutters = find_in(window.upcast_ref(), "profile-cut-stutters")
            .and_then(|w| w.downcast::<gtk::CheckButton>().ok())
            .expect("the Cut stutters checkbox");
        assert!(!stutters.is_active(), "off unless the profile says yes");
        stutters.set_active(true);
        dialog::save_as_to(&profile::dir(&paths).join("Stutters.txt"));
        let saved = profile::load(&paths, "Stutters").expect("saved");
        assert!(saved.contains("## options\nCut stutters: yes"), "{saved}");
        assert!(profile::option_on(&saved, profile::OPTION_CUT_STUTTERS));
        let template = find_in(window.upcast_ref(), "profile-template")
            .and_then(|w| w.downcast::<gtk::TextView>().ok())
            .expect("the template box");
        let buffer = template.buffer();
        let (start, end) = buffer.bounds();
        assert!(
            !buffer.text(&start, &end, false).contains("## options"),
            "the options are not text in the box"
        );
        // Off again and saved: the section goes.
        stutters.set_active(false);
        dialog::save_as_to(&profile::dir(&paths).join("Stutters.txt"));
        let saved = profile::load(&paths, "Stutters").expect("saved");
        assert!(!saved.contains("## options"), "{saved}");
        window.close();
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the round never ran"
    );
}
