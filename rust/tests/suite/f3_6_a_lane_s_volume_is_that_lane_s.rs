//! §06 F3.6: a volume named for a lane is that lane's: the preview's footage does not duck under it, the lane
//! starts at the bed's volumes times its own, and a whole-bed volume inside a lane's seconds stays the bed's when
//! its form opens. First rewrite: every volume ducked the whole bed in the preview, and opening the form on a
//! whole-bed volume over a lane's seconds made its first answer lane-only.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;

use naivepost::cut::{Cut, Fx, Lane, Seg};
use naivepost::cut_hear;
use naivepost::ui;

use crate::common::{self, cut_page_unpainted as cut_page, settle};

static RAN: AtomicBool = AtomicBool::new(false);

fn volume(t: f64, gain: f64, lane: &str) -> Fx {
    Fx {
        kind: "volume".to_string(),
        t,
        dur: 10.0,
        gain,
        lane: lane.to_string(),
        ..Default::default()
    }
}

fn mic() -> Lane {
    Lane {
        name: "mic".to_string(),
        src: "project:audio/mic.wav".to_string(),
        at: 0.0,
        off: 0.0,
        dur: 60.0,
    }
}

#[test]
fn f3_6_a_lane_s_volume_ducks_that_lane_only() {
    let segs = vec![Seg {
        s: 0.0,
        e: 60.0,
        ..Default::default()
    }];
    let fx = vec![volume(10.0, 0.25, "mic")];
    let mix = cut_hear::mix_at(&segs, &[mic()], &fx, 15.0, 1.0);
    assert!(
        (mix.gain - 1.0).abs() < 1e-9,
        "the footage is not ducked: {}",
        mix.gain
    );
    let own = mix
        .lane_gains
        .iter()
        .find(|(name, _)| name == "mic")
        .map(|(_, gain)| *gain);
    assert!(
        own.is_some_and(|gain| (gain - 0.25).abs() < 0.05),
        "the mic is: {own:?}"
    );
    // A whole-bed volume is heard by the footage and the lane alike.
    let bed = vec![volume(10.0, 0.5, "")];
    let mix = cut_hear::mix_at(&segs, &[mic()], &bed, 15.0, 1.0);
    assert!(mix.gain < 0.9, "the bed is ducked: {}", mix.gain);
    assert!(mix
        .lane_gains
        .iter()
        .all(|(_, own)| (own - 1.0).abs() < 1e-9));
}

fn round(app: &adw::Application) {
    let cut_ = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 60.0,
            ..Default::default()
        }],
        lanes: vec![mic()],
        fx: vec![volume(10.0, 0.5, "")],
        ..Default::default()
    };
    let window = cut_page(app, &cut_);
    let placed = ui::window_preview::newest_review_cut().fx[0].clone();
    ui::open_effect_form(&window, &placed);
    settle();
    let form = ui::volume_form_open().expect("the volume's form is open");
    assert_eq!(
        form.lane, "",
        "a whole-bed volume stays the bed's inside the mic's seconds"
    );
    ui::land_volume_form(&window);
    settle();
    assert_eq!(
        ui::window_preview::newest_review_cut().fx[0].lane,
        "",
        "and its answer leaves it the bed's"
    );
    window.close();
}

#[test]
fn f3_6_a_whole_bed_volume_s_form_keeps_it_the_bed_s() {
    common::one_app_round(|app| {
        round(app);
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
