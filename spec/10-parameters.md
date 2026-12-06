# 10 — Parameters

<!-- nav -->
[← 09 The LLM client, tools, gate, cache, log](09-llm-and-tools.md) · [↑ Contents](README.md) · [11 Flow index and UI flow map →](11-flow-index.md)
<!-- /nav -->

Every prototype constant, with meaning and proposed home ([`00-principles.md` §3](00-principles.md#3-rewrite-directive-a--no-implicit-behaviour)). Values are the prototype's; a "measured" note marks where its comments cite a measurement. Three homes, decided 2026-09-19: **P.policy** (§2) is about the video; the fields §2 names as derived are set per project by the User Context ([F0.7](03-shell.md#f07-derive-the-editing-policy-new)), the rest are defaults fixed in code; **P.machine** (§1) is about this machine and its servers — the dialog's values in `llm.conf`, the values of §1.1 fixed in code; **P.eng** (§5) is fixed in code and cannot be overridden. The test for a row: would two videos on one machine want different values (policy), would two machines (machine), or nobody (eng).

## 1. Machine settings (Settings dialog / llm.conf)

LLM server (empty = `http://127.0.0.1:8731`), LLM model, LLM key, decision model (new, `DECISION_MODEL`: a fast vision model on the same server for F1.6 S6's text gate; empty = the main model judges, the gate always runs); audio.cpp server (8765), key, voices folder (/mnt/models/audiocpp/voices; Flatpak: data home), ASR model (qwen3-asr), diarization model (sortformer-diar), TTS model (index-tts2), separation model (bs-roformer), aligner (none → prefer qwen3-aligner); Timing check (new, `AUDIOCPP_TIMING_MODEL`, the row after the aligner: the speech recognizer that times a word again where the aligner squeezed it at a cut edge, [04 F1.11](04-prepare.md#f111-place-the-edges-of-a-mark); empty = any served model of the Parakeet-TDT family, a typed id = that model when it is served for asr, `none` = no check; its Test says which model it would use, "no Parakeet-TDT model is served … (none is a success)" when none is, or "no timing check" for `none`; tooltip "A speech recognizer that times its own words (Parakeet-TDT, 25 European languages). Where the aligner squeezed a word at a cut edge, Prepare asks it where that word starts. Empty = any Parakeet-TDT model the server serves; none = no check, the word stays as the aligner placed it."); ffmpeg path (empty = PATH; ffprobe beside it); firefox path or "off"; sd.cpp server (1234), key; video server for smoothing choppy recordings (new, `VIDEO_SERVER`; empty = no smoothing, [04 F1.17](04-prepare.md#f117-choppy-video-made-smooth-new-2026-11-13)), key; remembered last project per root; writing the log to a file (new, `LOG_FILE`, off unless ticked). Also in `llm.conf`, no dialog box: `SUBTITLE_LANGUAGES`, the subtitle languages list (empty = en/eng/English, de/deu/German, fr/fra/French). Fixed in code, no box and no `llm.conf` key: P.machine.describeFrameWidth (new; 896 — the width every frame is scaled to before it goes to the vision model, height by aspect: a 16:9 frame is 896×504. A setting of the model, not of the edit: Qwen-VL reads images in 28-px patches and 896 = 32 × 28, so a 16:9 frame is 576 patches with nothing padded; Gemma 3 rescales to 896×896 anyway; Claude, GPT and LLaVA resize or tile to their own sizes, and 896 wide sits inside what they take. Prototype: fixed in code, `scale=896:-2`), and two bounds (new): P.machine.promptMaxChars (120 000, most one request may carry, [`09-llm-and-tools.md` §5](09-llm-and-tools.md#5-context-budgets-new)) and P.machine.briefMaxChars (120 000, the upload brief).

### 1.1 Tuning values (llm.conf only, no dialog box)

How the servers are driven and how the passes are sized: request sizes, windows, ceilings that guard against a bad answer, measured thresholds. About the machine, never the video; every value is a constant in code: nothing reads a `TUNE_<NAME>` entry in `llm.conf`, and the Settings dialog shows none of them. Moved out of the editing policy on 2026-09-19.

| parameter | default | meaning | prototype constant |
|---|---|---|---|
| P.machine.suggestMinSegments | min(1 + ⌊target/30⌋, 4) | fewer is refused | minSuggestSegs |
| P.machine.suggestMaxSegments | max(⌊target/5⌋, 40) | more is refused | maxSuggestSegs |
| P.machine.footageWindow | target × [0.6, 1.2] (≤ shortTargetSeconds) else [0.6, 1.5]; ceiling × maxSpeedRate | accepted footage for a target | suggestWindow, footageWindow |
| P.machine.maxProposedEffects | 1000 | cap on effects per cut reply (effectively none: the prompt decides) | fxMaxProposed |
| P.machine.captionBatch | 5 | clips per caption request | captionBatch |
| P.machine.retakePauseSeconds | 1.5 | a pause worth drawing in the retake brief (measured: 139/141 gaps cluster 0.7–1.1 s) | retakePause |
| P.machine.retakeRuns | 3 | identical retake calls pooled | retakeRuns |
| P.machine.retakeReachSeconds | 180 | max gap between an attempt and its replacement | retakeReach |
| P.machine.retakeMinSeconds | 0.3 | a shorter removal is a breath, not an attempt | retakeMin |
| P.machine.retakeCeil | 0.4 | refused when more than this share of speech is called abandoned | retakeCeil |
| P.machine.retakeFragmentSeconds | 6.0 | longest line still a broken-off fragment (measured: tails under 2 s, longest 5) | retakeFrag |
| P.machine.againReachSeconds | 25 | how much of the later take is read for the repeat | againReach |
| P.machine.seamReachWords | 140 | words shown each side of a join (measured: failures at 63 and 71 abandoned words with 70) | seamReach |
| P.machine.seamReachBackWords | 40 | an earlier take starting within this many of BEFORE's last words is shown in BEFORE, marked, with the reach note (13-news 04:15: 14 of 14 asks, 0 of 20 without) | seamReachBack |
| P.machine.seamMaxWords | 40 | most words a join may remove (words said: an entry the fixed transcript left empty is not counted, here or in seamCeil; 09-dao: a 34-word first take with 12 empty entries counted 46 and was refused) | seamMaxWords |
| P.machine.seamCeil | 0.6 | most of the shown words a join may remove | seamCeil |
| P.machine.seamSaidAgain | 0.55 | how much of a removal from BEFORE past seamMaxWords the take after the join must say again, in order (its content words, three letters or more, as a common subsequence of AFTER's opening): a first take abandoned whole goes however long it is; measured 2026-11-22 over every join of the lecture projects, the eight answers the 40-word maximum refused were restarts said again at 0.58–0.75 (one 0.31) and the 164 joins kept whole scored at most 0.48; a removal that opens where AFTER starts again goes too, said again shorter (2026-12-06: 09-account 9:26 at 0.22, 11-cloud 54:24 at 0.35) | seamSaidAgain |
| P.machine.seamRetries | 1 | a refused join is asked again this many times (new 2026-09-18) | seamRetries |
| P.machine.strayWordRatio | 10 | a word whose loudest moment is under 1/N of its recording's median word is "on no sound" (F1.13; measured: 1 of 18 155 words in three lectures) | strayRatio |
| P.machine.strayWordGapSeconds | 1.0 | …and it must start this long after the word before it | strayGapSeconds |
| P.machine.textEditThinking | on | thinking for the join pass (measured: 15/29 → 20/29 joins right, ~2 min a join) |  |
| P.machine.joinTemperature | 0 | the join pass's temperature, under the 1.0 of the other thinking jobs: a join has one right answer, and at 1.0 the same join came back differently from run to run (09-account, 2026-11-05: lowered to 0.6). Lowered to 0 on 2026-12-05: in whole runs side by side, words off the hand cut at 0 against 0.6: 12-admin 44 against 49, 13-news 9 against 13, 11-cloud 209 against 236, with a narrower spread (183-229 against 177-279); 0.3 came out worse than 0 on all three. It does not repeat exactly: the server's batching still flips a close answer. It is part of the join's cache key |  |
| P.machine.fixTemperature | 0 | the transcript fixer's temperature, under the 0.6 of the other execute jobs: repairing a heard line has one right answer, and sampling lost it now and then (10-api, 2026-11-22: "und mit warrants" came back as "Varints" in 6 of 8 asks at 0.6 and in 8 of 8 at 0; the run had kept "warnts", and the join then cut the words as a stumble); it is part of the block's cache key |  |
| P.machine.describeFramesPerReq | 4 | frames per vision request | framesPerReq |
| P.machine.describeRecentEvents | 3 | previous EVENT lines carried along | recentEvents |
| P.machine.describeCtxSegs | 2 | speech context: segments per side per source | ctxSegs |
| P.machine.describeCtxWindowSeconds | 10 | speech context: window per side per source | ctxWindow |
| P.machine.describeFrameWidth | 896 | width the frames sent to the describe model are scaled to, once, into `.llmframes/` (the stored frames stay full size); 896 px sits inside what the Prepare models take | new |
| P.machine.sceneThreshold | 1.0 | scdet score, on the 4-per-second stream, over which a frame starts a new scene (measured: 6 of 8 slide changes found; the source-rate pass found 3) | new |
| P.machine.sceneMinGapSeconds | 0.5 | scene changes nearer than this merge into the first | new |
| P.machine.fixBlockLines | 25 | transcript lines per fixer request | fixBlock |
| P.machine.fixContextSeconds | 5 | cross-source grounding window | ±5 s |
| P.machine.fixTries | 2 | attempts per block | try < 2 |
| P.machine.asrChunkQwenSeconds | 60 | ASR chunk for qwen3 | asrChunkQwen |
| P.machine.asrChunkMaxSeconds | 300 | ASR chunk for other models | asrChunkMax |
| P.machine.asrChunkMinSeconds | 20 | shortest ASR chunk | asrChunkMin |
| P.machine.silenceThresholdDB | −35 | silencedetect threshold | asrQuietDB |
| P.machine.silenceMinSeconds | 0.4 | silencedetect minimum | asrQuietMin |
| P.machine.diarWindowsSeconds | 90, 45, 25 | window ladder (measured: 90 passes, 150 fails) | diarWins |
| P.machine.diarHopShare | 2/3 | pass 1's stride as share of the window (each voice need only be seen once) | diarHopShare |
| P.machine.anchorPerSeconds | 12 | seconds of each voice in the anchor, at the 90 s window (a quarter of the window at the lower rungs) | anchorPer |
| P.machine.alignChunkMaxSeconds | 60 | alignment window | alignChunkMax |
| P.machine.alignChunkMinSeconds | 15 | shortest alignment window | alignChunkMin |
| P.machine.sepChunkMaxSeconds | 300 | separation chunk | sepChunkMax |
| P.machine.narrationContextSeconds | 4 | transcript rows joining a clip's brief | ±4 s |
| P.machine.refWantSeconds | 14 | automatic voice reference: length wanted | refWant |
| P.machine.refTakeMax | 3 | automatic voice reference: takes joined | refTakeMax |
| P.machine.translateBatch | 150 | lines per translation request — new; prototype sent all |  |
| P.machine.promptMaxChars | 120 000 | most characters of text one request may carry (images not counted); a request over it is refused, never sent ([09 §5](09-llm-and-tools.md#5-context-budgets-new)) | new |
| P.machine.briefMaxChars | 120 000 | the upload brief's bound (F5.6 S1), never more than the request has left beside the system message, the User Context and 24 000 characters for reads: over it every clip folds to its first lines, fewer until it fits, and the model reads the rest with `get_lines` | new |
| P.machine.thumbnailLongSide | 1280 |  | pubLongSide |

## 2. Editing policy (project; derived from the User Context by F0.7; else defaults)

What the finished video is like: lengths, silences, budgets, what runs. One row per parameter; chapters cite the first column. F0.7 derives seven fields, stored per project in `naivepost.json` with their `source`: markingPass, cutMode, captionsPass, speedPass, decorationsPass, targetLengthSeconds, language. narrationRewrite and keepSwearing are stored in the same block, but no derivation sets them, so they change only by editing the file. gameVolume is stored in the `produce` block and set on the Narrate page; ttsLanguage is language. Every other row is a constant in code, not per project and with no `POLICY_<NAME>` override. Prototype constant named for cross-checking ([`inventory/`](inventory)).

| parameter | default | meaning | prototype constant |
|---|---|---|---|
| P.policy.targetLengthSeconds | 0 (none) | finished length the cut aims at | ctxLength regex over the context |
| P.policy.language | en | the language the recordings are spoken in, as its code (two or three lower-case letters: en, de, fr): what ASR and alignment are told and what the voice speaks. Said in the User Context, set by F0.7 like every field here | the Language box on Prepare (`Project.Language`) |
| P.policy.shortTargetSeconds | 60 | a target up to this is a format (footage window narrows to ×[0.6, 1.2]); above it a wish | shortTarget |
| P.policy.minTakeSeconds | 2.0 | a shorter recording is a start/stop: written up as silence, no server asked | shortTake |
| P.policy.minSceneSeconds | 1.0 | shortest stretch worth suggesting, keeping or copying | minSegLn |
| P.policy.snapToleranceSeconds | 5.0 | how far a suggested edge may move to a word edge / silence / picture change inside a silence | snapTol |
| P.policy.deadAirMaxSeconds | 8.0 | a longer silence inside a clip is cut out | deadAirMax |
| P.policy.deadAirKeepSeconds | 0.5 | the beat left where dead air was cut, and the most the cut waits after a full stop ([05 F2.14](05-cut.md) S2b) | deadAirKeep |
| P.policy.maxSpeedRate | 4.0 | fastest dull footage may play to meet a target | maxSpeedRate |
| P.policy.speedGapSeconds | 4.0 | same-rate stretches nearer than this merge | speedGapMin |
| P.policy.captionMinSeconds | 0.3 | a shorter caption is dropped | caption floor |
| P.policy.effectDefaultSeconds | zoom/text/svg 3; stop/speed/volume/label 2 | length of an effect placed by hand |  |
| P.policy.effectDefaultFades | zoom 1; text/svg 0.3; volume 0.25; stop 0.5 | fade of an effect placed by hand |  |
| P.policy.suggestedZoomHeight | 0.6 | a proposed zoom's height fraction, centred | fxFrom |
| P.policy.reviewPadSeconds | 10 | ▶✂✂ plays this much before each join | reviewPad |
| P.policy.reviewAfterSeconds | 5 | ▶✂✂ plays this much after each join (new 2026-11-26, the person: half of the 10 s it played before) | (none) |
| P.policy.insertDefaultSeconds | 4 | length of a still/card with no length of its own | insDefault |
| P.policy.narrationMinWords | 8 | per-clip word floor | narrBudget |
| P.policy.narrationRewrite | off | ▶ on Narrate rewrites the lines that exist too; off: only clips without one get a line (new; prototype: always every line) |  |
| P.policy.narrationMaxWords | 30 | per-clip word ceiling | narrBudget |
| P.policy.narrationWordsPerSecond | 0.75 | words a clip second affords | narrBudget |
| P.policy.ttsLanguage | P.policy.language | prototype hard-coded "en" |  |
| P.policy.narratorSlots | 4 |  | narratorSlots |
| P.policy.gameVolume | 0.22 | game audio under the narration | GameVol |
| P.policy.subtitleBreakSeconds | 0.6 | cue building: a pause that breaks a cue | subBreak |
| P.policy.subtitleRowChars | 42 | cue building: characters per row | subRowChars |
| P.policy.subtitleMaxSeconds | 6 | cue building: longest cue | subMax |
| P.policy.subtitleHoldSeconds | 1.2 | cue building: hold | subHold |
| P.policy.subtitleMinSeconds | 0.8 | cue building: shortest cue | subMin |
| P.policy.publishFrames | 3 | first-run frames | defPubFrames |
| P.policy.publishWordsSnapPx | 10 | how near a dragged box on the thumbnail comes to the picture's or another box's edge or middle before it snaps there, pixels of the drawn picture (first rewrite: a 30 px grid was listed here that no drag used) | |
| P.policy.keepSwearing | true | caption cleaning rule; the rule itself is in the prompt, and nothing in code reads this field | captionSystem |
| P.policy.decorationDensity | "three or four across five minutes of finished video" | from the effects prompt | fxRules |
| P.policy.markingPass | retakes | which Prepare marking pass runs: joins ([F1.10](04-prepare.md#f110-repair-the-joins)), retakes ([F1.9](04-prepare.md#f19-mark-retakes)) or none — from the User Context | styleRead/styleMoments |
| P.policy.cutMode | model | how Suggest builds the cut: words (derived from the marked text, no model) or model | styleRead/styleMoments |
| P.policy.cameraLeadSeconds | 0.3 | the camera changes this long before the new speaker's first word ([05 F2.15](05-cut.md#f215-the-camera-follows-the-speaker-new)); new, a constant for now |  |
| P.policy.interjectionSeconds | 1.5 | a shorter stretch of talk inside the other's does not take the picture ([05 F2.15](05-cut.md#f215-the-camera-follows-the-speaker-new)); new, a constant for now |  |
| P.policy.minShotSeconds | 2.5 | no shot shorter than this is made by the camera rule ([05 F2.15](05-cut.md#f215-the-camera-follows-the-speaker-new)); new, a constant for now |  |
| P.policy.captionsPass | off (on when the User Context asks for captions; first rewrite: on, so a context-less project got captions burned over its clips) | whether [F3.9](06-effects.md#f39-captions-proposed-by-the-model-after-the-cut) is called at all | new |
| P.policy.speedPass | on | whether [F3.10](06-effects.md#f310-speeds-proposed-by-the-model) is called at all | new |
| P.policy.decorationsPass | on | whether [F3.11](06-effects.md#f311-decorations-proposed-by-the-model) is called at all | new |

## 3. Project settings (tab controls)

(Copy sources is gone: every added file is copied in, and `reference_sources` stays in the project file read by nothing, [01 §2](01-project-and-files.md#2-naivepostjson). Narration on/off is gone: there is no narration switch, [07 §1](07-narrate.md#1-screen); P.project.frameInterval is gone with Freq: describe sees the text gate's changes and a heartbeat of 20 s that doubles up to 160 s while nothing changes, the longest a change may go unseen, [04 F1.6](04-prepare.md#f16-frames-per-video) S6; first rewrite: stops 0.25 to 5, default 1; prototype: the extraction interval, stops 0, 0.1, 0.2, 0.5, 1 … 5), the User Context; encoder settings (mp4, h264, CRF 24, slow (prototype: veryslow), 1080, 30 fps, 128 kbit/s, subtitles none, no languages, mono off (VFR gone, [08 §1](08-produce.md#1-screen)), blurred edges on); publish state; aspect (source).

## 4. Prompts

system, describe, fix, retake, textedit, cut, captions, speed, effects, narrate, translate, youtube ([`prompts/`](prompts)); new: policy, [textgate](prompts/textgate.md) (F1.6 S6's judge, asked of the decision model). Thinking on for textedit, cut, narrate, youtube; off elsewhere. What a step sends is, for a project using a profile with a section for the step, that section in place of the shipped wording, else the shipped wording ([03 §5b](03-shell.md#5b-profiles-new)); per-machine prompt files are no longer read.

## 5. Engineering constants (fixed in code)

Those the chapters cite by name:

| constant | value | meaning |
|---|---|---|
| P.eng.catalogReuseSeconds | 300 | how long one audio.cpp model list answers the recordings of a Prepare (the aligner's choice): asked once a stretch, not once a recording (10-api, 2026-11-22: 132 requests in one Prepare) |
| P.eng.llmToolRounds | 8 | tool rounds per call (`09` [F6.1](09-llm-and-tools.md#2-tool-protocol-f61)) |
| P.eng.llmAttempts | 3 | validation attempts per job (cut, narrate, upload text) |
| P.eng.llmStallMinutes | 5 | a streamed call with no byte for this long is given up |
| P.eng.llmWholeMinutes | 10 | ceiling on an unstreamed call |
| P.eng.llmTailChars | 90 (360 kept) | heartbeat tail shown / kept of a streaming tail |
| P.eng.searchHits | 8 | hits per web query |
| P.eng.preloadLeadSeconds | 3 | preview: how far ahead the next clip is opened (tolerance 0.01 s) |
| P.eng.frameGridSeconds | 0.25 | extraction grid, restarted at every scene change: at the deepest zoom (240 px/s) one frame is 60 px, so the picture band has no black gaps (new) |
| P.eng.audiocppUnloadSeconds | 20 | the only deadline on an audio.cpp call (`unload_all_models`) |
| P.eng.breathVoiceDB | 17 | the breath after a full stop ends where sound within this much of the last word's peak comes back ([05 F2.14](05-cut.md) S2b) (new, 2026-11-15) |
| P.eng.squeezedShare | 0.35, from 4 letters | a word with less of the time its letters take at the speaker's pace is timed again by the speech recognizer at a cut edge ([04 F1.11](04-prepare.md#f111-place-the-edges-of-a-mark)) (new, 2026-11-15) |
| P.eng.retimeLateSeconds | 0.4 | the first removed word after kept speech, heard by the speech recognizer starting more than this after its aligned start: the kept word before runs up to where it is heard (new 2026-11-26, 12-admin 0:58) | (none) |
| P.eng.retimeMovedFarSeconds | 1.0 | a squeezed word heard this much earlier than aligned takes its end from the sound as well as its start, sought forward to the first P.eng.soundPauseSeconds of quiet ([04 F1.11](04-prepare.md#f111-place-the-edges-of-a-mark)) (new, 2026-11-29, 11-cloud 13:17) |
| P.eng.soundPauseSeconds | 0.25 | a quiet under the room's floor this long ends a word: longer than the gap between two words said together (F1.11, with retimeMovedFarSeconds) (new, 2026-11-29) |
| P.eng.joinFragmentWords | 12 | a take of at most this many words with text between two joins is a fragment: the join before it is shown AFTER through to where the take after it starts ([04 F1.10](04-prepare.md#f110-repair-the-joins)) (new, 2026-11-29, 11-cloud 102:36) |
| P.eng.stutterPerMinute | 3 | visible freezes a minute from which a recording is said to stutter, and from which its fillable ones are smoothed ([04 F1.6](04-prepare.md#f16-frames-per-video) S7, F1.17) (new, 2026-11-15) |
| P.eng.smoothMaxSeconds | 0.25 | the longest freeze the frame-interpolation service is asked to fill (F1.17 S2) (new, 2026-11-15) |
| P.eng.freezeSeconds | 0.1 – 1 | a visible freeze's length: shorter is not seen, longer is a still picture (F1.6 S7) |
| P.eng.freezeChange | 3 of 255, at 480 wide | the largest change at which a frame shows nothing new; a jump is 2 × the median of the 10 new frames before (F1.6 S7) |

The rest, by area:
Window minimum 1240×900 (opens at it, never smaller; everything fits at it); log heights 220 open, the body kept at 60 at least (TODO(spec): the 110 collapsed figure has no constant in the code; collapsed is the run bar row plus the log header, [03 §1](03-shell.md#1-the-window)); autosave 2 s; settings debounce 600 ms; typing debounce 400 ms; hang watchdog 200 ms / 3 s; tabGap 6, headSlack 90, name 28 chars (TODO(spec): not found as constants; the header title is sized by `header_title`'s natural 14 characters at about 8 px each); progress pulse 150 ms; checkpoint poll 200 ms; error tail 400 chars; log dir listing cap 12; frame extraction workers clamp(CPU/4, 2, 8), frame count round(length/interval), a lone last frame folded into the chunk before it, quality -q:v 2; ffprobe cache by path+size+mtime, fps window 1..240; timeline: ruler 16, selection band 22, effects row 26, gutter 30, thumb height 40..160 (64 at open, steps ×4/3 and ÷3/4), zoom 4 → 240 px/s (4 at open), zoom step 1.25, fold gutter 30 px with fold/kill/hear/selection minimum widths derived from the grab reaches, selection band ground 0.16 and floor 0.04 s, tick steps, pan viewW/8, grab reaches 6/8/9/10/12 px, drag slop 4, scrub throttle 90 ms, tick 100 ms, preload lead 3 s, preload tolerance 0.01 s, thumb batch 6, card preview 8 fps / 960 px / 48 textures, svg preview 512 px, waveform 200 buckets/s from the 16 kHz voice decode, line save 1 s, scrollbar gear 40 px, undo depth 50, colours; effect bars: label sizing 10 word / 5 number chars, text height 62, ends become handles from 30 px, row packing gives width from 0.4 s, hold slack 1/24 s; Narrate take band: ruler 12, lane 56, max 200 px/s, click slop 3 px; publish page: icon 22 px, box min 28, mono line 20; tier card: 6 slots, top 180, row 140, box 124, chips 338/244/230/108, pad 14; dual-mono: envelope average ≤ 1.0 and max ≤ 8 bytes also read as one lane; progress shares: Prepare inputs 0.3 (separation 0.1 of it), Suggest choose 0.7, Narrate write 0.5; text metrics 0.58 / 1.25 / 0.95 / 7 pt / 12 lines, edge dilation 0.08 / 0.85 / 16; card canvas 1920×1080 and timings, bake 25 fps; sd.cpp timeouts 15/60/30/1/10 s; web search 8 hits / 6000 chars / 15 s render / 45 s call / 15 s boot; LLM tokens 65536/8192, tool rounds 8, backoff 5 s–4 min, stall 5 min, whole 10 min, heartbeat 1 min, tail 90 chars, preview 110 chars; cache and log formats; TTS cache key format (frozen: changing it re-speaks every project).

### 5.1 Fixed in code, formerly listed as policy

Consequences of a format, a server, a standard or a measurement: nothing a user or a machine should set. Not in `llm.conf`. Moved on 2026-09-19.

| constant | value | meaning | prototype constant |
|---|---|---|---|
| P.eng.minPieceSeconds | 0.04 | shortest remainder a removal may leave (about a frame) | minPieceLn |
| P.eng.minClipSeconds | 0.5 | shortest clip the render makes; also the speed clamp floor | minClipLn |
| P.eng.talkPadSeconds | 0.2 | how close to a word still counts as inside it | talkPad |
| P.eng.seamMaxSeconds | 1.5 | a hole the model left between segments closes when somebody talked in it | seamMax |
| P.eng.suggestFallbackSegments | 20 | denominator for a reply whose segments have no readable end (progress only) | cut.go suggestMaxSegs |
| P.eng.effectMinSurvivingSeconds | 1.0 | a clamped effect band shorter than this is dropped | clampFxToSegs |
| P.eng.minRate | 0.05 | speed effect clamp, floor | fxMinRate |
| P.eng.maxRate | 100 | speed effect clamp, ceiling | fxMaxRate |
| P.eng.rampStepSeconds | 0.6 | one stair of a speed ramp on screen (measured: what renders) | rampStep |
| P.eng.maxGain | 10 | volume effect ceiling (playbin's own) | fxMaxGain |
| P.eng.effectMinSeconds | 0.1 | shortest an effect band may be dragged down to | cut_fx.go 0.1 |
| P.eng.effectMinSelectionSeconds | 0.2 | timeline needed under the band before ⏩ Speed treats it as a chosen stretch | cut_fx.go 0.2 |
| P.eng.aspectStaySeconds | 1.0 | length of the staying zoom an aspect change places | cut_fx.go 1.0 |
| P.eng.soundDipSeconds | 0.15 | fade down into a sound close and back out (short enough not to hear, long enough not to click) | sndDip |
| P.eng.soundMinPieceSeconds | 0.05 | under this a sound-over piece is not worth a segment of its own | sndMinLn |
| P.eng.repeatSkip | 3 | fuzzy repeat match: words skipped | repeatSkip |
| P.eng.repeatShare | 0.7 | fuzzy repeat match: share that must match | 0.7 |
| P.eng.dressReachWords | 8 | how far ahead in the transcript a word is sought when dressing aligner output | retake.go dressReach |
| P.eng.respellRunReachWords | 6 | max distance between two spellings of one stretch before the re-dressing walk gives up | subwords.go runReach |
| P.eng.wordPadSeconds | 0.08 | room a cut leaves a word | wordPad |
| P.eng.edgeReachSeconds | 0.8 | envelope-only edge placement: search reach | retake_edge |
| P.eng.edgePadSeconds | 0.05 | edge placement: how far past the trough's floor the edge stands (envelope-only and word-fenced) | retake_edge |
| P.eng.lateStampSeconds | 0.6 | envelope-only edge placement: how late a stamp may be | retake_edge |
| P.eng.envelopeWindowSeconds | 4 | envelope searched each side of a stamp (±400 buckets) | retake_edge.go 400 |
| P.eng.edgeTailDB | 12 | word-fenced edge placement: tail threshold | retake_edge |
| P.eng.edgeTailMaxSeconds | 0.25 | word-fenced edge placement: longest tail | retake_edge |
| P.eng.troughReachSeconds | 0.4 | word-fenced edge placement: how far the first trough is looked for | retake_edge |
| P.eng.joinReachWords | 3 | dedupe across a cut | joinReach |
| P.eng.restartReachWords | 60 | how far back before a cut, in kept words, a restart is looked for (new) | (none) |
| P.eng.restartMinWords | 5 | fewest words the take after a cut must open with, said already before it, to count as a restart (new; over the 22 lecture projects even 3 found only the one real restart) | (none) |
| P.eng.keepReachWords | 200 | backward match look-back | keepReach |
| P.eng.asrSampleRate | 16000 | the rate ASR and diarization are trained on; everything resampled to it | sampleRate |
| P.eng.asrCutSeekSeconds | 20 | how far a chunk cut slides to a silence | asrCutSeek |
| P.eng.mergeGapSeconds | 0.7 | transcript segment building: gap that ends a segment |  |
| P.eng.mergeMaxSeconds | 12 | transcript segment building: longest segment |  |
| P.eng.mergeMaxWordSeconds | 2 | transcript segment building: longest word |  |
| P.eng.mergeNearSeconds | 1 | transcript segment building: near join |  |
| P.eng.anchorMinSeconds | 4 | speech that makes a slot count as a voice | anchorMin |
| P.eng.anchorCutSeconds | 0.3 | shortest stretch of one voice worth cutting into the anchor | anchorCut |
| P.eng.minAnchorOverlap | 0.5 | anchor-block overlap to claim a slot | minAnchorOv |
| P.eng.turnGapSeconds | 0.5 | gap that ends a turn | diarTurnGap |
| P.eng.alignCutSeekSeconds | 4 | how far an alignment cut slides to a silence | alignCutSeek |
| P.eng.alignSoundPadSeconds | 0.25 | sound kept around an alignment piece | alignSoundPad |
| P.eng.partReachSeconds | 0.08 | how far either side of an aligned boundary between two touching words the place they part is looked for (one step of the aligner's grid; new) | (none) |
| P.eng.alignWindowWholeSeconds | 100 | longest alignment window asked about whole (new): qwen3-aligner timed 61-107 s windows with nothing lost and refused 118 s and more ("max_source_positions"), which is answered like no room, by halving | (prototype: windows of 60 s, `alignChunk`) |
| P.eng.alignClipMaxSeconds | 120 | sanity ceiling on a returned second: past it, the number was not seconds | alignClipMax |
| P.eng.alignBareWarnSeconds | 10 | voiced audio under no word before a warning | alignBareWarn |
| P.eng.alignBareShare | 0.08 | share of voiced audio under no word before a warning | alignBareShare |
| P.eng.frameWorkersMin | 2 | fewest frame extraction workers | |
| P.eng.frameWorkersMax | 8 | most frame extraction workers | |
| P.eng.sepCutSeekSeconds | 20 | how far a separation cut slides to a silence | sepCutSeek |
| P.eng.sepLopsidedDB | 10 | a stem this much quieter is dropped | sepLopsidedDB |
| P.eng.narrationLeadSeconds | 0.3 | line packing: lead | narrLead |
| P.eng.narrationGapSeconds | 0.3 | line packing: gap between lines | narrGap |
| P.eng.narrationTailSeconds | 0.2 | line packing: tail | narrTail |
| P.eng.narrationMaxExtendSeconds | 4 | fitting: most a clip is extended for its line | maxExtend |
| P.eng.narrationMaxTempo | 1.25 | fitting: fastest a line is spoken | maxTempo |
| P.eng.narrationRunInSeconds | 3 | audition lead-in | narrRunIn |
| P.eng.speechCharsPerSecond | 15 (8..28) | spoken-length estimate: default, floor, ceiling | speechRate |
| P.eng.emotionAlpha | 0.85 | TTS judge path | emoAlpha |
| P.eng.refMinTakeSeconds | 5 | automatic voice reference: shortest take | refMinLen |
| P.eng.refPadSeconds | 2 | automatic voice reference: pad | refPad |
| P.eng.refMinWordsPerSecond | 1.5 | automatic voice reference: a slower take is not speech | refMinRate |
| P.eng.refSampleRate | 48000 | voice reference write rate (above it ffmpeg writes WAVE_FORMAT_EXTENSIBLE, which the server refuses) | narrate_voice.go 48000 |
| P.eng.takeMinSeconds | 0.4 | shortest hand-picked take | takeMin |
| P.eng.pitchRangeSemitones | −6..+6, step 0.5 |  | pitchRange |
| P.eng.refLoudness | I −16, TP −1.5, LRA 7 | reference levelling | refLoud |
| P.eng.loudness | I −14, TP −1.5, LRA 11 | final mix | loudFlt |
| P.eng.clipLimiter | −1 dBFS (0.891) | per-clip ceiling | clipCeil |
| P.eng.publishMaxFrames | 8 | row cap | maxPubFrames |
| P.eng.titleBand | {0.5, 0.25, 1, 0.4} |  | pubTitleBox |
| P.eng.thumbnailJPEGMax | 2 MiB |  | pubJPEGMax |
| P.eng.blurSigma | 0.02·height, min 4, rounded up to a whole pixel | frame-edge blur | blurSigma |

<!-- nav -->
---
[← 09 The LLM client, tools, gate, cache, log](09-llm-and-tools.md) · [↑ top](#10--parameters) · [↑ Contents](README.md) · [11 Flow index and UI flow map →](11-flow-index.md)
<!-- /nav -->