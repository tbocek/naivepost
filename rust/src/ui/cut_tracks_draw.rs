//! The band's drawing passes, each from the scene alone: ruler, bars, marks, plates and the lanes.

use crate::ui::cut_colours::{
    BAND_GROUND, EDGE_AMBER, GUTTER_EDGE, GUTTER_GROUND, INSERT_VIOLET, JOIN_FRAME, JOIN_WASH,
    KEPT_BORDER, KEPT_EDGE, KEPT_TINT, KEPT_TINT_ALPHA, LANE_BORDER, LANE_GROUND, MARK_IN_GREEN,
    MARK_OUT_RED, RULER_INK, SELECTION_BLUE, WATCH_OUTLINE,
};
use crate::ui::cut_tracks::*;
use crate::{cut, cut_screen, cut_trim, fx_lane, timeline};

/// Each cut lane as its own row below the cameras (§F2.12 S5). The PRESS surfaces (`bands_for`) deliberately
/// stop at the camera rows: F2.9/F2.10 own what a click on a row means.
pub(crate) fn draw_lane_rows(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    for (index, lane) in scene.lanes.iter().enumerate() {
        let top = rows.lane_top(scene, index);
        // Past the gutter: a lane row filling from x = 0 paints over the rail and its sound switch reads as on the lane.
        let left = cut_screen::GUTTER_PX;
        fill(
            cr,
            LANE_GROUND,
            left,
            top,
            (tape - left).max(0.0),
            rows.row_h,
            1.0,
        );
        ink(cr, LANE_BORDER);
        cr.rectangle(left, top, (tape - left).max(0.0), 1.0);
        let _ = cr.fill();
        if let Some((x0, y, width, h)) = lane_item_box(scene, rows, index) {
            fill(cr, INSERT_VIOLET, x0, y, width, h, 0.75);
        }
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        cr.set_font_size(9.0);
        ink(cr, (0.9, 0.9, 0.92));
        let plate = scene
            .lane_plates
            .get(index)
            .map(String::as_str)
            .unwrap_or(lane.name.as_str());
        text_at(cr, left + 2.0, top + 10.0, plate);
    }
}

/// A cut lane's file on its own row, `(x, y, w, h)` in tape px: the box [`draw_lane_rows`] paints and the band's
/// hover and right-click take (§06 §2, 2026-11-19). `None` for a lane with no length on the band.
pub(crate) fn lane_item_box(
    scene: &Scene,
    rows: Rows,
    lane: usize,
) -> Option<(f64, f64, f64, f64)> {
    let item = scene.lanes.get(lane)?;
    let top = rows.lane_top(scene, lane);
    let (x0, width) = band_span_px(scene, item.at, item.at + item.dur);
    (width > 0.0).then_some((x0, top + 2.0, width, rows.row_h - 4.0))
}

/// §B's gutter: the first 30 px, inked from the ruler's bottom edge down (`draw_ruler` prints its first label at x = 2).
/// Painted LAST (see [`paint_at`]): several painters fill from x = 0 and would paint back over the rail. Keep the call order.
pub(crate) fn draw_gutter(cr: &cairo::Context, rows: Rows, height: f64) {
    fill(
        cr,
        GUTTER_GROUND,
        0.0,
        rows.selection,
        cut_screen::GUTTER_PX,
        (height - rows.selection).max(0.0),
        1.0,
    );
    ink(cr, GUTTER_EDGE);
    cr.rectangle(
        cut_screen::GUTTER_PX - 1.0,
        rows.selection,
        1.0,
        (height - rows.selection).max(0.0),
    );
    let _ = cr.fill();
}

/// F2.9 S2: the pieces a sound paste laid over the kept footage, with the painter [`crate::ui::cut_trim_press::paint_laid_pieces_in`].
pub(crate) fn draw_laid_pieces(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    let _ = cr.save();
    cr.translate(cut_screen::GUTTER_PX, 0.0);
    crate::ui::cut_trim_press::paint_laid_pieces_in(
        cr,
        tape,
        &cut::Cut {
            segs: scene.segs.clone(),
            ..Default::default()
        },
        scene.pps,
        rows.pictures,
        rows.row_h,
    );
    let _ = cr.restore();
}

pub(crate) fn draw_ruler(cr: &cairo::Context, scene: &Scene, tape: f64) {
    let step = tick_step_seconds(scene.pps);
    // The ticks count footage, not the session clock, so a night between two recordings is no jump in the numbers.
    // Each at its second's PAINTED x (after the gutter, through the folds); a tick inside a fold is dropped.
    let runs = scene.runs();
    let filmed = timeline::filmed_seconds(&runs, scene.tape_end());
    let mut last = f64::NEG_INFINITY;
    let marks: Vec<(f64, String)> = cut_trim::ruler_ticks(filmed, scene.pps, step)
        .into_iter()
        .filter_map(|(x, label)| {
            let painted = band_x(scene, timeline::clock_at(&runs, x / scene.pps));
            let fresh = painted > last + 1.0;
            last = last.max(painted);
            (fresh && painted <= tape).then_some((painted, label))
        })
        .collect();
    ink(cr, RULER_INK);
    for (x, _) in &marks {
        cr.rectangle(*x, 0.0, 1.0, cut_trim::RULER_H);
        let _ = cr.fill();
    }
    labels(cr, &marks);
}

pub(crate) fn labels(cr: &cairo::Context, ticks: &[(f64, String)]) {
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    cr.set_font_size(9.0);
    ink(cr, RULER_INK);
    // Past a fold two ticks can land close together: the second keeps its line and gives up its label.
    let mut free_from = f64::NEG_INFINITY;
    for (x, label) in ticks {
        if *x >= free_from {
            text_at(cr, x + 2.0, cut_trim::RULER_H - 4.0, label);
            free_from = x + cr.text_extents(label).map_or(40.0, |seen| seen.width()) + 6.0;
        }
    }
}

pub(crate) fn draw_band_ground(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    for (from, to) in scene.runs() {
        let (x0, width) = band_span_px(scene, from, to);
        if x0 >= tape || x0 + width < 0.0 {
            continue;
        }
        fill(
            cr,
            BAND_GROUND,
            x0,
            rows.selection,
            width,
            SELECTION_BAND_PX,
            1.0,
        );
    }
}

/// Green bar per kept scene (§1's badge 25, `go/cut_selband.go`): the scene the badges are about (held, else under the
/// line) is fuller and taller, with a light grip at each end. Boxes come from [`band_boxes`]; the ✕ is `cut_band_marks`'.
pub(crate) fn draw_kept_bars(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    let current = scene.marks.hear.as_ref().map(|hear| hear.index);
    for (index, (x, w)) in band_boxes(scene).into_iter().enumerate() {
        let seg = &scene.segs[index];
        // An insert laid over is not a section (2026-11-19, the user: "the violet part has a green marking, but this
        // is not a section"): its seconds get one violet bar below, across all its pieces.
        if seg.is_insert() || crate::cut_over_span::is_piece(seg) || x >= tape || x + w < 0.0 {
            continue;
        }
        let (inset, alpha) = if current == Some(index) {
            (2.0, 0.5)
        } else {
            (4.0, 0.4)
        };
        fill(
            cr,
            KEPT_TINT,
            x,
            rows.selection + inset,
            w.max(1.0),
            SELECTION_BAND_PX - 2.0 * inset,
            alpha,
        );
        for grip in [x, x + w] {
            fill(
                cr,
                KEPT_BORDER,
                grip - 1.5,
                rows.selection,
                3.0,
                SELECTION_BAND_PX,
                1.0,
            );
        }
    }
    // What an insert laid over plays in the cut: one violet bar from its start to its end, no grips inside it.
    let spans = crate::cut_over_span::spans(&scene.segs);
    for (index, x, w) in insert_boxes(scene) {
        if x >= tape || x + w < 0.0 || !spans.iter().any(|span| span.first() == index) {
            continue;
        }
        fill(
            cr,
            INSERT_VIOLET,
            x,
            rows.selection + 4.0,
            w.max(1.0),
            SELECTION_BAND_PX - 8.0,
            0.6,
        );
    }
}

/// The kept scenes over the pictures (`go/cut.go` 4154-4193): their stretch of ITS row tinted green, the wave strip fainter.
pub(crate) fn draw_kept_tint(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    let film = (rows.row_h - row_wave_px()).max(0.0);
    for (index, (x, w)) in band_boxes(scene).into_iter().enumerate() {
        let seg = &scene.segs[index];
        // An insert laid over is not the camera's kept footage: its frame marks it, the thumbnails untinted under it.
        if seg.is_insert() || crate::cut_over_span::is_piece(seg) || x >= tape || x + w < 0.0 {
            continue;
        }
        let top = rows.pictures + seg.cam.max(0) as f64 * rows.row_h;
        fill(cr, KEPT_TINT, x, top, w, film, KEPT_TINT_ALPHA);
        fill(cr, KEPT_TINT, x, top + film, w, row_wave_px(), 0.16);
        for edge in [x, x + w] {
            fill(cr, KEPT_EDGE, edge - 1.0, top, 2.0, rows.row_h, 1.0);
        }
    }
}

pub(crate) fn draw_effects_lane(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    // A bar under the span floor reserves no row (§2); painted after the row's owners it stays visible.
    let mut bars = fx_lane::lane_layout(&scene.fx);
    bars.sort_by_key(|bar| !bar.reserves_a_row);
    let owed = crate::ui::cut_debt_tail::owed(scene);
    for bar in bars {
        let (from, to) = scene.fx[bar.index].spans();
        let y = crate::ui::cut_band_rows::lane_row_top_px(rows.effects, bar.row);
        let (x0, width) = band_span_px(scene, from, to);
        let icon = fx_lane::lane_height_px(1);
        if x0 >= tape || x0 + width.max(icon) < 0.0 {
            continue;
        }
        // A point in time is a round badge at its point, placed, painted, hovered and pressed as the band's other
        // badges are (`cut_band_marks`, `Mark::Effect`); a stretch is a bar, never narrower than `BAR_MIN_PX`.
        if fx_lane::drawn_as_badge(&scene.fx[bar.index], width) {
            continue;
        }
        let width = fx_lane::drawn_width(width);
        // Same painter as the Cut page's own bars (`cut_lane_paint`), clipped to the bar's painted span.
        let view = crate::ui::cut_lane_paint::view_for(
            &scene.fx[bar.index],
            width,
            fx_lane::lane_height_px(1),
        );
        let _ = cr.save();
        cr.rectangle(x0, y, width, fx_lane::lane_height_px(1));
        cr.clip();
        cr.translate(x0, y);
        crate::ui::cut_lane_paint::paint_bar(cr, &view);
        let _ = cr.restore();
        // F3.3's sound debt, read at the red line: the bar's end dashed while the scene still owes those seconds.
        if owed.contains(&bar.index) {
            crate::ui::cut_debt_tail::paint(cr, (x0, y, width, fx_lane::lane_height_px(1)));
        }
    }
    // §2's lower edge is DASHED (`spec/img/06-lane.png`), on the lane's LAST pixel row (`rows.pictures - 1`): §05's decode
    // gate samples the next row. `- 0.5` at width 1 covers exactly one pixel row; clear the pattern after or cairo hands it to every later stroke.
    ink(cr, LANE_BORDER);
    cr.set_line_width(1.0);
    cr.set_dash(&LANE_DASH_PX, 0.0);
    cr.move_to(cut_screen::GUTTER_PX, rows.pictures - 0.5);
    cr.line_to(tape, rows.pictures - 0.5);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
}

/// The effects drawn as BARS on the band's effects lane, `(index into fx, (x, y, w, h))` in tape px, topmost first
/// (the reverse of the order [`draw_effects_lane`] paints them): the boxes the band's hover, click and right-click take
/// (§06 §2, 2026-11-19). One too short for a bar is a badge (`cut_band_marks::Mark::Effect`) and is not here.
pub(crate) fn effect_bar_boxes(scene: &Scene, rows: Rows) -> Vec<(usize, (f64, f64, f64, f64))> {
    let mut bars = fx_lane::lane_layout(&scene.fx);
    bars.sort_by_key(|bar| !bar.reserves_a_row);
    let lane = fx_lane::lane_height_px(1);
    bars.into_iter()
        .rev()
        .filter_map(|bar| {
            let (from, to) = scene.fx[bar.index].spans();
            let (x0, width) = band_span_px(scene, from, to);
            if fx_lane::drawn_as_badge(&scene.fx[bar.index], width) {
                return None;
            }
            let top = crate::ui::cut_band_rows::lane_row_top_px(rows.effects, bar.row);
            Some((bar.index, (x0, top, fx_lane::drawn_width(width), lane)))
        })
        .collect()
}

/// The effect a press at `(x, y)` on the band's effects lane lands on: its bar, or the icon a short one is drawn
/// as — the boxes [`draw_effects_lane`] paints. The last drawn wins, as it is on top.
pub(crate) fn effect_at(scene: &Scene, rows: Rows, x: f64, y: f64) -> Option<usize> {
    let mut bars = fx_lane::lane_layout(&scene.fx);
    bars.sort_by_key(|bar| !bar.reserves_a_row);
    let icon = fx_lane::lane_height_px(1);
    bars.into_iter().rev().find_map(|bar| {
        let (from, to) = scene.fx[bar.index].spans();
        let top = crate::ui::cut_band_rows::lane_row_top_px(rows.effects, bar.row);
        let (x0, width) = band_span_px(scene, from, to);
        // A badge is a mark of its own, pressed as one (`cut_band_marks`); an audio shift's stands on its camera's row.
        if fx_lane::drawn_as_badge(&scene.fx[bar.index], width) {
            return None;
        }
        let width = fx_lane::drawn_width(width);
        (x >= x0 && x < x0 + width && y >= top && y < top + icon).then_some(bar.index)
    })
}

pub(crate) fn draw_recording_edges(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    let film = (rows.row_h - row_wave_px()).max(1.0);
    for (index, recording) in scene.recordings.iter().enumerate() {
        let top = rows.pictures + scene.row_of(index) as f64 * rows.row_h;
        let (x0, x1) = (
            band_x(scene, recording.start) + 1.0,
            band_x(scene, recording.end) - 1.0,
        );
        if x1 < 0.0 || x0 > tape {
            continue;
        }
        edge_mark(cr, x0, 1.0, top, film, x1 - x0);
        if x1 - x0 > 3.0 {
            edge_mark(cr, x1, -1.0, top, film, x1 - x0);
        }
    }
}

pub(crate) fn edge_mark(cr: &cairo::Context, x: f64, dir: f64, top: f64, h: f64, room: f64) {
    let w = (room / 2.0).clamp(1.0, 9.0);
    let _ = cr.save();
    cr.rectangle(x.min(x + dir * w), top, w, h);
    cr.clip();
    cr.set_source_rgba(EDGE_AMBER.0, EDGE_AMBER.1, EDGE_AMBER.2, 0.7);
    cr.set_line_width(1.5);
    let mut dy = -w;
    while dy < h {
        cr.move_to(x, top + dy + w);
        cr.line_to(x + dir * w, top + dy);
        dy += 5.0;
    }
    let _ = cr.stroke();
    let _ = cr.restore();
    ink(cr, EDGE_AMBER);
    cr.set_line_width(2.0);
    cr.move_to(x, top);
    cr.line_to(x, top + h);
    let _ = cr.stroke();
}

/// The two washes §1 names over the picture: yellow over a recording the join pass took out entire (`retakes.tsv`
/// `whole`, F1.10; flagged, not an error), rose under a SPEED effect.
pub(crate) fn draw_join_washes(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    let film = (rows.row_h - row_wave_px()).max(1.0);
    for (index, recording) in scene.recordings.iter().enumerate() {
        if !scene.marks.whole.contains(&recording.base) {
            continue;
        }
        let (x0, w) = band_span_px(scene, recording.start, recording.end);
        if x0 >= tape || x0 + w < 0.0 || w <= 2.0 {
            continue;
        }
        let top = rows.pictures + scene.row_of(index) as f64 * rows.row_h;
        fill(cr, JOIN_WASH, x0, top, w, film, 0.3);
        ink(cr, JOIN_FRAME);
        cr.set_line_width(2.0);
        cr.rectangle(x0 + 1.0, top + 1.0, w - 2.0, film - 2.0);
        let _ = cr.stroke();
    }
    let height = (rows.row_h * scene.row_count.max(1) as f64).max(rows.row_h);
    let rose = fx_lane::bar_colour(crate::cut::EffectKind::Speed, false);
    for effect in &scene.fx {
        if effect.effect_kind() != Some(crate::cut::EffectKind::Speed) {
            continue;
        }
        let (from, to) = effect.spans();
        let (x0, width) = band_span_px(scene, from, to);
        if x0 >= tape || x0 + width < 0.0 {
            continue;
        }
        fill(cr, rose, x0, rows.pictures, width, height, 0.35);
    }
}

pub(crate) fn draw_watched_row(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    let Some(row) = scene.watched_row else { return };
    let y = rows.pictures + row.max(0) as f64 * rows.row_h;
    // Own rects rather than a stroked rectangle: a stroke straddles the path, so half falls outside the band for the bottom row.
    ink(cr, WATCH_OUTLINE);
    let from = band_x(scene, scene.runs().first().map(|run| run.0).unwrap_or(0.0));
    let to = band_x(scene, scene.tape_end()).min(tape);
    let mut x = from;
    while x < to {
        cr.rectangle(x, y, 12.0_f64.min(to - x), 2.0);
        cr.rectangle(x, y + rows.row_h - 2.0, 12.0_f64.min(to - x), 2.0);
        x += 20.0;
    }
    let _ = cr.fill();
}

pub(crate) fn draw_selection(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    let Some((from, to)) = scene.selection else {
        return;
    };
    let (x0, width) = band_span_px(scene, from, to);
    if x0 >= tape || x0 + width < 0.0 {
        return;
    }
    fill(
        cr,
        SELECTION_BLUE,
        x0,
        rows.selection,
        width.max(1.0),
        SELECTION_BAND_PX,
        0.6,
    );
    fill(
        cr,
        SELECTION_BLUE,
        x0,
        rows.pictures,
        width.max(1.0),
        rows.row_h * scene.row_count.max(1) as f64,
        0.35,
    );
    ink(cr, SELECTION_BLUE);
    for x in [x0, band_x(scene, to)] {
        cr.rectangle(x - 1.0, rows.selection, 2.5, SELECTION_BAND_PX);
        let _ = cr.fill();
    }
}

/// §1 / §06 §2 (2026-11-19): the height of an insert's name plate, the strip a hand hovers, clicks and right-clicks.
pub const INSERT_PLATE_PX: f64 = 14.0;
/// The violet frame round an insert laid over the footage (2026-11-19: a frame, not a filled block).
pub const INSERT_FRAME_PX: f64 = 2.0;
/// Its side edges, the resize grips, drawn this wide.
pub const INSERT_EDGE_PX: f64 = 4.0;
/// The plate's lettering.
const INSERT_PLATE_FONT: f64 = 10.0;
/// What one letter of the plate's name is taken to need, so the plate a press reads and the plate painted agree
/// without a cairo context (the painter clips the name to it).
const INSERT_PLATE_EM: f64 = 6.2;

/// Each insert's band on the tape: `(index into segs, x, width)` in tape px. A spliced card stands at its second (it
/// costs no session time, so it has no width of its own); one laid OVER spans the seconds it took — ONE box from its
/// first piece's start to its last one's end, across the scenes and gaps between (2026-11-19,
/// [`crate::cut_over_span::spans`]), named by its first piece.
pub(crate) fn insert_boxes(scene: &Scene) -> Vec<(usize, f64, f64)> {
    let drawn = band_boxes(scene);
    let spans = crate::cut_over_span::spans(&scene.segs);
    let box_of = |index: usize| -> (f64, f64) {
        let (x, w) = drawn[index];
        let seg = &scene.segs[index];
        let w = if seg.s == seg.e {
            0.0
        } else if w > 0.0 {
            w
        } else {
            (seg.e - seg.s) * scene.pps
        };
        (x, w)
    };
    scene
        .segs
        .iter()
        .enumerate()
        .filter(|(_, seg)| !seg.ins.is_empty())
        .filter_map(|(index, _)| {
            let Some(span) = spans.iter().find(|span| span.pieces.contains(&index)) else {
                let (x, w) = box_of(index);
                return Some((index, x, w.max(2.0)));
            };
            if span.first() != index {
                return None;
            }
            let x = span
                .pieces
                .iter()
                .map(|&piece| box_of(piece).0)
                .fold(f64::MAX, f64::min);
            let end = span
                .pieces
                .iter()
                .map(|&piece| box_of(piece).0 + box_of(piece).1)
                .fold(f64::MIN, f64::max);
            Some((index, x, (end - x).max(2.0)))
        })
        .collect()
}

/// §06 §2 (2026-11-19): an insert's NAME PLATE in tape px `(x, y, w, h)`: along the top of its band over the picture
/// rows — the whole width of one laid over (at least as wide as its name), and as wide as its name beside the hatched
/// marker of a spliced card. The
/// plate is the insert's handle on the band: hovered, clicked (its form) and right-clicked (taken out) like an
/// effect's bar; the rest of its band stays the pictures', where a press places the line or draws a selection.
pub(crate) fn insert_plate(
    scene: &Scene,
    rows: Rows,
    index: usize,
    x: f64,
    w: f64,
) -> (f64, f64, f64, f64) {
    let seg = &scene.segs[index];
    let named = (crate::cut_insert::insert_name(seg).chars().count() as f64 * INSERT_PLATE_EM
        + 8.0)
        .clamp(28.0, 200.0);
    // Never narrower than its name: at an hour's zoom four seconds are a few pixels, and the name must still read.
    let width = if seg.s == seg.e { named } else { w.max(named) };
    (x, rows.pictures + 1.0, width, INSERT_PLATE_PX)
}

pub(crate) fn draw_insert_bands(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    let height = (rows.row_h * scene.row_count.max(1) as f64).max(rows.row_h);
    for (index, x, w) in insert_boxes(scene) {
        let seg = &scene.segs[index];
        let plate = insert_plate(scene, rows, index, x, w);
        if x >= tape || x + w.max(plate.2) < 0.0 {
            continue;
        }
        let spliced = seg.s == seg.e;
        if spliced {
            fill(cr, INSERT_VIOLET, x, rows.pictures, w, height, 0.6);
            ink(cr, (0.35, 0.2, 0.5));
            for step in 0..4 {
                cr.rectangle(x + step as f64 * 4.0, rows.pictures, 1.5, height);
                let _ = cr.fill();
            }
        } else {
            // One laid over: a violet FRAME from its start to its end and nothing inside it, so the thumbnails it
            // stands over show through (2026-11-19: a filled block hid them; the user asked for the box around the
            // name alone). Its two side edges are grips that resize it (`cut_band_trim`), drawn heavier.
            ink(cr, INSERT_VIOLET);
            cr.set_line_width(INSERT_FRAME_PX);
            cr.rectangle(
                x + INSERT_FRAME_PX / 2.0,
                rows.pictures + INSERT_FRAME_PX / 2.0,
                (w - INSERT_FRAME_PX).max(0.0),
                height - INSERT_FRAME_PX,
            );
            let _ = cr.stroke();
            for edge in [x, x + w - INSERT_EDGE_PX] {
                cr.rectangle(edge, rows.pictures, INSERT_EDGE_PX, height);
            }
            let _ = cr.fill();
        }
        // The plate: violet, the file's name in white on it, clipped to it.
        let (px, py, pw, ph) = plate;
        fill(cr, INSERT_VIOLET, px, py, pw, ph, 0.95);
        let _ = cr.save();
        cr.rectangle(px, py, pw, ph);
        cr.clip();
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(INSERT_PLATE_FONT);
        ink(cr, (1.0, 1.0, 1.0));
        text_at(
            cr,
            px + 4.0,
            py + ph - 3.5,
            &crate::cut_insert::insert_name(seg),
        );
        let _ = cr.restore();
    }
}

pub(crate) fn draw_in_out_marks(cr: &cairo::Context, scene: &Scene, rows: Rows, tape: f64) {
    let Some((from, to)) = scene.selection else {
        return;
    };
    let height = rows.pictures + rows.row_h;
    // No clamp to the tape: `band_x` runs linearly past the last filmed second.
    for (x, colour) in [
        (band_x(scene, from), MARK_IN_GREEN),
        (band_x(scene, to), MARK_OUT_RED),
    ] {
        if x < 0.0 || x > tape {
            continue;
        }
        fill(cr, colour, x, 0.0, MARK_LINE_PX, height, 1.0);
        cr.set_source_rgb(colour.0, colour.1, colour.2);
        cr.move_to(x, 0.0);
        cr.line_to(x + FLAG_PX, 4.0);
        cr.line_to(x, 8.0);
        cr.close_path();
        let _ = cr.fill();
    }
}

pub(crate) fn draw_name_plates(cr: &cairo::Context, scene: &Scene, rows: Rows) {
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    cr.set_font_size(9.0);
    // Past the gutter, not at x = 2: the dark rail is painted AFTER this pass and would eat the name. Each line on its own
    // light backing, one under the other (dark ink read as clipped letters on dark frames; one y overprinted a correction).
    // One plate per ROW (§1), naming the recording at the view's left edge, so a scrolled band names what is under the plate.
    let rows_drawn = (0..scene.recordings.len())
        .map(|index| scene.row_of(index) + 1)
        .max()
        .unwrap_or(0);
    for row in 0..rows_drawn {
        let on_row: Vec<&timeline::Recording> = scene
            .recordings
            .iter()
            .enumerate()
            .filter(|(index, _)| scene.row_of(*index) == row)
            .map(|(_, recording)| recording)
            .collect();
        let mut on_row = on_row;
        on_row.sort_by(|a, b| {
            a.start
                .partial_cmp(&b.start)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let Some(recording) = on_row
            .iter()
            .find(|recording| band_x(scene, recording.end) > scene.origin)
            .or(on_row.last())
        else {
            continue;
        };
        let top = rows.pictures + row as f64 * rows.row_h;
        for (line, word) in plates(scene, recording).iter().enumerate() {
            let y = top + 10.0 + line as f64 * PLATE_LINE_PX;
            let x = cut_screen::GUTTER_PX + 2.0;
            if let Ok(extent) = cr.text_extents(word) {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
                cr.rectangle(x - 2.0, y - 9.0, extent.x_advance() + 4.0, PLATE_LINE_PX);
                let _ = cr.fill();
            }
            ink(cr, (0.95, 0.95, 0.95));
            text_at(cr, x, y, word);
        }
    }
}

pub(crate) fn text_at(cr: &cairo::Context, x: f64, y: f64, text: &str) {
    cr.move_to(x, y);
    let _ = cr.show_text(text);
}
