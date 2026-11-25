//! §07-narrate#1-screen **10**: the take band's duration label reads on its wash, the wave draws once decoded,
//! and an undecodable lane logs why (§00: failure is specific and local).

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;

use naivepost::narrate_screen;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle};

static RAN_TAKE: AtomicBool = AtomicBool::new(false);
static RAN_WAVE: AtomicBool = AtomicBool::new(false);
static RAN_LOG: AtomicBool = AtomicBool::new(false);

fn scratch_root(tag: &str) -> std::path::PathBuf {
    let root = naivepost::startup::session_dir(&std::env::temp_dir().join(format!(
        "np-ink-{}-{}",
        tag,
        std::process::id()
    )));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to this root");
    root
}

/// Built the way the shell builds it: the band's seconds come off the session folder the window pins.
fn narrate_page(app: &adw::Application, state: ui::NarrateState) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.set_default_size(1280, 800);
    window.present();
    ui::tab_button(&window, naivepost::shell::Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    ui::set_state(state);
    ui::refresh(&window);
    settle();
    window
}

fn base_state() -> ui::NarrateState {
    ui::NarrateState {
        segs: vec![
            naivepost::cut::Seg {
                s: 0.0,
                e: 30.0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: 30.0,
                e: 60.0,
                ..Default::default()
            },
        ],
        takes: vec![],
        voice: "narrator1".into(),
        session: 5.0,
        cut_at: 5.0,
        length: 60.0,
        clips: 2,
        has_cut: true,
        has_timeline: true,
        narrators: 1,
        voice_files: vec![],
        recording_covers_clip: true,
        ..Default::default()
    }
}

/// What `voice_ref::wav_header` measures and `wave_build` folds, without ffmpeg.
fn write_wav(path: &std::path::Path, rate: u32, samples: u32) {
    let data_bytes = samples * 2;
    let mut bytes: Vec<u8> = Vec::new();
    let push = |bytes: &mut Vec<u8>, value: u32| bytes.extend_from_slice(&value.to_le_bytes());
    let push16 = |bytes: &mut Vec<u8>, value: u16| bytes.extend_from_slice(&value.to_le_bytes());
    bytes.extend_from_slice(b"RIFF");
    push(&mut bytes, 36 + data_bytes);
    bytes.extend_from_slice(b"WAVEfmt ");
    push(&mut bytes, 16);
    push16(&mut bytes, 1);
    push16(&mut bytes, 1);
    push(&mut bytes, rate);
    push(&mut bytes, rate * 2);
    push16(&mut bytes, 2);
    push16(&mut bytes, 16);
    bytes.extend_from_slice(b"data");
    push(&mut bytes, data_bytes);
    bytes.resize(44 + data_bytes as usize, 0);
    // Not all-zero (a flat fold reads as an empty lane): a deterministic tone burst every other bucket.
    let period = (rate / 200).max(1) as usize;
    for at in 0..samples as usize {
        if at % 200 < 100 {
            let phase = (at % period) as f64 / period as f64 * std::f64::consts::TAU;
            let sample = (i16::MAX as f64 * 0.5 * phase.sin()) as i16;
            let offset = 44 + at * 2;
            bytes[offset..offset + 2].copy_from_slice(&sample.to_le_bytes());
        }
    }
    std::fs::create_dir_all(path.parent().expect("a parent folder")).expect("folder for the wav");
    std::fs::write(path, bytes).expect("the wav is written");
}

fn rgb(px: &[u8], width: i32, x: i32, y: i32) -> (u16, u16, u16) {
    let stride = width as usize * 3;
    let at = y as usize * stride + x as usize * 3;
    (px[at] as u16, px[at + 1] as u16, px[at + 2] as u16)
}

/// Is any pixel of these rows blue enough to be the envelope's own ink (89,153,229)?
fn any_blue(px: &[u8], width: i32, height: i32, from_y: i32) -> bool {
    (from_y..height).any(|y| {
        (0..width).any(|x| {
            let (r, _, b) = rgb(px, width, x, y);
            b > r + 60
        })
    })
}

#[test]
fn sec_07_narrate_1_screen_take_band_ink_the_lane_inks_its_takes_and_its_wave() {
    let _ = gtk::init();
    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(round);
    // GTK binds to the first thread that initialises it, so every check is a stage of this one activate.
    app.run_with_args::<&str>(&[]);
    assert!(
        RAN_TAKE.load(Ordering::SeqCst),
        "the take-ink check never ran"
    );
    assert!(RAN_WAVE.load(Ordering::SeqCst), "the wave check never ran");
    assert!(
        RAN_LOG.load(Ordering::SeqCst),
        "the refusal-log check never ran"
    );
}

fn round(app: &adw::Application) {
    let lane_h = narrate_screen::BAND_LANE_PX as i32;
    let ruler = narrate_screen::BAND_RULER_PX as i32;

    // A wide take is shaded, and its seconds can be read.
    {
        scratch_root("ink-take");
        let mut state = base_state();
        // 20 s of the 45 s reference is ~222 px of a 500 px fit view: no zoom (a test cannot know the live px/s).
        state.takes = vec![(5.0, 25.0)];
        ui::narrate_band::clear_hand();
        let window = narrate_page(app, state);
        // The band has seconds only over a measured recording (§A.7). No wave is staged, so the lane prints its
        // grey (191,199,204) waiting sentence, which the r >= 200 filter below rejects.
        let tree = naivepost::ui::window::narrate_session_tree().expect("a session folder");
        write_wav(&tree.voice_ref_base_wav(), 16_000, 45 * 16_000);
        ui::refresh(&window);
        settle();
        let width = 500i32;
        // The box, word and cue column come from the plan `paint` built for this width, not derived by hand.
        let plan = ui::narrate_band::painted_plan_for_test(width as f64, lane_h as f64);
        let (left, w, drawn_label) = plan
            .takes
            .first()
            .map(|held| (held.0, held.1, held.2.clone()))
            .expect("the one take this state holds is in the paint plan");
        assert!(
            w >= 100.0,
            "at fit this take is wide enough for its word — if this fails, the span is too short, not the \
             ink: {w} px in a {width} px image"
        );
        assert_eq!(
            naivepost::narrate_band::label_in((5.0, 25.0)),
            "20.0s",
            "§1: labelled with its DURATION ALONE"
        );
        assert_eq!(drawn_label, "20.0s", "and the plan drew exactly that word");
        let (px, pw, ph) = {
            let (px, pw, ph, _, _) = ui::narrate_band::painted_pixels_for_test(width, lane_h)
                .expect("the lane painted whole");
            (px, pw, ph)
        };
        // Green-led over the whole lane height: where the wave fills a column, a one-row test would fail.
        let shaded = (((left as i32).max(0))..((left + w) as i32).min(pw)).any(|x| {
            ((ruler + 1)..lane_h).any(|y| {
                let (r, g, b) = rgb(&px, pw, x, y);
                g > r + 30 && g > b + 20
            })
        });
        assert!(
            shaded,
            "the take is SHADED across its own seconds ({left}..{} px)",
            left + w
        );
        // The word sits at `left + 3`; only its letters pass the near-white filter (the red ▶-start bar is r-led,
        // the waiting sentence grey at 191).
        let columns = (((left + 3.0) as i32).max(0))..(((left + 63.0).min((pw - 1) as f64)) as i32);
        let readable = (ruler + 3..ruler + 16)
            .flat_map(|y| columns.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let (r, g, b) = rgb(&px, pw, x, y);
                r >= 200 && g >= 200 && b >= 200 && b.abs_diff(r) <= 12
            })
            .count();
        assert!(
            readable >= 3,
            "the take's seconds are inked LIGHT ENOUGH TO READ on the wash: {readable} bright pixels in the \
             label strip of a {pw}×{ph} lane (take at {left}..{} px)",
            left + w
        );
        RAN_TAKE.store(true, Ordering::SeqCst);
        window.close();
        settle();
    }

    // The wave is drawn once its envelope is decoded.
    {
        scratch_root("ink-wave");
        let window = narrate_page(app, base_state());
        // Stage the decode marker and the wav so the configured ffmpeg never runs; `wave_build::ensure` folds.
        let tree = naivepost::ui::window::narrate_session_tree().expect("a session folder");
        let reference = tree.voice_ref_base_wav();
        // 16 kHz is the decode's own rate, so `wave_build::SAMPLES_PER_BUCKET` divides it exactly.
        write_wav(&reference, 16_000, 45 * 16_000);
        let lane = format!("voice:{}", naivepost::narrate_data::take_base(&reference));
        let decoded = tree.voice16k_wav(&lane);
        write_wav(&decoded, 16_000, 45 * 16_000);
        naivepost::wave_build::ensure(&tree, &lane, &reference, &mut |_| {})
            .expect("the wave cache is folded from the staged decode");
        ui::refresh(&window);
        settle();
        // A draw func never decodes (§03-shell §1): the first paint says the lane is still being read.
        let (first, fw, fh, _, _) =
            ui::narrate_band::painted_pixels_for_test(500, lane_h).expect("the band painted");
        assert!(
            !any_blue(&first, fw, fh, ruler + 1),
            "the paint that asks for the envelope draws no wave: it never decodes inside the draw func"
        );
        assert!(
            naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
            "the envelope's worker answered"
        );
        let (px, pw, ph, _, _) =
            ui::narrate_band::painted_pixels_for_test(500, lane_h).expect("the band painted");
        assert!(
            any_blue(&px, pw, ph, ruler + 1),
            "the decoded envelope is drawn as BLUE ink below the ruler, not as the waiting sentence"
        );
        let grey_rows = (ruler + 2..ruler + 14).any(|y| {
            (0..pw).any(|x| {
                let (r, g, b) = rgb(&px, pw, x, y);
                r.abs_diff(191) <= 6 && g.abs_diff(199) <= 6 && b.abs_diff(204) <= 6
            })
        });
        assert!(
            !grey_rows,
            "with a wave drawn, the lane prints no \"reading the recording…\" sentence"
        );
        RAN_WAVE.store(true, Ordering::SeqCst);
        window.close();
        settle();
    }

    // An undecoded lane says why somewhere a person can read.
    {
        scratch_root("ink-bare");
        let window = narrate_page(app, base_state());
        // §1 gives the lane one public sentence, so the reason is logged once the paint's worker answers.
        let (px, pw, ph, _, _) =
            ui::narrate_band::painted_pixels_for_test(500, lane_h).expect("the band painted");
        assert!(
            naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
            "the envelope's worker answered"
        );
        assert!(
            ui::window::window_logs()
                .iter()
                .any(|line| line.starts_with("take band: ")),
            "the refusal reaches the log with its reason: {:?}",
            ui::window::window_logs()
        );
        assert!(
            !any_blue(&px, pw, ph, ruler + 1),
            "an undecoded lane draws no wave — there is nothing to draw yet"
        );
        RAN_LOG.store(true, Ordering::SeqCst);
        window.close();
        settle();
    }
}
