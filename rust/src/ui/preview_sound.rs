//! §05-cut#8 bullet 2 — one log line per change of the footage's own mute, and the stream volume reset at build.

use crate::cut_hear;
use crate::preview;

thread_local! {
    /// Whether this process already put the stream volume back to full (`reset_stream_volume` is the rule).
    static STREAM_RESET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// One line per change of the footage's own mute, or nothing when nothing changed.
pub fn report_mute_change(
    heard_before: bool,
    heard_now: bool,
    card_held: bool,
    log: &dyn Fn(&str),
) {
    let reason = if card_held {
        preview::MuteReason::OverPicture
    } else {
        preview::MuteReason::NotHeard
    };
    if let Some(line) = preview::sound_change(heard_before, heard_now, reason) {
        log(&line);
    }
}

/// Once per process, through the element this app owns.
pub fn reset_stream_volume_once() {
    if !preview::volume_is_app_owned() {
        return;
    }
    let owed = STREAM_RESET.with(|done| preview::reset_stream_volume(done.get()));
    let Some(gain) = owed else { return };
    debug_assert_eq!(gain, RESET_TO, "the reset writes the level it was told to");
    STREAM_RESET.with(|done| done.set(true));
    crate::ui::cut_cut_play::hand_gain(gain, crate::ui::line_position().t);
}

pub fn stream_gain_for_test() -> Option<f64> {
    crate::ui::window::preview_player().volume
}

/// The full level §8 requires, read from one place so the reset and `preview::reset_stream_volume` agree.
pub const RESET_TO: f64 = preview::STREAM_VOLUME;

/// The `heard_before` half of [`report_mute_change`].
pub fn heard_before() -> bool {
    crate::ui::window::live_player()
        .map(|player| !player.borrow().footage_muted)
        .unwrap_or(true)
}

pub fn card_holds_for_test(
    _window: &adw::ApplicationWindow,
    segs: &[crate::cut::Seg],
    t: f64,
) -> bool {
    crate::ui::cut_card_preview::card_hearing(
        &crate::cut::Cut {
            segs: segs.to_vec(),
            ..Default::default()
        },
        t,
    )
    .is_some_and(|hearing| hearing.footage_held)
}

/// The one spelling both halves of [`report_mute_change`] use, so a `footage_muted` flip cannot be read backwards.
pub fn heard_now(mix: &cut_hear::Mix) -> bool {
    !mix.footage_muted
}

thread_local! {
    static SOUND_CLOCK_NOTICED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn report_sound_clock_change(
    had_notice: bool,
    needs_notice: bool,
    snd: &str,
    log: &dyn Fn(&str),
) {
    let said = if !had_notice && needs_notice {
        crate::effect_overlap::says_render_only(snd)
    } else {
        None
    };
    if let Some(line) = said {
        log(line);
    }
    SOUND_CLOCK_NOTICED.with(|seen| seen.set(needs_notice));
}

/// The `had_notice` half of [`report_sound_clock_change`].
pub fn sound_clock_noticed() -> bool {
    SOUND_CLOCK_NOTICED.with(|seen| seen.get())
}

/// `None` for every answer that previews honestly, including no speed at all.
pub fn unpreviewable_snd_under(fx: &[crate::cut::Fx], t: f64) -> Option<&'static str> {
    fx.iter()
        .find(|effect| {
            effect.effect_kind() == Some(crate::cut::EffectKind::Speed) && {
                let (from, to) = effect.spans();
                t >= from && t < to
            }
        })
        .and_then(|effect| crate::effect_overlap::says_render_only(&effect.snd))
}
