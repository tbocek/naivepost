//! The `06-lane` screen's second image: the effects lane painted on its own at the spec's 1240 px width
//! (a whole window clamps headless and buries the lane), by the page's own painter.

use std::path::Path;

use crate::cut::{Cut, Fx, Seg};
use crate::layout;
use crate::ui::cut_tracks::{self, Scene};
/// The spec image's width; the height is the band's own rows, so no picture row is cut off.
const SHOT_W: i32 = 1240;
/// The Cut page's `SELECT_SURFACE_PPS`, so `snapshot_effects::paint`'s staging lands in the same place.
pub const PPS: f64 = 4.0;

/// The lane is the subject (§06-effects §2): it takes `<name>.png`, the page goes beside it.
pub fn is_lane_subject(screen: &str) -> bool {
    screen == "06-lane"
}

fn frame_lists(scene: &Scene) -> Vec<(String, Vec<std::path::PathBuf>)> {
    scene
        .recordings
        .iter()
        .map(|recording| {
            (
                recording.base.clone(),
                crate::ui::cut_picture::snapshot_frame_tree()
                    .map(|tree| cut_tracks::frame_paths(&tree, &recording.base))
                    .unwrap_or_default(),
            )
        })
        .collect()
}

/// The live page's track area (ruler to the last wave strip), gutter included: its controls are widgets a
/// cairo surface cannot show (QUESTIONS 3(a)). Returns the log sentence naming the box.
pub fn paint_track_area(window: &adw::ApplicationWindow, out: &Path) -> Result<String, String> {
    use adw::prelude::*;
    let layers = crate::ui::find_source_widget(window, "track-layers")
        .ok_or("the Cut page drew no track-layers overlay")?;
    let scene = crate::ui::cut_view::band_scene_for();
    // From the door the installed band paints from, so a row an edit added counts before GTK catches up.
    let tall = cut_tracks::band_height_for_window().max(1);
    let wide = layers.width().max(1);
    let (x, y) = crate::snapshot_face::widget_offset(window, &layers)?;
    // Painted at its own row geometry, not cropped: GTK clips a `DrawingArea` to what the page gave it.
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, wide, tall)
        .map_err(|why| format!("the track-area surface: {why}"))?;
    {
        let cr = cairo::Context::new(&surface).map_err(|why| why.to_string())?;
        let mut painted_scene = scene.clone();
        painted_scene.thumbs = frame_lists(&scene);
        cut_tracks::paint_at(
            &cr,
            &painted_scene,
            wide as f64,
            tall as f64,
            cut_tracks::THUMB_DEFAULT_PX,
        );
    }
    // The gutter's controls are widgets, so the page's pixels for that column go on top.
    let inked = tall.min(layers.height()).max(0);
    if inked > 0 {
        let full = crate::snapshot_face::render_surface(
            window.upcast_ref(),
            window.width().max(1),
            window.height().max(1),
        )?;
        let cr = cairo::Context::new(&surface).map_err(|why| why.to_string())?;
        cr.set_source_surface(&full, -(f64::from(x)), -(f64::from(y)))
            .map_err(|why| why.to_string())?;
        cr.rectangle(0.0, 0.0, crate::cut_screen::GUTTER_PX, inked as f64);
        cr.clip();
        cr.paint()
            .map_err(|why| format!("the gutter rail's pixels: {why}"))?;
    }
    let mut file = std::fs::File::create(out).map_err(|why| format!("{}: {why}", out.display()))?;
    surface
        .write_to_png(&mut file)
        .map_err(|why| format!("writing the track area: {why}"))?;
    // 0 frames means a wrong folder; a large number means too few cells drawn.
    let listed = crate::ui::cut_picture::snapshot_frame_tree()
        .map(|tree| {
            scene
                .recordings
                .first()
                .map_or(0, |r| cut_tracks::frame_paths(&tree, &r.base).len())
        })
        .unwrap_or(0);
    Ok(format!(
        "track area cropped from the live page at x={x},y={y}: {wide}x{tall} px \
         (ruler + selection band + {} effect row(s) + {} row(s) of film with their wave strips; \
         {} frame(s) listed by the band's door)",
        crate::fx_lane::row_count(&scene.fx),
        scene.row_count.max(1),
        listed,
    ))
}

pub fn staged_tree(dir: &Path) -> Result<layout::Tree, String> {
    layout::Tree::new(session_folder(dir))
}

/// Must agree with `startup::session_dir(current_dir())`, the wave strip's reader; a bare temp root gets the
/// `session.naivepost` shape.
fn session_folder(dir: &Path) -> std::path::PathBuf {
    let session_beside_launch =
        crate::startup::session_dir(&std::env::current_dir().unwrap_or_default());
    if dir == session_beside_launch {
        return dir.to_path_buf();
    }
    if dir
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".naivepost"))
    {
        return dir.join("session.naivepost");
    }
    dir.join("session.naivepost")
}

const TAPE_SECONDS: f64 = SHOT_W as f64 / PPS;

/// Decoded mono audio where `wave_build::ensure` looks, folded into `cache/waves/<base>.wave`. `cached_peaks`
/// resolves the session from the working directory, so elsewhere the strip is flat.
pub fn stage_envelope(dir: &Path, lane: &str) -> Result<(), String> {
    let tree = staged_tree(dir)?;
    let decoded = tree.voice16k_wav(lane);
    let rate = crate::transcribe::SAMPLE_RATE;
    if let Some(parent) = decoded.parent() {
        std::fs::create_dir_all(parent).map_err(|why| format!("{}: {why}", parent.display()))?;
    }
    crate::snapshot::write_silence_wav(
        &decoded,
        rate as u32,
        ((TAPE_SECONDS + 1.0) * rate as f64) as u32,
    )
    .map_err(|why| format!("{}: {why}", decoded.display()))?;
    crate::wave_build::ensure(&tree, lane, &decoded, &mut |_| {})
}

pub fn staged_cut() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 300.0,
            cam: 0,
            ..Default::default()
        }],
        fx: vec![
            Fx {
                kind: "zoom".to_string(),
                t: 5.0,
                dur: 50.0,
                trans: 1.0,
                ..Default::default()
            },
            Fx {
                kind: "zoom".to_string(),
                t: 62.0,
                dur: 40.0,
                stay: true,
                ..Default::default()
            },
            Fx {
                kind: "speed".to_string(),
                t: 108.0,
                dur: 60.0,
                rate: 0.5,
                snd: "scene".to_string(),
                ..Default::default()
            },
            Fx {
                kind: "text".to_string(),
                t: 175.0,
                dur: 40.0,
                text: "Ethereum in one lecture".to_string(),
                ..Default::default()
            },
            Fx {
                kind: "volume".to_string(),
                t: 220.0,
                dur: 40.0,
                gain: 2.0,
                ..Default::default()
            },
            Fx {
                kind: "label".to_string(),
                t: 265.0,
                dur: 8.0,
                text: "intro".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}
