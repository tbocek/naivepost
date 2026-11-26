use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use gstreamer as gst;
use gstreamer::prelude::*;

/// A seek is only honoured once the first frame is decoded; a local file prerolls in well under this.
const PREROLL_WAIT_S: u64 = 3;

const CUE_POLL_MS: u64 = 20;

/// The file second its sound is silenced from (f64 bits, NaN for none); read on GStreamer's streaming thread.
static SILENCE_FROM: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0x7ff8_0000_0000_0000);

/// Silence the sound from `local` s on in the stream itself, so ▶✂ ends a cut where the render does (F2.2 S5).
/// `None` lets everything play; a cue clears it.
pub fn silence_from(local: Option<f64>) {
    let bits = local.unwrap_or(f64::NAN).to_bits();
    SILENCE_FROM.store(bits, Ordering::Relaxed);
    // A pipeline that came in as the spare reads its own cell, not the process-wide one.
    with_pipe(|pipe| {
        if let Some(own) = &pipe.silence {
            own.store(bits, Ordering::Relaxed);
        }
    });
}

pub fn silenced_from() -> Option<f64> {
    let at = f64::from_bits(SILENCE_FROM.load(std::sync::atomic::Ordering::Relaxed));
    (!at.is_nan()).then_some(at)
}

/// Floats, and a probe zeroing every sample at or past [`silenced_from`] on the file's own clock (stream time).
pub fn silencer() -> Result<gst::Element, String> {
    silencer_reading(None, true)
}

/// F3.13: the picture's own sound is silenced while a moved sound plays — here in the filter, never with playbin's
/// `mute`, which the sound server remembers per application and so carries into every later pipeline.
static PICTURE_QUIET: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_picture_quiet(quiet: bool) {
    PICTURE_QUIET.store(quiet, Ordering::Relaxed);
}

pub fn picture_quiet() -> bool {
    PICTURE_QUIET.load(Ordering::Relaxed)
}

/// The spare's filter reads its own cell: the playing pipeline's second is on another file's clock.
fn silencer_reading(own: Option<Arc<AtomicU64>>, picture: bool) -> Result<gst::Element, String> {
    let bin = gst::parse::bin_from_description(
        "audioconvert ! audio/x-raw,format=F32LE,layout=interleaved ! identity name=silencer",
        true,
    )
    .map_err(|err| format!("the sound filter: {err}"))?;
    let pad = bin
        .by_name("silencer")
        .and_then(|element| element.static_pad("src"))
        .ok_or("the sound filter has no output")?;
    pad.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
        if picture && PICTURE_QUIET.load(Ordering::Relaxed) {
            if let Some(gst::PadProbeData::Buffer(ref mut buffer)) = info.data {
                if let Ok(mut map) = buffer.make_mut().map_writable() {
                    map.fill(0);
                }
            }
            return gst::PadProbeReturn::Ok;
        }
        let from = match &own {
            Some(own) => f64::from_bits(own.load(Ordering::Relaxed)),
            None => f64::from_bits(SILENCE_FROM.load(Ordering::Relaxed)),
        };
        if from.is_nan() {
            return gst::PadProbeReturn::Ok;
        }
        let (Some(caps), Some(segment)) = (
            pad.current_caps(),
            pad.sticky_event::<gst::event::Segment>(0),
        ) else {
            return gst::PadProbeReturn::Ok;
        };
        let Some(structure) = caps.structure(0) else {
            return gst::PadProbeReturn::Ok;
        };
        let (Ok(rate), Ok(channels)) = (
            structure.get::<i32>("rate"),
            structure.get::<i32>("channels"),
        ) else {
            return gst::PadProbeReturn::Ok;
        };
        let Ok(segment) = segment.segment().clone().downcast::<gst::ClockTime>() else {
            return gst::PadProbeReturn::Ok;
        };
        if let Some(gst::PadProbeData::Buffer(ref mut buffer)) = info.data {
            let Some(start) = buffer.pts().and_then(|pts| segment.to_stream_time(pts)) else {
                return gst::PadProbeReturn::Ok;
            };
            silence_past(
                buffer.make_mut(),
                start.nseconds() as f64 / 1e9,
                from,
                rate as usize,
                channels as usize,
            );
        }
        gst::PadProbeReturn::Ok
    });
    Ok(bin.upcast())
}

/// Zero the samples of `buffer` (interleaved f32 starting at `start` seconds) that sit at or past `from`.
fn silence_past(buffer: &mut gst::BufferRef, start: f64, from: f64, rate: usize, channels: usize) {
    let Ok(mut map) = buffer.map_writable() else {
        return;
    };
    let frame = 4 * channels.max(1);
    let frames = map.len() / frame;
    let first = ((from - start) * rate as f64).ceil().max(0.0) as usize;
    if first >= frames {
        return;
    }
    map[first * frame..].fill(0);
}

#[derive(Clone, Copy)]
struct Pending {
    generation: u64,
    at_secs: f64,
    play: bool,
    seeked: bool,
    since: std::time::Instant,
}

struct Pipe {
    playbin: gst::Element,
    sink: gst::Element,
    file: String,
    /// The stream ran out (end of stream seen on the bus) since the last cue.
    ended: bool,
    pending: Option<Pending>,
    /// Bumped by every cue, so a newer cue's poll is the only one that acts.
    generation: u64,
    /// The spare's own silence cell; `None` reads the process-wide [`silenced_from`].
    silence: Option<Arc<AtomicU64>>,
    rate: f64,
    /// The file second at the stream's running time 0, and the seek count: what the shifted sound aligns to.
    seek_at: f64,
    seeks: u64,
}

/// A second pipeline prerolled paused at the next jump, so the join is a swap, not a reload (F2.2 S5). `at` is
/// the second of `pipe.file` it was asked for.
struct Spare {
    pipe: Pipe,
    at: f64,
}

/// Float slack between two numbers the same arithmetic produced, not a search radius.
const SPARE_MATCH_S: f64 = 0.05;

thread_local! {
    static PIPE: RefCell<Option<Pipe>> = const { RefCell::new(None) };
    static SPARE: RefCell<Option<Spare>> = const { RefCell::new(None) };
    static SPARE_GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static SWAPPED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// GStreamer started and has `playbin` and `gtk4paintablesink`; asked once per process.
pub fn available() -> bool {
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| {
        gst::init().is_ok()
            && gst::ElementFactory::find("playbin").is_some()
            && gst::ElementFactory::find("gtk4paintablesink").is_some()
    })
}

fn build() -> Result<Pipe, String> {
    build_reading(None)
}

fn build_reading(silence: Option<Arc<AtomicU64>>) -> Result<Pipe, String> {
    let sink = gst::ElementFactory::make("gtk4paintablesink")
        .build()
        .map_err(|err| format!("gtk4paintablesink: {err}"))?;
    let playbin = gst::ElementFactory::make("playbin")
        .property("video-sink", &sink)
        .build()
        .map_err(|err| format!("playbin: {err}"))?;
    if let Ok(filter) = silencer_reading(silence.clone(), true) {
        playbin.set_property("audio-filter", &filter);
    }
    Ok(Pipe {
        playbin,
        sink,
        file: String::new(),
        ended: false,
        pending: None,
        generation: 0,
        silence,
        rate: 1.0,
        seek_at: 0.0,
        seeks: 0,
    })
}

pub fn cue(file: &str, at_secs: f64, play: bool) -> Result<(), String> {
    cue_silenced(file, at_secs, play, None)
}

/// [`cue`] with the silence second set before decoding starts, so no buffer of the new place passes unfiltered.
pub fn cue_silenced(
    file: &str,
    at_secs: f64,
    play: bool,
    silence: Option<f64>,
) -> Result<(), String> {
    silence_from(silence);
    let generation = PIPE.with(|slot| -> Result<u64, String> {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(build()?);
        }
        let pipe = slot.as_mut().expect("built just above");
        if pipe.file != file {
            let _ = pipe.playbin.set_state(gst::State::Null);
            let uri =
                gst::glib::filename_to_uri(file, None).map_err(|err| format!("{file}: {err}"))?;
            pipe.playbin.set_property("uri", uri.as_str());
            pipe.file = file.to_string();
        }
        pipe.ended = false;
        if pipe.playbin.set_state(gst::State::Paused).is_err() {
            return Err(failed(pipe, "the pipeline would not pause"));
        }
        pipe.rate = 1.0;
        pipe.generation += 1;
        pipe.pending = Some(Pending {
            generation: pipe.generation,
            at_secs,
            play,
            seeked: false,
            since: std::time::Instant::now(),
        });
        Ok(pipe.generation)
    })?;
    if finish_cue(generation) {
        glib::timeout_add_local(std::time::Duration::from_millis(CUE_POLL_MS), move || {
            if finish_cue(generation) {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
    }
    Ok(())
}

fn failed(pipe: &Pipe, what: &str) -> String {
    let said = pipe
        .playbin
        .bus()
        .and_then(|bus| bus.pop_filtered(&[gst::MessageType::Error]))
        .and_then(|message| match message.view() {
            gst::MessageView::Error(err) => Some(err.error().to_string()),
            _ => None,
        })
        .unwrap_or_else(|| what.to_string());
    let _ = pipe.playbin.set_state(gst::State::Null);
    format!("{}: {said}", pipe.file)
}

/// One non-blocking step of cue `generation`: `Ok(true)` while steps remain, `Ok(false)` once landed or superseded.
fn step_cue(pipe: &mut Pipe, generation: u64) -> Result<bool, String> {
    let Some(pending) = pipe
        .pending
        .filter(|pending| pending.generation == generation)
    else {
        return Ok(false);
    };
    let (state, _, _) = pipe.playbin.state(gst::ClockTime::ZERO);
    match state {
        Err(_) => {
            pipe.pending = None;
            return Err(failed(pipe, "the pipeline did not preroll"));
        }
        Ok(gst::StateChangeSuccess::Async) => {
            if pending.since.elapsed() > std::time::Duration::from_secs(PREROLL_WAIT_S) {
                pipe.pending = None;
                return Err(failed(pipe, "the pipeline did not preroll"));
            }
            return Ok(true);
        }
        Ok(_) => {}
    }
    if !pending.seeked {
        let at = gst::ClockTime::from_nseconds((pending.at_secs.max(0.0) * 1e9) as u64);
        if pipe
            .playbin
            .seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, at)
            .is_err()
        {
            pipe.pending = None;
            return Err(failed(pipe, "the seek was refused"));
        }
        pipe.seek_at = pending.at_secs.max(0.0);
        pipe.seeks += 1;
        // A flushing seek prerolls again; until it lands `position` answers the cued second.
        pipe.pending = Some(Pending {
            seeked: true,
            since: std::time::Instant::now(),
            ..pending
        });
        return Ok(true);
    }
    pipe.pending = None;
    if pending.play {
        if pipe.playbin.set_state(gst::State::Playing).is_err() {
            return Err(failed(pipe, "the pipeline would not play"));
        }
        crate::ui::window::log_line(&format!(
            "    built-in player: {} from {}",
            pipe.file,
            crate::tools::mm_ss(pending.at_secs)
        ));
    }
    Ok(false)
}

fn finish_cue(generation: u64) -> bool {
    match PIPE.with(|slot| {
        slot.borrow_mut()
            .as_mut()
            .map(|pipe| step_cue(pipe, generation))
    }) {
        Some(Ok(more)) => more,
        Some(Err(why)) => {
            crate::ui::window::log_line(&crate::preview::playback_failure(
                "the built-in player",
                &why,
            ));
            false
        }
        None => false,
    }
}

/// A spare that fails is dropped with its reason in the log; its join then reloads.
fn finish_spare(generation: u64) -> bool {
    let stepped = SPARE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let spare = slot.as_mut()?;
        if spare.pipe.generation != generation {
            return None;
        }
        Some(step_cue(&mut spare.pipe, generation))
    });
    match stepped {
        Some(Ok(more)) => more,
        Some(Err(why)) => {
            crate::ui::window::log_line(&format!(
                "    built-in player: the spare could not preroll ({why}) \u{2014} the join is a reload"
            ));
            SPARE.with(|slot| *slot.borrow_mut() = None);
            false
        }
        None => false,
    }
}

/// F2.2 S5: preroll the spare at `at_secs` of `file`, paused, its sound silenced from `silence`. Asked every tick
/// within the lead: a spare already on this file and second is left alone; a new ask drops the old one.
pub fn preroll(file: &str, at_secs: f64, silence: Option<f64>) -> Result<(), String> {
    let same = SPARE.with(|slot| {
        slot.borrow().as_ref().is_some_and(|spare| {
            spare.pipe.file == file && (spare.at - at_secs).abs() < SPARE_MATCH_S
        })
    });
    if same {
        return Ok(());
    }
    drop_spare();
    let own = Arc::new(AtomicU64::new(silence.unwrap_or(f64::NAN).to_bits()));
    let mut pipe = build_reading(Some(own))?;
    let uri = gst::glib::filename_to_uri(file, None).map_err(|err| format!("{file}: {err}"))?;
    pipe.playbin.set_property("uri", uri.as_str());
    pipe.file = file.to_string();
    if pipe.playbin.set_state(gst::State::Paused).is_err() {
        return Err(failed(&pipe, "the spare would not pause"));
    }
    let generation = SPARE_GENERATION.with(|cell| {
        let next = cell.get() + 1;
        cell.set(next);
        next
    });
    pipe.generation = generation;
    pipe.pending = Some(Pending {
        generation,
        at_secs,
        play: false,
        seeked: false,
        since: std::time::Instant::now(),
    });
    SPARE.with(|slot| *slot.borrow_mut() = Some(Spare { pipe, at: at_secs }));
    crate::ui::window::log_line(&format!(
        "    built-in player: the spare prerolls {file} from {}",
        crate::tools::mm_ss(at_secs)
    ));
    if finish_spare(generation) {
        glib::timeout_add_local(std::time::Duration::from_millis(CUE_POLL_MS), move || {
            if finish_spare(generation) {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
    }
    Ok(())
}

pub fn spare_ready(file: &str, at_secs: f64) -> bool {
    SPARE.with(|slot| {
        slot.borrow().as_ref().is_some_and(|spare| {
            spare.pipe.pending.is_none()
                && spare.pipe.file == file
                && (spare.at - at_secs).abs() < SPARE_MATCH_S
        })
    })
}

/// The join: the spare becomes the playing pipeline and the old one goes down (`cut_picture::show_video` re-points
/// the picture). `false` means no spare: cue as usual.
pub fn swap_in(file: &str, at_secs: f64, silence: Option<f64>) -> bool {
    if !spare_ready(file, at_secs) {
        // Say why the join reloads: the one line that tells a held spare apart from none at all.
        let held = SPARE.with(|slot| {
            slot.borrow().as_ref().map(|spare| {
                format!(
                    "{} from {}{}",
                    spare.pipe.file,
                    crate::tools::mm_ss(spare.at),
                    if spare.pipe.pending.is_some() {
                        ", still prerolling"
                    } else {
                        ""
                    }
                )
            })
        });
        crate::ui::window::log_line(&format!(
            "    built-in player: the jump to {file} from {} finds {} \u{2014} reloading",
            crate::tools::mm_ss(at_secs),
            held.map(|h| format!("the spare holding {h}"))
                .unwrap_or_else(|| "no spare".to_string())
        ));
        return false;
    }
    let Some(spare) = SPARE.with(|slot| slot.borrow_mut().take()) else {
        return false;
    };
    let outgoing = PIPE.with(|slot| slot.borrow_mut().replace(spare.pipe));
    if let Some(old) = outgoing {
        let _ = old.playbin.set_state(gst::State::Null);
    }
    // The silence before the first sample plays: this pipeline's own cell and the process-wide second both.
    silence_from(silence);
    let played = with_pipe(|pipe| {
        pipe.ended = false;
        pipe.playbin.set_state(gst::State::Playing).is_ok()
    })
    .unwrap_or(false);
    if !played {
        let why = with_pipe(|pipe| failed(pipe, "the spare would not play")).unwrap_or_default();
        crate::ui::window::log_line(&crate::preview::playback_failure(
            "the built-in player",
            &why,
        ));
        return false;
    }
    SWAPPED.with(|cell| cell.set(cell.get() + 1));
    // A shifted sound follows the pipeline swapped in (its file, its clock); `play_shift` re-reads it.
    crate::play_shift::follow();
    crate::ui::window::log_line(&format!(
        "    built-in player: {file} from {} \u{2014} the spare pipeline was already sitting there, swapped in",
        crate::tools::mm_ss(at_secs)
    ));
    true
}

pub fn drop_spare() -> bool {
    match SPARE.with(|slot| slot.borrow_mut().take()) {
        Some(spare) => {
            let _ = spare.pipe.playbin.set_state(gst::State::Null);
            true
        }
        None => false,
    }
}

pub fn swapped_for_test() -> u64 {
    SWAPPED.with(|cell| cell.get())
}

/// Pause, keeping the frame on the picture. Answers whether it was playing.
pub fn pause() -> bool {
    let was = with_pipe(|pipe| {
        let mut was = false;
        if let Some(pending) = pipe.pending.as_mut() {
            was = pending.play;
            pending.play = false;
        }
        let was = was || pipe.playbin.current_state() == gst::State::Playing;
        if was {
            let _ = pipe.playbin.set_state(gst::State::Paused);
        }
        was
    })
    .unwrap_or(false);
    crate::play_shift::follow();
    was
}

/// Play on from where it is held (a stop's still released, F2.2 S5). Answers whether a pipeline was there.
pub fn resume() -> bool {
    let done = with_pipe(|pipe| {
        !pipe.file.is_empty() && pipe.playbin.set_state(gst::State::Playing).is_ok()
    })
    .unwrap_or(false);
    crate::play_shift::follow();
    done
}

pub fn set_rate(rate: f64) -> bool {
    let done = with_pipe(|pipe| {
        let Some(at) = pipe.playbin.query_position::<gst::ClockTime>() else {
            return false;
        };
        let ok = pipe
            .playbin
            .seek(
                rate,
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::SeekType::Set,
                at,
                gst::SeekType::None,
                gst::ClockTime::NONE,
            )
            .is_ok();
        if ok {
            pipe.rate = rate;
            pipe.seek_at = at.nseconds() as f64 / 1e9;
            pipe.seeks += 1;
        }
        ok
    })
    .unwrap_or(false);
    crate::play_shift::follow();
    done
}

/// Let the file go: the pipeline down to nothing, so the next cue starts clean and nothing holds the file.
pub fn stop() {
    with_pipe(|pipe| {
        let _ = pipe.playbin.set_state(gst::State::Null);
        pipe.file.clear();
        pipe.ended = false;
        pipe.pending = None;
    });
    drop_spare();
    crate::play_shift::drop_sound();
}

pub fn playing() -> bool {
    with_pipe(|pipe| match pipe.pending {
        Some(pending) => pending.play,
        None => pipe.playbin.current_state() == gst::State::Playing,
    })
    .unwrap_or(false)
}

pub fn file() -> Option<String> {
    with_pipe(|pipe| (!pipe.file.is_empty()).then(|| pipe.file.clone())).flatten()
}

/// In seconds of its file; also reads the bus, so an end of stream is noticed here.
pub fn position() -> Option<f64> {
    with_pipe(|pipe| {
        drain(pipe);
        if let Some(pending) = pipe.pending {
            return Some(pending.at_secs);
        }
        pipe.playbin
            .query_position::<gst::ClockTime>()
            .map(|at| at.nseconds() as f64 / 1e9)
    })
    .flatten()
}

pub fn ended() -> bool {
    with_pipe(|pipe| {
        drain(pipe);
        pipe.ended && pipe.pending.is_none()
    })
    .unwrap_or(false)
}

/// F2.5 S6: muted and levelled by property, never by stopping; answers whether a pipeline was there.
pub fn set_volume(gain: f64) -> bool {
    let done = with_pipe(|pipe| {
        if pipe.file.is_empty() {
            return false;
        }
        pipe.playbin
            .set_property("volume", gain.clamp(0.0, crate::cut_hear::MAX_GAIN));
        true
    })
    .unwrap_or(false);
    crate::play_shift::follow();
    done
}

pub fn volume_for_test() -> Option<f64> {
    with_pipe(|pipe| pipe.playbin.property::<f64>("volume"))
}

/// `None` before the first cue.
pub fn paintable() -> Option<gst::glib::Object> {
    with_pipe(|pipe| pipe.sink.property::<gst::glib::Object>("paintable"))
}

/// What the shifted sound ([`crate::play_shift`]) follows of the playing pipeline.
pub(crate) struct Main {
    pub playbin: gst::Element,
    pub file: String,
    /// A cue is still on its way (prerolling or seeking): the picture's position is not yet the cued second.
    pub pending: bool,
    pub generation: u64,
    pub seeks: u64,
    /// The file second at the picture's running time 0 (the cued second while a cue is on its way).
    pub start: f64,
    pub rate: f64,
    pub silence: Option<f64>,
}

pub(crate) fn main_for_shift() -> Option<Main> {
    with_pipe(|pipe| {
        drain(pipe);
        let bits = match &pipe.silence {
            Some(own) => own.load(Ordering::Relaxed),
            None => SILENCE_FROM.load(Ordering::Relaxed),
        };
        let silence = f64::from_bits(bits);
        (!pipe.file.is_empty()).then(|| Main {
            playbin: pipe.playbin.clone(),
            file: pipe.file.clone(),
            pending: pipe.pending.is_some(),
            generation: pipe.generation,
            seeks: pipe.seeks,
            start: pipe
                .pending
                .map_or(pipe.seek_at, |pending| pending.at_secs.max(0.0)),
            rate: pipe.rate,
            silence: (!silence.is_nan()).then_some(silence),
        })
    })
    .flatten()
}

pub(crate) fn silencer_for(own: Arc<AtomicU64>) -> Result<gst::Element, String> {
    silencer_reading(Some(own), false)
}

fn with_pipe<T>(act: impl FnOnce(&mut Pipe) -> T) -> Option<T> {
    PIPE.with(|slot| slot.borrow_mut().as_mut().map(act))
}

/// Read what the bus holds: an end of stream marks the file run out; nothing else is kept, so the bus never grows.
fn drain(pipe: &mut Pipe) {
    let Some(bus) = pipe.playbin.bus() else {
        return;
    };
    while let Some(message) = bus.pop() {
        if let gst::MessageView::Eos(_) = message.view() {
            pipe.ended = true;
        }
    }
}
