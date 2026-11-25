//! §06-effects#4-render-how-each-effect-becomes-ffmpeg — the filter text and frame boxes of
//! [`naivepost::render_fx`], checked without running ffmpeg.

use naivepost::render_fx as render;

/// S6: a label is never drawn, so it cannot change a picture by accident.
#[test]
fn sec_06_effects_4_render_how_each_effect_becomes_ffmpeg_s6_a_label_renders_nothing() {
    assert!(!render::is_rendered("label"));
    for kind in ["zoom", "speed", "stop", "text", "svg", "volume"] {
        assert!(render::is_rendered(kind), "{kind} renders");
    }
    assert!(!render::is_rendered("marker"));
}

/// S7: with an aspect the resolution tier names the short side (1080p on 9:16 = 1080×1920), even sides.
#[test]
fn sec_06_effects_4_render_how_each_effect_becomes_ffmpeg_s7_the_frame_box_is_the_tier_on_the_short_side(
) {
    assert_eq!(render::frame_box("", 1920, 1080), (1920, 1080));
    assert_eq!(render::frame_box("source", 1280, 720), (1280, 720));

    assert_eq!(render::frame_box("9:16", 1920, 1080), (1080, 1920));
    assert_eq!(render::frame_box("16:9", 1920, 1080), (1920, 1080));
    assert_eq!(render::frame_box("1:1", 1920, 1080), (1080, 1080));
    assert_eq!(render::frame_box("4:5", 1920, 1080), (1080, 1350));

    // Even sides whatever the ratio: every encoder offered is 4:2:0.
    for aspect in ["9:16", "16:9", "1:1", "4:5", "3:4"] {
        let (w, h) = render::frame_box(aspect, 1920, 1080);
        assert_eq!((w % 2, h % 2), (0, 0), "{aspect} came out {w}x{h}");
    }
    assert_eq!(render::frame_box("3:4", 1920, 1080), (1080, 1440));

    assert_eq!(render::frame_box("wide", 1280, 720), (1280, 720));
    assert_eq!(render::frame_box("9:", 1280, 720), (1280, 720));
    assert_eq!(render::TIER_SHORT_SIDE, 1080);
}
