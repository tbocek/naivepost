# 02 — Services and the tool catalogue

<!-- nav -->
[← 01 The project on disk](01-project-and-files.md) · [↑ Contents](README.md) · [03 The shell →](03-shell.md)

**In depth:** [3.1 Shared](#31-shared) · [3.2 Describe (per chunk of frames)](#32-describe-per-chunk-of-frames) · [3.3 Fix (per block of transcript lines)](#33-fix-per-block-of-transcript-lines) · [3.4 Retake marking](#34-retake-marking) · [3.5 Text edit (per join)](#35-text-edit-per-join) · [3.6 Cut (model-chosen)](#36-cut-model-chosen) · [3.7 Captions / speed / decorations (per clip)](#37-captions--speed--decorations-per-clip) · [3.8 Narration](#38-narration) · [3.9 Upload text and thumbnail](#39-upload-text-and-thumbnail) · [3.10 Translate (per batch of numbered lines)](#310-translate-per-batch-of-numbered-lines)
<!-- /nav -->

## 1. The servers

Every request to any of them — and every web search and page read — is timed and written to the project's `requests.tsv` (new; [09 §10](09-llm-and-tools.md#10-every-request-timed-new)); each server is given one of this app's requests at a time, and requests to different servers run side by side: a narration speaking on audio.cpp while the LLM writes a title, and two LLM jobs take turns, except the text gate's, Describe's and Fix's recordings and translation's batches, which run side by side up to the slots the LLM server reports in its `/health` (`slots`, held to 1–16; no count or one slot is one at a time; [09 §4](09-llm-and-tools.md#4-liveness-and-the-gate-f63)).

| what | default | serves | API |
|---|---|---|---|
| OpenAI-compatible LLM | `http://127.0.0.1:8731` | every text and vision job | `POST /v1/chat/completions` (streaming, tools), `GET /v1/models` |
| audio.cpp | `http://127.0.0.1:8765` (or, below the box, `NAIVEPOST_TTS_URL` then `AUDIOCPP_SERVER`) | speech to text, alignment, diarization, voice separation, text to speech | `GET /health`, `GET /v1/models` (id, family, task), `POST /v1/ui/upload` (raw body, `X-Audiocpp-Filename`), `POST /v1/tasks/run` `{"model","request"}`, `POST /v1/audio/speech`, `POST /v1/tasks/unload_all_models` |
| sd.cpp (sd-server) | `http://127.0.0.1:1234` (or `SD_SERVER` below the settings box) | the thumbnail when one is drawn | `GET /sdcpp/v1/capabilities`, `POST /sdcpp/v1/img_gen` → job id, `GET /sdcpp/v1/jobs/{id}`, `POST /sdcpp/v1/jobs/{id}/cancel` |
| ffmpeg / ffprobe | on PATH (or a configured path; ffprobe from the same folder) | frames, waveforms, cuts, encodes | subprocesses |
| video server (optional, new) | none: no box filled, no smoothing | frame interpolation of a choppy recording's picture ([04 F1.17](04-prepare.md#f117-choppy-video-made-smooth-new-2026-11-13)) | `POST /api/jobs` → job, `PUT /api/jobs/{id}/upload?offset=N`, `GET /api/jobs/{id}`, `GET /api/jobs/{id}/download`, `POST /api/jobs/{id}/cancel`, `DELETE /api/jobs/{id}` |

An empty server box means the loopback default. A host with no scheme is read as `https://host`. Keys are sent as `Authorization: Bearer …` only when non-empty. Every JSON body is sent with `Content-Type: application/json` (the upload's raw body is the one body that is not JSON): the llama.cpp router reads an unlabelled body anyway, but a proxy in front of a model (FastAPI) answers 400 "Input should be a valid dictionary" to the same bytes. An upload's body is the file's own bytes, byte for byte (first rewrite: the file went through a lossy UTF-8 copy, every non-UTF-8 byte became three, and audio.cpp answered 500 "invalid WAV RIFF header" to an ASR chunk 1.9 times its size). The settings file is re-read per request (each URL, key and model id), so a settings change lands on the next request; the LLM server has no env override.

Audio model ids (settings, with defaults): ASR `qwen3-asr`, diarization `sortformer-diar`, TTS `index-tts2`, separation `bs-roformer`, aligner: none by default (any model declared task `align`, preferring `qwen3-aligner`). A missing model is reported with a compiled-in install hint ("the weights install with: docker compose exec audio python3 tools/model_manager_v2.py install <package> --models-root models", package per shipped default: sortformer_diar_4spk_v1_q8_0, bs_roformer_q8_0) — offered only when the configured id is the shipped diarization or separation default; for a hand-picked id the weights would be a guess, and `qwen3-asr` has no package to name. Compiled-in defaults: the four model ids, the aligner preference and the dev-box voices path; no call leaves the machine unless a box points elsewhere. An aligner is chosen by task, not id: the Settings verdict names which of several the run tries first.

Requests ride the run's cancel context, so ⏹ aborts them, with one exception: the sd.cpp submit and poll are sent with no cancel check, so ⏹ is read between two polls, which then sends the job's cancel; a submit or poll already on the wire is not aborted. Aborted means on the wire too: a request waiting for its first byte, reading a reply or sending its body reads the switch every 100 ms and on ⏹ closes its connection and comes back at once, so the server sees the client go and is free for the next request; the call reads as stopped (no retry, its `requests.tsv` row `cancelled`), never as a server that is not answering. §4's give-up closes its connection the same way (first rewrite: the switch was read only before a request went out and after its whole reply was in, so a thinking model streaming a cut, a transcription of an hour or a long line being spoken held the run on "stopping…" until the server finished, and the server kept working for nobody, the next run queuing behind it; 2026-11-25: a synthesis whose wav was still arriving took the stop for "try again" and never came back). Prototype: `/health`, `/v1/models`, `/v1/audio/speech` (a synthesis in flight cannot be stopped), `unload_all_models` and the sd.cpp cancel do not ride it. Requests to the audio and drawing servers have no client timeout (an hour of audio is an hour of work; only the 10 s every request gets to connect), except `unload_all_models` at 20 s (housekeeping), called quietly and best-effort at the end of every run, even one that used no audio, and by diarization when the server has no room ([§2](#2-model-roles-which-job-asks-which-server)). LLM calls have a silence rule (streamed) or a whole-call ceiling ([`09-llm-and-tools.md` §4](09-llm-and-tools.md#4-liveness-and-the-gate-f63)).

## 2. Model roles (which job asks which server)

| job | model | thinking | answers with |
|---|---|---|---|
| speech to text | ASR (audio.cpp) | – | text per chunk (≤ 60 s for qwen3-family, else ≤ 300 s, halved on an out-of-memory answer — "out of memory", "no room", "oom" or "failed to allocate" — down to 20 s) |
| word times | aligner (audio.cpp) | – | start/end per word, the chunk's own words in hand (a window up to P.eng.alignWindowWholeSeconds (100 s) asked whole, halved on an out-of-memory or "max_source_positions" answer; a 500 asked once more) |
| who spoke when | diarization (audio.cpp) | – | speaker turns per window (90 → 45 → 25 s ladder); an ask the server has no room for unloads every audio model and is made once more (">>> [<source>] diarization: the audio server had no room -- unloading its models and asking again") |
| voice split | separation (audio.cpp) | – | voice and rest stems |
| what is on screen | LLM with vision | off | one EVENT per frame + a running STATE, four frames a call |
| clean transcript | LLM | off | the same lines respelled; times and speakers unchanged, enforced |
| joins (markingPass joins) | LLM | on | the words that go at the join, quoted from each side, so the two takes run on as one; only deletions accepted |
| retakes (markingPass retakes) | LLM | off | line numbers of abandoned stretches, three runs pooled |
| model cut (cutMode model) | LLM (+ web tools) | on | segments in session seconds copied off the timeline; three attempts, web tools withdrawn after the first rejected one, thinking off for a retry when the model reasoned and wrote nothing |
| captions, speed, effects | LLM | off | per clip, in the clip's own seconds |
| narration | LLM (+ web tools) → TTS | on | a line per clip with an emotion; spoken in the cloned voice |
| upload text | LLM (+ web tools) | on | title, thumbnail (frame or instruction), description; ↻ over the thumbnail asks it again for the picture alone ([08 F5.7](08-produce.md#f57-page-runs)) |
| thumbnail | sd.cpp | – | an image edited from real frames; only when an instruction exists and no frame was named |
| text gate | decision model (LLM with vision) | off | `judge_text`: did the text change between two frames ([§3.12](#312-text-gate-per-pair-of-frames-f16-s6)) |
| who is who (two cameras or more) | LLM (with vision) | off | `name_speakers`: each speaker's name and camera ([§3.13](#313-who-is-who-once-per-session-f116)) |
| plan: research, outline, script, B-roll, a change (per topic, on the person's press) | LLM (+ firefox) | on | `note_source`, `set_outline`, `set_script`, `write_card` ([§3.14](#314-plan-per-step-of-a-topic)) |
| subtitles in other languages | LLM | off | numbered lines translated, in batches of P.machine.translateBatch per language |

## 3. Tool catalogue (rewrite directive B)

**Prototype:** of everything below only `web_search` and `web_read` exist, offered to the cut, the narration and the upload text; every other job answers with one JSON reply, parsed and re-asked on failure ([`09-llm-and-tools.md` §2](09-llm-and-tools.md#2-tool-protocol-f61)). The rest is the rewrite. Tools are offered per job, each WITH its arguments as a JSON schema (`parameters`: the args of its table below, typed — line, clip and frame numbers integers (but `get_lines`, sharing `get_events`' schema, types its line numbers as numbers; the narration's `get_lines` is offered as `clip`, `from`, `to`), seconds and rates numbers, `calm`/`changed` booleans, `side`/`kind`/`pos` their listed words — and every arg without `?` required). A llama.cpp server builds its reply grammar from that schema, and a tool offered by name alone is answered with `{}`: the first rewrite offered names only, so every call reached its executor with no arguments (probed 2026-10-25). Each result is a short JSON object; problems come back as `{"error": "<one sentence the model can act on>"}` and never end the flow. Numbers the model must not compute are always identifiers from the request (line, clip, frame numbers; offsets as stamped).

### 3.1 Shared

| tool | args | result |
|---|---|---|
| `get_context` | – | the User Context and the policy fields relevant to this job |
| `get_lines` | `from`, `to` (line numbers of the session timeline) | the stamped lines |
| `get_events` | `from`, `to` (session seconds) | EVENT lines in the range |
| `web_search` | `broad`, `medium`, `narrow` | up to 8 hits with snippets (only where the prototype offered it: cut, narrate, upload text); 45 s per call |
| `web_read` | `url` | page text (≤ 6000 bytes); 45 s per call |
| `get_frames` | `clip` or `from`, `to` (session seconds) | that stretch's frames as images, stamped as the request stamps them |
| `finish` | – | ends the job; answers with the job's own check list (below) |

A call may run P.eng.llmToolRounds (8) tool-call rounds; beyond that the step gets no answer from it.

### 3.2 Describe (per chunk of frames)

Reads: none offered (new). Describe is one request per chunk and its message already carries the frames, the STATE, the last EVENT lines, the speech and the User Context. Offered `get_frames`, `get_events`, `get_context` and `speech_around` (first rewrite), the model opened nearly every chunk with one of them, whichever were on offer, and each chunk cost two or three requests (10-interview). A read called anyway is still answered.

| tool | args | result |
|---|---|---|
| `describe_frames` | `events` (one `{frame, text}` for every frame, `frame` 1..n as stamped), `state` | none goes back: the call is the answer, read as the `record_event` a frame and the `set_state` it holds, below; frames it left without an event are asked for again in a new request |
| `record_event` | `frame` (1..n as stamped), `text`, `calm?` (bool) | not offered since 2026-12-02; what a `describe_frames` call, a line of prose and a cached reply are read as: the frame the event landed on and its session second; a frame recorded twice replaces; error when `frame` is not in this batch. It also takes a frame named by its stamped second (`"frame": 1680` for `[+1680.0s] FRAME 1 of 4`) |
| `set_state` | `text` | not offered, as above; empty text clears the state rather than leaving the old one |
| `speech_around` | `from`, `to` (session seconds) | not offered, and not in the catalogue the other jobs draw from; called anyway, every line spoken in that stretch, from every recording — not the brief's two-per-side extract |

One call, offered alone and asked for outright (`tool_choice` required; describe does not think) (new, 2026-12-02; until then `record_event`, `set_state` and `finish` were offered beside a wording that showed EVENT and STATE lines). The model reads the tool as "Write what happens at each frame, and the running state after them.", `events` as "One entry for every frame, in the order the frames came.", `frame` as "The frame's number as printed: FRAME 1 of 4 is 1.", `text` as "What happens at that frame and how hectic or calm it is, or the one word \"same\"." and `state` as "The running state after these frames, at most 50 words." Replayed on 42 recorded requests (115 frames) of six sessions: asked the earlier way 31 came back with an event for every frame and a state; the one call 41, 42 and, in the shipped wording, 42; `record_event` a frame and `set_state` as separate calls 6, the state left out 36 times; lines alone with no tool 42 and 40. A profile's older wording, which still shows the lines, asked with the one call: 42.

`finish`, called anyway, answers with the frames still without an event, plus the batch's first frame if left "same" with no history to be the same as. A reply in prose, as the shipped describe prompt shows it ("EVENT [+14.2s]: …" lines and a "STATE: …" line), is read into the `record_event`/`set_state` calls it stands for: each stamped line to the nearest frame within 1 s of its stamp, otherwise dropped; with no stamps, an "EVENT:" label or the words in front of the STATE line are the first frame's line; nothing labelled records nothing. A label counts only where it starts a line, and of several the last is the answer (drafts come before it); a line read this way is taken only if it reads as a description: not empty, at most 400 characters, no "**". What is not taken leaves its frame open, so the chunk is asked again (first rewrite: "EVENT:" and "STATE:" were found anywhere in the text, so a model that thought in its answer, "**Drafting EVENT:**" … "Final EVENT: …", had its notes written as the event: 10-htlc, 2026-11-13, the one row of a 6 s recording). A reply whose calls record nothing (a bare `finish` beside such text) is read as prose, and so is a cached reply that is not a call list; a reply with both is read text first and calls after, so a call naming a frame of the batch wins and the text fills the frames the calls left without an event (the user's model numbers `record_event` by the frame's seconds, `frame: 22` in a batch of four, which is refused); the reply cached is that merged list, and a cached list is read in the `{"0": name, "1": args}` form it is filed in (first rewrite: read as pairs only, so every replayed tool reply was written "same" throughout) (first rewrite: a prose reply was parsed as a call list and every frame written "same"; a prose reply with a bare `finish` was refused for frames without an event until Prepare failed, 08-dex 2026-10-29, the same shape in 3 of 3 replays). Prototype, all invisible to the model: the stamps come back as prose; each line is snapped to the nearest frame within half an interval and **dropped without a word when further off**; an unparseable offset is dropped silently; a reply with no label at all is filed as the description; a multi-line answer is flattened to one; the batch's first frame is force-written as "Calm; same view." when the model said "same".

### 3.3 Fix (per block of transcript lines)

| tool | args | result |
|---|---|---|
| `fix_line` | `n` (the line's number in the block, as shown), `text` (its cleaned text) | none goes back: the calls are the answer, and a refused block is asked again as a new request with the reason |

One chat call per block (new, 2026-12-02; until then no tool, the block's rows answered back as TSV): the User Context, the context around the block and its rows, numbered, each with its times and speaker (`n⇥start⇥end⇥speaker⇥text`), and the answer is one `fix_line` call a line. The call is asked for outright (`tool_choice` required): the fixer does not think, so nothing is lost by it. The model reads the tool as "Write one line's cleaned text. Call it once for every line, in order.", `n` as "The line's number, as given." and `text` as "That line's cleaned text, and only that line's." A line with no call refuses the answer ("3 of the 4 lines were answered -- call fix_line once for every line, 1 to 4"), as does one called with no text or a number not in the block. A reply that calls nothing and holds the rows as text is read as before, with or without their numbers in front: a server that refuses the `tools` field is asked without it ([09 §2](09-llm-and-tools.md#2-tool-protocol-f61) S5). The cache keys a block on its rows as they were asked before they were numbered, so no project is fixed again for the numbering. Measured on 48 recorded blocks (539 lines) of six sessions, temperature 0: every block whole in each of three runs (the TSV answer 47 of 48; at 0.6, 43 and 44), no line holding its neighbour's words, the text as close to the fix on record as a second asking of the TSV shape; a block takes 22 s for 17. Shapes that did worse: every text in one list, where a sentence slid into the line after it in 3 to 8 blocks with nothing to refuse it by; numbered rows shown without their times (1 block); a call naming its line by its start time (8 blocks answered no line). For a text answer, The enforcement is the prototype's comparison, kept strict: a count, a time (to the hundredth it was sent with) or a speaker that moved, or a row emptied, refuses the answer, and so does a block of six words or more sent back unchanged with no capital or punctuation in any line ("the lines came back exactly as asked, with no capitals or punctuation -- write them as clean text"); unlike the prototype, the refusal's reason is put in front of the model on its one retry, and a block refused twice keeps its ASR lines. The first rewrite offered `fix_line(n, text)`, `flag_line(n, why)`, `get_lines` and `finish` together; on a real model the reads answered nothing, the model answered nothing after them, and the blocks kept the ASR's text. What differs now: one tool, no reads, the call asked for outright, and the rows numbered.

### 3.4 Retake marking

| tool | args | result |
|---|---|---|
| `mark_abandoned` | `from`, `to`, `again` (line numbers; `again` 0 = never picked up) | **ok with the stretch that will actually be removed** — the seconds left after trimming to the words the later take repeats and placing the edges on the audio — plus the running share of the session's speech now marked; or the refusal ("lines a-b say they are said again at line c, which is inside them -- not a mark", out of range, farther than P.machine.retakeReachSeconds, shorter than P.machine.retakeMinSeconds) |
| `unmark` | `from`, `to` | ok |
| `get_lines` | `from`, `to` | the lines again, with the pause before each in seconds — including those under P.machine.retakePauseSeconds, which the brief omits |
| `get_events` | `from`, `to` (session seconds) | the session timeline's EVENT rows in the range, on the clock the lines are stamped on |

No `get_frames`: no picture travels with a retake request (first rewrite: offered and always answered "this request carried no frames to read").

`finish` answers with the total marked against P.machine.retakeCeil, so a model over the ceiling can take some back. Prototype: three identical calls are pooled and deduped; each mark is trimmed to the repeated tail by a fuzzy matcher; a whole take gets `again` rewritten to 0; a rephrase is trimmed to the broken-off fragment; a refused mark is re-heard by a second ASR pass and sometimes resurrected; overlapping marks are merged; over the ceiling **every mark from all three runs is thrown away**. The model is told none of it.

### 3.5 Text edit (per join)

| tool | args | result |
|---|---|---|
| `remove_at_join` | `drop_before`, `drop_after` (the words that go, quoted) | none goes back: the call is the answer, and a refused one is asked again as a new request with the reason ([04 F1.10](04-prepare.md#f110-repair-the-joins)) |

One call, offered alone and left to the model (no `tool_choice`), thinking on (new, 2026-11-30; until then no tool, the same two quotes as one JSON reply). The model reads the tool as "Remove words at the join.", `drop_before` as "The LAST words of BEFORE to remove, copied letter for letter as shown; empty to remove nothing." and `drop_after` as "The FIRST words of AFTER to remove, copied letter for letter as shown; as few as possible, usually empty." A reply that calls nothing and holds `{"drop_before":"…","drop_after":"…"}` in its text is read the same way: the model answered so 31 times of 140, a profile's older wording asks for it, and a server that refuses the `tools` field is asked without it ([09 §2](09-llm-and-tools.md#2-tool-protocol-f61) S5). The cache files the two quotes as that JSON either way. Measured on 70 joins of 11-cloud and 12-admin asked twice (qwen3.8-flash-next, thinking on, 0.6), within one word of the hand cut: 93 of 140, the JSON reply 86 and 89. What did worse and is not done: the call forced (`tool_choice` required), which the server answers without thinking, 64; thinking as the call's first argument with the server's own off, 84, in 12 s a join for 20; the rules in the tool's description instead of the prompt, 87; and the house rules and the request's last line naming the call instead of showing the JSON shape, 81, though every answer then came as a call: the shape shown is the call's arguments, and stays. The app matches each quote bare against the end of BEFORE and the start of AFTER (a quote that starts, on BEFORE, or ends, on AFTER, inside a word-list entry holding several words takes that entry whole: it is timed as one; 09-news, "that. The" refused "The last article…" twice and the sentence stayed in twice) and refuses a quote that does not match, a removal over P.machine.seamMaxWords, or one over P.machine.seamCeil of the words shown, both counting words said only (an entry the fixed transcript left empty is not a word); the counts it finds go through the same ceilings a hand edit's do ([`04-prepare.md` F1.10](04-prepare.md#f110-repair-the-joins)).

First rewrite: `drop_words(side, count)`, `keep_join`, `get_words` offered as tools, the model counting where it now quotes, while the prompt asked for the joined text; the model, told two things, answered nothing usable at 125 of 127 asks on 07-news (2026-10-26), and with a consistent tool prompt it still scored below the quoted answer (15/18 against 17/18). Prototype: the model returned the joined text and the app derived the counts by matching backwards.

### 3.6 Cut (model-chosen)

| tool | args | result |
|---|---|---|
| `add_segment` | `start`, `end` (session seconds copied off lines), `why` | ok with **what the segment became**: the snapped edges and how far each moved, the seconds a mark will take out of it, whether it survives P.policy.minSceneSeconds, and the running footage total against the target window — or the error (no footage under an edge, so the segment would be dropped; past the end, with the mm:ss reading of the model's own number — footage being every filmed run, spoken in or not, so a recording nobody spoke in is footage a segment may sit on (first rewrite: only the runs with words were footage); ends before start; overlaps an added segment) |
| `remove_segment` | `start` | ok |
| `set_speed` | `start`, `rate` | ok with the rate as applied (P.eng.minRate…maxRate, lowered where the clip would otherwise render under P.eng.minClipSeconds) and the resulting on-screen length |
| `cut_status` | – | kept footage so far, the target window, segment count against its floor and ceiling, and the marks and dead air still to come out — the walk-back's own arithmetic over the segments as they stand, so a cut aimed at the target is not cut under it afterwards (first rewrite: both always 0) — the reading `finish_cut` would give, at any time |
| `finish_cut` | – | the whole-cut checks (count within [min, max], footage within the target window) as a problem list, worst first, or ok |

### 3.7 Captions / speed / decorations (per clip)

| tool | args | result |
|---|---|---|
| `add_caption` | `clip`, `start`, `end` (offsets), `text` | ok with the caption as placed — clamped into the clip, with its fades — or error (clip not in this batch; under P.policy.captionMinSeconds; no words) |
| `set_clip_speed` | `clip`, `rate` | ok with the rate as applied and the on-screen length; error when the clip has a caption and the rate is over 1 — the prompt's own rule, enforced again: it MUST be said, not silently dropped |
| `add_effect` | `clip`, `kind` (zoom/stop/volume), `start`, `end`, `gain?`, `closer?`, `glide?`, `keep?` (middle/top) | ok with the effect as placed (clamped into the clip, the app's fades, for a zoom the box used: the model names no box, so it is the frame's middle; the decorations pass then applies a zoom's `closer`, `glide` and `keep`, F3.11); error when the kind is not one of the three, the span is empty, or a volume gain of 1 would do nothing |
| `get_frames` | `clip`, `at?` | the clip's frames — the prototype shows this pass no pictures, and a zoom it proposes is a centred punch-in, as here |

### 3.8 Narration

| tool | args | result |
|---|---|---|
| `write_line` | `clip`, `at` (offset), `text`, `emotion`, `pos?` | ok with **the line as it will play**: where it lands after packing behind the line above (lead, gap, tail), how many words fit against the ceiling, whether the clip will be grown, the schedule slid earlier or the speech sped up to make room — and the emotion resolved into its eight weights; error when the clip is not one given, `pos` is not top/center/bottom, or the emotion is not in the vocabulary |
| `leave_silent` | `clip` | ok |
| `list_emotions` | – | the eight bases with their kin words and the named blends with recipes — the table the prototype keeps to itself |
| `get_lines` | `clip`, `from`, `to` (seconds from the clip's start; all three in the offered schema — first rewrite: offered with the shared `from`/`to` schema, so the model could not name a clip and every read was refused) | the transcript around a clip, beyond the brief's ±P.machine.narrationContextSeconds |
| `describe_insert` | `clip` | what is actually on an inserted card: its text, parameters, length. The prototype passes only the **file name**, so "tier.svg?S=Dust II" is all the writer knows about a full-screen graphic |

`finish` names the clips with no answer and those whose lines will not fit, so they can be rewritten shorter instead of squeezed by the render. Prototype: one JSON answer matched to clips by echoed bounds within 0.5 s, scanning forward; **a single clip skipped, a single echo more than half a second out, or entries out of clip order rejects the whole reply**, three times, then the run fails with nothing written; `pos` outside five known words silently becomes bottom; entries are re-sorted by (clip, offset) though out-of-order clips were just rejected; and the user's hand-made "this clip plays its own audio" list is wiped every run.

### 3.9 Upload text and thumbnail

| tool | args | result |
|---|---|---|
| `set_title` | `text` | ok with the words as printed across the picture and the size they take — or the warning they will overflow the band (over seven words) |
| `set_description` | `text` | ok |
| `pick_frame` | `clip`, `offset` | ok with **the frame actually taken and how far it is from the moment asked for** (frames are offered one a second, `prepare::MODEL_FRAME_STEP`, out of the 250 ms grid; first rewrite: every P.project.frameInterval seconds; the prototype takes the nearest at any distance), and a note that a picked frame means nothing is drawn |
| `set_thumbnail_instruction` | `text`, `negative?` | ok; error when a frame was already picked — instead of the prototype silently clearing one with the other |
| `get_frames` | `clip`, `at?` | the candidate frames, so the picture is chosen by looking, not position — the prototype picks the middles of three equal bands and shows the writer none |
| `get_events` | `from`, `to` (produced seconds) | the clip blocks of that stretch, as `get_lines` reads them — what was on screen is their SEEN lines (first rewrite: offered and answered "no such tool for this job") |

`finish` requires a title and a description. Prototype: the three labelled lines are peeled off the front of prose (at most three, quotes stripped, a first description line under 40 characters ending in a colon dropped); a thumbnail line folding a `frame:` into itself clears the instruction unconditionally; a frame naming a clip not in the cut leaves neither frame nor instruction; a missing title or instruction silently keeps the previous run's.

### 3.10 Translate (per batch of numbered lines)

| tool | args | result |
|---|---|---|
| `translate_lines` | `lines` (one `{n, text}` for every line of the batch) | none goes back: the call is the answer; an entry whose number is not in the batch or whose text is empty is left out, and counts as missing |

One call, offered alone and asked for outright (`tool_choice` required; the translation does not think) (new, 2026-12-02; until then `translate_line(n, text)` and `finish` were offered beside a wording that asked for the numbered lines back as text). The model reads the tool as "Write every line's translation.", `lines` as "One entry for every line, in order.", `n` as "The line's number, as given." and `text` as "That line translated, and only that line." The list is read also when the model wrote it as a JSON string inside the call, as it did in 3 of 8 asks of one batch. A reply that calls nothing and holds `n<TAB>text` lines is read as before, and so is a reply of `translate_line` calls, which a cache from before holds. Replayed on 12 recorded batches (1,687 lines) of several sessions, same model, thinking off: asked the earlier way 5 and 5 batches came back whole (1,669 and 1,668 lines), 94 and 157 lines far longer or shorter than their source, a sign of words moved between lines; text alone with no tool, 2 batches, 171 such lines; one `translate_line` call a line, 9 batches, 63 such lines, at 210 s a batch for 90; the one call, 10 batches (1,681 lines) and, in the shipped wording, 11 (1,686), 30 and 6 such lines, at about 115 s.

The app re-asks once for the numbers still missing, then ships the original text for any still missing — a track is never dropped for one bad line, but the log names the lines still in the other language. Two prototype behaviours the rewrite MUST fix, not keep: the cue's placement tag (`{\an8}`) is sent into the translation as a word and never checked on return, so a model dropping it loses that caption's placement; and the model's line breaks are re-wrapped at P.policy.subtitleRowChars on return, contradicting the prompt asking to keep them.

### 3.11 Policy derivation (once per project, F0.7)

| tool | args | result |
|---|---|---|
| `get_context` | – | the User Context and the fields it may set |
| `set_policy` | `field`, `value`, `because` | ok or error (unknown field, out of range) |

The model reads the User Context, without its script, and sets only the fields it speaks to ("clips under 2 s", "about 12 minutes", "keep the swearing"); every other field keeps its default. The pipeline fields are among them: markingPass ("I read from a script, stumbled and started again" → joins; "a gaming session, cut out the dead stretches" → retakes), cutMode, captionsPass, speedPass, decorationsPass. They decide which flows and jobs run at all. The log says each stored value with its `because`; there is no policy form.

### 3.12 Text gate (per pair of frames, F1.6 S6)

| tool | args | result |
|---|---|---|
| `judge_text` | `changed` (true/false), `what` (one short line) | the verdict is the answer; no result is sent back |

Asked of the decision model (Settings → Decision; empty, the main model) with two frames, FIRST and SECOND, and the [textgate](prompts/textgate.md) prompt. One call per question; an answer without `judge_text`, or a `changed` that is not true or false, is a failed judge (the gate keeps the pixel pass's change). The tool belongs to no job, like §3.11's.

### 3.13 Who is who (once per session, F1.16)

| tool | args | result |
|---|---|---|
| `name_speakers` | `people`: one entry per speaker, each `speaker` (its label, copied), `name` (the person, or their part in the conversation), `camera` (copied; empty when none shows them), `because` (one short line) | the call is the answer; no result is sent back |

Asked of the main model with one frame per camera, thinking off, so the call is required ([04 F1.16](04-prepare.md#f116-who-is-who-new)). A list sent as a JSON string is unpacked. A server that refuses tools is asked again without them and the same object is read from the text. The tool belongs to no job, like §3.11's. Measured on the interview (2026-12-02, 16 asks each way): 16 of 16 right as a call and as JSON text.

### 3.14 Plan (per step of a topic)

| tool | args | result |
|---|---|---|
| `read_source` | `url` | the page's story as text: the largest of its `article`/`main` blocks where one holds 1,500 characters or more, else the whole body, under the page's title; at most 16,000 bytes; a problem is `web_read failed: <reason>` |
| `note_source` | `link` (the source's own), `title`, `facts` (5 to 12 short sentences, numbers, names and dates as the page gives them) | "kept: N facts"; a link the topic does not have yet (a page the search found) becomes a source of it; no link or no facts is refused |
| `set_outline` | `bullets`: each `text` and, optional, `sub` (at most three) | "kept: N bullets"; replaces the outline; an empty list is refused |
| `set_script` | `paragraphs` | "kept: N paragraphs"; replaces the script; an empty list is refused |
| `write_card` | `svg`: one whole file | "kept: it runs N s", the card written into the project's `assets/`, where Cut's Insert opens, as `<project>-<topic>-<n>.svg` under the first `n` from the piece's place that is not taken, so a card already there is never written over, and noted on the piece by the path rule, `project:assets/…`, so it goes where the project goes (new 2026-12-06; first build: beside the project as `<episode title>-<topic>-<place>.svg`, written over, its absolute path kept); a card that breaks the contract is refused with what to fix |

Offered by step ([03 Plan](03-shell.md#5b-profiles-new)): research `read_source`, `web_search`, `note_source`, `finish`; outline `set_outline` alone; script `set_script` alone; a piece of B-roll `write_card` and `finish`; a change in the person's words `read_source`, `web_search`, `note_source`, `set_outline`, `set_script` and `finish`. Asked of the main model with thinking on; an outline and a script end with their one call, research and a change with `finish`. Research, outline, script and a change share one short prompt, with the User Context under it cut where its script starts, and the step's own words end the request (B-roll's system message is its own, below); the request holds the topic (title, the person's input, the ticked sources), the episode's other topics by name, the rules kept (the series' from every episode of it, [03 Plan](03-shell.md#5b-profiles-new)), and what the steps before left: the facts for every step but research, the outline for the script, and the start of the last episode's script for its voice with the script and with a change, which also gets the script as it stands. A research run marks a ticked link it could not read (`web_read failed`) on its source, and clears the mark of one it read. `finish` in research is refused while a ticked source that could be read has no facts ("finish: no note_source yet for <link>…"; one of five was left out on the first run). `read_source` is not `web_read`: that one returns a page's first 6,000 bytes, which on a news page are its menus, tag lists and price tickers (2026-12-03: 6,000 bytes of Cloudflare's blog post held no sentence of the post). Measured on qwen3-next, one topic from five links: research 75 to 104 s (53 to 74 facts, every source kept once `finish` checked), outline 14 s, script 15 s, and 297 s when it had to be asked again for length.

**B-roll** (new 2026-12-03; the person: "I want to be able to describe as a new item a broll, and an animated SVG is created"). One ask a piece. Its system message is B-roll's own prompt followed by the card contract the assets folder carries as `CARDS.md` ([05 F2.12](05-cut.md)), not the script's prompt and not the User Context; the request holds the topic, its facts, its outline, its script ("what is said while it shows") and the person's description. The card is checked as it is kept, and a refusal is the model's to fix in the same ask: the whole file from `<svg` to `</svg>`; `viewBox="0 0 1920 1080"`; no href but `data:`; no `@font-face`; no `{{placeholders}}` (the card is used once); nothing hidden as a plain attribute (`opacity="0"`, `display="none"`, `visibility="hidden"` outside the animation tags), since the file as written is the finished card wherever nothing plays it (the first card drawn was an empty background in every preview); and it moves, as the app's own reader of animations finds it, for 3 to 30 s. Measured on qwen3-next: a timeline card from one sentence in 65 to 75 s, 9 to 10 s long.

## 4. Degraded modes

- No aligner: cut points come off the waveform ("clean wherever there is a silence to cut in, and unable to cut between two words of one breath").
- No firefox, or inside Flatpak: no web tools; the model writes only what the material says.
- sd.cpp down: the render completes; the thumbnail half fails and is logged. A job the server forgot is an ordinary failed poll, "the drawing server at <url> answered <status>" (prototype: "sd.cpp forgot job <id> (<status>) -- it was probably restarted mid-draw" on 404/410); a server reporting no `supported_modes` is assumed able to draw; the Settings test falls back to `/v1/models` to name an OpenAI-shaped tenant of the port.
- An LLM server refusing `tools` (an error on the first round that is not a stop; a `tools` error on a later round fails the call): the job runs as one JSON answer with the prototype's parsers and retry turns.
- Flatpak: no web tools; no desktop entry, icon or MIME package written (the manifest exports them); voices folder in the sandbox's data dir.
- A reply cut off at the token limit: with tools, everything already called stands; a SEGMENTS list (the model cut's answer, [05 F2.14](05-cut.md#f214-suggest-a-cut) S2b) keeps the segments written out in full and is asked for the rest, in chunks (new 2026-11-23, the user: "if its too large, chunk it"; the prototype asked again "with far fewer items", which made a different, shorter cut).

## 5. Details confirmed against the code (verification pass)

- **Request bodies.** `/v1/tasks/run`: ASR `{"audio","language"}`, diarization `{"audio"}`, alignment `{"audio","text","language"}` (`text` with digits said as words in German and English, folded back into the written token on the answer) — `audio` is always the server-side path an upload returned, never local. `/v1/audio/speech`: `{"model","input","voice_ref","language","options"}` with `voice_ref` the uploaded path of `narrate/voice_ref.wav` (re-uploaded before every line: a remembered path dies with a server restart), `options` the emotion vector plus `seed`, `language` = P.policy.ttsLanguage (P.policy.language, as ASR and alignment send; prototype: hard-coded "en"). `img_gen`: `prompt`, `negative_prompt?`, `width?`, `height?`, `seed` (always), `ref_images` (data URLs — an edit model is conditioned on references, not `init_image`), `auto_resize_ref_image` (always), `output_format?`; everything else deliberately left to the server's start-up flags.
- **Diarization reply.** The turns list is read under `speaker_turns` (audio.cpp's nemotron diarizer), `turns`, `speakers` or `diarization`, each turn `start_sample`/`end_sample` (seconds and milliseconds also read) and `speaker_id`: a number, or a name ending in one (`speaker_0` is voice 0, transcribed SPEAKER_00), any other name hashed to a number (first rewrite: `speaker_turns` unknown, so a good answer failed the run with "no speaker turns in it"). A reply with no list but audio.cpp's `timing` is nobody speaking, an empty list: that is how the nemotron diarizer answers silence (probed 2026-10-28: `{"timing":{"wall_ms":15.65}}` on 2.5 s of silence; first rewrite: failed Prepare with "no speaker turns in it"). A reply with neither is the model's failure.
- **sd.cpp waits.** A poll a second, measured from the ask; no client timeout on capabilities, submit, poll or cancel (prototype: 15 s, 60 s, 30 s, 10 s).
- **Settings tests** (thirteen buttons and "Test All", each with its own verdict; [03 F0.13](03-shell.md#f013-tests)): LLM — one completion, `max_tokens` 16, thinking forced off, 60 s; LLM vision — a generated 48 px red square as a data URL, 120 s, passes only if the reply contains "red"; Decision — the text gate's own request; TTS endpoint — `/health` then the catalogue, looking for family `index_tts2` or task `clon`; TTS model, ASR, diarization, separation — one id each against `/v1/models`, checking the declared task; aligner — by task, never by id (a box could only disagree with the server); ffmpeg — the binary found on PATH or as typed, `ffprobe` beside it, then `-filters`/`-encoders` against `rubberband, subtitles, loudnorm, atempo, amix, adelay, alimiter` and `libx264, libx265, aac, libopus`; firefox — `--version`, then a real headless search. `GET /v1/models` on the LLM backs only "Fetch models" (the id has no default and must be one the server lists) and the sd.cpp fallback probe.
- **No Save in Settings.** The file is written 600 ms after the last keystroke and again on close if a write is owed; a save resets the cached TTS model id and the "already listening on" note.

## 6. What waits for what

An overview across the tabs of the servers in §1 at work: what waits for what, what runs side by side, and what memory allows. The flows in [04](04-prepare.md) to [08](08-produce.md) say each step; where the two differ, the flows hold. Nothing is started by the app: running the stack is the stack's job.

### 6.1 The flow

Time runs downward. `│` is a dependency, `‖` marks things that already run at
the same time.

```
PREPARE  ────────────────────────────────────────────────────────────────────
  catalog check                                            audio.cpp
  voice separation (only sources flagged for it)           audio.cpp   sep
        │
        ├─────────────────────────────┐
        │                             │
  frames, per video          ‖   per recording, in turn:
  ffmpeg, sharded                     wav 16k mono          ffmpeg
  over 2–8 workers                    speech to text        audio.cpp  asr
        │                             word alignment        audio.cpp  align
        │                             diarization           audio.cpp  diar
  │                             (window 90/45/25 s, first that fits)
        │                             (2 passes, ffmpeg cuts each window)
        │                             merge into segments   local
        └─────────────┬───────────────┘
                      │  frames AND transcripts
              text gate: did the text on screen change?     LLM (vision)
                      │  picks the frames describe sees
              describe, 4 frames per request                LLM (vision)
                      │  one chunk at a time: each carries the last chunk's STATE
              fix the transcripts, block by block           LLM
                      │  needs the event log and the other mics
              merge → session.tsv                           local
                      │
              which seconds go (the policy's marking pass):  LLM
                joins    → textedit, one call per join, the words that go
                retakes  → retake, 3 identical calls pooled
                      │
CUT  ────────────────────────────────────────────────────────────────────────
  cut from the words: no model at all — every filmed second minus the marks
  cut chosen by the model: cut                              LLM
  then captions → speed → effects, as the policy switches   LLM, in that order
           them on (speed is told what got captioned; effects sees both)
                      │
NARRATE  ─────────────────────────────────────────────────────────────────────
  write the narration, one call                             LLM
                      │
  speak each line, one at a time                            audio.cpp  clon
                      │
PRODUCE  ─────────────────────────────────────────────────────────────────────
  ┌───────────────────────────────┬──────────────────────────────────────┐
  │ upload text (title, thumbnail │ subtitles from the aligned words     │
  │ line, description)      LLM   │        │                             │
  │        │                      │ translate, one call per language LLM │
  │ a frame named → cropped       │        │                             │
  │ locally, no GPU               │ encode every clip, in turn    ffmpeg │
  │ otherwise → draw       sd.cpp │        │                             │
  │                               │ join (stream copy)            ffmpeg │
  │                               │ loudness + mux subs           ffmpeg │
  │                               │ .srt + .vtt per language      local  │
  └───────────────────────────────┴──────────────────────────────────────┘
        the two halves already run side by side; neither reads the other's files
                      │
  poster (the thumbnail, as jpeg) and the <video> tag        local
  written once both halves are in
```

### 6.2 What runs in parallel today

1. **Frames ‖ speech**. Frame extraction is ffmpeg on the CPU, the
   speech track is the GPU server: they do not contend, so they are two
   threads with two progress tracks.
2. **Frame extraction itself** is sharded across a quarter of the CPU threads as workers, clamped to
   2–8, each decoding its own time range of the same file. One worker when
   there are fewer than four frames per worker, or in every-frame mode.
3. **Upload text + thumbnail ‖ the render**. The words half and
   the video half touch no common file, so a model thinking about a title no
   longer leaves the encoder idle.
4. **Text gate, Describe and Fix, one recording per LLM slot; translation, one
   batch per slot.** They run side by side up to the `slots` in the LLM server's
   `/health`; one slot, or none reported, runs them in turn. The Settings row for
   the LLM shows the count.

Everything else is a loop.

### 6.3 What could run in parallel, and what makes it safe

Ordered by what it would actually save on a session like a lecture.

| # | what | why it is safe | what it costs |
|---|---|---|---|
| 1 | **Translation ‖ clip encodes** | The translated `.srt` is only needed by the final mux, which happens after every clip is encoded. Today the translation (LLM, GPU) finishes before the first clip is encoded (ffmpeg, CPU). | On the 10:29 lecture: translate took 3m 03s of a 5m 18s Produce. Nearly all of it is recoverable. |
| 4 | **The retake pool, 3 at once** | The three calls are already identical by design and their answers are pooled. Running them concurrently changes nothing about the result. | With the retakes marking pass only. Cuts that pass to a third of its wall clock. |
| 5 | **Clip encodes, N at a time** | Each clip is its own ffmpeg invocation writing its own file; only the concat list needs them all. | The whole encode is CPU-bound and single-threaded per clip today. |
| 6 | **Diarization ‖ ASR+alignment**, within one recording | Diarization reads the wav and answers turns; it never reads `words.json`. Only the merge into segments needs both. | Both hit audio.cpp, so this only helps if that server will hold two models and serve them at once. |
| 7 | **Speech track, one recording per worker** | Recordings are independent until the merge. | Same caveat as 6 — it is one server, and it is the bottleneck already. |
| 8 | **Caption / speed / effect batches** | Within each pass the batches are independent (5 clips each); the *passes* are not — speed is told what got captioned and effects sees both. | Where the policy switches the passes on. |

### 6.4 What cannot be parallelised

- **Chunks of one recording's description.** Each request carries the previous
  chunk's `STATE` line. That is the whole reason the output reads as *what is
  happening* rather than *what is in this picture*.
- **The four cut passes.** Cut → captions → speed → effects is a chain of
  inputs, not a preference.
- **Prepare's last pass** (textedit / retake) needs the merged timeline, which
  needs every recording's transcript and every video's event log.
- **join and mux** need every clip.

### 6.5 Memory, which is the real limit

Parallelism here is not free: three of the four services want the same GPU and
the same RAM.

- **The LLM server** is the big one. The halogen build this is developed
  against pins about 68 GiB of weights and reserves a KV pool of 524288
  positions; `/health` reports `"slots": 4`, so it will accept four requests at
  once and schedule them itself. Items 2 and 3 of §6.2 and 4 and 8 of §6.3 are all
  "send more than one request" — the server, not the app, decides how well that goes.
- **audio.cpp** loads models lazily and holds a few at a time
  (`max_loaded_models`, `idle_unload_ms` in `config-audiocpp.json` — 3 and five
  minutes in this stack). ASR, align, diar, sep and TTS are five different
  models: running two tasks at once can mean a load and an unload between every
  request, which is slower than doing them in turn. Items 6 and 7 of §6.3 are only
  worth it on a server configured to hold both.
- **sd.cpp** holds whatever model it was started with, for the one thumbnail.
- **ffmpeg** is CPU and memory-cheap, and is the one thing that can always
  overlap with a GPU job — which is what items 1 and 5 of §6.3 exploit, and what the
  two parallel tracks that already exist were built for.

The app unloads the audio models when a run ends (after the
chain's next step has started — the next step usually wants them back).

### 6.6 What is skipped on a re-run

None of the above costs anything if the answer is already on disk. Re-running
is a resume:

| stage | skipped when |
|---|---|
| voice separation | both halves exist |
| frames | `.interval` marker matches the interval and scale |
| wav, ASR, alignment, diarization | `voice16k.wav`, `words.json`, `words.aligned.json`, `turns.json` exist |
| describe | the chunk is already in `events.tsv`; otherwise the request is looked up in `cache/llm/describe` |
| fix | per block, `cache/llm/transcript` |
| textedit / retake / translate | `cache/llm/<step>`, keyed on the whole request (retake also on the run number, so the pool stays a pool) |
| narration TTS | the wav is named after the text, emotion, voice and re-roll |
| upload text | `produce/publish/publish.json` exists |
| thumbnail | `thumbnail.stamp` matches the images, instruction and crop |
| the video | `<name>.stamp` matches the settings, cut, narration wavs and source files |

Two of those are **existence** checks and not input checks: change the ASR
model or the aligner in Settings and Prepare will not redo a recording that has
`words.json` / `words.aligned.json` already. Delete the file to re-run that
stage.

<!-- nav -->
---
[← 01 The project on disk](01-project-and-files.md) · [↑ top](#02--services-and-the-tool-catalogue) · [↑ Contents](README.md) · [03 The shell →](03-shell.md)
<!-- /nav -->
