//! §04-prepare#4-parameters-used — every parameter Prepare may be tuned by, and where its value comes from.
//! Entries are built from the constants the code already uses, so the catalogue holds no numbers of its own.

use naivepost::align;
use naivepost::asr;
use naivepost::cut;
use naivepost::cut_captions;
use naivepost::cut_cards;
use naivepost::cut_clamp;
use naivepost::cut_copy;
use naivepost::cut_effects_pass;
use naivepost::cut_insert;
use naivepost::cut_line;
use naivepost::cut_review;
use naivepost::cut_screen;
use naivepost::cut_select;
use naivepost::cut_speed;
pub use naivepost::cut_speed::short_number as num;
use naivepost::cut_speed_pass;
use naivepost::cut_trim;
use naivepost::diarize;
use naivepost::edges;
use naivepost::frames;
use naivepost::fx_aspect;
use naivepost::fx_audio_shift;
use naivepost::fx_band;
use naivepost::fx_lane;
use naivepost::fx_record;
use naivepost::fx_svg;
use naivepost::fx_text;
use naivepost::fx_volume;
use naivepost::fx_zoom;
use naivepost::hand_edit;
use naivepost::llm_budget;
use naivepost::llm_liveness;
use naivepost::llm_retry;
use naivepost::prepare;
use naivepost::preview;
use naivepost::produce_render;
use naivepost::produce_runs;
use naivepost::produce_screen;
use naivepost::produce_subtitles;
use naivepost::produce_upload;
use naivepost::project;
use naivepost::render_fx;
use naivepost::requests;
use naivepost::roles;
use naivepost::runqueue;
use naivepost::separate;
use naivepost::suggest;
use naivepost::tools::{clips, cutpass, describe, retakes, textedit};
use naivepost::transcribe;
use naivepost::ui;
use naivepost::watchdog;
use naivepost::wave;
use naivepost::word_list;

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub id: &'static str,
    /// §10's spelling of the value: `90, 45, 25`, `2/3`, `-35`, `on`.
    pub spelled: String,
    pub from: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Set per project by the User Context.
    Policy,
    /// §3's fourth home; §10 spells `P.` only for `P.project.frameInterval`, the rest are [`Family::Other`].
    Project,
    /// The Settings dialog / `llm.conf`.
    Machine,
    /// Fixed in code.
    Eng,
    /// An engineering value §10 has no row for.
    Other,
}

pub fn secs(values: &[f64]) -> String {
    values
        .iter()
        .copied()
        .map(num)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn param(id: &'static str, spelled: String, from: &'static str) -> Param {
    Param { id, spelled, from }
}

/// One of §6's colours, spelled as three components (`0.2 0.8 0.3`).
pub fn colour(id: &'static str, rgb: naivepost::ui::cut_colours::Rgb, from: &'static str) -> Param {
    param(id, spell_tint(rgb), from)
}

/// Every parameter Prepare reads, in §4's order.
pub fn prepare() -> Vec<Param> {
    let mut params = vec![
        param(
            "P.policy.minTakeSeconds",
            num(requests::MIN_TAKE_SECONDS),
            "requests::MIN_TAKE_SECONDS",
        ),
        param(
            "P.machine.retakePauseSeconds",
            num(retakes::RETAKE_PAUSE_SECONDS),
            "tools::retakes::RETAKE_PAUSE_SECONDS",
        ),
        param(
            "P.machine.retakeRuns",
            roles::RETAKE_RUNS_POOLED.to_string(),
            "roles::RETAKE_RUNS_POOLED",
        ),
        param(
            "P.machine.retakeReachSeconds",
            num(retakes::RETAKE_REACH_SECONDS),
            "tools::retakes::RETAKE_REACH_SECONDS",
        ),
        param(
            "P.machine.retakeMinSeconds",
            num(retakes::RETAKE_MIN_SECONDS),
            "tools::retakes::RETAKE_MIN_SECONDS",
        ),
        param(
            "P.machine.retakeCeil",
            num(retakes::RETAKE_CEIL),
            "tools::retakes::RETAKE_CEIL",
        ),
        param(
            "P.machine.retakeFragmentSeconds",
            num(retakes::RETAKE_FRAGMENT_SECONDS),
            "tools::retakes::RETAKE_FRAGMENT_SECONDS",
        ),
        param(
            "P.machine.againReachSeconds",
            num(retakes::AGAIN_REACH_SECONDS),
            "tools::retakes::AGAIN_REACH_SECONDS",
        ),
        param(
            "P.machine.seamReachWords",
            textedit::SEAM_REACH_WORDS.to_string(),
            "tools::textedit::SEAM_REACH_WORDS",
        ),
        param(
            "P.machine.seamMaxWords",
            textedit::SEAM_MAX_WORDS.to_string(),
            "tools::textedit::SEAM_MAX_WORDS",
        ),
        param(
            "P.machine.seamCeil",
            num(textedit::SEAM_CEIL),
            "tools::textedit::SEAM_CEIL",
        ),
        param(
            "P.machine.seamSaidAgain",
            num(textedit::SEAM_SAID_AGAIN),
            "tools::textedit::SEAM_SAID_AGAIN",
        ),
        param(
            "P.machine.describeFramesPerReq",
            roles::VISION_FRAMES_PER_CALL.to_string(),
            "roles::VISION_FRAMES_PER_CALL",
        ),
        param(
            "P.machine.describeRecentEvents",
            describe::RECENT_EVENTS.to_string(),
            "tools::describe::RECENT_EVENTS",
        ),
        param(
            "P.machine.describeCtxSegs",
            describe::CTX_SEGS.to_string(),
            "tools::describe::CTX_SEGS",
        ),
        param(
            "P.machine.describeCtxWindowSeconds",
            num(describe::CTX_WINDOW_SECONDS),
            "tools::describe::CTX_WINDOW_SECONDS",
        ),
        param(
            "P.machine.fixBlockLines",
            prepare::FIX_BLOCK_LINES.to_string(),
            "prepare::FIX_BLOCK_LINES",
        ),
        param(
            "P.machine.captionBatch",
            cut_captions::BATCH.to_string(),
            "cut_captions::BATCH",
        ),
        // F0.5's two clocks: no `P.` id in §10, so the bare `machine.` prefix.
        param(
            "machine.checkpointPollMs",
            format!("{} ms", runqueue::CHECKPOINT_POLL.as_millis()),
            "runqueue::CHECKPOINT_POLL",
        ),
        param(
            "machine.progressPulseMs",
            format!("{} ms", runqueue::PROGRESS_PULSE.as_millis()),
            "runqueue::PROGRESS_PULSE",
        ),
        param(
            "machine.hangWatchdogBeatMs",
            format!("{} ms", watchdog::HEARTBEAT.as_millis()),
            "watchdog::HEARTBEAT",
        ),
        param(
            "machine.hangWatchdogSilenceSeconds",
            format!("{} s", watchdog::SILENCE_LIMIT.as_secs()),
            "watchdog::SILENCE_LIMIT",
        ),
    ];
    params.extend(audio());
    params.extend(engineering());
    params
}

fn audio() -> Vec<Param> {
    vec![
        param(
            "P.machine.asrChunkQwenSeconds",
            num(asr::CHUNK_QWEN),
            "asr::CHUNK_QWEN",
        ),
        param(
            "P.machine.asrChunkMaxSeconds",
            num(asr::CHUNK_MAX),
            "asr::CHUNK_MAX",
        ),
        param(
            "P.machine.asrChunkMinSeconds",
            num(asr::CHUNK_MIN),
            "asr::CHUNK_MIN",
        ),
        param(
            "P.machine.alignChunkMaxSeconds",
            num(align::WINDOW),
            "align::WINDOW",
        ),
        param(
            "P.machine.alignChunkMinSeconds",
            num(align::MIN_PIECE),
            "align::MIN_PIECE",
        ),
        param(
            "P.machine.sepChunkMaxSeconds",
            num(separate::CHUNK_MAX_SECONDS),
            "separate::CHUNK_MAX_SECONDS",
        ),
        param(
            "P.machine.silenceThresholdDB",
            num(asr::QUIET_DB),
            "asr::QUIET_DB",
        ),
        param(
            "P.machine.silenceMinSeconds",
            num(asr::QUIET_MIN),
            "asr::QUIET_MIN",
        ),
        param(
            "P.machine.diarWindowsSeconds",
            secs(&roles::DIAR_WINDOWS_SECONDS),
            "roles::DIAR_WINDOWS_SECONDS",
        ),
        param(
            "P.machine.diarHopShare",
            format!("{}/{}", roles::DIAR_HOP_SHARE.0, roles::DIAR_HOP_SHARE.1),
            "roles::DIAR_HOP_SHARE",
        ),
        param(
            "P.machine.anchorPerSeconds",
            num(roles::ANCHOR_PER_SECONDS),
            "roles::ANCHOR_PER_SECONDS",
        ),
        param(
            "P.eng.minAnchorOverlap",
            num(diarize::MIN_ANCHOR_OVERLAP),
            "diarize::MIN_ANCHOR_OVERLAP",
        ),
        param(
            "P.eng.mergeGapSeconds",
            num(transcribe::MERGE_GAP),
            "transcribe::MERGE_GAP",
        ),
        param(
            "P.eng.mergeMaxSeconds",
            num(transcribe::MERGE_MAX_LEN),
            "transcribe::MERGE_MAX_LEN",
        ),
        param(
            "P.eng.mergeMaxWordSeconds",
            num(transcribe::MERGE_MAX_WORD),
            "transcribe::MERGE_MAX_WORD",
        ),
        param(
            "P.eng.mergeNearSeconds",
            num(transcribe::MERGE_NEAR),
            "transcribe::MERGE_NEAR",
        ),
        param(
            "P.eng.turnGapSeconds",
            num(transcribe::TURN_GLUE),
            "transcribe::TURN_GLUE",
        ),
        param(
            "P.eng.asrSampleRate",
            transcribe::SAMPLE_RATE.to_string(),
            "transcribe::SAMPLE_RATE",
        ),
        param(
            "P.eng.asrCutSeekSeconds",
            num(asr::SEEK_MAX),
            "asr::SEEK_MAX",
        ),
        param(
            "P.eng.alignCutSeekSeconds",
            num(align::CUT_SEEK),
            "align::CUT_SEEK",
        ),
        param("P.eng.alignSoundPadSeconds", num(align::PAD), "align::PAD"),
        param(
            "P.eng.partReachSeconds",
            num(naivepost::edges::PART_REACH),
            "edges::PART_REACH",
        ),
        param(
            "P.eng.alignWindowWholeSeconds",
            num(align::WINDOW_WHOLE),
            "align::WINDOW_WHOLE",
        ),
        // A bare number past this ceiling was a sample count that did not say so.
        param(
            "P.eng.alignClipMaxSeconds",
            num(align::PLAIN_AS_SAMPLES),
            "align::PLAIN_AS_SAMPLES",
        ),
        param(
            "P.eng.alignBareWarnSeconds",
            num(align::BARE_WARN),
            "align::BARE_WARN",
        ),
        param(
            "P.eng.alignBareShare",
            num(align::BARE_SHARE),
            "align::BARE_SHARE",
        ),
        param(
            "P.eng.sepLopsidedDB",
            num(separate::LOPSIDED_DB),
            "separate::LOPSIDED_DB",
        ),
    ]
}

fn engineering() -> Vec<Param> {
    vec![
        param(
            "P.eng.frameGridSeconds",
            num(prepare::EXTRACTION_GRID),
            "prepare::EXTRACTION_GRID",
        ),
        param(
            "P.eng.frameWorkersMin",
            frames::WORKERS_MIN.to_string(),
            "frames::WORKERS_MIN",
        ),
        param(
            "P.eng.frameWorkersMax",
            frames::WORKERS_MAX.to_string(),
            "frames::WORKERS_MAX",
        ),
        param(
            "P.machine.sceneThreshold",
            num(frames::SCENE_THRESHOLD),
            "frames::SCENE_THRESHOLD",
        ),
        param(
            "P.machine.sceneMinGapSeconds",
            num(frames::SCENE_MIN_GAP),
            "frames::SCENE_MIN_GAP",
        ),
        param(
            "P.machine.describeFrameWidth",
            frames::LLM_FRAME_WIDTH.to_string(),
            "frames::LLM_FRAME_WIDTH",
        ),
        // §10 gives the kept frames' JPEG quality no id, so it is spelled after the frame-width row.
        param(
            "machine.jpegQuality",
            frames::STORED_FRAME_JPEG_QUALITY.to_string(),
            "frames::STORED_FRAME_JPEG_QUALITY",
        ),
        param(
            "P.eng.keepReachWords",
            hand_edit::KEEP_REACH.to_string(),
            "hand_edit::KEEP_REACH",
        ),
        param(
            "P.eng.joinReachWords",
            textedit::JOIN_REACH_WORDS.to_string(),
            "tools::textedit::JOIN_REACH_WORDS",
        ),
        param(
            "P.eng.restartReachWords",
            textedit::RESTART_REACH_WORDS.to_string(),
            "tools::textedit::RESTART_REACH_WORDS",
        ),
        param(
            "P.eng.restartMinWords",
            textedit::RESTART_MIN_WORDS.to_string(),
            "tools::textedit::RESTART_MIN_WORDS",
        ),
        param(
            "P.eng.repeatSkip",
            naivepost::retakes::REPEAT_SKIP.to_string(),
            "retakes::REPEAT_SKIP",
        ),
        param(
            "P.eng.repeatShare",
            num(naivepost::retakes::REPEAT_SHARE),
            "retakes::REPEAT_SHARE",
        ),
        param(
            "P.eng.wordPadSeconds",
            num(edges::WORD_PAD),
            "edges::WORD_PAD",
        ),
        param(
            "P.eng.edgeReachSeconds",
            num(edges::EDGE_REACH),
            "edges::EDGE_REACH",
        ),
        param(
            "P.eng.lateStampSeconds",
            num(edges::LATE_STAMP),
            "edges::LATE_STAMP",
        ),
        param(
            "P.eng.envelopeWindowSeconds",
            num(edges::ENVELOPE_WINDOW),
            "edges::ENVELOPE_WINDOW",
        ),
        param(
            "P.eng.edgeTailDB",
            num(edges::EDGE_TAIL_DB),
            "edges::EDGE_TAIL_DB",
        ),
        param(
            "P.eng.edgeTailMaxSeconds",
            num(edges::EDGE_TAIL_MAX),
            "edges::EDGE_TAIL_MAX",
        ),
        param(
            "P.eng.troughReachSeconds",
            num(edges::TROUGH_REACH),
            "edges::TROUGH_REACH",
        ),
        param(
            "P.machine.strayWordRatio",
            word_list::STRAY_RATIO.to_string(),
            "word_list::STRAY_RATIO",
        ),
        param(
            "P.machine.strayWordGapSeconds",
            num(word_list::STRAY_GAP_SECONDS),
            "word_list::STRAY_GAP_SECONDS",
        ),
        param(
            "P.eng.dressReachWords",
            word_list::DRESS_REACH_WORDS.to_string(),
            "word_list::DRESS_REACH_WORDS",
        ),
        param(
            "P.eng.respellRunReachWords",
            word_list::RESPPELL_REACH_WORDS.to_string(),
            "word_list::RESPPELL_REACH_WORDS",
        ),
        param(
            "P.eng.maxGain",
            num(fx_record::gain_ceiling()),
            "fx_record::gain_ceiling",
        ),
        param(
            "P.eng.soundDipSeconds",
            num(fx_lane::SOUND_DIP_SECONDS),
            "fx_lane::SOUND_DIP_SECONDS",
        ),
        param(
            "P.eng.effectMinSurvivingSeconds",
            cut_clamp::MIN_SURVIVING_SECONDS.to_string(),
            "cut_clamp::MIN_SURVIVING_SECONDS",
        ),
        param(
            "P.eng.minPieceSeconds",
            num(cut_select::MIN_SECONDS),
            "cut_select::MIN_SECONDS",
        ),
        param(
            "P.policy.minSceneSeconds",
            num(cut_select::MIN_SCENE_SECONDS),
            "cut_select::MIN_SCENE_SECONDS",
        ),
        param(
            "P.policy.insertDefaultSeconds",
            num(cut_insert::DEFAULT_SECONDS),
            "cut_insert::DEFAULT_SECONDS",
        ),
        // §09 §3's patiences: no `P.` row in §10, so the bare `llm.` prefix.
        param(
            "llm.backoffSeconds",
            llm_retry::BACKOFF_SECONDS
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<String>>()
                .join(", "),
            "llm_retry::BACKOFF_SECONDS",
        ),
        param(
            "llm.retrySeconds",
            llm_retry::RETRY_SECONDS.to_string(),
            "llm_retry::RETRY_SECONDS",
        ),
        param(
            "P.eng.llmStallMinutes",
            llm_liveness::STALL_MINUTES.to_string(),
            "llm_liveness::STALL_MINUTES",
        ),
        param(
            "P.eng.llmWholeMinutes",
            llm_liveness::WHOLE_MINUTES.to_string(),
            "llm_liveness::WHOLE_MINUTES",
        ),
        // Spelled plain, no thousands separator.
        param(
            "P.machine.promptMaxChars",
            llm_budget::PROMPT_MAX_CHARS.to_string(),
            "llm_budget::PROMPT_MAX_CHARS",
        ),
    ]
}

/// §05-cut#6-parameters-used, in §6's order. A value §10 gives no `P.` id takes a bare prefix (`preview.`, …).
pub fn cut() -> Vec<Param> {
    vec![
        // Also catalogued for Prepare, which keeps a scene by the same bound.
        param(
            "P.policy.minSceneSeconds",
            num(cut_select::MIN_SCENE_SECONDS),
            "cut_select::MIN_SCENE_SECONDS",
        ),
        param("P.eng.minPieceSeconds", num(cut_select::MIN_SECONDS), "cut_select::MIN_SECONDS"),
        param(
            "P.policy.snapToleranceSeconds",
            num(cutpass::SNAP_TOLERANCE_SECONDS),
            "tools::cutpass::SNAP_TOLERANCE_SECONDS",
        ),
        param(
            "P.policy.reviewPadSeconds",
            num(cut_review::REVIEW_PAD_SECONDS),
            "cut_review::REVIEW_PAD_SECONDS",
        ),
        param(
            "P.policy.reviewAfterSeconds",
            num(cut_review::REVIEW_AFTER_SECONDS),
            "cut_review::REVIEW_AFTER_SECONDS",
        ),
        param(
            "P.policy.targetLengthSeconds",
            format!("{} (none)", num(naivepost::project::Policy::default().target_length_seconds.value)),
            "project::Policy::target_length_seconds",
        ),
        param(
            "P.policy.deadAirMaxSeconds",
            num(suggest::DEAD_AIR_MAX_SECONDS),
            "suggest::DEAD_AIR_MAX_SECONDS",
        ),
        param(
            "P.policy.deadAirKeepSeconds",
            num(suggest::DEAD_AIR_KEEP_SECONDS),
            "suggest::DEAD_AIR_KEEP_SECONDS",
        ),
        param(
            "P.eng.seamMaxSeconds",
            num(suggest::SEAM_MAX_SECONDS),
            "suggest::SEAM_MAX_SECONDS",
        ),
        param(
            "P.policy.shortTargetSeconds",
            num(cutpass::SHORT_TARGET_SECONDS),
            "cutpass::SHORT_TARGET_SECONDS",
        ),
        param("P.policy.maxSpeedRate", num(cutpass::MAX_RATE), "cutpass::MAX_RATE"),
        // F3.9 S5: read from §3.7's tool, the one place 0.3 is written for this rule.
        param(
            "P.policy.captionMinSeconds",
            num(clips::CAPTION_MIN_SECONDS),
            "tools::clips::CAPTION_MIN_SECONDS",
        ),
        param(
            "P.policy.speedGapSeconds",
            num(cut_speed_pass::GAP_SECONDS),
            "cut_speed_pass::GAP_SECONDS",
        ),
        param(
            "effects.proposedRampSeconds",
            num(cut_speed_pass::PROPOSED_RAMP_SECONDS),
            "cut_speed_pass::PROPOSED_RAMP_SECONDS",
        ),
        param(
            "effects.neutralRateTolerance",
            num(cut_speed_pass::NEUTRAL_TOLERANCE),
            "cut_speed_pass::NEUTRAL_TOLERANCE",
        ),
        param(
            "effects.proposedZoomHeight",
            num(cut_effects_pass::ZOOM_HEIGHT),
            "cut_effects_pass::ZOOM_HEIGHT",
        ),
        param(
            "effects.proposedStopFadeSeconds",
            num(cut_effects_pass::STOP_FADE_CAP_SECONDS),
            "cut_effects_pass::STOP_FADE_CAP_SECONDS",
        ),
        // Formula rows: §10 gives no number, so the row is §10's own text and the function that computes it.
        param(
            "P.machine.suggestMinSegments",
            "min(1 + \u{230a}target/30\u{230b}, 4)".to_string(),
            "tools::cutpass::min_segments",
        ),
        param(
            "P.machine.suggestMaxSegments",
            "max(\u{230a}target/5\u{230b}, 40)".to_string(),
            "tools::cutpass::max_segments",
        ),
        param(
            "P.machine.footageWindow",
            "target \u{00d7} [0.6, 1.2] (\u{2264} shortTargetSeconds) else [0.6, 1.5]; ceiling \u{00d7} maxSpeedRate"
                .to_string(),
            "tools::cutpass::footage_window",
        ),
        param(
            "P.policy.insertDefaultSeconds",
            num(cut_insert::DEFAULT_SECONDS),
            "cut_insert::DEFAULT_SECONDS",
        ),
        param(
            "P.eng.soundMinPieceSeconds",
            num(cut_copy::MIN_SOUND_PIECE_SECONDS),
            "cut_copy::MIN_SOUND_PIECE_SECONDS",
        ),
        // F3.2's framing zoom; §10 rows the same constant as `P.eng.aspectStaySeconds` below.
        param(
            "effects.aspectHoldSeconds",
            num(fx_aspect::HOLD_SECONDS),
            "fx_aspect::HOLD_SECONDS",
        ),
        param(
            "P.eng.aspectStaySeconds",
            num(fx_aspect::HOLD_SECONDS),
            "fx_aspect::HOLD_SECONDS",
        ),
        param(
            "effects.defaultRate",
            num(cut_speed::DEFAULT_RATE),
            "cut_speed::DEFAULT_RATE",
        ),
        param(
            "effects.previewRasterPx",
            num(fx_svg::PREVIEW_RASTER_PX),
            "fx_svg::PREVIEW_RASTER_PX",
        ),
        param(
            "effects.defaultGain",
            num(fx_volume::DEFAULT_GAIN),
            "fx_volume::DEFAULT_GAIN",
        ),
        param(
            "effects.volumeMinSeconds",
            num(fx_volume::MIN_SECONDS),
            "fx_volume::MIN_SECONDS",
        ),
        param(
            "effects.audioShiftMaxMs",
            fx_audio_shift::MAX_MS.to_string(),
            "fx_audio_shift::MAX_MS",
        ),
        param(
            "effects.audioShiftMarkSeconds",
            num(fx_audio_shift::MARK_SECONDS),
            "fx_audio_shift::MARK_SECONDS",
        ),
        param(
            "effects.renderZoomFps",
            num(render_fx::ZOOM_GRID_FPS),
            "render_fx::ZOOM_GRID_FPS",
        ),
        param(
            "effects.renderZoomDepthCap",
            num(render_fx::ZOOM_DEPTH_CAP),
            "render_fx::ZOOM_DEPTH_CAP",
        ),
        param(
            "effects.renderTierShortSide",
            render_fx::TIER_SHORT_SIDE.to_string(),
            "render_fx::TIER_SHORT_SIDE",
        ),
        param("card.bakeFps", num(cut_cards::BAKE_FPS), "cut_cards::BAKE_FPS"),
        param(
            "card.canvas",
            format!(
                "{}\u{00d7}{}",
                cut_cards::CANVAS.0,
                cut_cards::CANVAS.1
            ),
            "cut_cards::CANVAS",
        ),
        param("preview.playTickMs", format!("{} ms", preview::TICK_MS), "preview::TICK_MS"),
        param(
            "P.eng.preloadLeadSeconds",
            num(preview::PRELOAD_LEAD_SECONDS),
            "preview::PRELOAD_LEAD_SECONDS",
        ),
        param("preview.cardFps", num(cut_insert::PREVIEW_FPS), "cut_insert::PREVIEW_FPS"),
        param(
            "P.eng.talkPadSeconds",
            num(suggest::TALK_PAD_SECONDS),
            "suggest::TALK_PAD_SECONDS",
        ),
        param("preview.thumbBatch", ui::cut_tracks::THUMB_BATCH.to_string(), "ui::cut_tracks::THUMB_BATCH"),
        param(
            "cut.panedTopPx",
            ui::cut_page_layout::SELF_SPLIT_TOP_PX.to_string(),
            "ui::cut_page_layout::SELF_SPLIT_TOP_PX",
        ),
        param(
            "cut.panedPreviewPx",
            ui::cut_page_layout::SELF_SPLIT_PREVIEW_PX.to_string(),
            "ui::cut_page_layout::SELF_SPLIT_PREVIEW_PX",
        ),
        // Engineering values without `P.` ids, each spelled after §D's name for it.
        param("layout.edgeGrabPx", num(cut_trim::EDGE_GRAB_PX), "cut_trim::EDGE_GRAB_PX"),
        param("layout.picGripPx", num(cut_select::PIC_GRIP_PX), "cut_select::PIC_GRIP_PX"),
        param("layout.snapPx", num(cut_select::SNAP_PX), "cut_select::SNAP_PX"),
        param("layout.lineReachPx", num(cut_line::EDGE_REACH_PX), "cut_line::EDGE_REACH_PX"),
        param("layout.rulerPx", num(cut_trim::RULER_H), "cut_trim::RULER_H"),
        param("layout.selBandPx", num(ui::cut_tracks::SELECTION_BAND_PX), "ui::cut_tracks::SELECTION_BAND_PX"),
        param("layout.effectRowPx", num(fx_lane::lane_height_px(1)), "fx_lane::lane_height_px"),
        param("layout.zoomAtOpen", num(cut_screen::ZOOM_AT_OPEN), "cut_screen::ZOOM_AT_OPEN"),
        param("layout.zoomMaxPps", num(cut_screen::ZOOM_MAX), "cut_screen::ZOOM_MAX"),
        param("layout.zoomStep", num(cut_screen::ZOOM_STEP), "cut_screen::ZOOM_STEP"),
        param("layout.undoDepth", cut::UNDO_DEPTH.to_string(), "cut::UNDO_DEPTH"),
        param("layout.waveCacheMagic", String::from_utf8_lossy(wave::MAGIC).to_string(), "wave::MAGIC"),
        // §6's colours: no `P.` id, so the bare `cut.colour.` prefix.
        colour("cut.colour.keptTint", ui::cut_colours::KEPT_TINT, "ui::cut_colours::KEPT_TINT"),
        colour(
            "cut.colour.keptBorder",
            ui::cut_colours::KEPT_BORDER,
            "ui::cut_colours::KEPT_BORDER",
        ),
        colour(
            "cut.colour.selectionBlue",
            ui::cut_colours::SELECTION_BLUE,
            "ui::cut_colours::SELECTION_BLUE",
        ),
        colour(
            "cut.colour.insertViolet",
            ui::cut_colours::INSERT_VIOLET,
            "ui::cut_colours::INSERT_VIOLET",
        ),
        colour(
            "cut.colour.speedTint",
            fx_lane::bar_colour(naivepost::cut::EffectKind::Speed, false),
            "fx_lane::bar_colour",
        ),
        colour(
            "cut.colour.markInGreen",
            ui::cut_colours::MARK_IN_GREEN,
            "ui::cut_colours::MARK_IN_GREEN",
        ),
        colour(
            "cut.colour.markOutRed",
            ui::cut_colours::MARK_OUT_RED,
            "ui::cut_colours::MARK_OUT_RED",
        ),
        colour(
            "cut.colour.edgeAmber",
            ui::cut_colours::EDGE_AMBER,
            "ui::cut_colours::EDGE_AMBER",
        ),
        colour("cut.colour.ground", ui::cut_colours::GROUND, "ui::cut_colours::GROUND"),
        colour(
            "cut.colour.gutterGround",
            ui::cut_colours::GUTTER_GROUND,
            "ui::cut_colours::GUTTER_GROUND",
        ),
        colour(
            "cut.colour.gutterEdge",
            ui::cut_colours::GUTTER_EDGE,
            "ui::cut_colours::GUTTER_EDGE",
        ),
        colour(
            "cut.colour.bandGround",
            ui::cut_colours::BAND_GROUND,
            "ui::cut_colours::BAND_GROUND",
        ),
        colour(
            "cut.colour.keptEdge",
            ui::cut_colours::KEPT_EDGE,
            "ui::cut_colours::KEPT_EDGE",
        ),
        colour(
            "cut.colour.filmGround",
            ui::cut_colours::FILM_GROUND,
            "ui::cut_colours::FILM_GROUND",
        ),
        colour("cut.colour.slate", ui::cut_colours::SLATE, "ui::cut_colours::SLATE"),
        colour(
            "cut.colour.joinWash",
            ui::cut_colours::JOIN_WASH,
            "ui::cut_colours::JOIN_WASH",
        ),
        colour(
            "cut.colour.joinFrame",
            ui::cut_colours::JOIN_FRAME,
            "ui::cut_colours::JOIN_FRAME",
        ),
        // Last on purpose: `cut_parameters_used` expects `cut.colour.playhead` as the final row.
        colour(
            "cut.colour.playhead",
            ui::cut_colours::PLAYHEAD_RGB,
            "ui::cut_colours::PLAYHEAD_RGB",
        ),
    ]
}

/// §06-effects#6-parameters-used, in §6's order; ids §05 §6 names as well keep their row in [`cut`].
/// §I's `killMin`, `fxMinBand` and `fxGrab` have no constant here and are absent.
pub fn effects() -> Vec<Param> {
    vec![
        param("P.eng.minRate", num(cut_speed::MIN_RATE), "cut_speed::MIN_RATE"),
        param("P.eng.maxRate", num(cut_speed::MAX_RATE), "cut_speed::MAX_RATE"),
        // §10: also the speed clamp floor, so one row serves both.
        param("P.eng.minClipSeconds", num(cutpass::MIN_CLIP_SECONDS), "tools::cutpass::MIN_CLIP_SECONDS"),
        param("P.eng.rampStepSeconds", num(cut_speed::RAMP_STEP_SECONDS), "cut_speed::RAMP_STEP_SECONDS"),
        // One row for a family of kinds: the cell names every constant behind it.
        param(
            "P.policy.effectDefaultSeconds",
            format!(
                "zoom/text/svg {}; stop/speed/volume/label {}",
                num(fx_zoom::DEFAULT_SECONDS),
                num(fx_volume::LINE_SECONDS)
            ),
            "fx_zoom::DEFAULT_SECONDS + fx_volume::LINE_SECONDS",
        ),
        param(
            "P.policy.effectDefaultFades",
            format!(
                "zoom {}; text/svg {}; volume {}; stop {}",
                num(fx_zoom::GLIDE_SECONDS),
                num(fx_text::FADE_SECONDS),
                num(fx_volume::FADE_SECONDS),
                num(cut_speed::STOP_FADE_SECONDS)
            ),
            "fx_zoom::GLIDE_SECONDS + fx_text::FADE_SECONDS + fx_volume::FADE_SECONDS + cut_speed::STOP_FADE_SECONDS",
        ),
        // Spelled twice on purpose (§10, and `effects.proposedZoomHeight` in [`cut`]); one constant.
        param(
            "P.policy.suggestedZoomHeight",
            num(cut_effects_pass::ZOOM_HEIGHT),
            "cut_effects_pass::ZOOM_HEIGHT",
        ),
        // Wording the effects prompt states; what refuses a runaway reply is `P.machine.maxProposedEffects`.
        param(
            "P.policy.decorationDensity",
            "\"three or four per five minutes\"".to_string(),
            "cut_effects_pass::DENSITY_GUIDE",
        ),
        // Counted through `counts_against_effect_cap`, which exempts a whole-segment rate (05-cut#8).
        param(
            "P.machine.maxProposedEffects",
            cut_effects_pass::MAX_PROPOSED_EFFECTS.to_string(),
            "cut_effects_pass::MAX_PROPOSED_EFFECTS",
        ),
        param("effects.zoomFloorSeconds", num(fx_zoom::MIN_SECONDS), "fx_zoom::MIN_SECONDS"),
        param("effects.textMinSeconds", num(fx_text::MIN_SECONDS), "fx_text::MIN_SECONDS"),
        // Not a form floor: below it a drag is a slipped click, and ⏩ Speed falls through to the line.
        param("effects.markedBandMinSeconds", num(cut_speed::MIN_MARKED_SECONDS), "cut_speed::MIN_MARKED_SECONDS"),
        // F3.8: the lane's own thresholds (§A.9), each under the prefix of the rule that reads it.
        param(
            "effects.gripMinPx",
            num(fx_band::GRIP_MIN_PX),
            "fx_band::GRIP_MIN_PX",
        ),
        param(
            "effects.killMinPx",
            num(fx_band::KILL_MIN_PX),
            "fx_band::KILL_MIN_PX",
        ),
        param(
            "effects.formDebounceMs",
            num(fx_band::DEBOUNCE_MS),
            "fx_band::DEBOUNCE_MS",
        ),
        param(
            "machine.holdReleaseSeconds",
            num(fx_band::HOLD_RELEASE_SECONDS),
            "fx_band::HOLD_RELEASE_SECONDS",
        ),
        param(
            "P.eng.effectMinSelectionSeconds",
            num(cut_speed::MIN_MARKED_SECONDS),
            "cut_speed::MIN_MARKED_SECONDS",
        ),
        param("P.eng.effectMinSeconds", num(fx_lane::MIN_BAND_SECONDS), "fx_lane::MIN_BAND_SECONDS"),
        // "snap 8/10 px" is split: 8 px is `layout.snapPx` in [`cut`], 10 px drags a text box over a picture.
        param("layout.gripPx", num(cut_select::GRIP_PX), "cut_select::GRIP_PX"),
        param("effects.snapPx", num(fx_text::SNAP_PX), "fx_text::SNAP_PX"),
        param("effects.textAdvance", num(fx_text::CHAR_ADVANCE_EM), "fx_text::CHAR_ADVANCE_EM"),
        param("effects.textLineHeight", num(fx_text::LINE_HEIGHT_EM), "fx_text::LINE_HEIGHT_EM"),
        param("effects.textAscent", num(fx_text::ASCENT_EM), "fx_text::ASCENT_EM"),
        param("effects.textMinPoints", num(fx_text::MIN_POINTS), "fx_text::MIN_POINTS"),
        param("effects.textMaxLines", fx_text::MAX_LINES.to_string(), "fx_text::MAX_LINES"),
        // §6's "edge dilation" is the radius; darkness and directions are shape, not tuning, so uncatalogued.
        param("effects.edgeRadius", num(fx_text::EDGE_RADIUS_EM), "fx_text::EDGE_RADIUS_EM"),
        param(
            "P.policy.keepSwearing",
            project::Policy::default().keep_swearing.value.to_string(),
            "project::Policy::default — keep_swearing",
        ),
        param(
            "P.policy.language",
            project::Policy::default().language.value,
            "project::Policy::default — language",
        ),
    ]
}

/// §08 Produce's rows (§10): the five numbers that build a cue and the size of one translation request.
pub fn produce() -> Vec<Param> {
    vec![
        param(
            "P.policy.subtitleBreakSeconds",
            num(produce_subtitles::SUBBREAK_SECONDS),
            "produce_subtitles::SUBBREAK_SECONDS",
        ),
        param(
            "P.policy.subtitleRowChars",
            produce_subtitles::ROW_CHARS.to_string(),
            "produce_subtitles::ROW_CHARS",
        ),
        param(
            "P.policy.subtitleMaxSeconds",
            num(produce_subtitles::MAX_SECONDS),
            "produce_subtitles::MAX_SECONDS",
        ),
        param(
            "P.policy.subtitleHoldSeconds",
            num(produce_subtitles::HOLD_SECONDS),
            "produce_subtitles::HOLD_SECONDS",
        ),
        param(
            "P.policy.subtitleMinSeconds",
            num(produce_subtitles::MIN_SECONDS),
            "produce_subtitles::MIN_SECONDS",
        ),
        param(
            "P.machine.translateBatch",
            produce_subtitles::BATCH.to_string(),
            "produce_subtitles::BATCH",
        ),
        param(
            "P.eng.thumbnailJPEGMax",
            produce_runs::JPEG_MAX_BYTES.to_string(),
            "produce_runs::JPEG_MAX_BYTES",
        ),
        param(
            "P.policy.publishWordsSnapPx",
            num(produce_screen::OVERLAY_SNAP_PX),
            "produce_screen::OVERLAY_SNAP_PX",
        ),
        param(
            "P.policy.gameVolume",
            num(project::Produce::default().game_volume),
            "project::Produce::default — game_volume",
        ),
        param(
            "P.eng.loudness",
            loudnorm_spelled(produce_render::LOUDNORM),
            "produce_render::LOUDNORM",
        ),
        param(
            "P.eng.clipLimiter",
            limiter_spelled(),
            "produce_render::LIMITER",
        ),
        param(
            "P.eng.blurSigma",
            blur_sigma_spelled(),
            "produce_render::blur_sigma",
        ),
        param(
            "P.machine.thumbnailLongSide",
            produce_screen::THUMB_LONG_SIDE.to_string(),
            "produce_screen::THUMB_LONG_SIDE",
        ),
        param(
            "P.eng.titleBand",
            title_band_spelled(),
            "project::TitleBox::default",
        ),
        param(
            "P.policy.publishFrames",
            naivepost::produce_upload_frames::SPREAD_COUNT.to_string(),
            "produce_upload_frames::SPREAD_COUNT",
        ),
        param(
            "P.eng.publishMaxFrames",
            produce_screen::MAX_IMAGES.to_string(),
            "produce_screen::MAX_IMAGES",
        ),
        param(
            "P.machine.briefMaxChars",
            produce_upload::BRIEF_MAX_CHARS.to_string(),
            "produce_upload::BRIEF_MAX_CHARS",
        ),
        // §4's engineering sentence: prose in §10, so the bare `produce.` prefix (`params_produce` spells them).
        param(
            "produce.exportLadder",
            crate::common::params_produce::export_ladder(),
            "produce_runs::JPEG_QUALITIES + JPEG_RETRY_LIMIT",
        ),
        param(
            "produce.posterJPEGQuality",
            crate::common::params_produce::poster_quality(),
            "produce_embed::POSTER_QSCALE",
        ),
        param(
            "produce.sdWaitSeconds",
            crate::common::params_produce::sd_timeouts(),
            "bodies::sd_waits",
        ),
        param(
            "produce.seekBeforeInput",
            crate::common::params_produce::seek_rule(),
            "produce_render::SEEK_FLAG + INPUT_FLAG",
        ),
        param(
            "produce.mp4StreamFlags",
            crate::common::params_produce::mp4_flags(),
            "produce_render::MP4_STREAM_FLAGS + MP4_START_FLAGS",
        ),
    ]
}

/// The three numbers of the `loudnorm` filter string the renderer is sent, as §10 spells them.
pub fn loudnorm_spelled(filter: &str) -> String {
    let tail = filter.split("loudnorm=").nth(1).unwrap_or_default();
    // `I=-14:TP=-1.5:LRA=11` → `I -14, TP -1.5, LRA 11`: pairs apart on commas, each value off its key.
    tail.split(':')
        .map(|pair| pair.replace('=', " "))
        .collect::<Vec<_>>()
        .join(", ")
}

/// §10's `−1 dBFS (0.891)`, both from [`produce_render::LIMITER`].
fn limiter_spelled() -> String {
    let amplitude = produce_render::LIMITER
        .split("limit=")
        .nth(1)
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_string();
    // 20·log10(0.891) = −1 dBFS, rounded to the whole decibel §10 writes.
    let db = (20.0 * amplitude.parse::<f64>().unwrap_or(1.0).log10()).round();
    format!("{db} dBFS ({amplitude})")
}

/// §10's `P.eng.titleBand` spelling, `{0.5, 0.25, 1, 0.4}`, from [`project::TitleBox`].
fn title_band_spelled() -> String {
    let band = project::TitleBox::default();
    format!(
        "{{{}, {}, {}, {}}}",
        num(band.cx),
        num(band.cy),
        num(band.wf),
        num(band.hf)
    )
}

/// §10's `0.02·height, min 4`, from both constants [`produce_render::blur_sigma`] reads.
fn blur_sigma_spelled() -> String {
    format!(
        "{}\u{b7}height, min {}",
        num(produce_render::BLUR_SIGMA_FRACTION),
        num(produce_render::BLUR_SIGMA_MIN)
    )
}

pub fn find(id: &str) -> Option<Param> {
    prepare().into_iter().find(|param| param.id == id)
}

/// Which home an id's prefix names, including ids Prepare does not use.
pub fn family(id: &str) -> Family {
    if id.starts_with("P.policy.") {
        Family::Policy
    } else if id.starts_with("P.project.") {
        Family::Project
    } else if id.starts_with("P.machine.") {
        Family::Machine
    } else if id.starts_with("P.eng.") {
        Family::Eng
    } else {
        Family::Other
    }
}

pub fn spell_tint(rgb: naivepost::ui::cut_colours::Rgb) -> String {
    [rgb.0, rgb.1, rgb.2]
        .into_iter()
        .map(|part| {
            let text = format!("{part}");
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        })
        .collect::<Vec<String>>()
        .join(" ")
}
