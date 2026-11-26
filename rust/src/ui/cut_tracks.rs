//! §05-cut.md §1 "Tracks": the band's drawing, from state alone, so it paints into a memory surface and is measured
//! a pixel at a time. The red playhead has its own surface ([`paint_playhead`]) so a tick does not repaint the band.

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui::cut_picture_rows as picture_rows;
pub use crate::ui::cut_picture_rows::{allow_frame_decoding, first_second, THUMB_BATCH};
use crate::{clock, cut, cut_screen, cut_trim, fx_lane, layout, timeline};

use crate::ui::cut_colours::{GROUND, PLAYHEAD_RGB};
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
pub(crate) use crate::ui::cut_tracks_draw::*;
pub const PLAYHEAD_PX: f64 = 2.0;
/// §A: ruler 16 px, selection band 22, effects row 26, picture row `thumbHt + 4`.
pub const SELECTION_BAND_PX: f64 = 22.0;
pub const LANE_DASH_PX: [f64; 2] = [4.0, 3.0];
pub const PICTURE_ROW_EXTRA_PX: f64 = 4.0;
/// The lower third of a camera row's pitch (§27 Tracks); no §10 row gives it.
pub const ROW_WAVE_PX: f64 = (THUMB_DEFAULT_PX as f64 + PICTURE_ROW_EXTRA_PX) / 3.0;
pub const WAVE_MIN_PX: f64 = 6.0;
pub const FILM_MIN_PX: f64 = 16.0;
pub(crate) const MARK_LINE_PX: f64 = 3.0;
pub(crate) const FLAG_PX: f64 = 10.0;
pub const CROSS_MIN_PX: f64 = 50.0;

pub fn thumb_px() -> u32 {
    CUT_PAGE.with(|page| page.thumb_px.get())
}

pub fn set_thumb_px(px: u32) {
    CUT_PAGE.with(|CutPage { thumb_px: cell, .. }| {
        cell.set(px.clamp(cut_screen::THUMB_MIN, cut_screen::THUMB_MAX))
    });
}

/// As the grip left it; every painter and press reader asks this, never the opening [`ROW_WAVE_PX`].
pub fn row_wave_px() -> f64 {
    let room = thumb_px() as f64 + PICTURE_ROW_EXTRA_PX - FILM_MIN_PX;
    CUT_PAGE
        .with(|page| page.wave_px.get())
        .min(room)
        .max(WAVE_MIN_PX)
}

pub fn set_row_wave_px(px: f64) {
    let room = thumb_px() as f64 + PICTURE_ROW_EXTRA_PX - FILM_MIN_PX;
    CUT_PAGE.with(|CutPage { wave_px: cell, .. }| cell.set(px.min(room).max(WAVE_MIN_PX)));
}

pub fn rows_pitch_px() -> i32 {
    thumb_px() as i32 + PICTURE_ROW_EXTRA_PX as i32
}

/// §A's tick ladder `0.2 0.5 1 2 5 10 30 60 120 300 600 s`: the first step at least 70 px apart at this zoom.
pub fn tick_step_seconds(pps: f64) -> f64 {
    const LADDER: [f64; 11] = [
        0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 120.0, 300.0, 600.0,
    ];
    LADDER
        .into_iter()
        .find(|step| step * pps >= 70.0)
        .unwrap_or(*LADDER.last().expect("the ladder is not empty"))
}

#[derive(Debug, Clone)]
pub struct Scene {
    pub pps: f64,
    /// Scroll into the timeline, px; the band is drawn translated by `-origin`.
    pub origin: f64,
    pub segs: Vec<cut::Seg>,
    pub fx: Vec<cut::Fx>,
    pub recordings: Vec<timeline::Recording>,
    /// The row each of `recordings` is drawn on (`timeline::rows_for`); empty means all on row 0.
    pub recording_rows: Vec<usize>,
    pub folds: Vec<[f64; 2]>,
    pub selection: Option<(f64, f64)>,
    pub watched_row: Option<i32>,
    pub row_count: usize,
    pub shift: std::collections::BTreeMap<String, f64>,
    pub thumbs: Vec<(String, Vec<std::path::PathBuf>)>,
    pub marks: crate::ui::cut_band_marks::BandMarks,
    pub line: f64,
}

/// Band pixels after the 30 px gutter, unscrolled (§B: second 0 is at x = 30); a folded stretch takes no width.
pub fn band_x(scene: &Scene, t: f64) -> f64 {
    let span = band_span(scene);
    // Past the last filmed second: extrapolate, or every late mark piles on `total_px`.
    let last = span
        .cells
        .iter()
        .filter(|cell| !cell.folded)
        .map(|cell| cell.end)
        .fold(0.0_f64, f64::max);
    span.x_of(t.min(last)) + (t - last).max(0.0) * scene.pps
}

/// [`band_x`] inverted, scroll added back, through folds and unfilmed gaps, extrapolated past the last second.
pub fn band_t_at(scene: &Scene, x_px: f64) -> f64 {
    span_t_at(&band_span(scene), x_px + scene.origin)
}

pub fn span_t_at(span: &timeline::Span, x: f64) -> f64 {
    let pps = span.pps.max(f64::EPSILON);
    let last = span
        .cells
        .iter()
        .filter(|cell| !cell.folded)
        .map(|cell| cell.end)
        .reduce(f64::max);
    let Some(last) = last else {
        return ((x - span.gutter_px) / pps).max(0.0);
    };
    let total = span.total_px();
    if x >= total {
        return last + (x - total) / pps;
    }
    span.t_at(x).max(0.0)
}

pub fn span_x_of(span: &timeline::Span, t: f64) -> f64 {
    let last = span
        .cells
        .iter()
        .filter(|cell| !cell.folded)
        .map(|cell| cell.end)
        .fold(0.0_f64, f64::max);
    if span.cells.iter().all(|cell| cell.folded) {
        return span.gutter_px + t * span.pps;
    }
    span.x_of(t.min(last)) + (t - last).max(0.0) * span.pps
}

pub fn band_span(scene: &Scene) -> timeline::Span {
    timeline::Span::new(
        timeline::cells(&scene.runs(), &scene.folds),
        scene.pps,
        cut_screen::GUTTER_PX,
    )
}

pub fn band_boxes(scene: &Scene) -> Vec<(f64, f64)> {
    scene
        .segs
        .iter()
        .map(|seg| {
            let shift = shift_of_camera(&scene.shift, seg.cam);
            band_span_px(
                scene,
                session_second(seg.s, shift),
                session_second(seg.e, shift),
            )
        })
        .collect()
}

fn session_second(local: f64, shift: f64) -> f64 {
    // `session_at(session, session, …)` would double the second.
    (local - shift).max(0.0)
}

pub fn band_span_px(scene: &Scene, from: f64, to: f64) -> (f64, f64) {
    let x0 = band_x(scene, from);
    let x1 = band_x(scene, to.max(from));
    (x0, (x1 - x0).max(0.0))
}

impl Scene {
    pub(crate) fn row_of(&self, index: usize) -> usize {
        self.recording_rows.get(index).copied().unwrap_or(0)
    }

    pub(crate) fn runs(&self) -> Vec<(f64, f64)> {
        timeline::filmed_runs(&self.recordings)
    }

    pub(crate) fn tape_end(&self) -> f64 {
        self.runs().last().map(|(_, end)| *end).unwrap_or(0.0)
    }
}

#[allow(clippy::too_many_arguments)] // one field of Scene per argument; a struct would only rename them
pub fn scene_of(
    segs: &[cut::Seg],
    fx: &[cut::Fx],
    folds: &[[f64; 2]],
    recordings: &[timeline::Recording],
    selection: Option<(f64, f64)>,
    watched_row: Option<i32>,
    row_count: usize,
    shift: &std::collections::BTreeMap<String, f64>,
    pps: f64,
    origin: f64,
    line: f64,
) -> Scene {
    Scene {
        pps,
        origin,
        segs: segs.to_vec(),
        fx: fx.to_vec(),
        recordings: recordings.to_vec(),
        recording_rows: Vec::new(),
        marks: Default::default(),
        folds: folds.to_vec(),
        selection,
        watched_row,
        row_count,
        shift: shift.clone(),
        thumbs: Vec::new(),
        line,
    }
}

pub fn scene_from(
    cut_: &cut::Cut,
    recordings: &[timeline::Recording],
    selection: Option<(f64, f64)>,
    watched_row: Option<usize>,
    line: f64,
) -> Scene {
    let mut scene = scene_of(
        &cut_.segs,
        &cut_.fx,
        &cut_.folds,
        recordings,
        selection,
        watched_row.map(|row| row as i32),
        timeline::row_count(recordings, cut_),
        &cut_.shift,
        crate::ui::cut_view::pps(),
        crate::ui::cut_view::origin(),
        line,
    );
    scene.recording_rows = timeline::rows_for(recordings, cut_);
    scene.marks = crate::ui::cut_band_marks::marks_for(
        cut_,
        recordings,
        &scene.recording_rows,
        scene.row_count,
        line,
        crate::ui::cut_hand::held_clip_or_edge().as_ref(),
    );
    scene.marks.whole = crate::ui::cut_band_marks::whole_takes();
    scene
}

/// Anything charging for the stack asks this: `install` sized the surfaces before any cut.
pub fn band_height_for_window() -> i32 {
    let mut scene = crate::ui::cut_view::band_scene_for();
    scene.thumbs = scene
        .recordings
        .iter()
        .map(|recording| {
            (
                recording.base.clone(),
                crate::ui::cut_picture::snapshot_frame_tree()
                    .map(|tree| frame_paths(&tree, &recording.base))
                    .unwrap_or_default(),
            )
        })
        .collect();
    band_height_for(&scene)
}

pub fn scrollbar() -> gtk::Scrollbar {
    let bar = gtk::Scrollbar::new(
        gtk::Orientation::Horizontal,
        Some(&gtk::Adjustment::new(0.0, 0.0, 1.0, 1.0, 1.0, 1.0)),
    );
    bar.set_widget_name("track-scrollbar");
    bar
}
/// Returns the scrollbar. `scene` and `thumbs` are asked at draw time, so a project opened later gets its frames.
pub fn install(
    window: &adw::ApplicationWindow,
    host: &gtk::Box,
    after: &gtk::Widget,
    scene: impl Fn() -> Scene + Clone + 'static,
    tree: impl Fn() -> Option<layout::Tree> + Clone + 'static,
) -> gtk::Scrollbar {
    // Frames are listed on a worker and held per folder version (`cut_picture_cache`): a paint never lists.
    let thumb_for = move |base: &str| {
        tree()
            .map(|tree| crate::ui::cut_picture_cache::frames_of(&tree, base))
            .unwrap_or_default()
    };
    let with_thumbs = move || {
        let mut held = scene();
        held.thumbs = held
            .recordings
            .iter()
            .map(|recording| (recording.base.clone(), thumb_for(&recording.base)))
            .collect();
        held
    };
    let band = build(
        band_height_px(&with_thumbs(), thumb_px()).ceil() as i32,
        // The minimum, not the width: `build` makes the band expand; headless tests never lay out.
        BAND_WIDTH_PX,
    );
    attach(&band.surface, &band.playhead, &band.layers, with_thumbs);
    // The draw is clipped to its allocation, so ask for the width GTK gave it or the ruler stops at 480 px.
    let widen = band.layers.clone();
    let redraw = band.surface.clone();
    widen.connect_map(move |_| {
        redraw.queue_draw();
    });
    let resize = band.layers.clone();
    let repaint = band.surface.clone();
    resize.connect_realize(move |_| {
        repaint.queue_draw();
    });
    let measured = window.clone();
    band.surface.connect_resize(move |_, _, _| {
        let measured = measured.clone();
        glib::idle_add_local_once(move || crate::ui::cut_view::settle_view(&measured));
    });
    // F2.12 S6. Hand over the surface just built: `band_of` would answer an older page's band.
    crate::ui::cut_card_hold::wire(window, &band.surface);
    host.insert_child_after(&band.layers, Some(after));
    let bar = scrollbar();
    let stacked: gtk::Widget = band.layers.upcast();
    host.insert_child_after(&bar, Some(&stacked));
    bar
}

pub const BAND_WIDTH_PX: i32 = 480;

pub fn band_height_for(scene: &Scene) -> i32 {
    band_height_px(scene, thumb_px()).ceil() as i32
}

pub fn idle_band_height() -> i32 {
    band_height_for(&idle_scene(1))
}

pub fn idle_scene(count: usize) -> Scene {
    Scene {
        pps: crate::ui::cut_view::pps(),
        origin: 0.0,
        segs: Vec::new(),
        fx: Vec::new(),
        recordings: Vec::new(),
        recording_rows: Vec::new(),
        marks: Default::default(),
        folds: Vec::new(),
        selection: None,
        watched_row: None,
        row_count: count.max(1),
        shift: Default::default(),
        thumbs: Vec::new(),
        line: 0.0,
    }
}

/// The height is settled when the picture is asked for, so a redraw that only queues a frame lands on it.
pub fn attach(
    surface: &gtk::DrawingArea,
    playhead: &gtk::DrawingArea,
    layers: &gtk::Overlay,
    scene: impl Fn() -> Scene + Clone + 'static,
) {
    let for_band = scene.clone();
    let band_area = surface.clone();
    let overlay = layers.clone();
    surface.set_draw_func(move |_, cr, width, height| {
        let held = for_band();
        fit_band_height(&overlay, &band_area, &held);
        paint_at(
            cr,
            &held,
            width.max(1) as f64,
            height.max(1) as f64,
            thumb_px(),
        );
    });
    let for_head = scene;
    playhead.set_draw_func(move |_, cr, _width, height| {
        let held = for_head();
        paint_playhead(cr, playhead_x(&held), height.max(1) as f64);
    });
}

pub struct Band {
    pub surface: gtk::DrawingArea,
    pub playhead: gtk::DrawingArea,
    pub layers: gtk::Overlay,
}

pub fn build(height: i32, width: i32) -> Band {
    let surface = gtk::DrawingArea::new();
    surface.set_widget_name("track-band");
    picture_rows::note_band(&surface);
    // §1: the band runs the page's width; `FILL`, not `START`, or GTK keeps handing every draw 480 px.
    surface.set_size_request(width, height);
    surface.set_hexpand(true);
    surface.set_halign(gtk::Align::Fill);
    let playhead = gtk::DrawingArea::new();
    playhead.set_widget_name("track-playhead");
    playhead.set_size_request(width, height);
    playhead.set_hexpand(true);
    playhead.set_halign(gtk::Align::Fill);
    playhead.set_can_target(false);
    let layers = gtk::Overlay::new();
    layers.set_widget_name("track-layers");
    layers.set_hexpand(true);
    layers.set_halign(gtk::Align::Fill);
    let badges = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    badges.set_widget_name("fold-badges");
    badges.set_can_target(false);
    badges.set_halign(gtk::Align::Start);
    badges.set_valign(gtk::Align::Start);
    // §B's gutter: a 30 px rail of overlay children — `gutter-badges` (§1 badge 23), `gutter-switches` (badge 29).
    let rail = || {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_can_target(false);
        column.set_halign(gtk::Align::Start);
        column.set_valign(gtk::Align::Start);
        column.set_margin_start(2);
        column.set_margin_top(cut_trim::RULER_H as i32 + 2);
        column
    };
    let gutter_badges = rail();
    gutter_badges.set_widget_name("gutter-badges");
    let gutter_switches = rail();
    gutter_switches.set_widget_name("gutter-switches");
    layers.set_child(Some(&surface));
    layers.add_overlay(&playhead);
    layers.add_overlay(&badges);
    layers.add_overlay(&gutter_badges);
    layers.add_overlay(&gutter_switches);
    // A `Fixed` of their own: the stacking rail would move every control below a switch.
    let gutter_rows = gtk::Fixed::new();
    gutter_rows.set_widget_name("gutter-row-switches");
    gutter_rows.set_halign(gtk::Align::Start);
    gutter_rows.set_valign(gtk::Align::Start);
    gutter_rows.add_css_class("cut-gutter-col");
    layers.add_overlay(&gutter_rows);
    // The rail is dark ink: flat glyphs, not Adwaita's light button plate.
    for column in [&gutter_badges, &gutter_switches] {
        column.add_css_class("cut-gutter-col");
    }
    install_gutter_css_once();
    for holder in [
        badges.upcast_ref::<gtk::Widget>(),
        gutter_badges.upcast_ref(),
        gutter_switches.upcast_ref(),
        gutter_rows.upcast_ref(),
    ] {
        holder.set_visible(false);
    }
    Band {
        surface,
        playhead,
        layers,
    }
}

fn install_gutter_css_once() {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&format!(
            ".cut-gutter-col button {{ background: none; border: none; box-shadow: none; \
             min-width: 26px; min-height: 18px; padding: 0 1px; margin: 0; }}\n\
             /* The rail is dark ink (`draw_gutter`), so its glyphs must arrive in light ink: left at the\
                theme's default colour the whole-cut fold-all badge painted dark-on-dark and read as absent\
                -- the render showed only a smudge at the top of the gutter. */\n\
             .cut-gutter-col button {{ color: #f2f2f2; font-size: 15px; }}\n\
             /* §1's gutter shows the per-lane sound switches as ROUND buttons with a ground of their own\
                (badge 29, `spec/img/05-cut.png`), unlike the fold-all badge which is a bare glyph: only\
                those get a plate. 22 px inside the {} px column leaves the round shape room to read as\
                round under the cairo renderer. */\n\
             .cut-gutter-col button.round {{ background: #6b6b6b; border-radius: 13px;\n\
                 min-width: 22px; min-height: 22px; color: #f2f2f2; }}",
            crate::cut_screen::GUTTER_PX as i32
        ));
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().expect("a display to style"),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
}

fn gutter_column(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Box> {
    let content = window.content()?;
    crate::ui::window::find_widget_by_name(content.upcast_ref(), name)?
        .downcast::<gtk::Box>()
        .ok()
}

pub fn gutter_badges_box(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    gutter_column(window, "gutter-badges").or_else(|| crate::ui::cut_folds::fold_badges_box(window))
}

pub fn gutter_switches_box(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    gutter_column(window, "gutter-switches")
}

pub fn gutter_row_switches(window: &adw::ApplicationWindow) -> Option<gtk::Fixed> {
    let content = window.content()?;
    crate::ui::window::find_widget_by_name(content.upcast_ref(), "gutter-row-switches")?
        .downcast::<gtk::Fixed>()
        .ok()
}

pub fn row_wave_top(row: usize) -> f64 {
    rows(&crate::ui::cut_view::band_scene_for(), thumb_px()).wave_top(row)
}

pub fn band_of(window: &adw::ApplicationWindow) -> Option<(gtk::DrawingArea, gtk::Overlay)> {
    let content = window.content()?;
    let layers = crate::ui::window::find_widget_by_name(content.upcast_ref(), "track-layers")?
        .downcast::<gtk::Overlay>()
        .ok()?;
    let band = crate::ui::window::find_widget_by_name(layers.upcast_ref(), "track-band")?
        .downcast::<gtk::DrawingArea>()
        .ok()?;
    Some((band, layers))
}

pub fn fit_band_height_for_window(window: &adw::ApplicationWindow, scene: &Scene) {
    if let Some((band, layers)) = band_of(window) {
        fit_band_height(&layers, &band, scene);
    }
}

pub fn band_height_px(scene: &Scene, thumb_px: u32) -> f64 {
    rows(scene, thumb_px).height(scene)
}

/// Compared against the size request, not the measured height, which only catches up after the next layout.
pub fn fit_band_height(layers: &gtk::Overlay, band: &gtk::DrawingArea, scene: &Scene) {
    let tall = band_height_for(scene);
    if band.size_request().1 == tall {
        return;
    }
    // Height only: a width request pins the band to its minimum and undoes the `hexpand` span.
    band.set_size_request(-1, tall);
    layers.set_size_request(-1, tall);
    let held = layers.observe_children();
    for index in 0..held.n_items() {
        let Some(child) = held.item(index) else {
            continue;
        };
        let Ok(area) = child.downcast::<gtk::DrawingArea>() else {
            continue;
        };
        if area != *band {
            area.set_size_request(-1, tall);
        }
    }
}

impl Rows {
    fn height(&self, scene: &Scene) -> f64 {
        self.pictures + scene.row_count.max(1) as f64 * self.row_h
    }

    pub fn camera_rows(&self, scene: &Scene) -> usize {
        scene.row_count.max(1)
    }
}

pub const ROW_GRIP_PX: f64 = 3.0;

/// §1 badge 2: a picture row's bottom edge within [`ROW_GRIP_PX`]; answers how many rows sit at or above it.
pub fn row_grip_at(scene: &Scene, y: f64) -> Option<usize> {
    let rows = rows_for_press(scene);
    let count = rows.camera_rows(scene);
    (1..=count)
        .find(|above| (y - (rows.pictures + *above as f64 * rows.row_h)).abs() <= ROW_GRIP_PX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    Row(usize),
    Wave,
}

pub fn grip_at(scene: &Scene, y: f64) -> Option<Grip> {
    if let Some(above) = row_grip_at(scene, y) {
        return Some(Grip::Row(above));
    }
    let rows = rows_for_press(scene);
    let count = rows.camera_rows(scene);
    (0..count)
        .any(|row| (y - rows.wave_top(row)).abs() <= ROW_GRIP_PX)
        .then_some(Grip::Wave)
}

pub fn paint_at(cr: &cairo::Context, scene: &Scene, width: f64, height: f64, thumb_px: u32) {
    fill(cr, GROUND, 0.0, 0.0, width, height, 1.0);
    let rows = rows(scene, thumb_px);
    let tape = width.max(BAND_WIDTH_PX as f64) + scene.origin;
    let _ = cr.save();
    cr.translate(-scene.origin, 0.0);
    draw_ruler(cr, scene, tape);
    draw_band_ground(cr, scene, rows, tape);
    draw_kept_bars(cr, scene, rows, tape);
    draw_effects_lane(cr, scene, rows, tape);
    picture_rows::draw_picture_rows(cr, scene, rows, tape);
    crate::ui::cut_wave_rows::draw_row_waves(cr, scene, rows, tape);
    draw_kept_tint(cr, scene, rows, tape);
    draw_join_washes(cr, scene, rows, tape);
    draw_recording_edges(cr, scene, rows, tape);
    draw_watched_row(cr, scene, rows, tape);
    draw_selection(cr, scene, rows, tape);
    draw_insert_bands(cr, scene, rows, tape);
    draw_in_out_marks(cr, scene, rows, tape);
    draw_laid_pieces(cr, scene, rows, tape);
    crate::ui::cut_band_marks::paint_tape(cr, scene, rows);
    let _ = cr.restore();
    draw_gutter(cr, rows, height);
    crate::ui::cut_band_marks::paint_pinned(cr, scene, rows);
    draw_name_plates(cr, scene, rows);
    crate::ui::cut_clip_place::draw(cr, scene, rows);
}

pub const THUMB_DEFAULT_PX: u32 = cut_screen::THUMB_AT_OPEN;

#[derive(Debug, Clone, Copy)]
pub struct Rows {
    pub selection: f64,
    pub effects: f64,
    pub pictures: f64,
    pub row_h: f64,
}

impl Rows {
    pub fn wave_top(&self, row: usize) -> f64 {
        self.pictures + row as f64 * self.row_h + (self.row_h - row_wave_px())
    }
}

pub fn bands_for(fx_rows: usize) -> crate::cut_select::SurfaceBands {
    let held = rows_of(fx_rows, thumb_px());
    // A camera row is a picture band plus its wave strip (§27 Tracks); a 0 wave-height would make it unaimable (F2.9).
    crate::cut_select::SurfaceBands {
        ruler: (0.0, cut_trim::RULER_H),
        selection: (cut_trim::RULER_H, held.effects),
        fx: (held.effects, held.pictures),
        first_picture: held.pictures,
        row_height: (held.row_h - row_wave_px()).max(0.0),
        wave_height: row_wave_px().min(held.row_h),
    }
}

pub fn rows_for_press(scene: &Scene) -> Rows {
    rows(scene, thumb_px())
}

pub(crate) fn rows(scene: &Scene, thumb_px: u32) -> Rows {
    rows_of(fx_lane::row_count(&scene.fx), thumb_px)
}

fn rows_of(fx_rows: usize, thumb_px: u32) -> Rows {
    let selection = cut_trim::RULER_H;
    let effects = crate::ui::cut_band_rows::lane_top_px(cut_trim::RULER_H, SELECTION_BAND_PX);
    let pictures = crate::ui::cut_band_rows::pictures_top_px(effects, fx_rows as f64);
    Rows {
        selection,
        effects,
        pictures,
        row_h: thumb_px as f64 + PICTURE_ROW_EXTRA_PX,
    }
}

fn shift_of_camera(shift: &std::collections::BTreeMap<String, f64>, cam: i32) -> f64 {
    shift.get(&format!("cam{cam}")).copied().unwrap_or(0.0)
}

pub(crate) const PLATE_LINE_PX: f64 = 11.0;

pub fn plates(scene: &Scene, recording: &timeline::Recording) -> Vec<String> {
    let mut out = vec![recording.base.clone()];
    if let Some(shift) = scene.shift.get(&recording.base) {
        out.push(format!("{:+.2} s", shift));
    }
    if let Some(sound) = crate::ui::cut_sound_plate::carried(&recording.base) {
        out.push(format!("sound: {sound}"));
    }
    out
}

pub fn playhead_x(scene: &Scene) -> f64 {
    band_x(scene, scene.line) - scene.origin
}

pub fn paint_playhead(cr: &cairo::Context, x: f64, height: f64) {
    cr.set_source_rgb(PLAYHEAD_RGB.0, PLAYHEAD_RGB.1, PLAYHEAD_RGB.2);
    cr.rectangle(x, 0.0, PLAYHEAD_PX, height);
    let _ = cr.fill();
}

/// Prepare's extracted frames, oldest first; cached in the scene so a draw never touches the disk.
pub fn frame_paths(tree: &layout::Tree, base: &str) -> Vec<std::path::PathBuf> {
    let dir = tree.frames_dir(base);
    crate::ui::cut_picture_cache::note_listed_here();
    let mut out: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                // The frame's stamp is the rule (§B.3), not the suffix: `.png` too, so the bench can plant one.
                .filter(|path| {
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|name| name.ends_with(".jpg") || name.ends_with(".png"))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    // Two files can claim the same second and the row draws one cell per second; the newest file wins.
    out.dedup_by(|a, b| {
        let same_second = |p: &std::path::Path| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(clock::read_frame)
        };
        match (same_second(a), same_second(b)) {
            (Some(x), Some(y)) if (x - y).abs() < f64::EPSILON => {
                let newer = |p: &std::path::Path| {
                    std::fs::metadata(p)
                        .and_then(|m| m.modified())
                        .map(|t| {
                            t.duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(0)
                        })
                        .unwrap_or(0)
                };
                newer(a) >= newer(b)
            }
            _ => false,
        }
    });
    out
}

/// The last at or before it, else the first: "nearest" means "not from the future".
pub fn frame_near(paths: &[std::path::PathBuf], at: f64) -> Option<std::path::PathBuf> {
    // Compared as instants (`clock::read_frame`), not names: `…48.000.jpg` sorts after `…48.000`.
    let instant = |path: &std::path::PathBuf| {
        path.file_name()
            .and_then(|name| name.to_str())
            .and_then(clock::read_frame)
    };
    paths
        .iter()
        .rfind(|path| instant(path).is_some_and(|stamp| stamp <= at + 1e-6))
        .or_else(|| paths.first())
        .cloned()
}

pub(crate) fn fill(
    cr: &cairo::Context,
    rgb: (f64, f64, f64),
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    alpha: f64,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    cr.set_source_rgba(rgb.0, rgb.1, rgb.2, alpha);
    cr.rectangle(x, y, w, h);
    let _ = cr.fill();
}

pub(crate) fn ink(cr: &cairo::Context, rgb: (f64, f64, f64)) {
    cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
}
