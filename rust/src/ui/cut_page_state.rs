//! Everything the Cut page holds between presses, in one place. One per window thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

type PerWindow<T> = RefCell<Vec<Rc<RefCell<Vec<T>>>>>;
/// A stop's still: the frame file, its change time and its decoded surface.
type Still = (PathBuf, Option<SystemTime>, Option<cairo::ImageSurface>);
type ByFile<T> = RefCell<HashMap<PathBuf, (SystemTime, T)>>;

pub(crate) struct CutPage {
    pub(crate) whole:
        std::cell::RefCell<Option<(std::path::PathBuf, std::time::SystemTime, Vec<String>)>>,
    pub(crate) band_press_drags: std::cell::RefCell<Option<crate::ui::cut_band_press::BarDrag>>,
    /// A bar drag in flight: the whole gesture costs ONE history entry.
    pub(crate) in_flight: std::cell::Cell<bool>,
    pub(crate) history_spent: std::cell::Cell<bool>,
    pub(crate) left: std::cell::RefCell<Option<crate::ui::cut_band_trim::BorderDrag>>,
    /// An over-insert's edge in hand (F2.12 S5): the drag resizes the insert, the footage following.
    pub(crate) insert_edge: std::cell::RefCell<Option<crate::ui::cut_insert_edge::InsertEdge>>,
    /// An effect bar's end in hand on the band's effects lane (F3.8).
    pub(crate) effect_edge: std::cell::RefCell<Option<crate::ui::cut_effect_edge::EffectEdge>>,
    /// Thumbnail-size grip in hand: rows above the edge taken, and the thumbnail height at the press.
    pub(crate) grip: std::cell::Cell<Option<(usize, u32)>>,
    /// The sound strip's height at the press of its grip.
    pub(crate) wave_grip: std::cell::Cell<Option<f64>>,
    /// The pointer the band last asked for: set only on change, to save a display round trip per motion.
    pub(crate) shown: std::cell::Cell<Option<&'static str>>,
    pub(crate) left_gesture: std::cell::RefCell<Option<gtk4::GestureDrag>>,
    pub(crate) right_gesture: std::cell::RefCell<Option<gtk4::GestureClick>>,
    pub(crate) band_motion: std::cell::RefCell<Option<gtk4::EventControllerMotion>>,
    pub(crate) cam_watches:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::cut_cam::Watch>>>>,
    pub(crate) watched_css_loaded: std::cell::Cell<bool>,
    pub(crate) camera_refresh: std::cell::Cell<bool>,
    pub(crate) card_hold_clicks: std::cell::RefCell<Option<gtk4::GestureClick>>,
    pub(crate) snapshot_cards_dir: std::cell::RefCell<Option<std::path::PathBuf>>,
    pub(crate) folders: std::cell::RefCell<
        std::collections::HashMap<std::path::PathBuf, Option<std::path::PathBuf>>,
    >,
    pub(crate) present: std::cell::RefCell<std::collections::HashSet<std::path::PathBuf>>,
    pub(crate) film_cache_asked: std::cell::RefCell<std::collections::HashSet<std::path::PathBuf>>,
    pub(crate) failed: std::cell::RefCell<std::collections::HashSet<std::path::PathBuf>>,
    pub(crate) queue: std::cell::RefCell<Option<crate::ui::cut_film_cache::Queue>>,
    pub(crate) session_recordings: PerWindow<crate::timeline::Recording>,
    pub(crate) session_declared: std::cell::RefCell<Vec<std::cell::Cell<bool>>>,
    pub(crate) fold_tables: PerWindow<(f64, f64)>,
    /// Per-form-kind debounce: last keystroke time, and whether a timer waits (so a burst costs ONE commit).
    pub(crate) form_stamps:
        std::cell::RefCell<std::collections::HashMap<String, (std::time::Instant, bool)>>,
    /// F3.8 S5: the record the open effect form writes into; `None` while no effect form is open.
    pub(crate) form_target: std::cell::RefCell<Option<crate::ui::cut_form_live::Target>>,
    /// `None` = nothing picked up.
    pub(crate) held: std::cell::RefCell<Option<crate::ui::cut_hand::Hand>>,
    pub(crate) label_form: std::cell::RefCell<Option<crate::fx_label::Form>>,
    /// The window whose label form was last shown, so a stale window cannot answer for a live one.
    pub(crate) last_label_window: std::cell::RefCell<Option<adw::ApplicationWindow>>,
    /// Set while [`refresh_effects_lane`] writes the widgets, so its own property writes cannot re-enter it.
    pub(crate) lane_refresh: std::cell::Cell<bool>,
    pub(crate) lane_css_loaded: std::cell::Cell<bool>,
    pub(crate) picture_owed: std::cell::RefCell<Option<crate::ui::settle::Owed>>,
    pub(crate) frame_shown: std::cell::RefCell<Option<std::path::PathBuf>>,
    pub(crate) preview_asked: std::cell::RefCell<Option<(String, f64)>>,
    pub(crate) preview_base: std::cell::RefCell<Option<String>>,
    pub(crate) snapshot_dir: std::cell::RefCell<Option<std::path::PathBuf>>,
    pub(crate) video_shown: std::cell::Cell<bool>,
    pub(crate) shapes:
        std::cell::RefCell<std::collections::HashMap<std::path::PathBuf, Option<(i32, i32)>>>,
    pub(crate) plate_shape: std::cell::RefCell<Option<(i32, i32)>>,
    pub(crate) lists: std::cell::RefCell<
        std::collections::HashMap<
            std::path::PathBuf,
            (crate::ui::cut_picture_cache::Stamp, Vec<std::path::PathBuf>),
        >,
    >,
    pub(crate) listing: std::cell::RefCell<std::collections::HashSet<std::path::PathBuf>>,
    pub(crate) pictures: std::cell::RefCell<
        std::collections::HashMap<
            std::path::PathBuf,
            (
                crate::ui::cut_picture_cache::Stamp,
                Option<crate::ui::cut_picture_cache::Picture>,
            ),
        >,
    >,
    pub(crate) decoding: std::cell::RefCell<Option<std::path::PathBuf>>,
    pub(crate) next: std::cell::RefCell<Option<std::path::PathBuf>>,
    pub(crate) rendering: std::cell::RefCell<std::collections::HashSet<std::path::PathBuf>>,
    pub(crate) on_landed: std::cell::Cell<Option<fn()>>,
    pub(crate) listed_here: std::cell::Cell<usize>,
    /// §7: the live page's picture row draws placeholders and decodes nothing; set-only (snapshots are one-shot).
    pub(crate) decode_frames: std::cell::Cell<bool>,
    /// `None` for a file that would not decode.
    pub(crate) thumbs: std::cell::RefCell<
        std::collections::HashMap<
            crate::ui::cut_picture_rows::ThumbKey,
            Option<cairo::ImageSurface>,
        >,
    >,
    pub(crate) picture_rows_asked:
        std::cell::RefCell<std::collections::HashSet<crate::ui::cut_picture_rows::ThumbKey>>,
    pub(crate) worker:
        std::cell::RefCell<Option<std::sync::mpsc::Sender<crate::ui::cut_picture_rows::ThumbKey>>>,
    pub(crate) bands: std::cell::RefCell<Vec<glib::WeakRef<gtk4::DrawingArea>>>,
    pub(crate) drawn_box: std::cell::Cell<Option<(f64, f64, f64, f64)>>,
    /// §F3.4 S5 snap lines shown: set while a placed caption's box is dragged.
    pub(crate) edit_snap: std::cell::Cell<bool>,
    /// A paint never decodes (§03-shell §1).
    pub(crate) still: RefCell<Option<Still>>,
    pub(crate) still_asked:
        std::cell::RefCell<Option<(std::path::PathBuf, Option<std::time::SystemTime>)>>,
    /// `Some(None)`: looked at, no output; `None`: not looked at yet. Merging them breaks the first-Prepare rebuild.
    pub(crate) seen: std::cell::RefCell<Option<Option<(u64, u64)>>>,
    pub(crate) in_video: std::cell::Cell<Option<(f64, f64)>>,
    pub(crate) drag_begins: std::cell::RefCell<Vec<Option<f64>>>,
    pub(crate) select_press_drags: std::cell::RefCell<
        Vec<std::rc::Rc<std::cell::RefCell<Option<crate::ui::cut_select_press::Drag>>>>,
    >,
    pub(crate) band_select_gestures: std::cell::RefCell<Option<gtk4::GestureDrag>>,
    pub(crate) lengths: std::cell::RefCell<std::collections::HashMap<String, f64>>,
    pub(crate) unreadable: std::cell::RefCell<Vec<String>>,
    pub(crate) measuring: std::cell::RefCell<(Vec<String>, Option<crate::ui::settle::Owed>)>,
    /// `None` is no form open, which also hides the holder.
    pub(crate) speed_form: std::cell::RefCell<Option<crate::cut_speed::Form>>,
    pub(crate) last_speed_window: std::cell::RefCell<Option<adw::ApplicationWindow>>,
    pub(crate) band_esc_keys: std::cell::RefCell<Option<gtk4::EventControllerKey>>,
    pub(crate) recorder: std::cell::Cell<Option<crate::ui::cut_suggest_land::Recorder>>,
    pub(crate) read: std::cell::Cell<Option<fn() -> crate::cut::Cut>>,
    pub(crate) session: std::cell::RefCell<Option<crate::ui::cut_suggest_land::Session>>,
    pub(crate) paint: std::cell::Cell<Option<crate::ui::cut_suggest_progress::Paint>>,
    /// Every reading painted, oldest first: GTK's `ProgressBar` has no getter.
    pub(crate) said: std::cell::RefCell<Vec<crate::ui::cut_suggest_watch::Progress>>,
    pub(crate) svg_chooser_asks: std::cell::Cell<usize>,
    pub(crate) svg_armed: std::cell::Cell<bool>,
    /// Carried apart from the form: the arm happens before the form exists.
    pub(crate) svg_file: std::cell::RefCell<Option<String>>,
    pub(crate) svg_form: std::cell::RefCell<Option<crate::fx_svg::Form>>,
    /// The only strong handle on the form's window, so a closed window's tree cannot answer for a live one.
    pub(crate) last_svg_window: std::cell::RefCell<Option<adw::ApplicationWindow>>,
    /// Per-file preview rasters, process-wide so one logo placed six times asks ffmpeg ONCE (S5).
    pub(crate) svg_rasters: std::cell::RefCell<crate::fx_svg::Rasters>,
    pub(crate) text_armed: std::cell::Cell<bool>,
    pub(crate) text_form: std::cell::RefCell<Option<crate::fx_text::Form>>,
    pub(crate) last_text_window: std::cell::RefCell<Option<adw::ApplicationWindow>>,
    /// §A thumbnail height (40..160 px), session only.
    pub(crate) thumb_px: std::cell::Cell<u32>,
    /// Session only, like the thumbnail height.
    pub(crate) wave_px: std::cell::Cell<f64>,
    pub(crate) trimmed: std::cell::Cell<Option<(usize, crate::cut_trim::Border)>>,
    pub(crate) verb_hand: std::cell::RefCell<Option<crate::cut_select::Selection>>,
    /// No zoom saved or chosen: the session stays fitted to the band.
    pub(crate) fits_the_band: std::cell::Cell<bool>,
    pub(crate) zoom_project: std::cell::RefCell<Option<crate::layout::Tree>>,
    /// The band's one pixels-per-second, seeded at the open zoom; the toolbar −/+ and the wheel step it.
    pub(crate) pps: std::cell::Cell<f64>,
    /// In timeline pixels from the start of the gutter.
    pub(crate) origin: std::cell::Cell<f64>,
    pub(crate) glide: std::cell::Cell<Option<(f64, f64)>>,
    pub(crate) bar_width: std::cell::Cell<f64>,
    /// `None` is no form open, which also hides the holder.
    pub(crate) volume_form: std::cell::RefCell<Option<crate::fx_volume::Form>>,
    pub(crate) last_volume_window: std::cell::RefCell<Option<adw::ApplicationWindow>>,
    pub(crate) waves: ByFile<Option<Rc<crate::wave::Wave>>>,
    pub(crate) sources: ByFile<HashMap<String, PathBuf>>,
    /// `None` means never told where the red line stands, so arming refuses instead of arming at t = 0.
    pub(crate) zoom_line_known: std::cell::RefCell<Option<bool>>,
    pub(crate) zoom_armed: std::cell::Cell<bool>,
    /// `None` hides `zoom-form`. Held by value, as the cut keeps moving under it.
    pub(crate) zoom_form: std::cell::RefCell<Option<crate::fx_zoom::Form>>,
    pub(crate) zoom_form_refresh: std::cell::Cell<bool>,
    pub(crate) last_zoom_window: std::cell::RefCell<Option<adw::ApplicationWindow>>,
}

thread_local! {
    pub(crate) static PAGE: CutPage = CutPage {
        whole: std::cell::RefCell::new(None),
        band_press_drags: std::cell::RefCell::new(None),
        in_flight: std::cell::Cell::new(false),
        history_spent: std::cell::Cell::new(false),
        left: std::cell::RefCell::new(None),
        insert_edge: std::cell::RefCell::new(None),
        effect_edge: std::cell::RefCell::new(None),
        grip: std::cell::Cell::new(None),
        wave_grip: std::cell::Cell::new(None),
        shown: std::cell::Cell::new(None),
        left_gesture: std::cell::RefCell::new(None),
        right_gesture: std::cell::RefCell::new(None),
        band_motion: std::cell::RefCell::new(None),
        cam_watches: std::cell::RefCell::new(Vec::new()),
        watched_css_loaded: std::cell::Cell::new(false),
        camera_refresh: std::cell::Cell::new(false),
        card_hold_clicks: std::cell::RefCell::new(None),
        snapshot_cards_dir: std::cell::RefCell::new(None),
        folders: std::cell::RefCell::new(std::collections::HashMap::new()),
        present: std::cell::RefCell::new(std::collections::HashSet::new()),
        film_cache_asked: std::cell::RefCell::new(std::collections::HashSet::new()),
        failed: std::cell::RefCell::new(std::collections::HashSet::new()),
        queue: std::cell::RefCell::new(None),
        session_recordings: std::cell::RefCell::new(Vec::new()),
        session_declared: std::cell::RefCell::new(Vec::new()),
        fold_tables: std::cell::RefCell::new(Vec::new()),
        form_stamps: std::cell::RefCell::new(std::collections::HashMap::new()),
        form_target: std::cell::RefCell::new(None),
        held: std::cell::RefCell::new(None),
        label_form: std::cell::RefCell::new(None),
        last_label_window: std::cell::RefCell::new(None),
        lane_refresh: std::cell::Cell::new(false),
        lane_css_loaded: std::cell::Cell::new(false),
        picture_owed: std::cell::RefCell::new(None),
        frame_shown: std::cell::RefCell::new(None),
        preview_asked: std::cell::RefCell::new(None),
        preview_base: std::cell::RefCell::new(None),
        snapshot_dir: std::cell::RefCell::new(None),
        video_shown: std::cell::Cell::new(false),
        shapes: std::cell::RefCell::new(std::collections::HashMap::new()),
        plate_shape: std::cell::RefCell::new(None),
        lists: std::cell::RefCell::new(std::collections::HashMap::new()),
        listing: std::cell::RefCell::new(std::collections::HashSet::new()),
        pictures: std::cell::RefCell::new(std::collections::HashMap::new()),
        decoding: std::cell::RefCell::new(None),
        next: std::cell::RefCell::new(None),
        rendering: std::cell::RefCell::new(std::collections::HashSet::new()),
        on_landed: std::cell::Cell::new(None),
        listed_here: std::cell::Cell::new(0),
        decode_frames: std::cell::Cell::new(false),
        thumbs: std::cell::RefCell::new(std::collections::HashMap::new()),
        picture_rows_asked: std::cell::RefCell::new(std::collections::HashSet::new()),
        worker: std::cell::RefCell::new(None),
        bands: std::cell::RefCell::new(Vec::new()),
        drawn_box: std::cell::Cell::new(None),
        edit_snap: std::cell::Cell::new(false),
        still: std::cell::RefCell::new(None),
        still_asked: std::cell::RefCell::new(None),
        seen: std::cell::RefCell::new(None),
        in_video: std::cell::Cell::new(None),
        drag_begins: std::cell::RefCell::new(Vec::new()),
        select_press_drags: std::cell::RefCell::new(Vec::new()),
        band_select_gestures: std::cell::RefCell::new(None),
        lengths: std::cell::RefCell::new(std::collections::HashMap::new()),
        unreadable: std::cell::RefCell::new(Vec::new()),
        measuring: std::cell::RefCell::new((Vec::new(), None)),
        speed_form: std::cell::RefCell::new(None),
        last_speed_window: std::cell::RefCell::new(None),
        band_esc_keys: std::cell::RefCell::new(None),
        recorder: std::cell::Cell::new(None),
        read: std::cell::Cell::new(None),
        session: std::cell::RefCell::new(None),
        paint: std::cell::Cell::new(None),
        said: std::cell::RefCell::new(Vec::new()),
        svg_chooser_asks: std::cell::Cell::new(0),
        svg_armed: std::cell::Cell::new(false),
        svg_file: std::cell::RefCell::new(None),
        svg_form: std::cell::RefCell::new(None),
        last_svg_window: std::cell::RefCell::new(None),
        svg_rasters: std::cell::RefCell::default(),
        text_armed: std::cell::Cell::new(false),
        text_form: std::cell::RefCell::new(None),
        last_text_window: std::cell::RefCell::new(None),
        thumb_px: std::cell::Cell::new(crate::ui::cut_tracks::THUMB_DEFAULT_PX),
        wave_px: std::cell::Cell::new(crate::ui::cut_tracks::ROW_WAVE_PX),
        trimmed: std::cell::Cell::new(None),
        verb_hand: std::cell::RefCell::new(None),
        fits_the_band: std::cell::Cell::new(false),
        zoom_project: std::cell::RefCell::new(None),
        pps: std::cell::Cell::new(crate::cut_screen::ZOOM_AT_OPEN),
        origin: std::cell::Cell::new(0.0),
        glide: std::cell::Cell::new(None),
        bar_width: std::cell::Cell::new(0.0),
        volume_form: std::cell::RefCell::new(None),
        last_volume_window: std::cell::RefCell::new(None),
        waves: std::cell::RefCell::new(std::collections::HashMap::new()),
        sources: std::cell::RefCell::new(std::collections::HashMap::new()),
        zoom_line_known: std::cell::RefCell::new(None),
        zoom_armed: std::cell::Cell::new(false),
        zoom_form: std::cell::RefCell::new(None),
        zoom_form_refresh: std::cell::Cell::new(false),
        last_zoom_window: std::cell::RefCell::new(None),
    };
}
