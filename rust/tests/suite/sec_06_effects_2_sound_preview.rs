// §06-effects §2: the preview obeys a speed's sound answer ("the two 1× sound answers cannot be previewed; mute
// mutes the preview", inventory/effects.md §A.3), through `cut_hear::mix_at` and the paused and playing doors.

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::ui;
use naivepost::{cut_hear, cut_play_leg, fx_record, fx_volume};

use crate::common;
use crate::common::settle;

/// One speed effect, at `t` for `dur` seconds, carrying `snd` as its sound answer.
fn speed(t: f64, dur: f64, rate: f64, snd: &str) -> Fx {
    Fx {
        kind: "speed".into(),
        t,
        dur,
        rate,
        snd: snd.into(),
        ..Default::default()
    }
}

/// The footage the line runs over: one scene covering 0..20, heard, so a silence can only come from an effect.
fn footage() -> Vec<Seg> {
    vec![Seg {
        s: 0.0,
        e: 20.0,
        ..Default::default()
    }]
}

/// §A.3 "The earliest covering effect's answer wins": of two speeds over one second the first listed decides.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s8_the_first_covering_speed_answers_for_silence() {
    let earlier = speed(9.0, 8.0, 2.0, "");
    let later = speed(11.0, 2.0, 2.0, "mute");
    let both = [earlier.clone(), later.clone()];
    assert!(
        !cut_hear::mix_at(&footage(), &both, 12.0, 1.0).bed_silenced,
        "the earliest covering answer is the empty one, so the bed stays audible"
    );
    let swapped = [later.clone(), earlier.clone()];
    assert!(
        cut_hear::mix_at(&footage(), &swapped, 12.0, 1.0).bed_silenced,
        "listed first, the silent answer is the one that decides"
    );
    for order in [&both, &swapped] {
        assert!(
            cut_hear::mix_at(&footage(), order, 12.5, 1.0).bed_silenced
                == cut_hear::bed_silenced_under(order, 12.5),
            "the mix and the rule agree at 12.5 s whatever the order"
        );
    }
    // A stop needs no special case: §1 migrated a legacy silence to `snd: "mute"`.
    let stop = speed(10.0, 2.0, 0.0, "mute");
    assert!(fx_record::is_stop(&stop), "rate 0 is a stop");
    assert!(
        cut_hear::bed_silenced_under(std::slice::from_ref(&stop), 11.0),
        "and a silent stop silences"
    );
    let loud_stop = speed(10.0, 2.0, 0.0, "");
    assert!(
        !cut_hear::bed_silenced_under(std::slice::from_ref(&loud_stop), 11.0),
        "a stop that kept its sound is not silence"
    );
}

/// §2's dashed debt tail on the real lane bar: the scene-end record wears it, its effect-end neighbour does not.
fn the_scene_end_sound_wears_the_tail_and_its_neighbour_does_not(app: &adw::Application) {
    let scene_snd = speed(10.0, 5.0, 1.0, "scene");
    let own_snd = speed(20.0, 5.0, 1.0, "own");
    let mut seeded = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 60.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    seeded.fx.push(scene_snd);
    seeded.fx.push(own_snd);
    let window = common::cut_page(app, &seeded);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 12.0 });
    ui::refresh_effects_lane(&window);
    settle();
    let tails = ui::cut_debt_tail::on_band();
    println!("TAILS on the band: {tails:?}");
    assert!(
        tails.contains(&0),
        "the `scene` bar carries the dashed debt tail (§2: only the scene's end leaves a gap to point at)"
    );
    assert!(
        !tails.contains(&1),
        "the `own` bar next to it never does: its sound closes on the record's last frame"
    );
    window.close();
    settle();
    RAN_TAIL.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s8_only_the_scene_end_sound_wears_the_tail() {
    run_once();
    assert_eq!(stopped_early(), None, "the activation stopped early");
    assert!(
        RAN_TAIL.load(std::sync::atomic::Ordering::SeqCst),
        "the tail check never finished"
    );
}

/// §2 "mute mutes the preview" + §A.6 "Preview gain applies even paused": the paused door answers silence too.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s8_a_parked_line_in_a_silent_stretch_is_silent() {
    let muted = speed(10.0, 4.0, 2.0, "mute");
    assert_eq!(
        fx_volume::heard_while_paused(std::slice::from_ref(&muted), 11.0),
        0.0,
        "paused mid-silence"
    );
    assert!(
        fx_volume::heard_while_paused(std::slice::from_ref(&muted), 9.0) > 0.0,
        "paused outside it"
    );
    let loud = Fx {
        kind: "volume".into(),
        t: 12.0,
        dur: 4.0,
        gain: 2.0,
        ..Default::default()
    };
    assert_eq!(
        fx_volume::heard_while_paused(std::slice::from_ref(&loud), 14.0),
        cut_hear::gain_under(std::slice::from_ref(&loud), 14.0),
        "a raised passage is still heard raised"
    );
    // A silent speed outranks the volume over the seconds they share: the bed is the bed.
    assert_eq!(
        fx_volume::heard_while_paused(&[loud0(), muted], 13.0),
        0.0,
        "silence over a boost"
    );
}

/// A volume effect raised to ×2 over 12..16.
fn loud0() -> Fx {
    Fx {
        kind: "volume".into(),
        t: 12.0,
        dur: 4.0,
        gain: 2.0,
        ..Default::default()
    }
}

/// Set by the wired check at its last line; shared across threads, since GTK runs `connect_activate` on its own.
static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_TAIL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_SCENE_CLICK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_MUTE_CLICK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Why the activation stopped, if it did: a panic inside GTK's activate does not unwind.
static STOP_REASON: std::sync::LazyLock<std::sync::Arc<std::sync::Mutex<Option<String>>>> =
    std::sync::LazyLock::new(|| std::sync::Arc::new(std::sync::Mutex::new(None)));

/// The wording §9 fixes, read from its single source rather than paraphrased here.
fn render_only_sentence() -> &'static str {
    naivepost::effect_overlap::says_render_only("scene").expect("`scene` earns the sentence")
}

/// What `apply_mix`'s door hands the log for a sound answer, through the seam the tick calls it by.
fn notice_for(snd: &str) -> Option<String> {
    let said = std::cell::RefCell::new(Vec::<String>::new());
    ui::preview_sound::report_sound_clock_change(
        false,
        !naivepost::fx_lane::previewable_sound(snd),
        snd,
        &|line| said.borrow_mut().push(line.to_string()),
    );
    said.into_inner().into_iter().next()
}

/// §2 / §9 ("sound at 1× in the render only"): a two-clock speed is said about from `ui::apply_mix` once on entry.
fn a_two_clock_speed_says_so_in_the_preview(app: &adw::Application) {
    let window = common::cut_page(app, &Cut::default());
    let scene_speed = speed(10.0, 4.0, 2.0, "scene");
    let asked = cut_hear::mix_at(&footage(), std::slice::from_ref(&scene_speed), 11.0, 1.0);
    assert!(
        asked.sound_needs_two_clocks,
        "a `scene` speed needs a clock the preview does not have"
    );
    println!("PREVIEW NOTICE: {}", render_only_sentence());
    assert_eq!(notice_for("scene").as_deref(), Some(render_only_sentence()));
    assert_eq!(
        notice_for("own").as_deref(),
        naivepost::effect_overlap::says_render_only("own")
    );
    for snd in ["", "pitch", "mute"] {
        assert_eq!(notice_for(snd), None, "`{snd}` owes no sentence");
    }
    // Before it (9 s) nothing is owed; three ticks inside it say one sentence, not three.
    ui::apply_mix(&footage(), &[], 9.0);
    assert!(
        !ui::preview_sound::sound_clock_noticed(),
        "9 s is an ordinary stretch"
    );
    for _ in 0..3 {
        let mix = ui::apply_mix(&footage(), std::slice::from_ref(&scene_speed), 11.0);
        assert!(
            mix.sound_needs_two_clocks,
            "the tick's own answer carries the question"
        );
    }
    assert!(
        ui::preview_sound::sound_clock_noticed(),
        "the door remembers it has already said this — a 100 ms tick would otherwise print it ten times a second"
    );
    // Walking out and back in earns it again: a per-entry notice, not a once-per-process one.
    ui::apply_mix(&footage(), &[], 16.0);
    assert!(
        !ui::preview_sound::sound_clock_noticed(),
        "leaving the stretch clears the remembered notice"
    );
    ui::apply_mix(&footage(), std::slice::from_ref(&scene_speed), 11.0);
    assert!(
        ui::preview_sound::sound_clock_noticed(),
        "re-entering says it again"
    );
    // The answers the preview can copy leave that state alone.
    for snd in ["", "pitch", "mute"] {
        let effect = speed(10.0, 4.0, 2.0, snd);
        let mix = ui::apply_mix(&footage(), std::slice::from_ref(&effect), 11.0);
        assert!(
            !mix.sound_needs_two_clocks,
            "`{snd}` previews as the render does"
        );
        assert!(
            !ui::preview_sound::sound_clock_noticed(),
            "`{snd}` says nothing about the clock"
        );
    }
    window.close();
    settle();
    RAN.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Mark a stretch on the selection ground, as a drag leaves it, so the Speed form has seconds to work on.
fn mark_band(window: &adw::ApplicationWindow, from: f64, to: f64) {
    let band = ui::draw_selection(
        window,
        naivepost::cut_select::Surface::SelectionBand,
        None,
        from,
        to,
    );
    assert!(band.is_some(), "the band was drawn");
    settle();
}

/// Choose a dropdown row the way a popover pick arrives: `set_selected` emits `notify::selected`.
fn choose(window: &adw::ApplicationWindow, name: &str, index: usize) {
    common::widget(window, name)
        .downcast::<gtk::DropDown>()
        .unwrap_or_else(|_| panic!("`{name}` is a DropDown"))
        .set_selected(index as u32);
    settle();
}

/// Open the Speed form over `from..to` by clicking ✚ Effect → Speed, pick `sound_row` (`cut_speed::SOUND_CHOICES`),
/// set the length, and land the form's answer (F3.8 S5).
fn place_speed_by_click(
    app: &adw::Application,
    from: f64,
    to: f64,
    sound_row: usize,
    length: &str,
) -> adw::ApplicationWindow {
    let window = common::cut_page(app, &Cut::default());
    mark_band(&window, from, to);
    common::click(&window, "effect-item-speed");
    settle();
    choose(&window, "speed-field-sound", sound_row);
    common::entry(&window, "speed-field-length").set_text(length);
    let _ = ui::land_speed_form(&window);
    settle();
    window
}

/// The one speed record a placed cut carries, or a message naming what it holds instead.
fn only_speed(cut: &Cut) -> &naivepost::cut::Fx {
    let speeds: Vec<&naivepost::cut::Fx> = cut
        .fx
        .iter()
        .filter(|effect| effect.kind == "speed")
        .collect();
    assert_eq!(
        speeds.len(),
        1,
        "the form was to place exactly one speed: {:?}",
        cut.fx
            .iter()
            .map(|f| (&f.kind, f.t, f.dur))
            .collect::<Vec<_>>()
    );
    speeds[0]
}

/// §2 "the two 1× sound answers cannot be previewed", reached by clicking ✚ Effect ▾ → Speed, then the mix door.
fn placed_scene_sound_speed_is_said_about_in_the_preview(app: &adw::Application) {
    // A 4 s band at 30..34, "1× to the scene's end" (row 3).
    let window = place_speed_by_click(app, 30.0, 34.0, 3, "4");
    let cut = ui::window_preview::newest_review_cut();
    let placed = only_speed(&cut);
    assert_eq!(
        placed.snd, "scene",
        "the row the click chose stored the scene-end answer"
    );
    let inside = placed.t + placed.dur / 2.0;
    let mix = ui::apply_mix(&cut.segs, &cut.fx, inside);
    assert!(
        mix.sound_needs_two_clocks,
        "a placed `scene` speed is one the preview cannot copy (§2)"
    );
    assert!(
        ui::preview_sound::sound_clock_noticed(),
        "entering the stretch said §9's sentence once: {}",
        render_only_sentence()
    );
    for _ in 0..3 {
        ui::apply_mix(&cut.segs, &cut.fx, inside);
    }
    let lines = std::cell::RefCell::new(Vec::new());
    ui::preview_sound::report_sound_clock_change(true, true, "scene", &|line| {
        lines.borrow_mut().push(line.to_string())
    });
    assert!(
        lines.borrow().is_empty(),
        "already noticed, so a further tick adds no line: {:?}",
        lines.borrow()
    );
    println!(
        "CLICK PLACED snd={} at {:.1} for {:.1}s -> {}",
        placed.snd,
        placed.t,
        placed.dur,
        render_only_sentence()
    );
    window.close();
    settle();
}

/// §2 "mute mutes the preview" + §9 "silence the whole bed" through the click path: playing and paused alike.
fn placed_silent_speed_silences_the_preview_bed(app: &adw::Application) {
    let window = place_speed_by_click(app, 30.0, 34.0, 4, "4");
    let cut = ui::window_preview::newest_review_cut();
    let placed = only_speed(&cut);
    assert_eq!(
        placed.snd, "mute",
        "the Silent row stores the mute answer (§1's migration spelling)"
    );
    let inside = placed.t + placed.dur / 2.0;
    let mix = ui::apply_mix(&cut.segs, &cut.fx, inside);
    assert!(
        mix.bed_silenced,
        "the mix says the bed is silenced under this speed"
    );
    assert_eq!(
        mix.gain, 0.0,
        "every pipeline is asked for nothing — footage AND lane together"
    );
    assert_eq!(
        ui::paused_preview_gain(inside),
        0.0,
        "and a line PARKED inside the silent stretch is silent too (§A.6)"
    );
    let outside = ui::apply_mix(&cut.segs, &cut.fx, placed.t - 2.0);
    assert!(
        !outside.bed_silenced && outside.gain > 0.0,
        "nothing covers the second before it: gain {}",
        outside.gain
    );
    window.close();
    settle();
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s5_a_placed_scene_sound_speed_is_said_about_in_the_preview(
) {
    run_once();
    assert_eq!(stopped_early(), None, "the activation stopped early");
    assert!(
        RAN_SCENE_CLICK.load(std::sync::atomic::Ordering::SeqCst),
        "the clicked scene-sound check never finished"
    );
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s5_a_silent_speed_silences_the_preview_bed() {
    run_once();
    assert_eq!(stopped_early(), None, "the activation stopped early");
    assert!(
        RAN_MUTE_CLICK.load(std::sync::atomic::Ordering::SeqCst),
        "the clicked silent-speed check never finished"
    );
}

/// One activation per binary (`g_application_run` refuses a second claimant); each entry test asserts on it.
fn run_once() {
    let root = std::env::temp_dir().join(format!("np-sec06-sound-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(move |app| {
            // A panic inside `connect_activate` does not unwind, so it is caught and named here.
            if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                a_two_clock_speed_says_so_in_the_preview(app)
            })) {
                *STOP_REASON.lock().unwrap() = Some(format_check_panic(&e));
            }
            if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                the_scene_end_sound_wears_the_tail_and_its_neighbour_does_not(app)
            })) {
                let reason = format_check_panic(&e);
                STOP_REASON.lock().unwrap().get_or_insert(reason);
            }
            for (check, done) in [
                (
                    &placed_scene_sound_speed_is_said_about_in_the_preview
                        as &dyn Fn(&adw::Application),
                    &RAN_SCENE_CLICK,
                ),
                (
                    &placed_silent_speed_silences_the_preview_bed as &dyn Fn(&adw::Application),
                    &RAN_MUTE_CLICK,
                ),
            ] {
                if let Err(e) =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(app)))
                {
                    let reason = format_check_panic(&e);
                    STOP_REASON.lock().unwrap().get_or_insert(reason);
                } else {
                    done.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
            app.quit();
        });
        app.run_with_args::<&str>(&[]);
    });
}

/// The `catch_unwind` payload as one line, also written to a file: libtest swallows the panic hook's message.
fn format_check_panic(payload: &(dyn std::any::Any + Send)) -> String {
    let text = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_else(|| "a panic with no message".to_string());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(std::env::temp_dir().join("np-sec06-sound-panic.log"))
    {
        use std::io::Write;
        let _ = writeln!(f, "{text}");
    }
    format!("the wired check panicked: {text}")
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s8_a_speed_that_needs_two_clocks_says_so_in_the_preview(
) {
    run_once();
    assert_eq!(stopped_early(), None, "the activation stopped early");
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the wired check never finished"
    );
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s8_the_answers_the_preview_can_copy_say_nothing() {
    run_once();
    assert_eq!(stopped_early(), None, "the activation stopped early");
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the wired check never finished"
    );
}

fn stopped_early() -> Option<String> {
    STOP_REASON.lock().unwrap().clone()
}

/// §2: the playing leg routes the same silence; a mute only the paused door honoured would un-mute on ▶.
#[test]
fn sec_06_effects_2_the_lane_and_the_preview_s8_the_playing_leg_routes_the_same_silence() {
    let cut = naivepost::cut::Cut {
        segs: footage(),
        fx: vec![speed(10.0, 4.0, 1.5, "mute")],
        ..Default::default()
    };
    assert_eq!(
        cut_play_leg::route(&cut, 11.0, 1.0).gain,
        0.0,
        "routing a silent stretch asks for nothing"
    );
    assert!(
        cut_play_leg::route(&cut, 9.0, 1.0).gain > 0.0,
        "and everything else runs at the slider"
    );
    // Silence is a gain question, never a rate one: the speed's flat rate still travels.
    assert_eq!(
        cut_play_leg::route(&cut, 11.0, 1.0).rate,
        1.5,
        "the picture keeps the speed's clock under the silence"
    );
}
