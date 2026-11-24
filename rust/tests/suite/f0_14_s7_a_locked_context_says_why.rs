//! §03 F0.14 S7: a project whose profile cannot be read keeps its stored context read-only, and the box says why
//! (its tooltip, and the log once). First rewrite: the box only went read-only, with no word of the reason.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::ui;

use crate::common;

static RAN: AtomicBool = AtomicBool::new(false);

#[test]
fn f0_14_s7_a_locked_context_says_why() {
    common::pin_private_cwd();
    let root = common::temp_dir_tagged("profile-locked");
    let dir = root.join("demo.naivepost");
    common::copy_fixture(&dir);
    let mut project = naivepost::project::load(&dir).expect("the project loads");
    project.profile = Some(naivepost::project::ProfileUse {
        name: "Gone Away".into(),
        ..Default::default()
    });
    naivepost::project::save(&project, &dir).expect("saved");
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Prepare", &dir);
        window.present();
        common::settle();
        let editor = common::find_named(&window, "bench-text")
            .and_then(|w| w.downcast::<gtk4::TextView>().ok())
            .expect("the context box");
        assert!(!editor.is_editable(), "the stored context is read-only");
        let tip = editor
            .tooltip_text()
            .map(|t| t.to_string())
            .unwrap_or_default();
        assert!(
            tip.contains("Gone Away") && tip.contains("read-only"),
            "it says why: {tip:?}"
        );
        let told = ui::window_logs()
            .iter()
            .filter(|line| line.contains("Gone Away"))
            .count();
        assert_eq!(told, 1, "said once in the log: {:?}", ui::window_logs());
        window.close();
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst));
}
