//! 03-shell §1's margins: "nothing on a page or in the bottom bar touches the window's edge or a divider".

use gtk4 as gtk;

/// The gap on each side of a divider, either way.
pub const DIVIDER_GAP_PX: i32 = 12;

pub const PAGE_EDGE_PX: i32 = 12;

pub const TEXT_INSET_PX: i32 = 8;

/// The bottom bar's distance from the window's left, right and bottom edges.
pub const BAR_EDGE_PX: i32 = 12;

pub const BAR_TOP_PX: i32 = 12;

/// Between the run row and the log header under it, and between the run row's controls.
pub const BAR_GAP_PX: i32 = 8;

/// GTK lays margins outside a widget's size request, so the band's request is its height less these.
pub const BAR_MARGINS_PX: i32 = BAR_TOP_PX + BAR_EDGE_PX;

pub const BAR_SPACING_PX: i32 = BAR_MARGINS_PX + BAR_GAP_PX;

/// The children of every divider kept off it; the shell's own divider is left out (its halves keep 12 px).
pub fn css() -> String {
    format!(
        "paned.horizontal > :first-child {{ margin-right: {DIVIDER_GAP_PX}px; }}\n\
         paned.horizontal > :last-child {{ margin-left: {DIVIDER_GAP_PX}px; }}\n\
         paned.vertical > :first-child {{ margin-bottom: {DIVIDER_GAP_PX}px; }}\n\
         paned.vertical > :last-child {{ margin-top: {DIVIDER_GAP_PX}px; }}\n\
         #main-divider > :first-child {{ margin-bottom: 0; }}\n\
         #main-divider > :last-child {{ margin-top: 0; }}\n\
         button.text-button {{ padding-top: 0; padding-bottom: 0; min-height: 34px; }}\n\
         #play-button, #stop-button, #play-recording-button, #play-cut-button, #review-cuts-button, #narrate-play, \
         #take-play, #sample-play, #sample-stop, .media-button {{ font-family: \"Noto Sans Symbols 2\"; }}\n\
         .video-plate, .video-plate:hover, .video-plate:active, .video-plate:focus {{ background: #000000; \
         border: none; border-radius: 0; box-shadow: none; outline: none; padding: 0; min-width: 0; min-height: 0; }}\n"
    )
}

/// Never less than the text box already had.
pub fn text_box(view: &gtk::TextView) {
    use gtk::prelude::TextViewExt;
    view.set_left_margin(view.left_margin().max(TEXT_INSET_PX));
    view.set_right_margin(view.right_margin().max(TEXT_INSET_PX));
    view.set_top_margin(view.top_margin().max(TEXT_INSET_PX));
    view.set_bottom_margin(view.bottom_margin().max(TEXT_INSET_PX));
}

pub fn install_once() {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&css());
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
}
