//! F3.9 S5: a caption lands at its clip's session second plus its offset. The pass was handed each clip's length
//! only and summed the lengths inside the batch for a start, so a caption for a clip at 37.2 s landed at about 1 s,
//! over other footage or none (2026-11-21; the speeds and decorations passes had the real starts all along).

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::cut_captions::Call;
use naivepost::ui;

use crate::common;

#[test]
fn f3_9_a_caption_lands_on_its_clip_s_session_second() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        let seg = |s: f64, e: f64| Seg {
            s,
            e,
            ..Default::default()
        };
        let cut = Cut {
            segs: vec![seg(37.2, 47.2), seg(60.0, 70.0)],
            ..Default::default()
        };
        let window = common::cut_page(app, &cut);
        // Captions are off unless the context asks (P.policy.captionsPass); this page asks for them.
        naivepost::ui::window_policy::write_policy_field(
            "captionsPass",
            "on",
            "this test",
            naivepost::project::Origin::User,
        );
        let said = ui::run_captions_pass_with_reply(
            &window,
            &[ui::CaptionBatch {
                clips: vec![(1, 10.0), (2, 10.0)],
                calls: vec![
                    Call {
                        clip: 1,
                        start: 1.0,
                        end: 3.0,
                        text: "on the first clip".into(),
                    },
                    Call {
                        clip: 2,
                        start: 2.0,
                        end: 4.0,
                        text: "on the second".into(),
                    },
                ],
            }],
        );
        assert_eq!(said, "2 caption(s) placed");
        let mut placed: Vec<(String, f64)> = ui::window_preview::newest_review_cut()
            .fx
            .iter()
            .filter(|fx| fx.kind == "text")
            .map(|fx| (fx.text.clone(), fx.t))
            .collect();
        placed.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(
            placed,
            [
                ("on the first clip".to_string(), 38.2),
                ("on the second".to_string(), 62.0)
            ],
            "each at its clip's session second plus its offset"
        );
        window.close();
    });
}
