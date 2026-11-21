//! §06 F3.1 S3/S4: a staying zoom has no glide, so its form greys Fade in as it greys Fade out, with the reason in
//! the tooltip. First rewrite: Fade in took any answer and the record kept 0.

use adw::prelude::*;
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::fx_zoom;
use naivepost::ui;

use crate::common::{self, cut_page_unpainted as cut_page, settle};

fn zoom(stay: bool) -> Fx {
    Fx {
        kind: "zoom".into(),
        t: 10.0,
        dur: 5.0,
        stay,
        trans: if stay { 0.0 } else { 1.0 },
        tout: if stay { 0.0 } else { 1.0 },
        hf: Some(0.5),
        ..Default::default()
    }
}

fn round(app: &adw::Application) {
    for stay in [true, false] {
        let cut_ = Cut {
            segs: vec![Seg {
                s: 0.0,
                e: 60.0,
                ..Default::default()
            }],
            fx: vec![zoom(stay)],
            ..Default::default()
        };
        let window = cut_page(app, &cut_);
        ui::open_effect_form(&window, &zoom(stay));
        settle();
        let entry = ui::cut_zoom_hand::zoom_entry("zoom-field-fade-in").expect("the Fade in box");
        assert_eq!(entry.is_sensitive(), !stay, "stay {stay}");
        if stay {
            assert_eq!(entry.tooltip_text().as_deref(), Some(fx_zoom::NO_GLIDE_IN));
        }
        window.close();
        settle();
    }
}

#[test]
fn f3_1_s4_a_staying_zoom_greys_its_fade_in() {
    common::pin_private_cwd();
    common::one_app_round(round);
}
