//! F3.13 in the preview: a camera's sound moved against its picture, played by a second, sound-only playbin of the
//! same file on the picture's clock (not `av-offset`, which leaves silence after every seek).

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gstreamer as gst;
use gstreamer::prelude::*;

const FOLLOW_MS: u64 = 40;

/// A delay this small is no delay (the stepper's values are whole milliseconds).
const NO_DELAY_S: f64 = 0.0005;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Key {
    main: usize,
    generation: u64,
    seeks: u64,
    rate: f64,
    delay: f64,
    start: f64,
}

struct Sound {
    playbin: gst::Element,
    file: String,
    /// The silence second (▶✂) on this pipeline's own clock: the picture's less the delay.
    silence: Arc<AtomicU64>,
    /// The line-up of its last seek, and the file second it seeked to.
    seeked: Option<(Key, f64)>,
    based: Option<gst::ClockTime>,
    ended: bool,
}

thread_local! {
    static SOUND: RefCell<Option<Sound>> = const { RefCell::new(None) };
    /// The delay asked for the second the picture shows, in seconds (+ later).
    static WANTED: Cell<f64> = const { Cell::new(0.0) };
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    static SAID: Cell<bool> = const { Cell::new(false) };
}

/// F3.13: the shown second's camera sound moved `delay` s (+ later); 0 plays the picture's own sound with no second
/// pipeline. Answers whether a sound pipeline runs for it.
pub fn set_sound_shift(delay: f64) -> bool {
    let delay = (delay * 1000.0).round() / 1000.0;
    WANTED.with(|cell| cell.set(delay));
    follow();
    SOUND.with(|slot| slot.borrow().is_some())
}

pub fn wanted_shift() -> f64 {
    WANTED.with(|cell| cell.get())
}

pub fn drop_sound() {
    if let Some(sound) = SOUND.with(|slot| slot.borrow_mut().take()) {
        let _ = sound.playbin.set_state(gst::State::Null);
    }
    crate::play_built_in::set_picture_quiet(false);
    if let Some(main) = crate::play_built_in::main_for_shift() {
        // Undo a mute the sound server remembered for this app.
        if main.playbin.property::<bool>("mute") {
            main.playbin.set_property("mute", false);
        }
    }
}

fn build(file: &str) -> Result<Sound, String> {
    let playbin = gst::ElementFactory::make("playbin")
        .build()
        .map_err(|err| format!("playbin: {err}"))?;
    // Sound only: the picture is the other pipeline's.
    playbin.set_property_from_str("flags", "audio+soft-volume");
    let silence = Arc::new(AtomicU64::new(f64::NAN.to_bits()));
    if let Ok(filter) = crate::play_built_in::silencer_for(silence.clone()) {
        playbin.set_property("audio-filter", &filter);
    }
    let uri = gst::glib::filename_to_uri(file, None).map_err(|err| format!("{file}: {err}"))?;
    playbin.set_property("uri", uri.as_str());
    if playbin.set_state(gst::State::Paused).is_err() {
        let _ = playbin.set_state(gst::State::Null);
        return Err(format!("{file}: the sound pipeline would not pause"));
    }
    Ok(Sound {
        playbin,
        file: file.to_string(),
        silence,
        seeked: None,
        based: None,
        ended: false,
    })
}

/// Line the sound pipeline up with the picture pipeline as it stands now. Cheap when nothing moved.
pub fn follow() {
    let delay = wanted_shift();
    let Some(main) = crate::play_built_in::main_for_shift() else {
        drop_sound();
        return;
    };
    if delay.abs() < NO_DELAY_S {
        drop_sound();
        return;
    }
    // The picture's own sound is the same sound at the wrong second: silenced in the filter, never with `mute`.
    crate::play_built_in::set_picture_quiet(true);
    let failed = SOUND.with(|slot| -> Option<String> {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_none_or(|sound| sound.file != main.file) {
            if let Some(old) = slot.take() {
                let _ = old.playbin.set_state(gst::State::Null);
            }
            match build(&main.file) {
                Ok(sound) => *slot = Some(sound),
                Err(why) => return Some(why),
            }
        }
        let sound = slot.as_mut()?;
        line_up(sound, &main, delay).err()
    });
    if let Some(why) = failed {
        // A sound pipeline that cannot play is dropped; the picture's own sound comes back (unmoved).
        if !SAID.with(|said| said.replace(true)) {
            crate::ui::window::log_line(&format!(
                "    built-in player: the moved sound cannot play ({why}) \u{2014} the camera's sound is heard unmoved"
            ));
        }
        WANTED.with(|cell| cell.set(0.0));
        drop_sound();
        return;
    }
    watch();
}

fn watch() {
    if WATCHING.with(|cell| cell.replace(true)) {
        return;
    }
    glib::timeout_add_local(std::time::Duration::from_millis(FOLLOW_MS), || {
        if SOUND.with(|slot| slot.borrow().is_none()) {
            WATCHING.with(|cell| cell.set(false));
            return glib::ControlFlow::Break;
        }
        follow();
        glib::ControlFlow::Continue
    });
}

fn secs(at: f64) -> gst::ClockTime {
    gst::ClockTime::from_nseconds((at.max(0.0) * 1e9).round() as u64)
}

/// Seek the sound to the picture's start less the delay after a picture seek, then play or pause it with the picture.
fn line_up(sound: &mut Sound, main: &crate::play_built_in::Main, delay: f64) -> Result<(), String> {
    if let Some(bus) = sound.playbin.bus() {
        while let Some(message) = bus.pop() {
            match message.view() {
                gst::MessageView::Eos(_) => sound.ended = true,
                gst::MessageView::Error(err) => return Err(err.error().to_string()),
                _ => {}
            }
        }
    }
    sound
        .playbin
        .set_property("volume", main.playbin.property::<f64>("volume"));
    // A new pipeline's stream can come up muted from the sound server's memory of this app: it is never muted here.
    if sound.playbin.property::<bool>("mute") {
        sound.playbin.set_property("mute", false);
    }
    let silence = main.silence.map_or(f64::NAN, |from| from - delay);
    sound.silence.store(silence.to_bits(), Ordering::Relaxed);
    // Its own first preroll must land before it takes a seek.
    let (state, _, _) = sound.playbin.state(gst::ClockTime::ZERO);
    match state {
        Err(_) => return Err("the sound pipeline did not preroll".to_string()),
        Ok(gst::StateChangeSuccess::Async) if sound.seeked.is_none() => return Ok(()),
        Ok(_) => {}
    }
    let rate = if main.rate > 0.0 { main.rate } else { 1.0 };
    let key = Key {
        main: main.playbin.as_ptr() as usize,
        generation: main.generation,
        seeks: main.seeks,
        rate,
        delay,
        start: main.start,
    };
    if sound.seeked.map(|(was, _)| was) != Some(key) {
        // The picture's running time 0 is its `start`; the sound's is the second it is seeked to.
        let at = (main.start - delay).max(0.0);
        let _ = sound.playbin.set_state(gst::State::Paused);
        sound
            .playbin
            .seek(
                rate,
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::SeekType::Set,
                secs(at),
                gst::SeekType::None,
                gst::ClockTime::NONE,
            )
            .map_err(|_| "the sound pipeline refused the seek".to_string())?;
        sound.seeked = Some((key, at));
        sound.based = None;
        sound.ended = false;
    }
    let (_, current, pending) = main.playbin.state(gst::ClockTime::ZERO);
    let target = if pending == gst::State::VoidPending {
        current
    } else {
        pending
    };
    let playing = !main.pending && target == gst::State::Playing && current == gst::State::Playing;
    if !playing {
        if sound.based.take().is_some() {
            let _ = sound.playbin.set_state(gst::State::Paused);
        }
        return Ok(());
    }
    let (Some(clock), Some(base)) = (main.playbin.clock(), main.playbin.base_time()) else {
        return Ok(());
    };
    let Some((_, at)) = sound.seeked else {
        return Ok(());
    };
    // Sound second y plays at its running time (y − at)/rate and is due at the picture's (y + delay − start)/rate, so
    // the bases differ by (at − (start − delay))/rate: 0 unless the sound would start before the file does.
    let offset = (at - (main.start - delay)) / rate;
    let wanted = base + secs(offset);
    if sound.based == Some(wanted) {
        return Ok(());
    }
    let _ = sound.playbin.set_state(gst::State::Paused);
    if let Some(pipeline) = sound.playbin.downcast_ref::<gst::Pipeline>() {
        pipeline.use_clock(Some(&clock));
    }
    sound.playbin.set_start_time(gst::ClockTime::NONE);
    sound.playbin.set_base_time(wanted);
    sound
        .playbin
        .set_state(gst::State::Playing)
        .map_err(|_| "the sound pipeline would not play".to_string())?;
    sound.based = Some(wanted);
    Ok(())
}

pub fn sound_position_for_test() -> Option<f64> {
    SOUND.with(|slot| {
        slot.borrow().as_ref().and_then(|sound| {
            sound
                .playbin
                .query_position::<gst::ClockTime>()
                .map(|at| at.nseconds() as f64 / 1e9)
        })
    })
}

pub fn sound_state_for_test() -> Option<(gst::State, gst::State)> {
    SOUND.with(|slot| {
        slot.borrow().as_ref().map(|sound| {
            let (_, current, pending) = sound.playbin.state(gst::ClockTime::ZERO);
            (current, pending)
        })
    })
}

pub fn sound_file_for_test() -> Option<String> {
    SOUND.with(|slot| slot.borrow().as_ref().map(|sound| sound.file.clone()))
}

pub fn sound_volume_for_test() -> Option<f64> {
    SOUND.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|sound| sound.playbin.property::<f64>("volume"))
    })
}

pub fn picture_muted_for_test() -> Option<bool> {
    crate::play_built_in::main_for_shift()
        .map(|main| crate::play_built_in::picture_quiet() || main.playbin.property::<bool>("mute"))
}

pub fn any_mute_for_test() -> bool {
    let main = crate::play_built_in::main_for_shift()
        .is_some_and(|main| main.playbin.property::<bool>("mute"));
    let sound = SOUND.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|sound| sound.playbin.property::<bool>("mute"))
    });
    main || sound
}
