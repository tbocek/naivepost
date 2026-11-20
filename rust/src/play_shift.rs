//! F3.13 in the preview — `spec/06-effects.md` F3.13: a camera's sound MOVED against its picture, heard from a second,
//! sound-only pipeline of the same file.
//!
//! playbin's `av-offset` (the first build) only delays one stream against the other from the seek point on: a sound
//! moved later starts with seconds of silence after every seek and at every scene, because the sound from before the
//! seek is never decoded. Here the picture's pipeline ([`crate::play_built_in`]) keeps playing the picture, its own
//! sound muted, and a second playbin of the same file, sound only, plays from `picture − delay`. Both run on the
//! picture pipeline's clock, and the sound pipeline's base time is set from the picture's so that its running time
//! maps the picture's: sound sample `y` is due when the picture is at `y + delay`. Sound from before the file's first
//! second does not exist and is silence (the sound pipeline waits); past its end it runs out.
//!
//! Every move of the picture pipeline (cue, swap, pause, resume, rate, volume, stop) calls [`follow`], and while a
//! sound pipeline exists a 40 ms watch calls it too, so a cue still prerolling is followed when it lands.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gstreamer as gst;
use gstreamer::prelude::*;

/// How often the watch follows the picture pipeline while a shifted sound plays.
const FOLLOW_MS: u64 = 40;

/// A delay this small is no delay (the stepper's values are whole milliseconds).
const NO_DELAY_S: f64 = 0.0005;

/// What the sound pipeline was last lined up with: the picture pipeline (by pointer), its cue and seek counts, its
/// rate, and the delay.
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
    /// The line-up its last seek made, and the file second that seek put its stream at.
    seeked: Option<(Key, f64)>,
    /// The base time it was last set playing with.
    based: Option<gst::ClockTime>,
    /// The stream ran out (the sound past the file's end).
    ended: bool,
}

thread_local! {
    static SOUND: RefCell<Option<Sound>> = const { RefCell::new(None) };
    /// The delay asked for the second the picture shows, in seconds (+ later).
    static WANTED: Cell<f64> = const { Cell::new(0.0) };
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    static SAID: Cell<bool> = const { Cell::new(false) };
}

/// F3.13: the camera sound of the second the picture shows moved `delay` seconds (+ later than its picture); 0 plays
/// the picture pipeline's own sound as before, with no second pipeline. Asked at every cue, swap and follow tick.
/// Answers whether a sound pipeline runs for it.
pub fn set_sound_shift(delay: f64) -> bool {
    let delay = (delay * 1000.0).round() / 1000.0;
    WANTED.with(|cell| cell.set(delay));
    follow();
    SOUND.with(|slot| slot.borrow().is_some())
}

/// The delay last asked.
pub fn wanted_shift() -> f64 {
    WANTED.with(|cell| cell.get())
}

/// Drop the sound pipeline and give the picture pipeline its own sound back.
pub fn drop_sound() {
    if let Some(sound) = SOUND.with(|slot| slot.borrow_mut().take()) {
        let _ = sound.playbin.set_state(gst::State::Null);
    }
    crate::play_built_in::set_picture_quiet(false);
    if let Some(main) = crate::play_built_in::main_for_shift() {
        // A mute the sound server remembered for this app (from builds that muted with it) is undone here.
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
    // The picture's own sound is not heard while the moved one plays: it is the same sound at the wrong second. It
    // is silenced in the app's own filter, never with `mute` (see `play_built_in::set_picture_quiet`).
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

/// One step of the line-up: seek the sound to the picture's start less the delay when the picture seeked, then play
/// it on the picture's clock with the base time that maps the two, or hold it paused with the picture.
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
    // Sound second `y` runs at the sound's running time (y − at)/rate and is due with the picture's second y + delay,
    // at the picture's running time (y + delay − start)/rate: the bases differ by (at − (start − delay))/rate, which is
    // 0 unless the sound would start before the file does.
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

/// Test evidence: where the sound pipeline stands in its file, in seconds; `None` with none.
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

/// Test evidence: the sound pipeline's state (current, pending); `None` with none.
pub fn sound_state_for_test() -> Option<(gst::State, gst::State)> {
    SOUND.with(|slot| {
        slot.borrow().as_ref().map(|sound| {
            let (_, current, pending) = sound.playbin.state(gst::ClockTime::ZERO);
            (current, pending)
        })
    })
}

/// Test evidence: the file the sound pipeline holds.
pub fn sound_file_for_test() -> Option<String> {
    SOUND.with(|slot| slot.borrow().as_ref().map(|sound| sound.file.clone()))
}

/// Test evidence: the sound pipeline's volume property.
pub fn sound_volume_for_test() -> Option<f64> {
    SOUND.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|sound| sound.playbin.property::<f64>("volume"))
    })
}

/// Test evidence: whether the picture pipeline's own sound is silenced (in the app's filter; its `mute` stays off).
pub fn picture_muted_for_test() -> Option<bool> {
    crate::play_built_in::main_for_shift()
        .map(|main| crate::play_built_in::picture_quiet() || main.playbin.property::<bool>("mute"))
}

/// Test evidence: whether any pipeline of the preview is muted with playbin's `mute`, which reaches the sound server.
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
