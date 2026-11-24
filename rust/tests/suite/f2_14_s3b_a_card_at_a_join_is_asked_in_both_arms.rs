// F2.14 S3b "At most one breath at a join": "a join with an insert in it is left alone", asked of the cards of the
// cut the suggestion lands onto, in the words arm and the model's alike.
//
// The cards a suggestion lands with are the cut's own (S3), so the breath rule asks those. First rewrite: the words
// arm asked an empty list, so a card at a join never protected its breaths there, and the model's arm asked the
// cards its press had read, missing one placed while the model ran.
//
// The sounds are made here as `tests/suite/cut_breaths.rs` makes them: speech a 150 Hz voice, a breath noise near
// 3 kHz, 25 dB under it. One recording, the demo project's `lecture`: a sentence ending on an inhale, two seconds
// cut out, then an inhale and the next sentence.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::cut_breaths::SR;
use naivepost::shell::Page;
use naivepost::suggest::Applied;
use naivepost::ui;
use naivepost::ui::cut_suggest_land;

use crate::common::settle;
use crate::suite::_f2_14_press_fixture::Fixture;

static RAN: AtomicBool = AtomicBool::new(false);

struct Noise(u64);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

enum Part {
    Speech(f64),
    Breath(f64),
    Quiet(f64),
}

fn record(parts: &[Part]) -> Vec<i16> {
    let mut noise = Noise(7);
    let mut out: Vec<i16> = Vec::new();
    let mut last = 0.0f32;
    for part in parts {
        let (seconds, kind) = match part {
            Part::Speech(s) => (*s, 0),
            Part::Breath(s) => (*s, 1),
            Part::Quiet(s) => (*s, 2),
        };
        for n in 0..(seconds * SR as f64) as usize {
            let t = n as f32 / SR as f32;
            let w = noise.next();
            let v = match kind {
                0 => {
                    (1..=12)
                        .map(|h| {
                            (2.0 * std::f32::consts::PI * 150.0 * h as f32 * t).sin() / h as f32
                        })
                        .sum::<f32>()
                        * 0.12
                }
                1 => (w + 0.5 * last) * 0.012,
                _ => w * 0.0002,
            };
            last = w;
            out.push((v.clamp(-1.0, 1.0) * 32767.0) as i16);
        }
    }
    out
}

fn wav(samples: &[i16]) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(SR as u32).to_le_bytes());
    out.extend_from_slice(&(SR as u32 * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// Where the first clip of the landed cut ends.
fn first_end(cut: &Cut) -> f64 {
    cut.segs
        .iter()
        .find(|seg| seg.ins.is_empty())
        .map(|seg| seg.e)
        .expect("the cut keeps footage")
}

fn round(app: &adw::Application) {
    let f = Fixture::fresh("breath-at-a-card");
    // 0.3 quiet, 1.5 speech, 0.1 quiet, the inhale to 2.25; 2 s cut out; the inhale, 0.05 quiet, the next sentence.
    let samples = record(&[
        Part::Quiet(0.3),
        Part::Speech(1.5),
        Part::Quiet(0.1),
        Part::Breath(0.35),
        Part::Quiet(2.0),
        Part::Breath(0.35),
        Part::Quiet(0.05),
        Part::Speech(1.5),
        Part::Quiet(0.3),
    ]);
    let file = f.tree.voice16k_wav("lecture");
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the recording's folder");
    std::fs::write(&file, wav(&samples)).expect("write voice16k.wav");
    cut_suggest_land::point_session_at(Some(f.tree.clone()));
    let window = ui::build_window(app, &f.project, "Prepare");
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    settle();
    let join = 2.19;
    let spans = [(0.2, join), (4.31, 6.35)];
    let card = Seg {
        s: join,
        e: join,
        dur: 2.0,
        ins: "cards/title.svg".to_string(),
        ..Default::default()
    };
    let on_screen = |segs: Vec<Seg>| {
        let cut = Cut {
            segs,
            ..Default::default()
        };
        ui::seed_review_cut(&cut);
        ui::reopen_history_on(&cut);
    };
    // The rule is live on these sounds: with nothing at the join, the clip before ends where its breath begins.
    on_screen(Vec::new());
    let bare = cut_suggest_land::land_spans(&window, &spans);
    assert!(
        first_end(&bare) < join - 0.2,
        "two breaths at a bare join become one: {:?}",
        bare.segs
    );
    // The words arm, a card at the join on screen: both breaths stay.
    on_screen(vec![card.clone()]);
    let words = cut_suggest_land::land_spans(&window, &spans);
    assert_eq!(
        first_end(&words),
        join,
        "the words arm leaves a join with a card in it alone: {:?}",
        words.segs
    );
    // The model's arm, the card placed while the model ran (its press read none): both breaths stay.
    on_screen(vec![card]);
    let model = cut_suggest_land::land(
        &window,
        &Applied {
            segs: spans.to_vec(),
            ..Default::default()
        },
    );
    assert_eq!(
        first_end(&model),
        join,
        "the model's arm asks the cut it lands onto: {:?}",
        model.segs
    );
    cut_suggest_land::point_session_at(None);
    window.close();
}

#[test]
fn f2_14_s3b_a_card_at_a_join_is_asked_in_both_arms() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            round(app);
            RAN.store(true, Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    assert!(
        RAN.load(Ordering::SeqCst),
        "the round never ran inside activate"
    );
}
