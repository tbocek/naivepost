//! Everything the window and its shell hold between presses, one per window thread.

pub(crate) struct WindowPage {
    /// The clock every beat is measured against; the shell's `Pending` stores absolute deadlines on it.
    pub(crate) clock: std::cell::OnceCell<std::time::Instant>,
    pub(crate) shift: std::cell::Cell<std::time::Duration>,
    /// Typing re-arms the beat, not the timer, so a burst of keystrokes costs one write.
    pub(crate) autosave_standing: std::cell::Cell<bool>,
    pub(crate) pulse: std::cell::Cell<Option<glib::SourceId>>,
    pub(crate) window_bar:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::run::RunBar>>>>,
    /// A copy is a run of its own (F0.12 S0): it reports through the bookkeeping rather than painting its own bar.
    pub(crate) window_queue:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::runqueue::Queue>>>>,
    pub(crate) info_button: std::cell::RefCell<Vec<gtk4::Button>>,
    pub(crate) window_shells:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::shell::Shell>>>>,
    pub(crate) window_switch_latch: std::cell::RefCell<Option<std::rc::Rc<std::cell::Cell<bool>>>>,
    pub(crate) session:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::project::Project>>>>,
    pub(crate) review_cuts:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::cut::Cut>>>>,
    pub(crate) line_states: crate::ui::window::LineStates,
    /// F2.12 S1: `None` means no red line was ever placed ("click the timeline where the insert goes first").
    pub(crate) window_insert_place_known: std::cell::RefCell<Option<bool>>,
    pub(crate) run_bars:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::run::RunBar>>>>,
    pub(crate) play_session:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::project::Project>>>>,
    pub(crate) bench_open_row: std::cell::RefCell<Option<usize>>,
    /// How many readout repaints were asked; a landing paints only when it answers the newest.
    pub(crate) readout_asks: std::cell::Cell<u64>,
    pub(crate) read_here: std::cell::Cell<usize>,
    pub(crate) header_titles: std::cell::RefCell<Vec<gtk4::Label>>,
    pub(crate) cut_histories:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::cut::History>>>>,
    pub(crate) history_keys: std::cell::RefCell<Option<gtk4::EventControllerKey>>,
    pub(crate) zoom_gestures: std::cell::RefCell<Option<gtk4::GestureDrag>>,
    /// F2.4 S1: only a picture-band click sets it, while nothing plays with sources loaded.
    pub(crate) watched_row: std::cell::RefCell<Option<usize>>,
    pub(crate) insert_open: std::cell::RefCell<Option<crate::ui::window_insert::InsertOpen>>,
    pub(crate) logo_asks: std::cell::Cell<usize>,
    pub(crate) insert_asks: std::cell::Cell<usize>,
    pub(crate) line_roots: crate::ui::window_line_step::WindowFolders,
    pub(crate) session_dirs: crate::ui::window_line_step::WindowFolders,
    pub(crate) session_trees: crate::ui::window_line_step::WindowTrees,
    pub(crate) line_keys: std::cell::RefCell<Option<gtk4::EventControllerKey>>,
    pub(crate) logs: std::cell::RefCell<Vec<String>>,
    pub(crate) narrate_queue: std::cell::RefCell<crate::runqueue::Queue>,
    pub(crate) narrate_stage: std::cell::RefCell<String>,
    pub(crate) narrate_wrote: std::cell::Cell<bool>,
    pub(crate) policy_trackers:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::policy::Tracker>>>>,
    pub(crate) policy_watch_window: std::cell::RefCell<Option<adw::ApplicationWindow>>,
    pub(crate) preview_players:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::preview::Player>>>>,
    pub(crate) last_ask: std::cell::RefCell<Option<gtk4::FileDialog>>,
    pub(crate) last_open: std::cell::RefCell<Option<gtk4::FileDialog>>,
    pub(crate) choosers_shown: std::cell::Cell<usize>,
    pub(crate) remembered: std::cell::RefCell<std::collections::BTreeMap<String, String>>,
    pub(crate) open_question: std::cell::RefCell<Option<adw::MessageDialog>>,
    pub(crate) held_narration:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::narration::Narration>>>>,
    pub(crate) preview_volumes:
        std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<crate::cut_hear::PreviewVolume>>>>,
    pub(crate) selected: std::cell::RefCell<
        Vec<std::rc::Rc<std::cell::RefCell<Option<crate::cut_select::Selection>>>>,
    >,
    pub(crate) select_surfaces: std::cell::RefCell<
        Vec<std::rc::Rc<std::cell::RefCell<Option<crate::cut_select::Surface>>>>,
    >,
    pub(crate) select_gestures: std::cell::RefCell<Option<gtk4::GestureDrag>>,
    pub(crate) live_form: std::cell::RefCell<crate::fx_band::LiveForm>,
    pub(crate) line_clicks: std::cell::RefCell<Option<gtk4::GestureClick>>,
    pub(crate) band_line_clicks: std::cell::RefCell<Option<gtk4::GestureClick>>,
    /// `None` means the press fell where no border was in reach.
    pub(crate) trim_drags: std::cell::RefCell<Option<crate::ui::window_trim_strip::TrimDrag>>,
    pub(crate) trim_gestures: std::cell::RefCell<Option<gtk4::GestureDrag>>,
    /// The copy in hand (F2.9 S1): one app-wide, so ⧉ Paste has one answer.
    pub(crate) copy_hand: std::cell::RefCell<Option<crate::cut_copy::Hand>>,
    pub(crate) copy_esc_keys: std::cell::RefCell<Option<gtk4::EventControllerKey>>,
    pub(crate) delete_keys: std::cell::RefCell<Option<gtk4::EventControllerKey>>,
}

thread_local! {
    pub(crate) static PAGE: WindowPage = WindowPage {
        clock: std::cell::OnceCell::new(),
        shift: std::cell::Cell::new(std::time::Duration::ZERO),
        autosave_standing: std::cell::Cell::new(false),
        pulse: std::cell::Cell::new(None),
        window_bar: std::cell::RefCell::new(Vec::new()),
        window_queue: std::cell::RefCell::new(Vec::new()),
        info_button: std::cell::RefCell::new(Vec::new()),
        window_shells: std::cell::RefCell::new(Vec::new()),
        window_switch_latch: std::cell::RefCell::new(None),
        session: std::cell::RefCell::new(Vec::new()),
        review_cuts: std::cell::RefCell::new(Vec::new()),
        line_states: std::cell::RefCell::new(Vec::new()),
        window_insert_place_known: std::cell::RefCell::new(None),
        run_bars: std::cell::RefCell::new(Vec::new()),
        play_session: std::cell::RefCell::new(Vec::new()),
        bench_open_row: std::cell::RefCell::new(None),
        readout_asks: std::cell::Cell::new(0),
        read_here: std::cell::Cell::new(0),
        header_titles: std::cell::RefCell::new(Vec::new()),
        cut_histories: std::cell::RefCell::new(Vec::new()),
        history_keys: std::cell::RefCell::new(None),
        zoom_gestures: std::cell::RefCell::new(None),
        watched_row: std::cell::RefCell::new(None),
        logo_asks: std::cell::Cell::new(0),
        insert_open: std::cell::RefCell::new(None),
        insert_asks: std::cell::Cell::new(0),
        line_roots: std::cell::RefCell::new(Vec::new()),
        session_dirs: std::cell::RefCell::new(Vec::new()),
        session_trees: std::cell::RefCell::new(Vec::new()),
        line_keys: std::cell::RefCell::new(None),
        logs: std::cell::RefCell::new(Vec::new()),
        narrate_queue: std::cell::RefCell::new(crate::runqueue::Queue::new()),
        narrate_stage: std::cell::RefCell::new(String::new()),
        narrate_wrote: std::cell::Cell::new(false),
        policy_trackers: std::cell::RefCell::new(Vec::new()),
        policy_watch_window: std::cell::RefCell::new(None),
        preview_players: std::cell::RefCell::new(Vec::new()),
        last_ask: std::cell::RefCell::new(None),
        last_open: std::cell::RefCell::new(None),
        choosers_shown: std::cell::Cell::new(0),
        remembered: std::cell::RefCell::new(std::collections::BTreeMap::new()),
        open_question: std::cell::RefCell::new(None),
        held_narration: std::cell::RefCell::new(Vec::new()),
        preview_volumes: std::cell::RefCell::new(Vec::new()),
        selected: std::cell::RefCell::new(Vec::new()),
        select_surfaces: std::cell::RefCell::new(Vec::new()),
        select_gestures: std::cell::RefCell::new(None),
        live_form: std::cell::RefCell::new(crate::fx_band::LiveForm::default()),
        line_clicks: std::cell::RefCell::new(None),
        band_line_clicks: std::cell::RefCell::new(None),
        trim_drags: std::cell::RefCell::new(None),
        trim_gestures: std::cell::RefCell::new(None),
        copy_hand: std::cell::RefCell::new(None),
        copy_esc_keys: std::cell::RefCell::new(None),
        delete_keys: std::cell::RefCell::new(None),
    };
}
