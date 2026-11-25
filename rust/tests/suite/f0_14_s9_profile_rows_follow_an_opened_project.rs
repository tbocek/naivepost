//! F0.14 S9 (spec/03-shell.md §5b) — a profile's `## produce` rows changed while the project was closed are the
//! project's rows when it opens: in the window, on disk and greyed on Produce. Own file: one round per process.

use adw::prelude::*;
use naivepost::profile;
use naivepost::ui;

use crate::common;

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[test]
fn f0_14_s9_an_opened_project_takes_its_profiles_produce_rows() {
    common::pin_private_cwd();
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    profile::save(
        &paths,
        "Weekly",
        "A weekly news show.\n## produce\nTranslate: German\n",
    )
    .expect("the profile is on this machine");
    let root = common::temp_dir_tagged("profile-follows");
    let dir = root.join("demo.naivepost");
    common::copy_fixture(&dir);
    let mut project = naivepost::project::load(&dir).expect("the project loads");
    project.profile = Some(naivepost::project::ProfileUse {
        name: "Weekly".to_string(),
        values: Default::default(),
        ..Default::default()
    });
    project.produce.translate = Vec::new();
    naivepost::project::save(&project, &dir).expect("the project is kept");
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Produce", &dir);
        window.present();
        common::settle();
        let german = vec!["German".to_string()];
        assert_eq!(
            ui::session_handle().borrow().produce.translate,
            german,
            "in the window"
        );
        assert_eq!(
            naivepost::project::load(&dir)
                .expect("the project file")
                .produce
                .translate,
            german,
            "kept in naivepost.json"
        );
        assert_eq!(
            ui::produce_page::read_state().translate,
            german,
            "and shown on the Produce page"
        );
        window.close();
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the round never ran"
    );
}
