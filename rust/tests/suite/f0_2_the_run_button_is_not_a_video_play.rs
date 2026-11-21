//! §03 §2: the run bar's ▶ runs the step; it plays no video. At rest it wears a play with a cog (the app's own symbolic
//! icon, found by name once the window put its icon folder on the display's search path), not the plain play the
//! picture's transport wears.

use adw::prelude::*;
use naivepost::ui;

use crate::common;

#[test]
fn f0_2_the_run_button_is_not_a_video_play() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        let project = naivepost::project::Project::default();
        let window = ui::build_window(app, &project, "Prepare");
        window.present();
        common::settle();
        let play = ui::play_button(&window).expect("the run bar has its ▶");
        assert_eq!(
            play.icon_name().map(|name| name.to_string()),
            Some(naivepost::run::PLAY_ICON.to_string())
        );
        assert_ne!(
            naivepost::run::PLAY_ICON,
            "media-playback-start-symbolic",
            "not the video play"
        );
        assert!(
            gtk4::IconTheme::for_display(&WidgetExt::display(&window))
                .has_icon(naivepost::run::PLAY_ICON),
            "the theme finds the play with a cog by name"
        );
    });
}
