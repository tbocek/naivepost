# 07 — Narrate

<!-- nav -->
[← 06 Effects](06-effects.md) · [↑ Contents](README.md) · [08 Produce →](08-produce.md)

**Flows:** [F4.1](#f41--write-and-speak) · [F4.2](#f42-the-narration-call) · [F4.3](#f43-fit-a-line-to-its-clip-the-renders-rule-mirrored-by-the-row-warnings) · [F4.4](#f44-speak-a-line-tts) · [F4.5](#f45-preview-the-cut-with-narration) · [F4.6](#f46-choose-the-voice-and-build-the-reference) · [F4.7](#f47-edit-lines)
<!-- /nav -->

One editable line per clip: what is said, in which voice, with what emotion. ▶ writes and speaks the lines. There is no narration switch: the page is always live, and a video has a narration exactly when its narration has lines with words (first rewrite: a Narration tick that greyed the page).

## 1. Screen

![The Narrate page with four lines, one of them too long for its clip](img/07-narrate.png)

<sub>Screenshot of the prototype on a copy of the ETH lecture project. The project has narration off, so these four lines were written into the copy for the shot; their times, the “(~)” estimates and the warning are the app's own.</sub>

**1** Game audio (prototype and first rewrite: the Narration tick) · **2** preview · **3** back 3 s · ▶ · forward 3 s · **4** ＋ a line at the playhead · **5** slider over the cut, clock “session · cut/length” · **6** volume · **7** who speaks · **8** take ＋ − ▶ · **9** Add file… · **10** take band · **11** sample sentence · **12** sample ▶ ⏹ ⟳ · **13** pitch · **14** time field · **15** end time, “(~)” while estimated · **16** ▶ speak this line · **17** ⟳ re-roll · **18** ＋ a line below · **19** 🗑 remove · **20** “[emotion] words” · **21** the fit warning · **22** Inputs readout

Prototype: the row's ＋ is the full-width sign U+FF0B, which only CJK fonts carry; on a machine without one it draws as a missing-glyph box. The rewrite uses the list-add icon.

- **Page**: split left and right by a draggable divider (opened with the left column 560 px wide; extra window width goes to the right). The divider moves the column down to Cut's preview floor (240 px wide, 135 px tall frame), the frame following it; rows that do not fit a narrower column scroll sideways, so no control is lost (first rewrite: a frame pinned at 560 by 315 held the divider off everything to its left). The second divider moves as far as the halves' own minimums: dragged up, the frame shrinks to its floor and the handle stops, nothing is cut off (first rewrite: the upper half was clipped from the top). Left column, split top and bottom by a second draggable divider (opened with the upper part 404 px tall): above it, top to bottom, the game audio row, the preview, the transport row; below it, the voice picker. The transport row and the voice row each keep the divider gap (12 px) between themselves and the divider's line (first rewrite: both sat on the line, buttons glued to it from either side). Right column: the lines column.
- **Opening**: the page is the opened project's: its cut (clips, length, the clock's "/length"), its lines, its voice (the saved one; with none saved, `own` when a recording is tagged narrator 1; with neither, the picker stays empty, and its list with it, so nothing can be picked there), the pitch and the takes. A project opened after another starts on its own, never on the previous one's lines or voice (the first rewrite filled the page only in tests, so a live page read "00:00/00:00" and "the playhead is between clips" over a project with a cut).
- **Game audio** (new here): the column's top line, at its right end, "Game audio:" with a slider 0..1 (step 0.02, default 0.22, tooltip "how loud the original game audio sits under the narration"): the level the recording plays at under a spoken line, in the preview and in the render. Stored with the encoder settings (`produce.game_volume`, which both read); always shown (first rewrite: greyed with narration off), and greyed with "Set by the profile ‹name› — change it in Profiles" when the project's profile sets it. Prototype and first rewrite: a row among Produce's encoder settings.
- **No narration switch** (new): nothing on the page switches the narration off. A video is narrated when its narration has lines with words; the render speaks those and nothing else (a narration with none renders without a voice), and Produce's Inputs says "no narration" for it. Nothing greys for it. An older project's `no_narration` is ignored. Prototype and first rewrite: a **Narration tick** ("Whether this video has a narration. Unticked, ▶ writes none, the lines already written are left alone, and Produce drops the game-volume slider…") whose off state greyed the lines, the preview and the voice picker, hid the game audio slider, refused ▶ and rendered without lines.
- **Preview**: finished frame (crop, zoom, stops, titles), narration mixed over the cut's sound; click = play/pause. The picture plays IN the page, through the same built-in player as Cut's F2.1 S5 (a `playbin` into the GTK4 sink, the prototype's `NewPlayer`): the recording under the line, at that recording's own second; paused or between plays it shows the frame under the line. A picture program named in Settings (`PICTURE_PLAYER`) or `NAIVEPOST_PICTURE_PLAYER` plays in a process of its own instead. Every voice the page plays (a line, the preview's voice, a sample, the take band's stretches) plays on the voice player (`VOICE_PLAYER`, `NAIVEPOST_VOICE_PLAYER`, else `gst-play-1.0`), spoken to in its own flags (new): `gst-play-1.0` gets `--no-position --no-interactive --videosink=fakesink --volume=<gain> -s <from> <file>` and, having no duration flag, a take band stretch on it is ended by the band's own clock at the stretch's end; ffplay gets `-nodisp -autoexit -loglevel quiet -volume <0-100> -ss <from> [-t <length>] -i <file>`. First rewrite: ffplay's flags went to the default `gst-play-1.0`, which refused them ("Unknown option -nodisp"), so a sample and the take band made no sound, and a line's `start=… gain=…` was read as two more file names, so a line always played from its top at full level. The preview's picture is looked for again whenever what it depends on lands: the session's recordings (at open the page holds stand-ins the cut implies, which have no frames), a frame folder's listing, a decoded still; a second with no still shows the dark plate and is looked for again on the next tick or seek, never held as the answer; and the player's frames are put up when ▶ starts it whatever the plate showed before (first rewrite: the one look at open found nothing and was held for good, and "nothing found" was spelled like "the player's frames are up", so the preview was black at rest and while playing). The tick reads the player's second and a jump of the line (a gap skipped, a seek) is sought in it, so line, clock and picture never drift; the clock and slider follow the line whether it moves by play, by a seek or by a row. The clock's middle field is where the line's second falls in the finished video, worked out from the cut's clips at every paint (in a removed stretch: the kept length before it), never kept as a number of its own (first rewrite: a second number walked only by the tick and the 3 s buttons, so after a row's cue, a slider drag or a wheel notch it read `00:12 · 00:00/00:20` at 12 s on a cut kept whole; and a row's cue repainted neither the clock nor the slider). Transport (one row under the preview, left to right): back 3 s, ▶/⏸ (⏸ while the preview plays, the same answer the run bar gives; sized for both faces, so the swap never moves the row), forward 3 s, ＋ new line at this second, slider ("The cut's own clock — what the edit removed is not on this bar"; its range is 0..the cut's length, but its value is the line's session second, so once the cut has removed anything the knob does not show the place in the cut and a drag asks for that session second), clock "session · cut/length", shared volume. Paused, the wheel over the picture steps one frame at a fixed 25 fps, forward for a positive dy.
- **Lines column**: one row per entry, top to bottom, sorted by clip then offset; with no entries, one dimmed row "no narration lines yet — ＋ puts one at the playhead". Row: a header line, left to right: time entry (mm:ss.s, session clock; Enter commits and may move it to another clip; typing alone or leaving the field does nothing; a time in a gap is refused and written back), status ("– m:ss.s (~)": what is drawn today is the line's own start second, always with the "(~)", never a measured end; "(no line — this clip plays on its own audio)", "(caption — the viewer reads it; never spoken)", warnings "⚠ ~N s of speech, M s before the clip ends|the next line" and "⚠ this clip's lines run N s past it — the render will have them moved earlier[ and sped up]"), then at the header line's right end: ▶ speak this line — audition from 3 s ahead, never before the start of the line above it on the clip, then continue down the cut; a press while the line speaks starts it again, it does not pause. Three other cases only say their sentence, N being the row's number, and nothing plays: a wordless row "clip N has no line — playing it on its own audio" / "…and no recording covers it"; a caption "line N is a caption — read, never spoken; playing its moment" / "…and no recording covers its clip"; a synthesis in flight "still speaking line N for the first time — ⏹ gives up on it". A clip no recording covers speaks its take with no bed, over a frozen frame when a picture program is named, with the same sentences as any line ("speaking line N… ⏹ gives up on it", then "spoken — <file>" or the refusal), ⟳ re-roll (new take, same words), ＋ add a line below, 🗑 remove (clip plays its own audio). Under the header line, the row's full width: the text box, `[emotion] words`, `[top|center|bottom] words` for captions; may carry the line's second in the tag as `@N` (`[calm @65] Weee` moves the line; a second outside the clip or in its last second is refused, "m:ss is outside this clip — the line stays at m:ss.s") — write-only: the time field owns the number, the box never prints it back. Only top, center and bottom and an emotion of the vocabulary's bases and kin (weighted or not) are read as a tag; any other bracket, a named blend such as `[excited]` included, stays in the words. TODO(spec): a bracket with `@N` whose name is not of the vocabulary (`[excited @65] Weee`) still moves the line, and its name is dropped rather than kept in the words; the code does that today, and which of the two is meant is not settled. Words with no tag clear the line's emotion. Tooltip explains the tag, judge vs weighted mixes, the eight base emotions.
- **Voice picker**: three rows, top to bottom. Narrator 1's id is `own` (inventory voice ids, frozen; a `narrator1` the first rewrite wrote reads as the same voice and keys the same takes), and every part of the page asks one rule which slot an id names: the first rewrite had two, and the band's did not know `own`, so a project with no `voice.txt` showed Narrator 1 in the picker and hid the take band the sample is cut from. First row, left to right: unlabelled dropdown, tooltip "Who speaks the narration…" (No audio — captions only; Narrator 1 up to the highest slot a recording is tagged with, at most 4, none when nothing is tagged, each "Narrator N — everything they say in the cut"; every .wav in the voices folder); the take band's ＋ − ▶; "Add file…" (copies a recording into the voices folder; its chooser lists `.wav` only). Second row: the **Take band** (narrator slot with a recording only): everything that narrator says in the cut, end to end — the stretches of EVERY recording tagged with that narrator that the cut keeps (the Cut page's green bars, on the camera row each clip shows), in the cut's order; a voices-folder file, or a narrator recording no kept clip shows, is that file whole (first rewrite: the first tagged recording alone, whole, so a narrator filmed in nineteen files was offered half a minute). A take is stored in the seconds of the recording it lies in, under that recording's name, and shows on the band where that second is kept; a take dragged across a seam is one take in each recording; picks outside what the cut keeps stay stored, unseen, and come back when the cut keeps them again. When the band's stretches change (another voice, the session's recordings measured, the cut edited) its takes are read again from `takes.json`. The band's waveform ("reading the recording…" while the envelope decodes); red ▶-start bar, drawn through the ruler too; faint red bar under the pointer; blue live selection; playhead while ▶ walks; each take shaded, labelled with its duration alone ("4.2s") when wider than 34 px; the ruler on the Cut page's tick ladder (the first of 0.2, 0.5, 1, 2, 5, 10, 30, 60, 120, 300, 600 s at least 70 px apart at this zoom), every tick labelled `mm:ss` (`mm:ss.s` on a sub-second step) (first rewrite: a tick every 30 s at any zoom, so a recording under half a minute had a bare ruler and zooming in added no mark); own scrollbar once the wheel zooms past fit: the band keeps its place and width in the page and the window keeps its size, zoomed in the lane is the whole recording at that zoom and the band shows one view of it, the wheel keeping the second under the pointer where it is (the first rewrite gave the scroller the zoomed width as its minimum, so every notch widened the window); Shift+wheel moves the scrollbar. Everything on the band (ruler, wave, takes, red bar, playhead) is in the band's own seconds, mapped to each recording's seconds stretch by stretch, every length probed once per file; a built voice reference is not what the band shows (the first rewrite took the ruler's length from it, so the red bar and ▶ meant different seconds). Drag selects; ＋ makes a take (≥ 0.4 s); − takes seconds back out (splitting takes); click sets the red bar; ▶ plays the recordings' own seconds from the bar, take by take, each piece from the recording it lies in (prototype `takeQueue`): a bar inside a take plays from the bar to that take's end, then each later take whole; with no take after the bar, the recording from the bar to its end ("playing the recording from m:ss — nothing is picked after it"); the red bar stays where it was put (it is where ▶ starts) and a white playhead walks with what sounds, jumping over what is not picked; ▶ wears ⏹ while it plays, a second press stops ("stopped playing the takes"), the last take's end says "takes played" (the first rewrite played the built reference, which does not exist before a line is spoken, so ▶ did nothing); wheel zooms; Shift+wheel pans; one mouse notch is one zoom step (×1.25 in, ÷1.25 out, GTK's dy of ±1; first rewrite: dy was divided by 50 as if it were pixels, so a notch zoomed by 0.4 % and the wheel seemed to do nothing), and Shift+wheel pans an eighth of the view the way the wheel turned (first rewrite: always toward the start); "With no takes the seconds are chosen for you." Third row, left to right: Sample: an entry (default "This is the voice the narration will be spoken in. It should stay clear and easy to follow for a couple of minutes."), ▶ speaks it, ⏹, ⟳ new take; pitch −6..+6 semitones on a slider at least 140 px wide (about 12 px a semitone; the first rewrite's was 34 px, a knob with no track) ("Shift the reference recording before it is cloned — a different speaker, not the same one transposed"), with the value printed beside it; each move applies 400 ms after that move, earlier moves not cancelled, and says "Spoken by <voice> at ±X.X semitones (narrate/voice_ref.wav)". The pick reaches the Produce page's state at once, as Game audio does, so ▶ on Produce speaks, looks for takes in and stamps with the voice picked here (new, 2026-11-21; first rewrite: the Produce page read the voice once when it was wired, and rendered every line with the voice the project had opened with).
- **Take band's wave and click**: the wave is drawn as Cut's strips are, one column per pixel standing on a flat foot, on the meter curve, in the same colours (first rewrite: mirrored round the middle on a straight scale, a thin line with empty ground above and below). A click puts the red bar there and is "play from here": a take walk starts again from the bar, and the preview's line moves to that moment of the cut, so the transport's ▶ starts there and a running preview jumps there (first rewrite: only the band's own next ▶ read the bar). The red bar is the one position on the band: it goes with the preview, on the band's clock, which parts from the session clock at every stretch the cut took out (first rewrite: a white line at the session second, read as if it were a band second, stood minutes from the bar). A white line shows only while the band's own ▶ walks a take, where the sound is, the bar staying where that ▶ started. A voice shown as one whole file has no place in the cut, so only its bar moves.
- Inputs: "N clip(s) · mm:ss\[ · ⚠ N clip(s) unwritten, N line(s) off the cut]\[ · no timeline]"; "no cut yet — build one on the Cut step". Outputs: "narrate/ — narration.json, the voice reference and the synthesis cache".

## 2. Flows

### F4.1 ▶ Write and speak

<sub><!-- back -->[← F3.13](06-effects.md#f313-audio-shift-by-hand-new-2026-11-19) · [↑ 07 Narrate](#07--narrate) · [all flows](11-flow-index.md#3-all-flows) · [F4.2 →](#f42-the-narration-call)</sub>

```mermaid
flowchart TD
  A(["▶"]) --> G{"busy · no cut · no session timeline?"}
  G -- yes --> R["refused, each with its own sentence"]:::refuse
  G -- no --> P["pull half-typed rows · save the project"]
  P --> W["1/2 · “thinking about it”, pulsing · then “writing N/M clips”<br/>one call · F4.2"]
  W --> REP["a line for every clip without one · every clip when P.policy.narrationRewrite<br/>silent marks kept for clips not written<br/>the old file kept as narration.prev.json"]
  REP --> CO{"voice = captions only?"}
  CO -- yes --> C["“narrate: captions only — N line(s) written, none spoken”"]:::done
  CO -- no --> S["2/2 · per line: blank or cached → skipped · else speak it F4.4"]
  S --> OK["“narration ready and spoken — ▶ the preview hears it in place”"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

S1 Refuse: busy ("pausing after the current stage…"); no cut ("no cut yet — build one on the Cut step first"); no session timeline ("run Transcript first — no session timeline"). S2 Pull half-typed rows (a `[top]` or `[center]` box comes back as `bottom` on this path). S3 Save the project; job "narration" 1/2 — bar opens at "thinking about it", pulses every 150 ms until an attempt's answer has been read, then "writing N/M clips" (the count arrives with the answer, not clip by clip); log ">>> narrate: <why> — writing N clip(s), one LLM call, then speaking them" where <why> is the staleness reason ("there is no narration yet" / "clip N has no narration — it is new, or the cut moved under it" / "the narration has lines for clips the cut no longer has" / "every clip already has a line") or "rewriting every line"; one model call ([F4.2](#f42-the-narration-call)); its brief lists the whole cut, numbered through the whole cut, while the tools and the checks number only the clips this run writes. With no clip to write the call still goes out, every attempt fails with "every clip came back with no line at all", and the run ends "narration failed — see log" without speaking. S4 Keep the previous file as `narration.prev.json`. Write a line for every clip without one, and for every clip when P.policy.narrationRewrite is on (prototype: always rewrote every line, though the Readme promised only the missing ones); keep the silent marks of the clips not written — they hold the user's own "this clip plays its own audio" decisions (prototype: wiped them every run), but a marked clip has no entry, so it counts as without a line, is written like any other and loses its mark ([`12-decisions.md` §3](12-decisions.md#3-where-the-prototype-overrules-the-model--and-where-that-decision-moves)); save; rebuild (the page's rows show the written lines the moment they land, not on the next visit; first rewrite: the window's held narration was updated and the rows were not, so ▶ looked as if it wrote nothing until the page was rebuilt); ">>> narration written for N clips". S5 Captions-only voice → done ("narrate: captions only — N line(s) written, none spoken"). S6 "narration written — speaking it"; job "speaking" 2/2, over the lines with words that are not captions, the bar not moving until the pass ends: ⏹ checked between lines; skip a cached wav; else synthesize ([F4.4](#f44-speak-a-line-tts)). "    narrate: N line(s) spoken, M already in the cache" — four-space indent, not `>>> `. S7 Done: status "narration ready and spoken — ▶ the preview hears it in place", also when a line was refused (each refusal is only logged, "!!! narrate: <why>") / S5's sentence / "narration stopped" or "speaking stopped" / "narration failed — see log" (a call that gives up logs "!!! narrate: the call failed -- <the last attempt's fault>"; a server that gives no answer is that failure at once, "narrate call to <model>: …", not an empty answer rejected three times with thinking switched off ([09 §2](09-llm-and-tools.md#2-tool-protocol-f61) S8), and a call ⏹ stopped is "narration stopped" with no failure line) / "!!! narrate: no usable answer — nothing was written". (Prototype bug: written to the progress bar's hidden text, never shown; they belong on the status line.) Where it runs (new, [03 §1](03-shell.md#1-the-window)): S1 to S3 on the window thread (they read the page and paint the bar); the call, the save and the speaking pass on the run's worker, the stages, the written count and "speaking" landing as they happen. ▶ comes back at once, the bar stays open with ⏸ and ⏹ until the worker answers, and ⏹ reaches the call in flight and the speaking pass between two lines. First rewrite: the whole pass inside the ▶ handler, so ⏹ could not be pressed while it ran.

### F4.2 The narration call

<sub><!-- back -->[← F4.1](#f41--write-and-speak) · [↑ 07 Narrate](#07--narrate) · [all flows](11-flow-index.md#3-all-flows) · [F4.3 →](#f43-fit-a-line-to-its-clip-the-renders-rule-mirrored-by-the-row-warnings)</sub>

```text
SYSTEM  house rules + the "narrate" prompt
        + the speech addendum, when the clips play what people said out loud
        + the captions addendum, for a captions-only voice
USER    User Context (+ the speech rule)
        THE CLIPS AND WHAT IS KNOWN ABOUT EACH:
        CLIP 7: 200.0–218.0 (18 s of footage at 2x, 9 s on screen, at most 8 words -- fewer is better, none is fine)
          [+0.4s] NARRATOR: …        lines within ±P.machine.narrationContextSeconds
          [+6.1s] EVENT: …
          [+2.0s] MARKED: boss fight   [+4.0s] CAPTION: …
        CLIP 8: an insert — "not footage: a graphic or clip inserted here … Narrate what is ON it, or say nothing"
```

```mermaid
flowchart TD
  A(["the call · thinking ON · web tools"]) --> T["tools: write_line · leave_silent · list_emotions · get_lines · describe_insert · finish"]
  T --> V{"the clip one of those given · pos known · emotion known?"}
  V -- no --> E["that line's error back"]:::refuse
  E --> T
  V -- yes --> RES["answered with where it lands, how many words fit, whether it will be squeezed"]
  RES --> T
  T --> F{"finish: every clip answered, every line fits?"}
  F -- no --> T
  F -- yes --> OK["the lines"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

System = house rules + the "narrate" prompt (+ speech addendum when the clips play what people said out loud: "THIS VIDEO PLAYS WHAT PEOPLE SAID OUT LOUD… never say one back: set it up before it lands, or react after it"; + captions addendum for a captions-only voice: write for the eye, emotion "", every entry has a placement; + the precedence rule when there is a User Context). User = User Context (+ the speech rule) + "THE CLIPS AND WHAT IS KNOWN ABOUT EACH:" + per clip "CLIP n: a–b (X s[ of footage at Rx, Y s on screen], at most W words -- fewer is better, none is fine)" (a–b the session seconds to a tenth; W from the seconds on screen) with its lines within ±4 s as "[+Ns] LABEL: text" (narrator's mic as NARRATOR; "(no lines over this clip: nothing said, nothing described)"), inserts described ("not footage: a graphic or clip inserted here … Narrate what is ON it, or say nothing") with a "ON THE CARD: words" row per text on a card, effects as "[+Ns] TAG: words", TAG one of MARKED, CAPTION, ZOOM, STOP, SPEED, VOLUME, GRAPHIC, EFFECT. Word ceiling per clip = clamp(0.75 · seconds, P.policy.narrationMinWords 8, P.policy.narrationMaxWords 30). Thinking on; web tools offered. **Tools**: `write_line(clip, at, text, emotion, pos?)`, `leave_silent(clip)`, `list_emotions`, `get_lines(clip, from, to)` (at most 40 rows), `describe_insert(clip)`, `finish` ([`02-services.md` §3.8](02-services.md#38-narration)). Tool validation: clip must be one given; `at` clamped inside the clip, never its last second; `pos` must be top, center or bottom but is not kept: every written line lands with an empty `pos`, for a captions-only voice too; an emotion must be a base or a kin word, so `write_line` refuses the named blends `list_emotions` offers. An attempt fails on a clip outside the edit, a clip written twice ("clip N was written twice — one line per clip, rewrite it once"), no line anywhere, a clip with no answer, or a clip whose lines the fit ladder would have to move ([F4.3](#f43-fit-a-line-to-its-clip-the-renders-rule-mirrored-by-the-row-warnings), at 15 chars/s): logged ">>> narration attempt N rejected: <why>"; up to three attempts, each starting the conversation afresh; after an attempt that wrote nothing thinking stays off (">>> narrate: the model spent the whole call thinking and wrote nothing — asking again with thinking off"). The tool `finish` itself only checks completeness up to the highest clip answered. An answer in prose, no tools used, is read with the bound match of §6, and its three attempts re-read that one answer. Prototype: `{"entries":[{start,end,at,text,emotion}]}` matched to clips by echoed bounds within 0.5 s scanning forward, three attempts, thinking off after a call that wrote nothing. Progress = written clips / clips, reported once an answer is read. Never served from the reply cache (the TTS cache is the cache).

### F4.3 Fit a line to its clip (the render's rule, mirrored by the row warnings)

<sub><!-- back -->[← F4.2](#f42-the-narration-call) · [↑ 07 Narrate](#07--narrate) · [all flows](11-flow-index.md#3-all-flows) · [F4.4 →](#f44-speak-a-line-tts)</sub>

```mermaid
flowchart TD
  A(["a clip's lines"]) --> P["pack from max P.eng.narrationLeadSeconds, at<br/>never before the previous end + narrationGapSeconds + narrationTailSeconds · need = end + narrationTailSeconds"]
  P --> F{"fits?"}
  F -- yes --> OK["as placed"]:::done
  F -- no --> G["1 · grow the clip, ≤ P.eng.narrationMaxExtendSeconds, never past the footage"]
  G --> F2{"fits?"}
  F2 -- yes --> OK
  F2 -- no --> SL["2 · slide every line earlier, down to the lead<br/>“clip N: … moved X s earlier”"]
  SL --> F3{"fits?"}
  F3 -- yes --> OK
  F3 -- no --> SP["3 · speed up, ≤ P.eng.narrationMaxTempo · pack and slide again<br/>“… moved X s earlier” · “clip N: narration X s does not fit Y s — sped up Zx”"]
  SP --> CUT["what still overruns is cut by the clip's end"]:::refuse
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

Lines pack in order from max(P.eng.narrationLeadSeconds 0.3, at), never before the previous line's end + P.eng.narrationGapSeconds (0.3) + P.eng.narrationTailSeconds (0.2); need = packed end + P.eng.narrationTailSeconds (0.2). Over the clip: grow it by up to P.eng.narrationMaxExtendSeconds (4 s), never past the footage; still over: slide every line earlier, down to the lead; still over: speed up to P.eng.narrationMaxTempo (1.25×), then pack and slide earlier once more at the new tempo; only then log. The grow is silent; a slide that fits logs "clip N: the narration does not fit where it was placed — moved X s earlier", the speed rung logs that slide and then "clip N: narration X s does not fit Y s — sped up Zx". Speech length = the wav's duration if it exists, else — **on the Narrate page only** — characters / 15 per second. On the page a wav's duration counts through its own rate, clamped to 8..28 chars/s. In the render a line with no synthesis has length 0, takes no room; its cue is held to the next line or the clip's end.

### F4.4 Speak a line (TTS)

<sub><!-- back -->[← F4.3](#f43-fit-a-line-to-its-clip-the-renders-rule-mirrored-by-the-row-warnings) · [↑ 07 Narrate](#07--narrate) · [all flows](11-flow-index.md#3-all-flows) · [F4.5 →](#f45-preview-the-cut-with-narration)</sub>

```mermaid
flowchart TD
  A(["a line to speak"]) --> REF["the reference on disk · F4.6"]
  REF --> H{"audio.cpp healthy · TTS served and able to clone?"}
  H -- no --> R["failure, named"]:::refuse
  H -- yes --> UP["upload the reference — every line, a server path dies with a restart"]
  UP --> RQ["POST /v1/audio/speech · model, input, voice_ref, language = P.policy.ttsLanguage, options"]
  RQ --> EM{"a weighted tag, every name known?"}
  EM -- yes --> VEC["emotion_vector of 8 floats · alpha 1"]
  EM -- no --> JD["use_emotion_text · the names go to the judge · alpha 0.85"]
  VEC --> OUT
  JD --> OUT{"200 and ≥ 1000 bytes?"}
  OUT -- no --> R
  OUT -- yes --> W["narrate/tts/‹hash›.wav"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

S1 Reference on disk: a missing one is built first ([F4.6](#f46-choose-the-voice-and-build-the-reference)); if that fails its reason is logged and the line refused ("narrate/voice_ref.wav is not there yet -- …"). S2 Audio server health; TTS model served and able to clone. S3 Upload the reference every line (a server path dies with a restart). S4 POST /v1/audio/speech `{model, input: text, voice_ref: <server path>, language: "en", options: {emotion_alpha "0.85", seed, and either emotion_vector "<8 floats>" with emotion_alpha "1" (a weighted tag whose names are all known) or use_emotion_text "true" + emotion_text "<names>" (the judge)}}`. An empty tag sends neither emotion option. `language` = P.policy.ttsLanguage, which is P.policy.language, "en" when empty (prototype: hard-coded "en"). S5 Reply under 1000 bytes or non-200 = failure; else write `narrate/tts/<hash>.wav`. S6 Emotion vocabulary: eight bases (happy, angry, sad, afraid, disgusted, melancholic, surprised, calm) with kin words, 21 named blends as recipes over the bases; weights 0..1; unknown names go to the judge as words; never an error. Where it runs (new, [03 §1](03-shell.md#1-the-window)): a row's ▶ or ⟳ with no take on disk dials on a worker; the status line says "speaking line N… ⏹ gives up on it", then "spoken — <file>" and the page is busy (another row's ▶ says "still speaking line N for the first time — ⏹ gives up on it") until the take lands and plays from its lead-in. ⏹ on the preview gives up on it: the take is filed when it lands and not played. A take already on disk plays at once.

### F4.5 Preview the cut with narration

<sub><!-- back -->[← F4.4](#f44-speak-a-line-tts) · [↑ 07 Narrate](#07--narrate) · [all flows](11-flow-index.md#3-all-flows) · [F4.6 →](#f46-choose-the-voice-and-build-the-reference)</sub>

```mermaid
flowchart TD
  A(["click the picture or ▶"]) --> S{"clips?"}
  S -- no --> R["“nothing to preview yet — cut some clips first”"]:::refuse
  S -- yes --> P["play the cut from the line · gaps skipped forward"]
  P --> L{"entering a line?"}
  L -- "yes, its wav exists" --> PLAY["its wav starts at the offset the picture is at"]
  L -- "yes, no wav" --> SYN["the picture pauses · “synthesizing line N” → “line N ready” → resume at the line's start"]
  SYN -. fails .-> FAIL["“line N failed -- see log; playing on without it” · sticky until its ▶ retries"]:::refuse
  PLAY --> B["a clip boundary held while a line still speaks, up to 4 s<br/>ducked by the game volume · lanes and hushes as the cut says"]
  B --> STOP(["⏹ stops both players"])
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

S1 Click the picture or ▶: play from the start of the narration line under the playhead, else from the first clip's start, whatever second the playhead is on ("nothing to preview yet — cut some clips first"; "no recording covers the start of the cut" when the cue lands on nothing; "playing the cut from m:ss.s — ⏹ stops both players"). A press while playing holds both players ("paused — ▶ plays on from here") and the next press thaws them on their own second ("playing on from m:ss.s — ⏹ stops both players"). S2 The tick follows the picture; gaps skipped forward (past the last clip → pause); a clip boundary held while a line still speaks, up to 4 s; entering a line starts its wav at the picture's offset; a line with no wav pauses the picture, synthesizes ("synthesizing line N" / "line N ready"), resumes at the line's start; a line failing while the picture waits sets "line N failed -- see log; playing on without it" and resumes where the picture froze, not at the line's start; a failed line is sticky per wav until its own ▶ retries it ("line N failed to synthesize — see log; its ▶ retries"), which first clears the failure. S3 Sound equals the render's: whole clip ducked by the game volume while a line speaks; lanes and hushes follow the cut; speed effects apply at seeks. S4 Seeks snap to the cut (gap target → previous clip's end going back, next clip's start going forward). S5 Row selection does not follow the playhead; selecting a row moves the line to its lead-in, a running preview seeking there on the next tick (3 s ahead, never before the clip's start, unless another line speaks there, when the line itself); only a person's selection seeks: the rows are rebuilt on every repaint with the selected line and the keyboard focus carried over, and a selection the rebuild makes by itself moves nothing (first rewrite: GTK selected the first row when the focused one was rebuilt, so after a click on a line every frame step or seek threw the preview back to the first line's lead-in). S6 ⏹ stops both players, hands ▶ back to the step ("▶ is the step's again — the preview stopped"); it is live while the preview plays or is held (every change of the preview's transport repaints the run bar; first rewrite: it stayed grey, so a playing preview could not be stopped from the bar). Where it runs (new, [03 §1](03-shell.md#1-the-window)): S2's dial for a missing take goes to a worker, once per line; the tick keeps beating with the picture paused on the wait and the status line saying the line is being synthesized, and the take, or its refusal, is picked up when it lands. A take landing after the preview stopped or moved on is only filed.

### F4.6 Choose the voice and build the reference

<sub><!-- back -->[← F4.5](#f45-preview-the-cut-with-narration) · [↑ 07 Narrate](#07--narrate) · [all flows](11-flow-index.md#3-all-flows) · [F4.7 →](#f47-edit-lines)</sub>

```mermaid
flowchart TD
  W(["who speaks"]) --> K{"which voice?"}
  K -- "No audio — captions only" --> C["nothing is spoken"]:::done
  K -- "Narrator N" --> T{"a recording tagged N?"}
  T -- no --> R1["“narrator N is not tagged on the Prepare step — …”"]:::refuse
  T -- yes --> TK{"hand-picked takes?"}
  TK -- yes --> HP["the takes win outright · no cap, no diarization"]
  TK -- no --> AU["automatic: solo turns ≥ P.eng.refMinTakeSeconds, ≥ refMinWordsPerSecond<br/>up to refWantSeconds from ≤ refTakeMax pieces"]
  K -- "a .wav in the voices folder" --> VF["that file"]
  HP --> LV
  AU --> LV
  VF --> LV["level to I −16, TP −1.5, LRA 7 · mono 48 kHz → voice_ref_base.wav"]
  LV --> PS["pitch −6…+6 semitones, formants kept → voice_ref.wav"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

![A hand-picked take on the voice band](img/07-take.png)

<sub>Screenshot of the prototype on the ETH lecture project.</sub> Drag across the wave, press ＋: a 2.6 s take, the status says “take added: 0:00–0:03 — 1 take(s), 2.6 s of reference (14 s is plenty)”.

S1 Pick a voice: captions only (nothing spoken); Narrator N (recording tagged on Prepare; "narrator N is not tagged on the Prepare step — tag a recording, or pick another voice"); a voices-folder file ("voice X is no longer in DIR — pick another"). Switching keeps what was synthesized (cache key carries the voice) and reports the switch: "no audio — the narration is written and timed, never spoken" / "voice: narrator N's — it is re-cut from the recording on the next line spoken" / "voice: <name> — ▶ beside the sample plays it" / "could not install that voice — see log". S2 Reference: hand-picked takes win outright (no cap, no diarization needed), the takes of every recording tagged with the narrator, recordings oldest first, each piece cut from the recording it lies in (first rewrite: only the one recording the build was handed, so picks made in the others were left out of the voice); else automatic from diarization turns and transcript: takes ≥ P.eng.refMinTakeSeconds (5), ≥ 2 s from other speakers, ≥ 1.5 words/s, whole pieces, best first, until P.machine.refWantSeconds (14) is reached or 3 pieces are taken; errors "nothing is tagged as narrator N on the Prepare step", "no diarization for X -- run Prepare, or pick the seconds by hand under the video", "no clean solo stretch found for the voice reference". S3 Level to −16 LUFS / −1.5 dBTP / LRA 7, mono 48 kHz pcm → `voice_ref_base.wav`; pitch-shift (rubberband, formants preserved) → `voice_ref.wav`. A wav header the server cannot read (extensible format, > 48 kHz) is logged ("voice reference <file> is not a wav the server reads -- cutting it again") and re-cut; a project with `voice_ref.wav` but no `voice_ref_base.wav` renames the former to the base. S4 Takes: ＋ on a selection ≥ 0.4 s ("take added: a–b"; "that is X s — a take has to be at least 0.4 s"), − subtracts seconds (splitting takes), ▶ walks takes from the red bar; takes sorted, merged when touching; changing takes, pitch or voice removes the shifted reference (and the base where needed). A take's cache key carries the voice id only, not pitch or takes, so a line already on disk keeps its old take after either changes. S5 Sample: speak the entry text in the voice (cached per voice and text; "sample playing"; ⟳ = roll 1, always dialled, same seed each press, and it replaces the cached sample). Where it runs (new, [03 §1](03-shell.md#1-the-window)): the sample's ▶ and ⟳ synthesize on a worker ("synthesizing the sample…" until it lands; another press says "still synthesizing the last sample…"); sample ⏹ gives up on it, and a take landing after it is stopped at once. "Add file…" converts on a worker ("copying <file> into the voices folder…") and offers the voice when the copy lands ("<name> added to the voices folder — pick it in the voice dropdown").

### F4.7 Edit lines

<sub><!-- back -->[← F4.6](#f46-choose-the-voice-and-build-the-reference) · [↑ 07 Narrate](#07--narrate) · [all flows](11-flow-index.md#3-all-flows) · [F5.1 →](08-produce.md#f51--produce)</sub>

```mermaid
flowchart TD
  A1(["＋ beside the slider"]) --> P["pause, picture and voice"]
  P --> K{"where is the playhead?"}
  K -- "between clips" --> R1["“the playhead is between clips — …”"]:::refuse
  K -- "within 1 s of a line" --> J["jump to it · “a line already starts here — …”"]
  K -- "inside a speaking line" --> R2["“a line is speaking here until m:ss.s — add after it”"]:::refuse
  K -- "free" --> ADD["a line here · a silent marker, if any, becomes it"]:::done
  A2(["＋ on a row"]) --> BL["below: after its audio + 0.5 s, or +1.2 s on a wordless row"]:::done
  A3(["🗑"]) --> LAST{"the clip's last line?"}
  LAST -- yes --> SIL["“line removed — the clip at m:ss plays its own audio”"]:::done
  LAST -- no --> RM["“line removed”"]:::done
  A4(["the time field"]) --> MV{"inside a clip?"}
  MV -- no --> R3["written back · “… is outside the cut — …”"]:::refuse
  MV -- yes --> MOK["moved · adopts that clip's bounds"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

- **Add at the playhead** (＋ beside the slider): a playing preview is stopped first, picture and voice; a held one is left. Between clips → "the playhead is between clips — the cut has nothing to narrate here"; within 1 s of a line (any line, on any clip) → jump to it, "a line already starts here — edit it, or move the playhead (it is at m:ss.s)"; inside a speaking line (its length estimated at 15 chars/s + the 0.2 s tail, cut short by the next line) → "a line is speaking here until m:ss.s — add after it". If the clip's only entry is the empty "deliberately silent" marker, that entry moves to the playhead and becomes the line (no second row; "the silent marker became this line at m:ss.s"); otherwise "a line starts at m:ss.s", the second kept out of the clip's last one.
- **Add below** (＋ on a row): previous audio's end + 0.5 s for a row with words (a row with no take on disk counts from its start), else flat +1.2 s ("a line added below at m:ss.s"; "no room after this line — the clip ends first").
- **Move** (time field): into another clip adopts its bounds ("moved this line to the clip at m:ss — it now starts at m:ss.s"); a gap is refused and written back ("m:ss is outside the cut — this line stays in its clip (a–b), at m:ss.s"); a time in a clip's last second is not taken, the line landing in that clip at its old offset. A move emptying the old clip marks it deliberately silent, like a delete.
- **Delete**: row goes. Clip remembered as deliberately silent only if that was its last line ("line removed — the clip at m:ss plays its own audio"); otherwise bare "line removed".
- **Re-roll**: roll + 1, a new take spoken, heard from the line's own start (not the 3 s lead-in); the old wav stays.
- **Text**: `[tag] words`, several tags allowed; placement tag clears the emotion; emptying a box keeps the old emotion; autosaved 400 ms after typing, said on the status line and not in the log (first rewrite: "the line was written to narration.json" in the log at every pause), the rows rebuilt only when the write changed a line (a typed `@N` that moved it; first rewrite: rebuilt at every beat, so the box under the cursor was replaced mid-sentence); flushed on tab leave, window close, and before Produce reads the file. A line added, removed or moved is written as the page holds its lines, the boxes read onto their lines before the change and not after it (first rewrite: read after, by number, before the rows were rebuilt, so 🗑 on A of A, B, C left "A" at B's second and "B" at C's).
- **Refit** on entering the tab: when the cut moved, lines keep their place against the video ("the cut moved — N line(s) followed their clips[, N sit on video the cut no longer has]").

## 3. Data

`narrate/narration.json` ([`01-project-and-files.md` §4](01-project-and-files.md#4-narratenarrationjson)); `narration.prev.json`; `voice.txt`, `pitch.txt`, `takes.json`, `voice_ref_base.wav`, `voice_ref.wav`, `tts/*.wav`, `samples/*.wav`.

## 4. Parameters used

Parameters ([10](10-parameters.md)): narrationMinWords, narrationMaxWords, narrationWordsPerSecond (0.75), narrationLead, narrationGap, narrationTail, narrationMaxExtend, narrationMaxTempo, narrationContextWindow (±4 s), ttsLanguage, refMinTakeSeconds, refPadSeconds (2), refWantSeconds, refTakeMax (3), refMinWordsPerSecond (1.5), takeMinSeconds (0.4), emotionAlpha (0.85), runInSeconds (3), speech rate defaults (15, 8..28). Engineering: tick 100 ms, seek debounce 120 ms, autosave 400 ms, band geometry, cache key format (frozen).

## 5. Rules

Entries always sorted; a line's clip bounds = the cut's numbers; `at` never in the last second; empty text is a deliberate answer; preview plays the cut, sound equals the render's; boundary held while a line speaks; a hold resumes at the line's start; failed synthesis sticky until retried; captions-only short-circuits everything that speaks; the run bar is the preview's transport only once the preview started; cache keys stable, nothing deletes old wavs; hand-picked takes never re-ranked; a voice not on offer leaves the picker empty rather than pointing at the wrong speaker.

## 6. Details confirmed against the code (verification pass)

- **[F4.1](#f41--write-and-speak)**: previous file copied aside only once a valid narration came back ("    the narration it replaced is kept at <path>"); a clip written leaves the silent list; a captions-only voice still opens and closes the "speaking 2/2" job so the bar finishes.
- **[F4.2](#f42-the-narration-call) validation** (an answer in prose; tools match by clip number in any order, one line per clip): every clip must be answered — a skipped clip ("clip N (a-b) got no entry") or no clip with a line ("every clip came back with no line at all") is refused; entries matched forward only ("an entry says X-Y, which matches no clip (or is out of order)"); the record sorts by offset on save.
- **Inputs tooltip**: names `cut/cut.json` (clips, minutes), "⚠ <N clips unwritten, N lines off the cut> — ▶ writes the narration again" (the counts, not the staleness sentence; "1 clip", "2 clips"), `prepare/transcript/session.tsv` with line count and the ±4 s rule, the session context verbatim under "Session context (Describe), sent with the narration:", and, for a voice that speaks, "Spoken by <voice> at ±X.X semitones (narrate/voice_ref.wav)". A clip is "unwritten" when no entry sits on it and it is not deliberately silent, except that the bottom bar's count treats every clip as silent once the project has any silent mark (the tooltip asks per clip); a line is "off the cut" when on video the cut no longer has.
- **Re-roll / sample refusals**: "clip N has no line to re-roll"; "no audio is chosen — a caption has no take to re-roll"; "line N: new take, speaking it"; "pick a voice first"; "no audio is chosen — there is no voice to sample"; "type a sample sentence to hear the voice"; "still synthesizing the last sample…"; "sample playing" / "sample paused — ▶ resumes, ⏹ starts over" / "sample stopped[ — N player(s) stopped]". Each sample logs ">>> sample[ take N]: <voice> at ±X.X semitones — \"text\"" then "    sample: <file> (N kB, spoken in just now | spoken earlier)"; an answer under 46 bytes "!!! sample: <file> is N bytes — no audio came back".
- **Reference build**: logged ">>> voice reference built: X s, N words | N hand-picked take(s) from <base>". Automatic ranking: speaker with the most turn time; solo turns (nobody else within refPadSeconds), narrowed to their words, ranked by words said, length as tie-break; takes under refMinWordsPerSecond dropped unless that leaves none.
- **"Add file…"** converts the recording to mono PCM wav in the voices folder under a sanitised base name, never overwriting (`name-2`, `name-3` …); the file name is the voice id in every project's cache keys.
- **Take band messages**: "drag across the wave first — ＋ makes the selection a take"; "drag across the takes you want gone — － removes those seconds" (also the tooltips of ＋ and −); "nothing is picked in those seconds"; "no takes left — the seconds are chosen for you again on the next line spoken"; "no takes yet — drag across the wave and press ＋"; "playing the recording from m:ss — nothing is picked after it"; "playing N take(s), X s from m:ss"; "takes played" / "stopped playing the takes"; ▶ refused with "no project folder is open — nothing to play", "this voice has no recording to play — tag one on the Prepare step", "the red bar is at the end of the recording — click the band where ▶ should start"; commit status "takes — N take(s), X s of reference (14 s is plenty). Re-cut on the next line spoken.", after ＋ prefixed "take added: m:ss–m:ss — " `takes.json` keyed by recording base name, not slot, so re-tagging never moves anyone's takes; changing takes removes the built reference. The lane's envelope is read on a worker, never inside the draw: the first paint for a voice and its files says "reading the recording…" and the lane is drawn again when the peaks land; a failure is logged once, with its reason, when it lands (first rewrite: the decode ran inside the draw func, and its failure was logged on every paint).
- **Preview**: a gap is held only while the speaking line is within its clip's end + narrationMaxExtend; past the last clip both players pause; when the picture stops, narration stops too — except a line auditioned from its own ▶ over a clip with no footage, which speaks against a still frame.

<!-- nav -->
---
[← 06 Effects](06-effects.md) · [↑ top](#07--narrate) · [↑ Contents](README.md) · [08 Produce →](08-produce.md)
<!-- /nav -->
