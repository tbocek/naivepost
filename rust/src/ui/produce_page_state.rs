//! Everything the Produce page holds between presses; one per window thread, the worker reads what it was handed.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use gtk4 as gtk;

use crate::project::TitleBox;
use crate::ui::cut_picture_cache::FolderStamps;
use crate::ui::produce_page::ProduceState;
use crate::ui::produce_paint::{Held, SessionFrames, Stamp};
use crate::ui::produce_words_press::Hold;

pub(crate) struct ProducePage {
    /// The frames the cut shows, kept against the folder stamps and the scenes' cameras they were listed for.
    pub(crate) session_frames: RefCell<Option<(FolderStamps, String, SessionFrames)>>,
    /// `None` means nobody typed anything.
    pub(crate) asked_path: RefCell<Option<String>>,
    pub(crate) state: RefCell<ProduceState>,
    /// Change signals fire on `set_selected` / `set_value` / `set_active`; handlers check this to skip our repaint.
    pub(crate) settings_guard: Cell<bool>,
    pub(crate) css_loaded: Cell<bool>,
    /// Remembered at `build()`; one per process, so a second window cannot also claim it.
    pub(crate) root: RefCell<Option<gtk::Widget>>,
    pub(crate) words_dialog: RefCell<Option<adw::MessageDialog>>,
    pub(crate) confirm_dialog: RefCell<Option<adw::MessageDialog>>,
    /// Each plate picture decoded so far, with its stamp; `asked` holds what is on a worker now.
    pub(crate) pictures: RefCell<HashMap<PathBuf, (Stamp, Held)>>,
    pub(crate) asked: RefCell<HashMap<PathBuf, Stamp>>,
    pub(crate) slot_shown: RefCell<HashMap<usize, Option<PathBuf>>>,
    /// `build_window` resets `save_apply::open_dir` after a snapshot stages the real one, so the plates keep theirs.
    pub(crate) open_project: RefCell<Option<PathBuf>>,
    pub(crate) asks: RefCell<HashMap<&'static str, usize>>,
    pub(crate) dragging: RefCell<Option<(Hold, TitleBox)>>,
    pub(crate) words_gesture: RefCell<Option<gtk::GestureDrag>>,
    /// A press is on its worker: a second is ignored until the first lands, so two walks never write at once.
    pub(crate) busy: Cell<bool>,
}

thread_local! {
    pub(crate) static PAGE: ProducePage = ProducePage {
        session_frames: RefCell::new(None),
        asked_path: RefCell::new(None),
        state: RefCell::new(ProduceState { frames: Vec::new(), images_cleared: false, own: false, texts: Vec::new(), title: String::new(), thumb_title: String::new(), title_seeded: false, title_box: None, instruction: String::new(), negative: String::new(), description: String::new(), container: String::new(), codec: String::new(), preset: String::new(), resolution: String::new(), frame_rate: String::new(), audio: String::new(), subtitles: String::new(), translate: Vec::new(), game_volume: 0.22, crf: 24.0, mono: false, blurred_edges: true, clips: 0, to_speak: 0, publish_written: false, session_language: String::new(), cut_line: String::new(), first_spoken: String::new(), mixed_recordings: Vec::new(), voice: String::new(), base_shape: None, video_shape: (0, 0), }),
        settings_guard: Cell::new(false),
        css_loaded: Cell::new(false),
        root: RefCell::new(None),
        words_dialog: RefCell::new(None),
        confirm_dialog: RefCell::new(None),
        pictures: RefCell::new(HashMap::new()),
        asked: RefCell::new(HashMap::new()),
        slot_shown: RefCell::new(HashMap::new()),
        open_project: RefCell::new(None),
        asks: RefCell::new(HashMap::new()),
        dragging: RefCell::new(None),
        words_gesture: RefCell::new(None),
        busy: Cell::new(false),
    };
}
