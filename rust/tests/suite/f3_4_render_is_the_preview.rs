// F3.4 S4, the render half of `same function for preview and render`: `render_fx::title_svg`'s sheet takes its size,
// lines, baselines and edge from the `fx_text` doors the preview reads. The last check places a caption through the
// real widgets and renders that record.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;

use adw::prelude::*;
use naivepost::cut::{Cut, EffectKind, Fx, Seg};
use naivepost::fx_text;
use naivepost::produce_render::Clip;
use naivepost::render_fx;
use naivepost::timeline::Recording;
use naivepost::ui;

use crate::common;
use common::{release_last_window, settle};

/// The output frame, as `sec_06_effects_4_render.rs` builds its clips.
const FRAME: (i32, i32) = (1920, 1080);

/// Too long for one line in the lower third.
const WORDS: &str = "Ethereum in one lecture, covering gas, wallets and Layer 2 rollups";

/// Enough words to wrap in the narrow box too.
const MANY_WORDS: &str =
    "Ethereum in one lecture, covering gas, wallets, seed phrases, rollups, bridges, \
                          audits and why mainnet still matters to anyone who sends money";

/// Where the caption the widgets place stands, inside [`tape_cut`]'s one scene and filmed by [`declare_tape`]'s take.
const LINE: f64 = 20.0;

static RAN_WIRE: AtomicBool = AtomicBool::new(false);
static STOP_REASON: LazyLock<std::sync::Arc<std::sync::Mutex<Option<String>>>> =
    LazyLock::new(|| std::sync::Arc::new(std::sync::Mutex::new(None)));

macro_rules! step {
    ($which:expr, $body:expr) => {{
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| $body)).is_err() {
            *STOP_REASON.lock().unwrap() = Some(format!("{which} panicked", which = $which));
            return;
        }
    }};
}

fn stopped_early() -> Option<String> {
    STOP_REASON.lock().unwrap().clone()
}

/// Read back off the document, never recomputed from the builder.
fn attr(svg: &str, name: &str) -> String {
    let key = format!("{name}=\"");
    let from = svg
        .find(&key)
        .unwrap_or_else(|| panic!("no {name:?} in the sheet: {svg}"));
    let rest = &svg[from + key.len()..];
    rest.split('"').next().unwrap_or_default().to_string()
}

fn text_lines(svg: &str) -> Vec<(String, f64)> {
    svg.split("<text ")
        .skip(1)
        .map(|chunk| {
            let y = attr(chunk, "y")
                .parse::<f64>()
                .expect("a baseline is a number");
            let body = chunk.split('>').nth(1).expect("a text element has content");
            (body.split('<').next().unwrap_or_default().to_string(), y)
        })
        .collect()
}

fn caption(words: &str, box_: Option<(f64, f64, f64, f64)>) -> Fx {
    let mut effect = Fx {
        kind: "text".into(),
        t: 10.0,
        dur: 4.0,
        trans: 0.3,
        tout: 0.3,
        text: words.to_string(),
        ..Default::default()
    };
    if let Some((cx, cy, wf, hf)) = box_ {
        effect.cx = Some(cx);
        effect.cy = Some(cy);
        effect.wf = Some(wf);
        effect.hf = Some(hf);
    }
    effect
}

/// S4: the sheet's size, line count and every baseline are `fx_text`'s answers for the box.
fn f3_4_s4_the_render_sheet_uses_the_shared_fitter() {
    // The lower third of an HD frame, spelled the way the render spells it: through its own box door.
    let (bw, bh) = {
        let (_x, _y, w, h) = naivepost::produce_fx_chain::box_px(&caption(WORDS, None), FRAME);
        (w, h)
    };
    let (size, lines) = fx_text::fit(WORDS, bw as f64, bh as f64);
    assert!(
        lines.len() >= 2,
        "these words must wrap here or the check proves nothing: {lines:?}"
    );
    let svg = render_fx::title_svg(WORDS, bw, bh);
    assert_eq!(
        attr(&svg, "font-size"),
        format!("{size:.3}"),
        "the fitted size, asked of the shared fitter"
    );
    let drawn = text_lines(&svg);
    assert_eq!(
        drawn.len(),
        lines.len(),
        "one <text> per fitted line: {drawn:?} vs {lines:?}"
    );
    let want = fx_text::baselines(0.0, bh as f64, size, lines.len());
    for (index, (_, y)) in drawn.iter().enumerate() {
        assert!(
            (y - want[index]).abs() < 0.001,
            "line {index} sits at {y}, not the shared baseline {}",
            want[index]
        );
    }
    // And the preview agrees on the break: same words, same box fractions, same number of lines.
    let (_, _, preview_lines) =
        crate::common::caption_layout(&caption(WORDS, None), (FRAME.0 as f64, FRAME.1 as f64));
    assert_eq!(
        preview_lines.len(),
        drawn.len(),
        "the preview breaks the words differently: {preview_lines:?}"
    );
}

/// S4: the stroke is the shared constant scaled to the type, the face the preview's, and user words are escaped.
fn f3_4_s4_the_render_edge_scales_with_the_type() {
    let big = (1536i32, 173i32); // about the lower third of an HD frame
    let (big_size, big_lines) = fx_text::fit(MANY_WORDS, big.0 as f64, big.1 as f64);
    assert!(
        big_lines.len() >= 3,
        "the wide box must hold a wrapped case: {big_lines:?}"
    );
    let sheet = render_fx::title_svg(MANY_WORDS, big.0, big.1);
    assert_eq!(
        attr(&sheet, "stroke-width"),
        format!("{:.3}", fx_text::render_stroke_width(big_size))
    );
    assert_ne!(attr(&sheet, "stroke-width"), "12", "the fixed halo is gone");

    // A hopeless box lands on the 7 pt floor, and its edge shrinks with it.
    let tiny = (60i32, 24i32);
    let (small_size, small_lines) = fx_text::fit(MANY_WORDS, tiny.0 as f64, tiny.1 as f64);
    assert_eq!(
        small_size,
        fx_text::MIN_POINTS,
        "a small box takes the floor"
    );
    assert!(
        small_lines.len() >= 3,
        "and it still breaks the words: {} lines",
        small_lines.len()
    );
    let thin = render_fx::title_svg(MANY_WORDS, tiny.0, tiny.1);
    assert_eq!(
        attr(&thin, "stroke-width"),
        format!("{:.3}", fx_text::render_stroke_width(small_size))
    );
    assert!(
        attr(&thin, "stroke-width").parse::<f64>().unwrap() < 4.0,
        "and it is far under the old 12"
    );

    assert!(sheet.contains("font-family=\"sans-serif\""), "{sheet}");
    assert!(
        sheet.contains("font-weight=\"bold\""),
        "§S4 says bold sans: {sheet}"
    );
    assert!(
        sheet.contains("stroke-linejoin=\"round\""),
        "round-joined: {sheet}"
    );
    // §4's paint order: outline written before fill, or the letters eat their own edge on a bright picture.
    assert!(
        sheet.find("stroke=\"black\"").expect("the outline")
            < sheet.find("fill=\"white\"").expect("the letters"),
        "{sheet}"
    );
    assert!(
        !sheet.contains("<rect"),
        "transparent, no background plate: {sheet}"
    );

    let quoted = render_fx::title_svg("gas & <rollups>", 1536, 173);
    assert!(quoted.contains("gas &amp; &lt;rollups&gt;"), "{quoted}");
    let bare = quoted.split("<text").nth(1).expect("one line");
    assert!(!bare.contains(" & "), "a bare ampersand survived: {quoted}");
}

/// Empty words still get a transparent sheet: ffmpeg's looped input must have a file to open.
fn f3_4_s4_no_words_is_a_blank_sheet_not_a_missing_one() {
    let sheet = render_fx::title_svg("   ", 1536, 173);
    assert!(sheet.starts_with("<svg"), "{sheet}");
    assert!(sheet.contains("width=\"1536\" height=\"173\""), "{sheet}");
    assert!(
        !sheet.contains("<text"),
        "nothing to say, nothing drawn: {sheet}"
    );
}

fn tape_cut() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 300.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Declare the take as the page does, or §F2.1's "nothing was filmed" stops the transport and the placement.
fn declare_tape() {
    ui::set_session_recordings(&[Recording {
        base: "session-tape".to_string(),
        start: 0.0,
        end: 300.0,
    }]);
}

/// Place a caption as a person does: arm ❝ Text, press with zero travel, type, wait out the form's pause.
fn place_caption(window: &adw::ApplicationWindow, words: &str) -> Fx {
    ui::note_place(true);
    ui::set_line_position(window, naivepost::cut_line::LinePos { t: LINE });
    ui::set_playhead(window, LINE);
    let armed = ui::press_effect_item(window, EffectKind::Text);
    assert!(ui::text_armed(), "❝ Text did not arm -- {armed}");
    let landed = ui::text_drag_ended(window, (40.0, 40.0), (40.0, 40.0));
    assert!(
        ui::text_form_open().is_some(),
        "landing the box drew no form -- {landed}"
    );
    settle();
    ui::text_type_words(window, words);
    common::wait_until("the typed words landed in the cut", || {
        ui::window_preview::newest_review_cut()
            .fx
            .iter()
            .any(|fx| fx.kind == "text" && fx.text == words)
    });
    let cut_ = ui::window_preview::newest_review_cut();
    let placed = cut_
        .fx
        .iter()
        .rev()
        .find(|fx| fx.kind == "text")
        .cloned()
        .unwrap_or_else(|| panic!("the typed words put no caption on the cut"));
    assert_eq!(placed.text, words, "the form stored different words");
    placed
}

/// S4 through the user's path: the preview fits against the panel and the render against the output frame, so each
/// side's `fx_text` size over its own box is compared, and the line count both agree on.
fn f3_4_s4_a_caption_placed_by_the_widgets_renders_fitted(app: &adw::Application) {
    let window = common::cut_page(app, &tape_cut());
    declare_tape();
    let placed = place_caption(&window, WORDS);
    assert!(
        (placed.wf, placed.hf) == (Some(fx_text::LOWER_THIRD.wf), Some(fx_text::LOWER_THIRD.hf)),
        "a click stores the lower third's own box: {:?} x {:?}",
        placed.wf,
        placed.hf
    );

    // Render it: the same door a run walks, writing its title sheet into its own scratch folder.
    let scratch = common::temp_root("f34-render-sheet");
    let clip = Clip {
        no: 1,
        seg_s: placed.t - 1.0,
        on_screen: 10.0,
        rate: 1.0,
        frame: FRAME,
        src: FRAME,
        on_recording: true,
        scratch: scratch.clone(),
        fx: vec![placed.clone()],
        ..Default::default()
    };
    let built = naivepost::produce_fx_chain::for_clip(&clip, &clip.fx, clip.src, &scratch);
    let (_path, sheet) = built
        .title_files
        .first()
        .expect("the caption's sheet was written for ffmpeg");
    std::fs::write(scratch.join("title.svg"), sheet)
        .expect("and it goes to disk before ffmpeg is asked for it");
    let read_back =
        std::fs::read_to_string(scratch.join("title.svg")).expect("and is really there");

    // The box the render measured, through its own door: `fx_text::fit` over it is the layout both halves ask.
    let (bw, bh) = {
        let (_x, _y, w, h) = naivepost::produce_fx_chain::box_px(&placed, FRAME);
        (w, h)
    };
    let (size, lines) = fx_text::fit(&placed.text, bw as f64, bh as f64);
    assert!(
        lines.len() >= 2,
        "the placed caption does not even wrap in the render's box: {lines:?}"
    );
    assert_eq!(
        attr(&read_back, "font-size"),
        format!("{size:.3}"),
        "the render asks the shared fitter"
    );
    assert_eq!(
        text_lines(&read_back).len(),
        lines.len(),
        "and prints every line it returns"
    );
    assert_eq!(
        attr(&read_back, "stroke-width"),
        format!("{:.3}", fx_text::render_stroke_width(size))
    );

    let fit_panel = ui::cut_preview_frame::fit_size_of(
        naivepost::ui::window::PREVIEW_PANEL_W,
        naivepost::ui::window::PREVIEW_PANEL_H,
    );
    let (_, preview_size, preview_lines) = crate::common::caption_layout(&placed, fit_panel);
    assert!(
        preview_size > 0.0 && !preview_lines.is_empty(),
        "the preview painted nothing"
    );
    assert_eq!(
        preview_lines.len(),
        lines.len(),
        "the two halves break the words differently: {preview_lines:?} vs {lines:?}"
    );
    RAN_WIRE.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn round(app: &adw::Application) {
    step!(
        "f3_4_s4_a_caption_placed_by_the_widgets_renders_fitted",
        f3_4_s4_a_caption_placed_by_the_widgets_renders_fitted(app)
    );
    release_last_window();
}

#[test]
fn f3_4_s4_the_render_lays_words_as_the_preview_does() {
    let root = std::env::temp_dir().join(format!("np-f34-render-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    f3_4_s4_the_render_sheet_uses_the_shared_fitter();
    f3_4_s4_the_render_edge_scales_with_the_type();
    f3_4_s4_no_words_is_a_blank_sheet_not_a_missing_one();
    common::one_app_round(round);

    assert_eq!(stopped_early(), None, "the activation stopped early");
    assert!(RAN_WIRE.load(Ordering::SeqCst), "the wire check never ran");
}
