//! §05-cut#1-screen "Tracks" — every mark on the band a hand can press, drawn on the band and pressed there.
//! §06 §2 (2026-11-19): ONE rule for every item on the band — the round badges, an effect's bar, an insert's plate and
//! a cut lane's file: the one under the pointer is outlined white and named in a tooltip ("‹what› ‹name› ‹when› —
//! click to edit · right-click to remove"), and a right-click takes it out through the door that already removes that
//! kind of thing (one ↶ brings it back).

use adw::prelude::*;

use crate::cut::Seg;
use crate::cut_verbs::Badge;
use crate::timeline::Recording;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_tracks::{self, Rows, Scene};
use crate::{cut, cut_cam, cut_fold, cut_hear, cut_screen};

/// A ✕ or fold plate's radius (`segKillR 4 + segKillPad 3`).
pub const PLATE_R: f64 = 7.0;
/// A speaker's or a lens's plate.
pub const HEAR_PLATE_R: f64 = 8.0;
/// How far from its mark a press still takes it, either way.
pub const HIT_PX: f64 = 10.0;
const HEAR_R: f64 = 4.5;
const HEAR_MIN_PX: f64 = 28.0;
const HEAR_IN_PX: f64 = 14.0;
const KILL_IN_PX: f64 = 16.0;
/// How far from a bar's right end its caption stops: the round ✕ standing there ([`Mark::EffectCross`]) and a gap.
pub const CROSS_ROOM_PX: f64 = KILL_IN_PX + PLATE_R + 2.0;

const PLATE_DARK: (f64, f64, f64, f64) = (0.06, 0.06, 0.07, 0.55);
const PLATE_OFF: (f64, f64, f64, f64) = (0.06, 0.06, 0.07, 0.62);
const PLATE_ON: (f64, f64, f64, f64) = (0.15, 0.65, 0.3, 0.95);
const MARK_INK: (f64, f64, f64, f64) = (1.0, 1.0, 1.0, 0.92);
/// §2 Badges: the white ring drawn around the badge under the pointer, this far outside its plate.
pub const HOVER_RING_GAP_PX: f64 = 2.0;
const HOVER_RING: (f64, f64, f64, f64) = (1.0, 1.0, 1.0, 0.95);
const HOVER_RING_WIDTH: f64 = 2.0;

thread_local! {
    /// The mark under the pointer on the band ([`set_hovered`]), ringed when painted.
    static HOVERED: std::cell::RefCell<Option<Mark>> = const { std::cell::RefCell::new(None) };
}

/// §2 Badges: the mark the pointer stands on, or none; answers whether it changed (the band repaints only then).
pub fn set_hovered(mark: Option<Mark>) -> bool {
    HOVERED.with(|cell| {
        let mut held = cell.borrow_mut();
        if *held == mark {
            return false;
        }
        *held = mark;
        true
    })
}

/// The mark the pointer stands on, as the last motion over the band left it.
pub fn hovered() -> Option<Mark> {
    HOVERED.with(|cell| cell.borrow().clone())
}

/// How far a mark's plate reaches from its centre: the ring goes [`HOVER_RING_GAP_PX`] outside it.
pub fn plate_radius(mark: &Mark) -> f64 {
    match mark {
        // A box, outlined rather than ringed ([`outline`]); no radius of its own.
        Mark::Bar(_) | Mark::Insert(_) | Mark::LaneItem(_) => 0.0,
        Mark::SceneCross(_)
        | Mark::RowCross(_)
        | Mark::LaneCross(_)
        | Mark::Fold(..)
        | Mark::FoldAll(_)
        | Mark::SelectionCross
        | Mark::EffectCross(_)
        | Mark::InsertCross(_) => PLATE_R,
        Mark::RowSound(..)
        | Mark::LaneSound(..)
        | Mark::SceneSound(_)
        | Mark::SceneLane(..)
        | Mark::Lens(..)
        | Mark::Effect(_) => HEAR_PLATE_R,
    }
}

/// §06 §2: the one shape every item's tooltip takes — "‹what› ‹name› ‹when› — ‹what a click does› · right-click to
/// remove" — so a bar, a badge, an insert and a lane read alike.
pub fn item_tooltip(what: &str, name: &str, when: &str, click: &str) -> String {
    let named: Vec<&str> = [what, name, when]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    format!(
        "{} \u{2014} {click} \u{00b7} right-click to remove",
        named.join(" ")
    )
}

/// What a click on an item that opens its form says in the tooltip.
pub const CLICK_TO_EDIT: &str = "click to edit";

/// The seconds an item holds, as the tooltip says them: `13:42–13:46`.
pub fn span_words(from: f64, to: f64) -> String {
    format!(
        "{}\u{2013}{}",
        crate::tools::mm_ss(from),
        crate::tools::mm_ss(to)
    )
}

/// §2 Badges and bars: the tooltip an effect shows on the band, badge or bar alike — "‹Kind› ‹caption› ‹from–to› —
/// click to edit · right-click to remove". An audio shift is a point: "at m:ss".
pub fn effect_tooltip(effect: &cut::Fx) -> Option<String> {
    let kind = effect.effect_kind()?;
    let caption = crate::ui::cut_lane_paint::caption_of(effect);
    let (from, to) = effect.spans();
    let when = if kind == cut::EffectKind::AudioShift {
        format!("at {}", crate::tools::mm_ss(from))
    } else {
        span_words(from, to)
    };
    Some(item_tooltip(
        crate::fx_record::label_of(kind),
        &caption,
        &when,
        CLICK_TO_EDIT,
    ))
}

/// An insert's tooltip: its file, and where it stands — the seconds it took, or the second a spliced one is cut in at
/// with its own length.
pub fn insert_tooltip(seg: &Seg) -> String {
    let when = if seg.s == seg.e {
        format!(
            "spliced in at {} for {:.1} s",
            crate::tools::mm_ss(seg.s),
            seg.dur
        )
    } else {
        span_words(seg.s, seg.e)
    };
    // A pasted stretch is footage, with no form of its own to open.
    let click = if seg.copy_seconds().is_some() {
        "a pasted copy has no form"
    } else {
        CLICK_TO_EDIT
    };
    item_tooltip("Insert", &crate::cut_insert::insert_name(seg), &when, click)
}

/// A cut lane's tooltip. A click on its row does what a click on a row does; ＋ Add is how the cut takes from it.
pub fn lane_tooltip(lane: &cut::Lane) -> String {
    item_tooltip(
        "Lane",
        &lane.name,
        &span_words(lane.at, lane.at + lane.dur),
        "select on its row and \u{ff0b} Add cuts to it",
    )
}

/// The tooltip of a mark: an item's (an effect's badge or bar, an insert, a lane), else none.
pub fn tooltip_of(scene: &Scene, mark: &Mark) -> Option<String> {
    match mark {
        Mark::Effect(index) | Mark::Bar(index) => effect_tooltip(scene.fx.get(*index)?),
        // One laid over is named over all its seconds, however many scenes it covers.
        Mark::Insert(index) => Some(insert_tooltip(&match crate::cut_over_span::span_of(
            &scene.segs,
            *index,
        ) {
            Some(span) => Seg {
                s: span.from,
                e: span.to,
                ..scene.segs.get(*index)?.clone()
            },
            None => scene.segs.get(*index)?.clone(),
        })),
        Mark::LaneItem(lane) => Some(lane_tooltip(scene.lanes.get(*lane)?)),
        Mark::EffectCross(index) => {
            let effect = scene.fx.get(*index)?;
            let named: Vec<String> = [
                crate::fx_record::label_of(effect.effect_kind()?).to_string(),
                crate::ui::cut_lane_paint::caption_of(effect),
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
            Some(cross_tooltip(&named.join(" ")))
        }
        Mark::InsertCross(index) => Some(cross_tooltip(&format!(
            "Insert {}",
            crate::cut_insert::insert_name(scene.segs.get(*index)?)
        ))),
        _ => None,
    }
}

/// What the round ✕ at the right end of a bar or an insert says (2026-11-20).
pub fn cross_tooltip(what: &str) -> String {
    format!("remove {what} \u{2014} \u{21b6} Undo takes it back")
}

fn ring(cr: &cairo::Context, placed: &Placed) {
    cr.set_source_rgba(HOVER_RING.0, HOVER_RING.1, HOVER_RING.2, HOVER_RING.3);
    cr.set_line_width(HOVER_RING_WIDTH);
    cr.new_sub_path();
    cr.arc(
        placed.x,
        placed.y,
        plate_radius(&placed.mark) + HOVER_RING_GAP_PX,
        0.0,
        std::f64::consts::TAU,
    );
    let _ = cr.stroke();
}

/// §06 §2: the white outline round the hovered box (a bar, a plate, a lane's file), the box's ring: as wide as the
/// badge's ring and the same gap outside it.
fn outline(cr: &cairo::Context, (x, y, w, h): (f64, f64, f64, f64)) {
    cr.set_source_rgba(HOVER_RING.0, HOVER_RING.1, HOVER_RING.2, HOVER_RING.3);
    cr.set_line_width(HOVER_RING_WIDTH);
    let gap = HOVER_RING_GAP_PX / 2.0;
    cr.rectangle(x - gap, y - gap, w + 2.0 * gap, h + 2.0 * gap);
    let _ = cr.stroke();
}

/// Ring (or outline) the hovered mark among `marks`, if it is one of them.
fn ring_hovered<'a>(cr: &cairo::Context, mut marks: impl Iterator<Item = &'a Placed>) {
    let Some(hovered) = hovered() else {
        return;
    };
    if let Some(placed) = marks.find(|placed| placed.mark == hovered) {
        match placed.rect {
            Some(rect) => outline(cr, rect),
            None => ring(cr, placed),
        }
    }
}

/// What the band's marks say, read off the cut when the page builds its scene.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BandMarks {
    /// The cut holds folds, so the gutter badge unfolds them all (+); else it folds every gap (−).
    pub folded: bool,
    /// Each camera row: what a status calls it and whether its own sound is heard in any scene.
    pub rows: Vec<(String, bool)>,
    /// Each cut lane (the scene's `lanes` order): heard in any scene.
    pub lanes_heard: Vec<bool>,
    /// The emptied bottom row its ✕ may take (F2.11 S2).
    pub empty_row: Option<usize>,
    /// The scene the speaker and lens badges are about: held, else under the line.
    pub hear: Option<HearScene>,
    /// Recordings the join pass took out entire (`retakes.tsv`'s `whole`), washed yellow on their row.
    pub whole: Vec<String>,
}

/// The scene the badges are about.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HearScene {
    /// Its index in the cut.
    pub index: usize,
    /// The row it is shown from.
    pub row: usize,
    /// A recording on that row runs under it, so it has a sound of its own to switch.
    pub has_own: bool,
    /// Its own footage sound is heard (`!mute`).
    pub own_heard: bool,
    /// Each cut lane, heard in this scene.
    pub lanes_heard: Vec<bool>,
    /// The rows that filmed any of its seconds; a lens is drawn on each when there are two or more.
    pub filming: Vec<usize>,
}

/// One pressable mark.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    SceneCross(usize),
    SelectionCross,
    Fold((f64, f64), bool),
    FoldAll(bool),
    RowSound(usize, bool),
    RowCross(usize),
    LaneSound(usize, bool),
    LaneCross(usize),
    SceneSound(bool),
    SceneLane(usize, bool),
    Lens(usize, bool),
    /// §06-effects#2: an effect too short for a bar at the band's scale, as a round badge on the effects lane; the
    /// record's index in the cut's `fx`.
    Effect(usize),
    /// §06 §2 (2026-11-19): an effect's BAR on the band's effects lane; the record's index in `fx`.
    Bar(usize),
    /// §06 §2 (2026-11-19): an insert's name plate over the picture rows; its index in `segs`.
    Insert(usize),
    /// §06 §2 (2026-11-19): a cut lane's file on its own row; the lane's index in `lanes`.
    LaneItem(usize),
    /// §06 §2 (2026-11-20): the round ✕ at the right end of an effect's bar; a click takes the effect out. The
    /// record's index in `fx`.
    EffectCross(usize),
    /// §06 §2 (2026-11-20): the round ✕ at the right end of an insert laid over the footage; a click takes it out,
    /// the footage under it back. The span's first piece's index in `segs`.
    InsertCross(usize),
}

impl Mark {
    /// Whether a left press on it is its own (a badge's door, an item's form). A lane's file is hovered and
    /// right-clicked like every item, but a click on its row keeps the row's meaning.
    pub fn claims_click(&self) -> bool {
        !matches!(self, Mark::LaneItem(_))
    }

    /// An item the band draws as a box (outlined when hovered) rather than a round badge (ringed).
    pub fn is_box(&self) -> bool {
        matches!(self, Mark::Bar(_) | Mark::Insert(_) | Mark::LaneItem(_))
    }
}

/// A mark and where it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub mark: Mark,
    /// A badge's centre; a box's middle.
    pub x: f64,
    pub y: f64,
    pub pinned: bool,
    /// A box item's `(x, y, w, h)` in tape px, taken anywhere inside; `None` for a round badge, taken within
    /// [`HIT_PX`] of its centre.
    pub rect: Option<(f64, f64, f64, f64)>,
}

impl Placed {
    fn badge(mark: Mark, x: f64, y: f64, pinned: bool) -> Placed {
        Placed {
            mark,
            x,
            y,
            pinned,
            rect: None,
        }
    }

    fn boxed(mark: Mark, (x, y, w, h): (f64, f64, f64, f64)) -> Placed {
        Placed {
            mark,
            x: x + w / 2.0,
            y: y + h / 2.0,
            pinned: false,
            rect: Some((x, y, w, h)),
        }
    }

    /// Whether a press at tape pixel `(x, y)` lands on it.
    fn takes(&self, x: f64, y: f64) -> bool {
        match self.rect {
            Some((left, top, w, h)) => x >= left && x < left + w && y >= top && y < top + h,
            None => (x - self.x).abs() <= HIT_PX && (y - self.y).abs() <= HIT_PX,
        }
    }
}

/// The marks for one cut, read with the rules that own each answer.
pub fn marks_for(
    cut_: &cut::Cut,
    recordings: &[Recording],
    rows: &[usize],
    row_count: usize,
    line: f64,
    held: Option<&Seg>,
) -> BandMarks {
    let names: Vec<String> = (0..row_count.max(1))
        .map(|row| cut_cam::row_name(row as i32, recordings, rows))
        .collect();
    let last = row_count.max(1) - 1;
    let hear = cut_cam::held_or_line_scene(cut_, Some(line), held).map(|index| {
        let seg = &cut_.segs[index];
        let row = seg.cam.max(0) as usize;
        HearScene {
            index,
            row,
            has_own: recordings
                .iter()
                .zip(rows)
                .any(|(rec, placed)| *placed == row && rec.start < seg.e && rec.end > seg.s),
            own_heard: cut_hear::footage_sound_heard(seg),
            lanes_heard: cut_
                .lanes
                .iter()
                .map(|lane| seg.hears(&lane.name))
                .collect(),
            filming: cut_cam::filming_rows(seg, recordings, rows)
                .into_iter()
                .map(|row| row.max(0) as usize)
                .collect(),
        }
    });
    BandMarks {
        folded: !cut_.folds.is_empty(),
        rows: names
            .into_iter()
            .enumerate()
            .map(|(row, name)| (name, cut_hear::row_is_heard_anywhere(cut_, row as i32)))
            .collect(),
        lanes_heard: cut_
            .lanes
            .iter()
            .map(|lane| cut_hear::lane_is_heard_anywhere(cut_, &[lane.name.as_str()]))
            .collect(),
        empty_row: (row_count > 1 && cut_fold::row_is_empty(last, recordings, rows, &cut_.segs))
            .then_some(last),
        hear,
        whole: Vec::new(),
    }
}

/// The recordings the open project's join pass took out entire, read off `retakes.tsv` and re-read only when
/// that file changes (the band asks on every draw).
pub fn whole_takes() -> Vec<String> {
    let Ok(tree) = crate::layout::Tree::new(crate::startup::open_dir()) else {
        return Vec::new();
    };
    let file = tree.retakes_tsv();
    let Ok(changed) = std::fs::metadata(&file).and_then(|meta| meta.modified()) else {
        return Vec::new();
    };
    if let Some(held) = CUT_PAGE.with(|CutPage { whole: cell, .. }| {
        cell.borrow()
            .as_ref()
            .filter(|(path, at, _)| *path == file && *at == changed)
            .map(|(_, _, bases)| bases.clone())
    }) {
        return held;
    }
    let bases: Vec<String> = crate::textfmt::read_retakes(&file)
        .unwrap_or_default()
        .iter()
        .flat_map(|mark| {
            mark.whole
                .split(',')
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|base| !base.is_empty())
        .collect();
    CUT_PAGE.with(|CutPage { whole: cell, .. }| {
        *cell.borrow_mut() = Some((file, changed, bases.clone()))
    });
    bases
}

/// Where every mark stands on this scene's band, in the order a press asks them (gutter first: it sits over the
/// tape's head).
pub fn placed(scene: &Scene, rows: Rows) -> Vec<Placed> {
    let mut out = Vec::new();
    let band_y = rows.selection + cut_tracks::SELECTION_BAND_PX / 2.0;
    let rail = cut_screen::GUTTER_PX / 2.0;
    let marks = &scene.marks;
    let pin = |mark, y| Placed::badge(mark, rail, y, true);
    let has_gaps = !cut_fold::dropped_gaps(&scene.runs(), &scene.segs).is_empty();
    if has_gaps || marks.folded {
        out.push(pin(Mark::FoldAll(marks.folded), band_y));
    }
    for (row, (_, heard)) in marks.rows.iter().enumerate() {
        out.push(pin(
            Mark::RowSound(row, *heard),
            rows.wave_top(row) + cut_tracks::row_wave_px() / 2.0,
        ));
    }
    if let Some(row) = marks.empty_row {
        let picture = rows.pictures + row as f64 * rows.row_h;
        out.push(pin(
            Mark::RowCross(row),
            picture + (rows.row_h - cut_tracks::row_wave_px()) / 2.0,
        ));
    }
    for (lane, heard) in marks.lanes_heard.iter().enumerate() {
        let middle = rows.lane_top(scene, lane) + rows.row_h / 2.0;
        out.push(pin(Mark::LaneSound(lane, *heard), middle - HIT_PX));
        out.push(pin(Mark::LaneCross(lane), middle + HIT_PX));
    }
    for (index, (x, w)) in cut_tracks::band_boxes(scene).into_iter().enumerate() {
        // An insert laid over is not a section: no scene ✕ on it (its plate's right-click takes it out whole).
        let seg = &scene.segs[index];
        if seg.is_insert() || crate::cut_over_span::is_piece(seg) || w < cut_tracks::CROSS_MIN_PX {
            continue;
        }
        out.push(Placed::badge(
            Mark::SceneCross(index),
            x + w / 2.0,
            band_y,
            false,
        ));
    }
    if let Some((from, to)) = scene.selection {
        let (x, w) = cut_tracks::band_span_px(scene, from, to);
        if w >= 2.0 * KILL_IN_PX {
            out.push(Placed::badge(
                Mark::SelectionCross,
                x + w - KILL_IN_PX,
                band_y,
                false,
            ));
        }
    }
    let span = cut_tracks::band_span(scene);
    for badge in cut_fold::badges(&scene.folds, &scene.runs(), &scene.segs, &span) {
        out.push(Placed::badge(
            Mark::Fold(badge.gap, badge.folded),
            badge.x,
            band_y,
            false,
        ));
    }
    let lane_row = crate::fx_lane::lane_height_px(1);
    // Badges already standing on a camera row at one point, so the next one there stands beside them.
    let mut on_row: Vec<(usize, f64)> = Vec::new();
    for bar in crate::fx_lane::lane_layout(&scene.fx) {
        let effect = &scene.fx[bar.index];
        let (from, to) = effect.spans();
        let (x, w) = cut_tracks::band_span_px(scene, from, to);
        if !crate::fx_lane::drawn_as_badge(effect, w) {
            continue;
        }
        // F3.13 (2026-11-20): an audio shift belongs to ONE camera, so it stands on that camera's row — the lower part
        // of its pictures, clear of the scene's lens in the middle — never on the effects lane over every camera (the
        // person could not tell which camera a shift was on, and took one on the lower camera for the upper one's).
        let row = effect.cam.max(0) as usize;
        if effect.effect_kind() == Some(cut::EffectKind::AudioShift) && row < scene.row_count.max(1)
        {
            let film = rows.row_h - cut_tracks::row_wave_px();
            let y = rows.pictures + row as f64 * rows.row_h + film - HEAR_PLATE_R - 3.0;
            let beside = on_row
                .iter()
                .filter(|(r, at)| *r == row && (*at - x).abs() < 0.5)
                .count() as f64;
            on_row.push((row, x));
            out.push(Placed::badge(
                Mark::Effect(bar.index),
                x + HEAR_PLATE_R + beside * (2.0 * HEAR_PLATE_R + 2.0),
                y,
                false,
            ));
            continue;
        }
        out.push(Placed::badge(
            Mark::Effect(bar.index),
            x + HEAR_PLATE_R,
            crate::ui::cut_band_rows::lane_row_top_px(rows.effects, bar.row) + lane_row / 2.0,
            false,
        ));
    }
    if let Some(hear) = &marks.hear {
        let seg = &scene.segs[hear.index];
        let (x, w) = cut_tracks::band_span_px(scene, seg.s, seg.e);
        if w >= HEAR_MIN_PX {
            let cx = x + HEAR_IN_PX;
            let at = |mark, y| Placed::badge(mark, cx, y, false);
            if hear.has_own {
                out.push(at(
                    Mark::SceneSound(hear.own_heard),
                    rows.wave_top(hear.row) + cut_tracks::row_wave_px() / 2.0,
                ));
            }
            for (lane, heard) in hear.lanes_heard.iter().enumerate() {
                out.push(at(
                    Mark::SceneLane(lane, *heard),
                    rows.lane_top(scene, lane) + rows.row_h / 2.0,
                ));
            }
            if hear.filming.len() >= 2 {
                for row in &hear.filming {
                    let picture = rows.pictures + *row as f64 * rows.row_h;
                    out.push(at(
                        Mark::Lens(*row, *row == hear.row),
                        picture + (rows.row_h - cut_tracks::row_wave_px()) / 2.0,
                    ));
                }
            }
        }
    }
    // §06 §2 (2026-11-20): what runs over time — an effect's bar, an insert laid over the footage — carries a round ✕
    // at its right end, clear of that end's grip, as the selection carries its ✕; a click on it takes the thing out.
    for (index, (x, y, w, h)) in crate::ui::cut_tracks_draw::effect_bar_boxes(scene, rows) {
        if crate::fx_band::kill_open(w) {
            out.push(Placed::badge(
                Mark::EffectCross(index),
                x + w - KILL_IN_PX,
                y + h / 2.0,
                false,
            ));
        }
    }
    for (index, x, w) in crate::ui::cut_tracks_draw::insert_boxes(scene) {
        if crate::cut_over_span::span_of(&scene.segs, index).is_none()
            || !crate::fx_band::kill_open(w)
        {
            continue;
        }
        let (_, y, _, h) = crate::ui::cut_tracks_draw::insert_plate(scene, rows, index, x, w);
        out.push(Placed::badge(
            Mark::InsertCross(index),
            x + w - KILL_IN_PX,
            y + h / 2.0,
            false,
        ));
    }
    // An audio shift's badge on a camera row steps right past any badge it would cover there (a scene's lens and
    // speaker stand 14 px into the scene; with short thumbnails a shift at the scene's start sat on its lens).
    let reach = 2.0 * HEAR_PLATE_R + 2.0;
    for at in 0..out.len() {
        let Mark::Effect(index) = out[at].mark else {
            continue;
        };
        if scene.fx.get(index).and_then(|fx| fx.effect_kind()) != Some(cut::EffectKind::AudioShift)
        {
            continue;
        }
        for _ in 0..6 {
            let (x, y) = (out[at].x, out[at].y);
            let covered = out.iter().enumerate().any(|(other, placed)| {
                other != at
                    && !placed.pinned
                    && placed.rect.is_none()
                    && (placed.x - x).abs() < reach
                    && (placed.y - y).abs() < reach
            });
            if !covered {
                break;
            }
            out[at].x += reach;
        }
    }
    // §06 §2 (2026-11-19): the box items, after every badge so a badge standing on one keeps its press.
    for (index, rect) in crate::ui::cut_tracks_draw::effect_bar_boxes(scene, rows) {
        out.push(Placed::boxed(Mark::Bar(index), rect));
    }
    for (index, x, w) in crate::ui::cut_tracks_draw::insert_boxes(scene) {
        out.push(Placed::boxed(
            Mark::Insert(index),
            crate::ui::cut_tracks_draw::insert_plate(scene, rows, index, x, w),
        ));
    }
    for lane in 0..scene.lanes.len() {
        if let Some(rect) = crate::ui::cut_tracks_draw::lane_item_box(scene, rows, lane) {
            out.push(Placed::boxed(Mark::LaneItem(lane), rect));
        }
    }
    out
}

/// Paint the tape's marks.
pub fn paint_tape(cr: &cairo::Context, scene: &Scene, rows: Rows) {
    if let Some(hear) = &scene.marks.hear {
        let seg = &scene.segs[hear.index];
        let (x, w) = cut_tracks::band_span_px(scene, seg.s, seg.e);
        if hear.has_own {
            wash(cr, hear.own_heard, x, rows.wave_top(hear.row), w);
        }
        for (lane, heard) in hear.lanes_heard.iter().enumerate() {
            wash(cr, *heard, x, rows.lane_top(scene, lane), w);
        }
    }
    for placed in placed(scene, rows)
        .iter()
        .filter(|p| !p.pinned && !p.mark.is_box())
    {
        if let Mark::Effect(index) = placed.mark {
            if let Some(effect) = scene.fx.get(index) {
                crate::ui::cut_lane_paint::paint_badge(
                    cr,
                    effect,
                    placed.x,
                    placed.y,
                    HEAR_PLATE_R,
                );
            }
            continue;
        }
        paint_mark(cr, &placed.mark, placed.x, placed.y);
    }
    ring_hovered(cr, placed(scene, rows).iter().filter(|p| !p.pinned));
}

/// Paint the gutter's marks, after the gutter itself.
pub fn paint_pinned(cr: &cairo::Context, scene: &Scene, rows: Rows) {
    let marks = placed(scene, rows);
    for placed in marks.iter().filter(|p| p.pinned) {
        paint_mark(cr, &placed.mark, placed.x, placed.y);
    }
    ring_hovered(cr, marks.iter().filter(|p| p.pinned));
}

fn wash(cr: &cairo::Context, heard: bool, x: f64, top: f64, w: f64) {
    if heard {
        cr.set_source_rgba(0.2, 0.85, 0.35, 0.22);
    } else {
        cr.set_source_rgba(0.55, 0.55, 0.6, 0.3);
    }
    cr.rectangle(x, top, w.max(0.0), cut_tracks::row_wave_px());
    let _ = cr.fill();
}

fn paint_mark(cr: &cairo::Context, mark: &Mark, cx: f64, cy: f64) {
    match mark {
        Mark::SceneCross(_)
        | Mark::RowCross(_)
        | Mark::LaneCross(_)
        | Mark::EffectCross(_)
        | Mark::InsertCross(_) => {
            plate(cr, cx, cy, PLATE_R, PLATE_DARK);
            cross(cr, cx, cy, 4.0, (1.0, 1.0, 1.0, 0.9));
        }
        Mark::SelectionCross => {
            cross(cr, cx, cy, 3.0, (1.0, 1.0, 1.0, 0.85));
        }
        Mark::Fold(_, folded) | Mark::FoldAll(folded) => {
            plate(cr, cx, cy, PLATE_R, PLATE_DARK);
            sign(cr, cx, cy, *folded);
        }
        Mark::RowSound(_, on)
        | Mark::LaneSound(_, on)
        | Mark::SceneSound(on)
        | Mark::SceneLane(_, on) => {
            plate(
                cr,
                cx,
                cy,
                HEAR_PLATE_R,
                if *on { PLATE_ON } else { PLATE_OFF },
            );
            speaker(cr, cx, cy, *on);
        }
        Mark::Lens(_, on) => {
            plate(
                cr,
                cx,
                cy,
                HEAR_PLATE_R,
                if *on { PLATE_ON } else { PLATE_OFF },
            );
            lens(cr, cx, cy, *on);
        }
        // Painted by `paint_tape` with the record in hand (`cut_lane_paint::paint_badge`); the boxes by their own
        // passes (`cut_tracks_draw`), outlined here only when hovered.
        Mark::Effect(_) | Mark::Bar(_) | Mark::Insert(_) | Mark::LaneItem(_) => {}
    }
}

fn plate(cr: &cairo::Context, cx: f64, cy: f64, r: f64, rgba: (f64, f64, f64, f64)) {
    cr.set_source_rgba(rgba.0, rgba.1, rgba.2, rgba.3);
    cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
    let _ = cr.fill();
}

fn cross(cr: &cairo::Context, cx: f64, cy: f64, reach: f64, ink: (f64, f64, f64, f64)) {
    cr.set_source_rgba(ink.0, ink.1, ink.2, ink.3);
    cr.set_line_width(1.6);
    cr.move_to(cx - reach, cy - reach);
    cr.line_to(cx + reach, cy + reach);
    cr.move_to(cx + reach, cy - reach);
    cr.line_to(cx - reach, cy + reach);
    let _ = cr.stroke();
}

fn sign(cr: &cairo::Context, cx: f64, cy: f64, plus: bool) {
    cr.set_source_rgba(MARK_INK.0, MARK_INK.1, MARK_INK.2, MARK_INK.3);
    cr.set_line_width(1.6);
    cr.move_to(cx - 4.0, cy);
    cr.line_to(cx + 4.0, cy);
    if plus {
        cr.move_to(cx, cy - 4.0);
        cr.line_to(cx, cy + 4.0);
    }
    let _ = cr.stroke();
}

fn speaker(cr: &cairo::Context, cx: f64, cy: f64, on: bool) {
    let r = HEAR_R;
    cr.set_source_rgba(MARK_INK.0, MARK_INK.1, MARK_INK.2, MARK_INK.3);
    cr.move_to(cx - r, cy - r / 2.5);
    cr.line_to(cx - r / 2.5, cy - r / 2.5);
    cr.line_to(cx + r / 4.0, cy - r);
    cr.line_to(cx + r / 4.0, cy + r);
    cr.line_to(cx - r / 2.5, cy + r / 2.5);
    cr.line_to(cx - r, cy + r / 2.5);
    cr.close_path();
    let _ = cr.fill();
    cr.set_line_width(1.4);
    if on {
        for reach in [0.65, 1.05] {
            cr.new_sub_path();
            cr.arc(cx + r / 4.0, cy, r * reach, -0.9, 0.9);
        }
    } else {
        cr.move_to(cx + 0.55 * r, cy - 0.55 * r);
        cr.line_to(cx + 1.25 * r, cy + 0.55 * r);
        cr.move_to(cx + 1.25 * r, cy - 0.55 * r);
        cr.line_to(cx + 0.55 * r, cy + 0.55 * r);
    }
    let _ = cr.stroke();
}

fn lens(cr: &cairo::Context, cx: f64, cy: f64, on: bool) {
    cr.set_source_rgba(MARK_INK.0, MARK_INK.1, MARK_INK.2, MARK_INK.3);
    cr.set_line_width(1.4);
    cr.arc(cx, cy, HEAR_R * 0.82, 0.0, std::f64::consts::TAU);
    let _ = cr.stroke();
    if on {
        cr.arc(cx, cy, HEAR_R * 0.4, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
    }
}

/// This window's marks where its band draws them, in the band's own pixels: tape marks less the scroll, so each
/// `(x, y)` is where a press on the surface lands on it.
pub fn placed_on() -> Vec<Placed> {
    let scene = crate::ui::cut_view::band_scene_for();
    let rows = cut_tracks::rows_for_press(&scene);
    placed(&scene, rows)
        .into_iter()
        .map(|placed| {
            if placed.pinned {
                return placed;
            }
            Placed {
                x: placed.x - scene.origin,
                rect: placed.rect.map(|(x, y, w, h)| (x - scene.origin, y, w, h)),
                ..placed
            }
        })
        .collect()
}

/// The mark under a press at band pixel `(x, y)`, gutter first, badges before the boxes they stand on.
pub fn mark_at(scene: &Scene, rows: Rows, x: f64, y: f64) -> Option<Mark> {
    placed(scene, rows)
        .into_iter()
        .find(|p| p.takes(if p.pinned { x } else { x + scene.origin }, y))
        .map(|p| p.mark)
}

/// The mark under band pixel `(x, y)` whose left press is its own ([`Mark::claims_click`]): what a press, the
/// selection drag and the pointer's hand ask.
pub fn pressed_mark_at(scene: &Scene, rows: Rows, x: f64, y: f64) -> Option<Mark> {
    mark_at(scene, rows, x, y).filter(Mark::claims_click)
}

/// A press on the band: if a mark is under it, fire that mark's door, say what happened, repaint, and answer
/// true so the press places no line and starts no selection.
pub fn press_at(window: &adw::ApplicationWindow, x: f64, y: f64) -> bool {
    let scene = crate::ui::cut_view::band_scene_for();
    let rows = cut_tracks::rows_for_press(&scene);
    let Some(mark) = pressed_mark_at(&scene, rows, x, y) else {
        return false;
    };
    let said = fire(window, &scene, &mark);
    if let (Some(said), Some(status)) = (said, crate::ui::window::find_status(window.upcast_ref()))
    {
        status.set_text(&said);
    }
    crate::ui::cut_view::repaint_page(window);
    true
}

/// §06 §2: a right-click on the band. On an item it takes that item out through the door that already removes its kind
/// (one ↶ brings it back), closing its form first if that is open, says so, repaints, and answers true: an effect
/// (badge or bar) through `window_selection::remove_effect_at`, an insert through
/// `window_insert::remove_insert_at` (the footage it took comes back), a cut lane through its gutter ✕'s door. A
/// control (a ✕, a fold, a switch, a lens), or nothing, takes nothing.
pub fn right_press_at(window: &adw::ApplicationWindow, x: f64, y: f64) -> bool {
    let scene = crate::ui::cut_view::band_scene_for();
    let rows = cut_tracks::rows_for_press(&scene);
    let said = match mark_at(&scene, rows, x, y) {
        Some(Mark::Effect(index) | Mark::Bar(index) | Mark::EffectCross(index)) => {
            if let Some(kind) = scene.fx.get(index).and_then(|fx| fx.effect_kind()) {
                crate::ui::window_selection::close_effect_form_of(window, kind);
            }
            crate::ui::window_selection::remove_effect_at(window, index)
        }
        Some(Mark::Insert(index) | Mark::InsertCross(index)) => {
            crate::ui::window_insert::remove_insert_at(window, index)
        }
        Some(Mark::LaneItem(lane)) => {
            crate::ui::cut_verb_press::press_badge(window, Badge::CutLane, lane)
        }
        _ => return false,
    };
    set_hovered(None);
    if let Some(status) = crate::ui::window::find_status(window.upcast_ref()) {
        status.set_text(&said);
    }
    crate::ui::cut_view::repaint_page(window);
    true
}

fn fire(window: &adw::ApplicationWindow, scene: &Scene, mark: &Mark) -> Option<String> {
    use crate::ui::{cut_cameras, cut_folds, cut_verb_press::press_badge};
    let lane_name = |lane: usize| scene.lanes.get(lane).map(|lane| lane.name.clone());
    match mark {
        Mark::SceneCross(index) => Some(press_badge(window, Badge::GreenBar, *index)),
        Mark::SelectionCross => Some(press_badge(window, Badge::Selection, 0)),
        Mark::Fold(gap, _) => cut_folds::press_fold_at(window, *gap),
        Mark::FoldAll(_) => Some(cut_folds::press_fold_all(window)),
        Mark::RowSound(row, _) => {
            let name = scene.marks.rows.get(*row).map(|(name, _)| name.clone())?;
            Some(cut_cameras::press_row_switch(window, *row as i32, &name))
        }
        Mark::RowCross(row) => Some(press_badge(window, Badge::EmptyRow, *row)),
        Mark::LaneSound(lane, _) => {
            Some(cut_cameras::press_gutter_switch(window, &lane_name(*lane)?))
        }
        Mark::LaneCross(lane) => Some(press_badge(window, Badge::CutLane, *lane)),
        Mark::SceneSound(_) => cut_cameras::press_scene_sound(window),
        Mark::SceneLane(lane, _) => cut_cameras::press_speaker_badge(window, &lane_name(*lane)?),
        Mark::Lens(row, _) => cut_cameras::press_lens_row(window, *row),
        // A bar: its form, as a click on its badge opens it; with an effect in hand the
        // press puts that one down instead (F2.6 S1).
        Mark::Bar(_) if crate::ui::cut_hand::held_effect().is_some() => {
            crate::ui::window_selection::press_fx_lane(window);
            None
        }
        Mark::Insert(index) => Some(crate::ui::window_insert::press_edit_insert(window, *index)),
        Mark::LaneItem(_) => None,
        // The round ✕ at a bar's or an insert's right end takes it out, as its right-click does (one ↶ back).
        Mark::EffectCross(index) => {
            if let Some(kind) = scene.fx.get(*index).and_then(|fx| fx.effect_kind()) {
                crate::ui::window_selection::close_effect_form_of(window, kind);
            }
            Some(crate::ui::window_selection::remove_effect_at(
                window, *index,
            ))
        }
        Mark::InsertCross(index) => {
            Some(crate::ui::window_insert::remove_insert_at(window, *index))
        }
        Mark::Effect(index) | Mark::Bar(index) => {
            // A click opens its form, as a click on its bar does (F3.8 S1).
            let effect = scene.fx.get(*index)?.clone();
            let kind = crate::fx_record::label_of(effect.effect_kind()?);
            crate::ui::window_selection::close_any_effect_form(window);
            crate::ui::window_selection::open_effect_form(window, &effect)?;
            crate::ui::cut_form_frame::set_pinned(window, Some(&format!("edit {kind}")));
            Some(format!(
                "editing {kind} \u{2014} {}",
                crate::fx_band::KEPT_AS_YOU_TYPE
            ))
        }
    }
}
