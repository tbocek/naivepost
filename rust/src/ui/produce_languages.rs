//! F5.4 §S3/§S7/§S9 — the Produce page's Translate row: its ticks, what a tick does to the state,
//! and the render's spawner seam. Split out of `produce_page` because that file is at its size
//! budget.

use adw::prelude::*;
use gtk4 as gtk;
use std::rc::Rc;

use crate::produce_screen as screen;
use crate::project::TitleBox;
use crate::ui::produce_page::ProduceState;
use crate::ui::produce_page_state::{ProducePage, PAGE};

/// What a tick hands back to the page: `guarded` reads the repaint guard, `changed` records the tick.
type Guard = Rc<dyn Fn() -> bool>;
type Changed = Rc<dyn Fn(&str, bool)>;

pub fn wire_ticks(window: &adw::ApplicationWindow, guarded: Guard, changed: Changed) {
    for language in screen::TRANSLATE_LANGUAGES {
        let name = format!("translate-tick-{language}");
        let Some(tick) = crate::ui::produce_page::widget_in(window, &name)
            .and_then(|w| w.downcast::<gtk::CheckButton>().ok())
        else {
            continue;
        };
        let language = language.to_string();
        let guarded = Rc::clone(&guarded);
        let changed = Rc::clone(&changed);
        tick.connect_toggled(move |tick| {
            if guarded() {
                return;
            }
            changed(&language, tick.is_active());
        });
    }
}

/// One Translate tick applied to the page's state: the language joins or leaves `translate`, order
/// kept so the sidecars arrive in the order the row listed them (§F5.4 S9: one file per language,
/// in order).
pub fn apply(state: &mut ProduceState, language: &str, on: bool) {
    state.translate.retain(|t| t != language);
    if on {
        state.translate.push(language.to_string());
    }
}

pub fn status_line(language: &str, on: bool) -> String {
    format!("translate {language} {}", if on { "on" } else { "off" })
}

/// The render's spawner: the scripted one when a test has loaded it (this container has no ffmpeg —
/// `command -v ffmpeg` is empty), otherwise the real [`crate::produce_exec::spawn_tool`].
pub fn spawn(command: &crate::produce_exec::Command) -> Result<(), String> {
    match crate::produce_translate::spawn_for_test() {
        Some(sink) => sink(command),
        None => crate::produce_exec::spawn_tool(command),
    }
}

/// F5.6: the run's WORDS half, driven from the page.
fn stem_of(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    base.rsplit_once('.')
        .map_or(base, |(stem, _)| stem)
        .to_string()
}

/// The legs the words half drives, built from the run's own snapshot: `tree` for the folders, `run` for the
/// cut the frames are mapped through. Lives in `produce_languages` because every piece it reads is already
/// this module's (`extracted_frames`, `starts_of`, the seams below). The legs are OWNED here and moved into
/// an [`Owned`] so the walk can be handed one borrowing them, rather than this function returning references
/// to values that die with it.
pub fn upload_legs(tree: &crate::layout::Tree, run: &crate::produce_flow::Run) -> Owned {
    let (wide, high) = crate::produce_upload::frame_size_from_aspect(&run.aspect);
    let publish = publish_of_run(run);
    // Each media leg carries its own copy of the folder and the frame list: two closures cannot
    // share one moved value, and both must read the same snapshot taken at the press.
    let tree_draw = tree.clone();
    let tree_own = tree.clone();
    let frames = std::rc::Rc::new(frame_images(tree, run));
    let frames_own = std::rc::Rc::clone(&frames);
    let edited_by_hand = publish.own || !publish.prompt.trim().is_empty();
    // Nothing here answers for the model — a test replaces the SERVER (the settings' address
    // pointed at a loopback fake), never this leg, so every green test goes through the request,
    // its tools and the prose fallback exactly as a live server drives them.
    let ask_model = upload_ask(
        tree,
        &publish,
        extracted_frames(tree, run),
        starts_of(run),
        edited_by_hand,
    );
    Owned {
        save_publish: Box::new({
            let tree = tree.clone();
            move |next: &crate::project::Publish| save_publish(&tree, next)
        }),
        ask_model,
        ask_draw: draw_leg(),
        poll: poll_leg(),
        save_picture: Box::new(save_drawn),
        print: print_leg(title_band_of(&publish), {
            let texts = publish.texts.clone();
            move || texts.clone()
        }),
        nearest_frame: Box::new({
            let tree = tree.clone();
            let run = run.clone();
            move |at: f64| nearest_frame(&tree, &run, at)
        }),
        spread_frames: Box::new({
            let segs = run.cut.segs.clone();
            move || crate::produce_upload_frames::spread_rows(&segs)
        }),
        stored_stamp: read_picture_stamp(tree)
            .filter(|_| tree.thumbnail_plain_png().is_file() && tree.thumbnail_png().is_file()),
        write_stamp: Box::new({
            let tree = tree.clone();
            move |hash: &str| write_picture_stamp(&tree, hash)
        }),
        edited_by_hand,
        request_images: Box::new(move |publish: &crate::project::Publish| {
            crate::produce_upload_media::request_images(
                &tree_draw,
                publish,
                &frames,
                wide,
                high,
                crate::ui::window::log_line,
            )
        }),
        own_picture: Box::new(move |publish: &crate::project::Publish| {
            crate::produce_upload_media::write_own_picture(
                &tree_own,
                publish,
                &frames_own,
                wide,
                high,
                crate::ui::window::log_line,
            )
        }),
    }
}

pub fn upload_mats<'a>(
    legs: &'a Owned,
    run: &crate::produce_flow::Run,
) -> crate::produce_upload::Materials<'a> {
    crate::produce_upload::Materials {
        save_publish: &legs.save_publish,
        ask_model: &legs.ask_model,
        // `upload_half` has already dialled this brief through `legs.ask_model` and parsed the
        // answers, so the walk must not dial it a second time for the same press.
        model_asked: false,
        ask_draw: &legs.ask_draw,
        poll: &legs.poll,
        save_picture: &legs.save_picture,
        print: &legs.print,
        nearest_frame: &legs.nearest_frame,
        spread_frames: &legs.spread_frames,
        stored_stamp: legs.stored_stamp.clone(),
        write_stamp: &legs.write_stamp,
        edited_by_hand: legs.edited_by_hand,
        request_images: &legs.request_images,
        own_picture: &legs.own_picture,
        aspect: if run.aspect.trim().is_empty() {
            crate::produce_upload::DEFAULT_ASPECT.to_string()
        } else {
            run.aspect.clone()
        },
    }
}

pub struct Owned {
    pub save_publish: Box<PublishSaver>,
    pub ask_model: Box<crate::produce_upload::AskModel>,
    pub ask_draw: Box<crate::produce_upload::AskDraw>,
    pub poll: Box<crate::produce_upload::Poll>,
    pub save_picture: Box<crate::produce_upload::SavePicture>,
    pub print: Box<crate::produce_upload::PrintWords>,
    pub nearest_frame: Box<Nearest>,
    pub spread_frames: Box<Spread>,
    pub stored_stamp: Option<String>,
    pub write_stamp: Box<StampWriter>,
    pub edited_by_hand: bool,
    pub request_images: Box<Sender>,
    pub own_picture: Box<Taker>,
}

// The leg shapes `Owned` holds. Named once each so the struct reads as a list of doors, not as six lines of
// `Box<dyn Fn …>` (clippy's `type_complexity` rightly objects to the inline spelling).
type PublishSaver = dyn Fn(&crate::project::Publish) -> Result<(), String>;
type Nearest = dyn Fn(f64) -> Option<f64>;
type Spread = dyn Fn() -> Vec<String>;
type StampWriter = dyn Fn(&str) -> Result<(), String>;
type Sender = dyn Fn(&crate::project::Publish) -> crate::produce_upload_media::Sent;
type Taker = dyn Fn(&crate::project::Publish) -> Result<(), String>;

pub fn publish_of_run(run: &crate::produce_flow::Run) -> crate::project::Publish {
    run.publish.clone().unwrap_or_default()
}

/// F5.6 S1: the upload brief for this run, from the session's rows on disk.
pub fn upload_brief_for(tree: &crate::layout::Tree, run: &crate::produce_flow::Run) -> String {
    let all = crate::textfmt::read_session(&tree.session_tsv()).unwrap_or_default();
    // What was seen comes from the session's EVENT rows, already on the session clock the clips are cut on. Each
    // recording's own events.tsv counts from that recording's first second: read as it stood, every clip listed what
    // was on screen in every recording at the same local second (09-news: the Game Jam page and the "North Korean fake
    // job" slide under clip 1), and the stamps a frame answer copies pointed at the wrong recording.
    let (event_rows, rows): (Vec<_>, Vec<_>) = all.into_iter().partition(|row| row.is_event());
    let events: Vec<crate::textfmt::FrameEvent> = event_rows
        .into_iter()
        .map(|row| crate::textfmt::FrameEvent {
            start: row.start,
            end: row.end,
            text: row.text,
        })
        .collect();
    let clips = brief_clips(run, &rows, &events);
    crate::produce_upload::brief(&clips, &run.lines, crate::produce_upload::BRIEF_MAX_CHARS)
}

/// Every extracted JPEG this session has, as `(produced-clock moment, file)` pairs.
pub fn frame_images(
    tree: &crate::layout::Tree,
    run: &crate::produce_flow::Run,
) -> Vec<(f64, std::path::PathBuf)> {
    let mut out: Vec<(f64, std::path::PathBuf)> = Vec::new();
    let zero = crate::frames_run::session_zero(tree);
    for seg in run.cut.segs.iter().filter(|seg| seg.ins.is_empty()) {
        for source in run.sources.footage.iter() {
            let dir = tree.frames_dir(&stem_of(source));
            for (seconds, path) in crate::produce_upload_media::listed_frames(&dir, zero) {
                if seconds >= seg.s && seconds < seg.e {
                    out.push((seconds, path));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// F5.6: the run's WORDS half, driven from the page.
pub const UPLOAD_TEXT_KEPT_LOG: &str =
    "    publish: the upload text is already written \u{2014} kept (\u{21bb} beside the title asks again)";

pub fn upload_half(run: &crate::produce_flow::Run) -> Result<(), String> {
    let tree = session_tree();
    let brief = upload_brief_for(&tree, run);
    // The real `youtube` call goes out (§3.9): thinking on, its tools offered, each answered by the
    // rule that owns it. A test replaces the SERVER (the settings' address), never the leg.
    let publish = publish_of_run(run);
    // ONE dial per press (F5.6 S1's "one LLM call"): the legs carry the real leg, so the half asks
    // THAT and hands `walk` the answers it produced rather than making the walk dial a second time
    // for the same brief.
    let legs = upload_legs(&tree, run);
    let nothing_to_make = !publish.own
        && publish.prompt.trim().is_empty()
        && publish.frames.is_empty()
        && !tree.thumbnail_png().is_file();
    let no_words = publish.title.trim().is_empty() && publish.description.trim().is_empty();
    let answers = if crate::publish::is_written(&tree) && !nothing_to_make && !no_words {
        crate::ui::window::log_line(UPLOAD_TEXT_KEPT_LOG);
        crate::produce_upload::Answers::default()
    } else {
        let reply = (legs.ask_model)(&brief)?;
        answers_from(&reply, starts_of(run), |at| nearest_frame(&tree, run, at))
    };
    let mut mats = upload_mats(&legs, run);
    let keep_standing = |_: &crate::project::Publish| Ok(());
    if publish.own && answers.picked_frame.is_none() && tree.thumbnail_plain_png().is_file() {
        mats.own_picture = &keep_standing;
    }
    let outcome = crate::produce_upload::walk(
        &brief,
        &publish,
        &answers,
        &mats,
        crate::ui::window::log_line,
    );
    outcome.error.map_or(Ok(()), Err)
}

pub fn reword_half(run: &crate::produce_flow::Run) -> Result<(), String> {
    let tree = session_tree();
    let brief = upload_brief_for(&tree, run);
    let mut publish = publish_of_run(run);
    let legs = upload_legs(&tree, run);
    let reply = (legs.ask_model)(&brief)?;
    let answers = answers_from(&reply, starts_of(run), |at| nearest_frame(&tree, run, at));
    let answers = crate::produce_upload::Answers {
        title: answers.title,
        description: answers.description,
        ..Default::default()
    };
    if answers == crate::produce_upload::Answers::default() {
        return Err("the model answered with no title and no description".to_string());
    }
    publish.title_seeded = publish.title_seeded && answers.title.is_none();
    let next = crate::produce_upload::apply_text(&publish, &answers);
    (legs.save_publish)(&next)?;
    if !tree.thumbnail_plain_png().is_file() {
        return Ok(());
    }
    let texts = next.texts.clone();
    let print = print_leg(title_band_of(&next), move || texts.clone());
    print("title", std::slice::from_ref(&next.thumb_title))
}

/// ↻ over the thumbnail: ask the model for the picture again, then the run's walk with the stamp
/// forgotten. The prompt decides: a frame it names is taken as it is (nothing drawn), an instruction
/// it writes replaces the one in the box and is drawn. Title and description are not touched. The
/// record goes back as it was if the walk fails: a server that is down must not cost a chosen picture.
pub fn redraw_half(
    run: &crate::produce_flow::Run,
) -> Result<crate::produce_presses::Redrawn, String> {
    let tree = session_tree();
    let found = publish_of_run(run);
    let publish = crate::project::Publish {
        own: false,
        ..found.clone()
    };
    // The model is asked as if no picture had been chosen yet, so it is free to answer either way
    // and whatever it names, even the frame or the instruction already standing, reads as an answer.
    let unchosen = crate::project::Publish {
        own: false,
        prompt: String::new(),
        frames: Vec::new(),
        ..found.clone()
    };
    let ask = upload_ask(
        &tree,
        &unchosen,
        extracted_frames(&tree, run),
        starts_of(run),
        false,
    );
    let reply = ask(&upload_brief_for(&tree, run))?;
    let answered = answers_from(&reply, starts_of(run), |at| nearest_frame(&tree, run, at));
    let answers = crate::produce_upload::Answers {
        instruction: answered.instruction,
        negative: answered.negative,
        picked_frame: answered.picked_frame,
        ..Default::default()
    };
    if answers.picked_frame.is_none() && answers.instruction.is_none() {
        crate::ui::window::log_line(REDRAW_NO_ANSWER_LOG);
    }
    let legs = upload_legs(&tree, run);
    let mut mats = upload_mats(&legs, run);
    mats.stored_stamp = None;
    let outcome = crate::produce_upload::walk("", &publish, &answers, &mats, |line: &str| {
        if !line.is_empty() {
            crate::ui::window::log_line(line);
        }
    });
    if let Some(why) = outcome.error {
        (legs.save_publish)(&found)?;
        return Err(why);
    }
    if outcome.calls.iter().any(|call| call == "draw") {
        Ok(crate::produce_presses::Redrawn::Drawn)
    } else {
        Ok(crate::produce_presses::Redrawn::Taken)
    }
}

/// ↻ over the thumbnail when the model named neither a frame nor an instruction: what stands is used.
pub const REDRAW_NO_ANSWER_LOG: &str =
    "    publish: the model named no frame and no instruction \u{2014} using the images and instruction on the page";

/// The clips the render makes of the run's cut, in its order: "clip n" means the same to the model
/// as in the video.
fn played_clips(run: &crate::produce_flow::Run) -> Vec<crate::cut::Seg> {
    crate::cut_speed_split::sped_cut(&crate::cut::Cut {
        segs: crate::cut::spliced(run.cut.segs.clone()),
        ..run.cut.clone()
    })
}

fn starts_of(run: &crate::produce_flow::Run) -> Vec<f64> {
    played_clips(run).iter().map(|seg| seg.s).collect()
}

/// A segment's length in OUTPUT seconds: rate applied once (`narration::output_seconds`' own rule),
/// with the splice's explicit `dur` winning over the footage span when it has one.
fn output_length(seg: &crate::cut::Seg) -> f64 {
    let raw = if seg.dur > 0.0 {
        seg.dur
    } else {
        (seg.e - seg.s).max(0.0)
    };
    crate::narration::output_seconds(raw, seg.rate)
}

/// The S1 clip list: every kept segment with what was seen and said inside it, on the session
/// clock.
fn brief_clips(
    run: &crate::produce_flow::Run,
    rows: &[crate::textfmt::SessionLine],
    events: &[crate::textfmt::FrameEvent],
) -> Vec<crate::produce_upload::BriefClip> {
    let clips = played_clips(run);
    let mut out = Vec::with_capacity(clips.len());
    let mut at = 0.0;
    for (index, seg) in clips.iter().enumerate() {
        let inside: Vec<&crate::textfmt::FrameEvent> = events
            .iter()
            .filter(|e| overlaps(e.start, e.end, seg.s, seg.e))
            .collect();
        let seen: Vec<String> = inside.iter().map(|e| e.text.clone()).collect();
        // The middle of what the event covers inside this clip, from the clip's start: a frame there shows the event
        // itself, not the fade into it.
        let seen_at: Vec<f64> = inside
            .iter()
            .map(|e| (e.start.max(seg.s) + e.end.min(seg.e)) / 2.0 - seg.s)
            .collect();
        let said: Vec<String> = rows
            .iter()
            .filter(|r| overlaps(r.start, r.end, seg.s, seg.e))
            .map(|r| format!("{}: {}", r.who, r.text))
            .collect();
        out.push(crate::produce_upload::BriefClip {
            number: index + 1,
            at_output: at,
            seconds: output_length(seg),
            session: format!(
                "{}\u{2013}{}",
                crate::tools::mm_ss(seg.s),
                crate::tools::mm_ss(seg.e)
            ),
            seen: if seen.is_empty() {
                vec!["nothing was seen".to_string()]
            } else {
                seen
            },
            seen_at,
            said,
            rate: crate::produce_upload::brief_rate(seg),
            marked: crate::produce_upload::brief_marks(&run.cut.fx, seg),
        });
        at += output_length(seg);
    }
    out
}

fn overlaps(a_s: f64, a_e: f64, b_s: f64, b_e: f64) -> bool {
    a_s < b_e && b_s < a_e
}

/// The name a source's prepare folder is filed under: its base name without the extension.
pub(crate) fn source_stem(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    base.rsplit_once('.')
        .map_or(base, |(stem, _)| stem)
        .to_string()
}

/// Turn the model's reply into the tool answers: tools first if the reply carried them, prose
/// otherwise.
fn answers_from(
    reply: &str,
    starts: Vec<f64>,
    nearest: impl Fn(f64) -> Option<f64>,
) -> crate::produce_upload::Answers {
    if let Some(json) = reply.strip_prefix('{') {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&format!("{{{json}")) {
            return crate::produce_upload::Answers {
                title: string_field(&value, "title"),
                instruction: string_field(&value, "instruction"),
                negative: string_field(&value, "negative"),
                description: string_field(&value, "description"),
                picked_frame: value
                    .get("frame")
                    .and_then(|f| f.as_str())
                    .and_then(|line| crate::produce_details::frame_line(&format!("frame: {line}")))
                    .and_then(|named| crate::produce_details::frame_moment(named, &starts))
                    .and_then(&nearest),
            };
        }
    }
    let (title, thumbnail, description) = crate::produce_upload::peel(reply);
    let picked = thumbnail
        .as_deref()
        .and_then(|line| crate::produce_details::frame_line(frame_body(line)))
        .and_then(|named| crate::produce_details::frame_moment(named, &starts))
        .and_then(&nearest);
    let instruction = if picked.is_some() { None } else { thumbnail };
    crate::produce_upload::Answers {
        title,
        instruction,
        negative: None,
        description,
        picked_frame: picked,
    }
}

fn frame_body(line: &str) -> &str {
    line.strip_prefix("THUMBNAIL:")
        .map(str::trim)
        .unwrap_or(line)
}

fn string_field(value: &serde_json::Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
}

/// The frames actually on disk for this session, as produced-clock moments.
fn extracted_frames(tree: &crate::layout::Tree, run: &crate::produce_flow::Run) -> Vec<f64> {
    let mut out = Vec::new();
    let zero = crate::frames_run::session_zero(tree);
    for seg in &run.cut.segs {
        if !seg.ins.is_empty() {
            continue;
        }
        for source in run.sources.footage.iter() {
            let dir = tree.frames_dir(&source_stem(source));
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                // The one naming rule (`clock::frame_session_seconds`): a frame is named by its
                // real instant, read back as a session second against the session's zero.
                let Some(seconds) = name
                    .strip_suffix(".jpg")
                    .and_then(|stem| crate::clock::frame_session_seconds(stem, zero))
                else {
                    continue;
                };
                // On the session clock, as the frame is named and as every `frame:` entry is read.
                if seconds >= seg.s && seconds < seg.e {
                    out.push(seconds);
                }
            }
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    out
}

fn nearest_frame(
    tree: &crate::layout::Tree,
    run: &crate::produce_flow::Run,
    at: f64,
) -> Option<f64> {
    crate::produce_upload::nearest(&extracted_frames(tree, run), at)
}

pub fn save_publish(
    tree: &crate::layout::Tree,
    publish: &crate::project::Publish,
) -> Result<(), String> {
    crate::publish::save(publish, tree)
}

fn read_picture_stamp(tree: &crate::layout::Tree) -> Option<String> {
    std::fs::read_to_string(tree.thumbnail_stamp())
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|hash| !hash.is_empty())
}

fn write_picture_stamp(tree: &crate::layout::Tree, hash: &str) -> Result<(), String> {
    let path = tree.thumbnail_stamp();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    }
    std::fs::write(&path, format!("{hash}\n")).map_err(|why| format!("{}: {why}", path.display()))
}

/// Load a scripted draw for the next words half on this thread, with no picture: the walk then
/// reports the job finished with no image, exactly as it does for a live server that answers `done`
/// without one.
pub fn set_draw_for_test(draw: DrawSlot) {
    set_draw_picture_for_test(draw, Vec::new());
}

pub fn set_draw_picture_for_test(draw: DrawSlot, png: Vec<u8>) {
    PAGE.with(|ProducePage { draw: cell, .. }| cell.replace(Some((draw, png))));
}

/// Unload a scripted draw: the real submit and poll legs stand again on this thread (a test that
/// dials a fake sd.cpp over HTTP after another check scripted the draw).
pub fn clear_draw_for_test() {
    PAGE.with(|ProducePage { draw: cell, .. }| cell.replace(None));
}

fn scripted_png() -> Option<Vec<u8>> {
    PAGE.with(|ProducePage { draw: cell, .. }| cell.borrow().as_ref().map(|(_, png)| png.clone()))
}

pub type DrawSlot = std::sync::Arc<
    dyn Fn(&serde_json::Value) -> Result<crate::produce_upload::DrawnJob, String> + Send + Sync,
>;

pub(crate) fn carried_draw() -> Option<(DrawSlot, Vec<u8>)> {
    PAGE.with(|ProducePage { draw: cell, .. }| cell.borrow().clone())
}

pub(crate) fn load_draw(carried: Option<(DrawSlot, Vec<u8>)>) {
    if let Some((draw, png)) = carried {
        set_draw_picture_for_test(draw, png);
    }
}

/// The scripted draw leg: the script when one is loaded, otherwise the REAL submit at the address
/// the settings name (§F5.6 S6).
fn draw_leg() -> Box<crate::produce_upload::AskDraw> {
    match PAGE.with(|ProducePage { draw: cell, .. }| cell.borrow().clone()) {
        Some((script, _)) => Box::new(move |body| script(body)),
        None => {
            let tree = session_tree();
            Box::new(move |body| crate::produce_upload_draw::submit(&tree, body))
        }
    }
}

/// The poll leg's cadence (§F5.6 S6) lives inside [`crate::produce_upload_draw::wait_until_done`],
/// which logs each status line as it goes and answers only once the job reports done, so `walk`'s
/// loop sees a finished state on its first ask.
fn poll_leg() -> Box<crate::produce_upload::Poll> {
    match scripted_png() {
        Some(png) => Box::new(move |job| {
            Ok(crate::produce_upload::PollState {
                status: format!("done {}", job.id),
                ahead: 0,
                done: true,
                png: if png.is_empty() {
                    std::fs::read(session_tree().thumbnail_plain_png()).unwrap_or_default()
                } else {
                    png.clone()
                },
            })
        }),
        None => {
            let tree = session_tree();
            Box::new(move |job| {
                crate::produce_upload_draw::wait_until_done(
                    &tree,
                    job,
                    &|| false,
                    crate::ui::window::log_line,
                )
            })
        }
    }
}

/// Put a finished draw's bytes on disk as the plain picture (§F5.6 S6).
fn save_drawn(job: &crate::produce_upload::DrawnJob, png: &[u8]) -> Result<(), String> {
    let path = session_tree().thumbnail_plain_png();
    let bytes: Vec<u8> = if png.is_empty() {
        std::fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?
    } else {
        png.to_vec()
    };
    write_plain(&path, &bytes).map_err(|why| format!("job {}: {why}", job.id))?;
    std::fs::copy(&path, session_tree().thumbnail_png())
        .map(|_| ())
        .map_err(|why| format!("job {}: {why}", job.id))
}

/// The write itself, split out so the folder is created for a project that has never drawn before.
fn write_plain(path: &std::path::Path, png: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    }
    std::fs::write(path, png).map_err(|why| format!("{}: {why}", path.display()))
}

/// The print leg: one pass of words onto the picture, drawn for real (§F5.6 S7).
pub fn print_leg(
    band: TitleBox,
    texts: impl Fn() -> Vec<crate::project::TextMark> + 'static,
) -> Box<crate::produce_upload::PrintWords> {
    Box::new(move |kind: &str, words: &[String]| {
        let tree = session_tree();
        let plain = tree.thumbnail_plain_png();
        if !plain.is_file() {
            return Err("nothing has been drawn to print onto".to_string());
        }
        let out = tree.thumbnail_png();
        let title = if kind == "title" {
            words.join(" ")
        } else {
            String::new()
        };
        crate::produce_upload_print::print_words(&plain, &out, &texts(), &title, &band)
    })
}

/// The title band to print across: the record's own box when its publish state carries one, else
/// the app default `{0.5, 0.25, 1, 0.4}` that `TitleBox::default()` spells. §S3 snapshots the page
/// at the press, so a box dragged since the last write prints where the person sees it rather than
/// where an earlier run left it.
pub fn title_band_of(publish: &crate::project::Publish) -> TitleBox {
    publish.title_box.unwrap_or_default()
}

/// The band the title prints across, for a door that holds no run: the record on disk when it has
/// one, else the app default. The words half never asks this.
fn stored_title_band() -> TitleBox {
    crate::publish::load(&session_tree())
        .ok()
        .and_then(|record| record.title_box)
        .unwrap_or_default()
}

pub fn session_tree() -> crate::layout::Tree {
    crate::layout::Tree::new(crate::startup::open_dir()).unwrap_or_else(|_| {
        crate::layout::Tree::new(std::path::Path::new("session.naivepost"))
            .expect("the name ends in .naivepost")
    })
}

/// The User Context as the window held it when a Produce press was made, with the folder it belongs to. The halves
/// run on a worker, where the window's session cannot be read, and `naivepost.json` lags the window until the next
/// autosave: a context typed just before ▶ or ↻ is still the one the model is given.
static PRESSED_CONTEXT: std::sync::Mutex<Option<(std::path::PathBuf, String)>> =
    std::sync::Mutex::new(None);

/// Note the window's User Context for the run a press is starting. Called on the window's thread, at the press.
pub(crate) fn note_context_at_press() {
    let Some(context) = crate::ui::window_policy::live_user_context() else {
        return;
    };
    if let Ok(mut pressed) = PRESSED_CONTEXT.lock() {
        *pressed = Some((crate::startup::open_dir(), context));
    }
}

/// The User Context for a call about this folder: what the window held at the press, else the file.
fn context_for(tree: &crate::layout::Tree) -> String {
    let pressed = PRESSED_CONTEXT
        .lock()
        .ok()
        .and_then(|pressed| pressed.clone())
        .filter(|(dir, _)| dir == tree.dir())
        .map(|(_, context)| context);
    pressed.unwrap_or_else(|| {
        crate::project::load(tree.dir())
            .map(|project| project.context)
            .unwrap_or_default()
    })
}

pub fn upload_ask(
    tree: &crate::layout::Tree,
    publish: &crate::project::Publish,
    moments: Vec<f64>,
    starts: Vec<f64>,
    edited_by_hand: bool,
) -> Box<crate::produce_upload::AskModel> {
    let tree = tree.clone();
    let publish = publish.clone();
    Box::new(move |brief: &str| {
        // Read at call time, like the interval below: these are the rows the brief was built from,
        // so `get_lines` answers with the same lines the fold dropped rather than a stale copy.
        let rows = crate::textfmt::read_session(&tree.session_tsv()).unwrap_or_default();
        let frames = crate::produce_upload_call::Frames {
            moments: &moments,
            starts: &starts,
            // Read at call time, from the session folder this tree names: Freq is a project field,
            // so a run that started before a Freq change still answers on the grid in force now.
            interval: crate::prepare::MODEL_FRAME_STEP,
            lines: &rows,
        };
        let cancelled = || false;
        let context = context_for(&tree);
        let collected = crate::produce_upload_call::call(
            &tree,
            &context,
            brief,
            &publish,
            &frames,
            edited_by_hand,
            &cancelled,
            crate::ui::window::log_line,
        )?;
        Ok(render_answers(&publish, &collected))
    })
}

pub fn render_answers(
    base: &crate::project::Publish,
    collected: &crate::produce_upload_call::Collected,
) -> String {
    let publish = &collected.publish;
    let mut answer = serde_json::Map::new();
    if publish.title != base.title {
        answer.insert("title".into(), publish.title.clone().into());
    } else if publish.thumb_title != base.thumb_title {
        answer.insert("title".into(), publish.thumb_title.clone().into());
    }
    if publish.own && publish.frames != base.frames {
        if let Some(at) = publish
            .frames
            .first()
            .and_then(|f| f.strip_prefix("frame:"))
        {
            answer.insert("frame".into(), at.into());
        }
    } else if publish.prompt != base.prompt && !publish.prompt.trim().is_empty() {
        answer.insert("instruction".into(), publish.prompt.clone().into());
    }
    if publish.description != base.description {
        answer.insert("description".into(), publish.description.clone().into());
    }
    // The model wrote and repeated what stood: an answer all the same, unlike a call that wrote
    // nothing.
    if answer.is_empty() && collected.wrote {
        answer.insert("title".into(), publish.title.clone().into());
    }
    if answer.is_empty() {
        return String::new();
    }
    serde_json::Value::Object(answer).to_string()
}

/// F5.7: the six page presses, driven through [`crate::produce_presses`].
pub fn legs(
    has_cut: impl Fn() -> bool + 'static,
    rendering: impl Fn() -> bool + 'static,
    container: impl Fn() -> String + 'static,
) -> crate::produce_presses::Legs {
    use crate::produce_presses::Legs;
    // Each reader is shared through an `Rc` before it is captured: an `impl Fn` argument moves into
    // the first closure that takes it, and two of these legs read the same container (the video's
    // name, above all).
    let video_container = std::rc::Rc::new(container);
    let for_video = Rc::clone(&video_container);
    let for_copy = video_container;
    // The page's held state is read through `read_state` directly rather than passed in: it is a
    // thread-local clone, so every closure below can take its own copy of the reader without one
    // move fighting another.
    Legs {
        has_cut: Box::new(has_cut),
        has_video: Box::new(move || session_tree().final_video(&for_video()).is_file()),
        has_picture: Box::new(|| session_tree().thumbnail_png().is_file()),
        rendering: Box::new(rendering),
        // The marked texts, or the title line, depending on which pass `print_order` is on.
        // Whitespace-only entries drop out so an empty box cannot claim a print pass it never had.
        words_of: Box::new(move |kind: &str| match kind {
            "texts" => crate::ui::produce_page::read_state()
                .texts
                .iter()
                .map(|mark| mark.text.clone())
                .filter(|text| !text.trim().is_empty())
                .collect(),
            _ => vec![crate::ui::produce_page::read_state().thumb_title]
                .into_iter()
                .filter(|text| !text.trim().is_empty())
                .collect(),
        }),
        instruction: Box::new(move || crate::ui::produce_page::read_state().instruction),
        // §S3: a press with no run in front of it still reads the record on disk, which is what
        // "the page left it" means.
        print: print_leg(stored_title_band(), || {
            crate::ui::produce_page::read_state().texts
        }),
        encode: Box::new(spawn_argv),
        copy: Box::new(move |file: &str| copy_video_out(file, &for_copy())),
        jpeg_sizes: Box::new(|path: &str| crate::ui::produce_languages::jpeg_export(path).0),
        // Was the run stopped (⏹) rather than did a leg fail?
        was_stopped: Box::new(crate::cancel_leg::cancelled),
        // §F5.7's "clears `own`", gathered by the page that owns the flag
        // (`produce_press_wiring::legs` overrides this default with the real door).
        clear_own: Box::new(|| Ok(())),
        // The F5.6 words half does not count reprint passes here; it reports its own order
        // elsewhere.
        count_prints: false,
    }
}

fn spawn_argv(argv: &[String]) -> Result<(), String> {
    let command = crate::produce_exec::Command {
        step: "transcode",
        log: format!("transcode: {}", argv.join(" ")),
        argv: argv.to_vec(),
    };
    spawn(&command)
}

pub fn jpeg_export(to: &str) -> (Vec<u64>, std::path::PathBuf) {
    let tree = session_tree();
    let out = std::path::PathBuf::from(to);
    // The export folder is not guaranteed to exist yet: a session can export its thumbnail before
    // any encode has written a byte into `produce/`, and ffmpeg will not create a folder for its
    // output.
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|why| format!("{}: {why}", dir.display()))
            .ok();
    }
    let sizes = crate::produce_upload_media::jpeg_ladder(
        &tree.thumbnail_png(),
        &out,
        &crate::produce_runs::JPEG_QUALITIES,
        crate::ui::window::log_line,
    );
    (sizes, out)
}

fn copy_video_out(file: &str, container: &str) -> Result<(), String> {
    let from = session_tree().final_video(container);
    std::fs::copy(&from, file)
        .map(|_| ())
        .map_err(|why| format!("{file}: {why}"))
}

pub fn report(out: &crate::produce_presses::Outcome) {
    if let Some(why) = &out.error {
        crate::ui::window::log_line(&format!("!!! {why}"));
    }
}

/// F5.5 S5: write the `<video>` tag page beside the video.
pub fn tag_page(settings: &crate::project::Produce, language: &str) {
    let tree = crate::layout::Tree::new(crate::startup::open_dir()).unwrap_or_else(|_| {
        crate::layout::Tree::new(std::path::Path::new("session.naivepost"))
            .expect("a session folder")
    });
    let known = crate::roles::languages_or_built_in(
        &crate::settings::from_environment()
            .and_then(|paths| crate::settings::read(&paths).ok())
            .map(|conf| conf.subtitle_languages)
            .unwrap_or_default(),
    );
    crate::produce_tag_page::build_and_write(
        &tree,
        settings.container,
        settings.codec,
        language,
        &known,
        &*crate::produce_tag_page::poster_through(spawn),
        crate::ui::window::log_line,
    );
}
