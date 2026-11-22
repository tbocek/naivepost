//! §06 §9 Zoom, over inserts: none. A zoom framed on a camera is not drawn over an insert laid over that camera's
//! footage, whose picture is its file. First rewrite: only a spliced card was left alone.

use naivepost::cut::{Fx, Seg};
use naivepost::effect_overlap::acts_on_scene;

#[test]
fn f3_1_a_zoom_never_lands_on_a_laid_over_insert() {
    let zoom = Fx {
        kind: "zoom".into(),
        t: 0.0,
        dur: 60.0,
        cam: 0,
        hf: Some(0.5),
        ..Default::default()
    };
    let footage = Seg {
        s: 0.0,
        e: 30.0,
        cam: 0,
        ..Default::default()
    };
    let laid_over = Seg {
        s: 30.0,
        e: 60.0,
        cam: 0,
        ins: "project:assets/sting.mp4".into(),
        ..Default::default()
    };
    assert!(
        acts_on_scene(&zoom, &footage),
        "the camera's own footage zooms"
    );
    assert!(
        !acts_on_scene(&zoom, &laid_over),
        "the insert laid over it does not"
    );
    let volume = Fx {
        kind: "volume".into(),
        t: 0.0,
        dur: 60.0,
        gain: 0.5,
        ..Default::default()
    };
    assert!(
        acts_on_scene(&volume, &laid_over),
        "a volume still rides over it"
    );
}
