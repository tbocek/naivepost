//! F5.2 / §07 §1: the voice picked on the Narrate page is the one ▶ on Produce speaks and stamps with. The Produce page
//! read it once, when it was wired, so a voice picked afterwards never reached the render: it re-spoke every line with
//! the voice the project had opened with.

use adw::prelude::*;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;

#[test]
fn f5_2_the_render_speaks_the_voice_picked_on_narrate() {
    common::pin_private_cwd();
    let root = common::temp_dir("voice-reaches-produce");
    let dir = root.join("voice.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    naivepost::project::save(&naivepost::project::Project::default(), &dir).unwrap();
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("loads");
        let window = ui::window::build_window_at(app, &loaded, "Prepare", &dir);
        window.present();
        ui::tab_button(&window, Page::Narrate)
            .expect("a Narrate tab")
            .emit_clicked();
        common::settle();
        assert_ne!(
            ui::produce_page::read_state().voice,
            naivepost::narrate_screen::CAPTIONS
        );
        ui::press_voice(&window, naivepost::narrate_screen::CAPTIONS);
        common::settle();
        assert_eq!(
            ui::produce_page::read_state().voice,
            naivepost::narrate_screen::CAPTIONS,
            "the Produce page speaks what Narrate picked"
        );
    });
}
