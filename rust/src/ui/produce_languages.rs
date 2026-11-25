//! F5.4 §S3/§S7/§S9 — the Produce page's Translate row, the render's spawner seam, and the run's words half.

use adw::prelude::*;
use gtk4 as gtk;
use std::rc::Rc;

use crate::produce_screen as screen;
use crate::project::TitleBox;
use crate::ui::produce_page::ProduceState;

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

/// The language joins or leaves `translate`, order kept so the sidecars arrive as the row lists them (§F5.4 S9).
pub fn apply(state: &mut ProduceState, language: &str, on: bool) {
    state.translate.retain(|t| t != language);
    if on {
        state.translate.push(language.to_string());
    }
}

pub fn status_line(language: &str, on: bool) -> String {
    format!("translate {language} {}", if on { "on" } else { "off" })
}

/// The scripted spawner when a test loaded one, otherwise the real [`crate::produce_exec::spawn_tool`].
pub fn spawn(command: &crate::produce_exec::Command) -> Result<(), String> {
    match crate::produce_translate::spawn_for_test() {
        Some(sink) => sink(command),
        None => crate::produce_exec::spawn_tool(command),
    }
}

fn stem_of(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    base.rsplit_once('.')
        .map_or(base, |(stem, _)| stem)
        .to_string()
}

pub fn upload_legs(tree: &crate::layout::Tree, run: &crate::produce_flow::Run) -> Owned {
    let (wide, high) = crate::produce_upload::frame_size_from_aspect(&run.aspect);
    let publish = publish_of_run(run);
    let tree_draw = tree.clone();
    let tree_own = tree.clone();
    let frames = std::rc::Rc::new(frame_images(tree, run));
    let frames_own = std::rc::Rc::clone(&frames);
    let edited_by_hand = publish.own || !publish.prompt.trim().is_empty();
    // Nothing here answers for the model: a test fakes the server at the settings' address, never this leg.
    let ask_model = upload_ask(tree, run, &publish, edited_by_hand);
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
        // `upload_half` already dialled this brief through `legs.ask_model`; the walk must not dial it again.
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
    pub save_publish: Box<crate::produce_upload::SavePublish>,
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

// Named once each so `Owned` reads as a list of doors (clippy's `type_complexity`).
type Nearest = dyn Fn(f64) -> Option<f64>;
type Spread = dyn Fn() -> Vec<String>;
type StampWriter = dyn Fn(&str) -> Result<(), String>;
type Sender = dyn Fn(&crate::project::Publish) -> crate::produce_upload_media::Sent;
type Taker = dyn Fn(&crate::project::Publish) -> Result<(), String>;

pub fn publish_of_run(run: &crate::produce_flow::Run) -> crate::project::Publish {
    run.publish.clone().unwrap_or_default()
}

pub fn upload_brief_for(tree: &crate::layout::Tree, run: &crate::produce_flow::Run) -> String {
    let clips = upload_clips_for(tree, run);
    let context = context_for(tree);
    let system =
        crate::produce_upload_call::system(crate::settings::from_environment().as_ref(), &context);
    let budget = crate::produce_upload_call::brief_budget(&system, &context);
    crate::produce_upload::brief(&clips, &run.lines, budget)
}

pub fn upload_clips_for(
    tree: &crate::layout::Tree,
    run: &crate::produce_flow::Run,
) -> Vec<crate::produce_upload::BriefClip> {
    let all = crate::textfmt::read_session(&tree.session_tsv()).unwrap_or_default();
    // What was seen comes from the session's event rows, on the session clock the clips are cut on; each
    // recording's own events.tsv counts from that recording's first second.
    let (event_rows, rows): (Vec<_>, Vec<_>) = all.into_iter().partition(|row| row.is_event());
    let events: Vec<crate::textfmt::FrameEvent> = event_rows
        .into_iter()
        .map(|row| crate::textfmt::FrameEvent {
            start: row.start,
            end: row.end,
            text: row.text,
        })
        .collect();
    brief_clips(run, &rows, &events)
}

pub fn frame_images(
    tree: &crate::layout::Tree,
    run: &crate::produce_flow::Run,
) -> Vec<(f64, std::path::PathBuf)> {
    let zero = crate::frames_run::session_zero(tree);
    let cameras: Vec<(String, Vec<(f64, std::path::PathBuf)>)> = run
        .sources
        .footage
        .iter()
        .map(|source| {
            let stem = stem_of(source);
            let frames = crate::produce_upload_media::listed_frames(&tree.frames_dir(&stem), zero);
            (stem, frames)
        })
        .collect();
    let kept: Vec<&crate::cut::Seg> = run
        .cut
        .segs
        .iter()
        .filter(|seg| seg.ins.is_empty())
        .collect();
    crate::produce_upload_media::shown_frames(&run.cut, &cameras)
        .into_iter()
        .filter(|(seconds, _)| kept.iter().any(|seg| *seconds >= seg.s && *seconds < seg.e))
        .collect()
}

pub const UPLOAD_TEXT_KEPT_LOG: &str =
    "    publish: the upload text is already written \u{2014} kept (\u{21bb} beside the title asks again)";

/// F5.6: the run's words half, driven from the page.
pub fn upload_half(run: &crate::produce_flow::Run) -> Result<(), String> {
    let tree = session_tree();
    let brief = upload_brief_for(&tree, run);
    let publish = publish_of_run(run);
    // One dial per press (F5.6 S1): the half asks the leg and hands `walk` the answers.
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

/// ↻ over the thumbnail: the model is asked for the picture again, then the walk runs with the stamp forgotten.
/// A named frame is taken as is, an instruction replaces the box's and is drawn. A failed walk restores the record.
pub fn redraw_half(
    run: &crate::produce_flow::Run,
) -> Result<crate::produce_presses::Redrawn, String> {
    let tree = session_tree();
    let found = publish_of_run(run);
    let publish = crate::project::Publish {
        own: false,
        ..found.clone()
    };
    // Asked as if no picture had been chosen, so even what already stands reads as an answer.
    let unchosen = crate::project::Publish {
        own: false,
        prompt: String::new(),
        frames: Vec::new(),
        ..found.clone()
    };
    let ask = upload_ask(&tree, run, &unchosen, false);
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

pub const REDRAW_NO_ANSWER_LOG: &str =
    "    publish: the model named no frame and no instruction \u{2014} using the images and instruction on the page";

fn played_clips(run: &crate::produce_flow::Run) -> Vec<crate::cut::Seg> {
    crate::cut_speed_split::sped_cut(&crate::cut::Cut {
        segs: crate::cut::spliced(run.cut.segs.clone()),
        ..run.cut.clone()
    })
}

fn starts_of(run: &crate::produce_flow::Run) -> Vec<f64> {
    played_clips(run).iter().map(|seg| seg.s).collect()
}

fn output_length(seg: &crate::cut::Seg) -> f64 {
    let raw = if seg.dur > 0.0 {
        seg.dur
    } else {
        (seg.e - seg.s).max(0.0)
    };
    crate::narration::output_seconds(raw, seg.rate)
}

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
        // The middle of what the event covers inside this clip: a frame there shows the event, not the fade.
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

pub(crate) fn source_stem(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    base.rsplit_once('.')
        .map_or(base, |(stem, _)| stem)
        .to_string()
}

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

fn extracted_frames(tree: &crate::layout::Tree, run: &crate::produce_flow::Run) -> Vec<f64> {
    let mut out: Vec<f64> = frame_images(tree, run)
        .into_iter()
        .map(|(at, _)| at)
        .collect();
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

fn draw_leg() -> Box<crate::produce_upload::AskDraw> {
    let tree = session_tree();
    Box::new(move |body| crate::produce_upload_draw::submit(&tree, body))
}

fn poll_leg() -> Box<crate::produce_upload::Poll> {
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

fn write_plain(path: &std::path::Path, png: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    }
    std::fs::write(path, png).map_err(|why| format!("{}: {why}", path.display()))
}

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

/// The record's own box, else the default `{0.5, 0.25, 1, 0.4}`. §S3 snapshots the page at the press, so a box
/// dragged since the last write prints where the person sees it.
pub fn title_band_of(publish: &crate::project::Publish) -> TitleBox {
    publish.title_box.unwrap_or_default()
}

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

/// The User Context at the press: the halves run on a worker, and `naivepost.json` lags until the next autosave.
static PRESSED_CONTEXT: std::sync::Mutex<Option<(std::path::PathBuf, String)>> =
    std::sync::Mutex::new(None);

pub(crate) fn note_context_at_press() {
    let Some(context) = crate::ui::window_policy::live_user_context() else {
        return;
    };
    if let Ok(mut pressed) = PRESSED_CONTEXT.lock() {
        *pressed = Some((crate::startup::open_dir(), context));
    }
}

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
    run: &crate::produce_flow::Run,
    publish: &crate::project::Publish,
    edited_by_hand: bool,
) -> Box<crate::produce_upload::AskModel> {
    let tree = tree.clone();
    let publish = publish.clone();
    let moments = extracted_frames(&tree, run);
    let starts = starts_of(run);
    let clips = upload_clips_for(&tree, run);
    let narration = run.lines.clone();
    Box::new(move |brief: &str| {
        let frames = crate::produce_upload_call::Frames {
            moments: &moments,
            starts: &starts,
            // Freq is a project field, so a run started before a Freq change answers on the grid in force now.
            interval: crate::prepare::MODEL_FRAME_STEP,
            clips: &clips,
            narration: &narration,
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
    // The model repeated what stood: an answer all the same, unlike a call that wrote nothing.
    if answer.is_empty() && collected.wrote {
        answer.insert("title".into(), publish.title.clone().into());
    }
    if answer.is_empty() {
        return String::new();
    }
    serde_json::Value::Object(answer).to_string()
}

pub fn legs(
    has_cut: impl Fn() -> bool + 'static,
    rendering: impl Fn() -> bool + 'static,
    container: impl Fn() -> String + 'static,
) -> crate::produce_presses::Legs {
    use crate::produce_presses::Legs;
    // Shared through an `Rc`: an `impl Fn` moves into the first closure, and two legs read the container.
    let video_container = std::rc::Rc::new(container);
    let for_video = Rc::clone(&video_container);
    let for_copy = video_container;
    Legs {
        has_cut: Box::new(has_cut),
        has_video: Box::new(move || session_tree().final_video(&for_video()).is_file()),
        has_picture: Box::new(|| session_tree().thumbnail_png().is_file()),
        rendering: Box::new(rendering),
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
        print: print_leg(stored_title_band(), || {
            crate::ui::produce_page::read_state().texts
        }),
        encode: Box::new(spawn_argv),
        copy: Box::new(move |file: &str| copy_video_out(file, &for_copy())),
        jpeg_sizes: Box::new(|path: &str| crate::ui::produce_languages::jpeg_export(path).0),
        was_stopped: Box::new(crate::cancel_leg::cancelled),
        clear_own: Box::new(|| Ok(())),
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
    // ffmpeg will not create the export folder, and no encode may have made `produce/` yet.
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
