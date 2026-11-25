//! §05-cut#2 S1/S2: the Cut page's ▶ as the window seam; the rules live in [`crate::ui::cut_suggest_land`].

/// Refused or answered before the run bar opens; returns whether the caller must stop. With the preview cued or
/// playing (§F2.14's entry node), ▶ is the transport toggle and falls through to `press`.
pub fn on_play(
    window: &adw::ApplicationWindow,
    busy: bool,
    preview_started: bool,
    mut say: impl FnMut(&str),
    repaint: impl FnOnce(),
) -> bool {
    if preview_started {
        return false;
    }
    let answer = crate::ui::cut_suggest_land::suggest_press(
        window,
        &crate::ui::window_policy::live_session_policy(),
        busy,
    );
    if answer.refused {
        crate::ui::window::log_line(&format!(">>> suggest: {}", answer.said));
    }
    if !answer.said.is_empty() {
        say(&answer.said);
    }
    repaint();
    answer.stops
}
