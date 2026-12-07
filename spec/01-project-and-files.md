# 01 — The project on disk

<!-- nav -->
[← 00 Principles and rewrite directives](00-principles.md) · [↑ Contents](README.md) · [02 Services and the tool catalogue →](02-services.md)
<!-- /nav -->

A project is a folder ending in `.naivepost`. The folder **is** the output folder: nothing stores where work goes, so nothing can disagree. Every file inside is readable.

## 1. Layout

```text
<name>.naivepost/
  naivepost.json                     the project (§2)
  plan.json                          the Plan tab's episode: its title, the rules "remember …" kept (the episode's, and the series' said in it), and its topics, each with its part (opening, topic, closing), title, the person's input (its links in it), sources (link, ticked, kept when not from the input, title, facts, and a mark where research could not read it), outline, script paragraphs and B-roll (the paragraph it follows, the description, the card's file by the path rule, `project:assets/…`, and its seconds) ([03 Plan](03-shell.md#5b-profiles-new)); absent until the plan is changed
  naivepost.log                      every log line with its time, while Settings' log-file tick is on (03 §6)
  assets/                            the project's own cards and other inserts, where Insert and ▨ Image open and Plan draws its B-roll (05 F2.12, 06 F3.5, 03 Plan); CARDS.md guide; the two built-ins written when the insert chooser is first opened (decided 2026-12-06: the project's own folder, as the code had it, not one shared beside the projects as this line said)
  sources/                           copies of added files (every added file is copied in, an unclosed recording mended on the way: 03 F0.12 S2, S2b); <name>.part while a copy is in flight; .before-smooth/<file> the recording as it was before smoothing replaced its picture (04 F1.17)
  stems/                             voice-separation products: <base>.split-voice.wav, <base>.split-novoice.wav|.mkv
  prepare/
    inputs/meta.env                  INTERVAL (the 0.25 s extraction grid), SCALE always; VIDEO_FILE, VIDEO_BASE when there is footage; AUDIO_FILE, AUDIO_BASE when narrator 1 resolves
    inputs/<source>/                 (<source> = the file name less its LAST extension, for every stage alike: `talk.v2.mkv` files under `inputs/talk.v2`, a voice split's halves under `inputs/lecture.split-voice` and `inputs/lecture.split-novoice`; first rewrite: the merge and the describe plan cut at the first dot and read the original's folder for both halves)
    inputs/<source>/                 voice16k.wav (on the recording's own clock; voice16k.clock beside it says so; voice16k.mix names the recordings it was mixed from when a conversation's words are heard from more than the camera plays, 04 F1.15 S3), transcript.txt, transcript.tsv, transcript.srt,
                                     words.json, asrchunks.json, words.aligned.json, turns.json
                                     (scratch while running: asr/c00.wav… chunks, kept on failure, removed on success; align/ w<ms>.wav per window and its .plan; diar/ s.wav, a00.wav…, anchor.list, anchor.wav, seg.wav, cc.list, win.wav)
    inputs/frames/<source>/          <YYYY-MM-DD_HH-MM-SS.mmm>.jpg on the 250 ms grid restarted at each scene change, named by the real instant (the recording's file-name stamp plus the second into it; first rewrite: session seconds printed as 1970-01-01_…, renamed in place on the next run);
                                     scenes.tsv (time, score); textscenes.tsv (the text gate's answer, F1.6 S6); holds.tsv (`# freezes 2`, then start, length and repeat|late of each visible freeze, 04 F1.6 S7); .smoothed marker once smoothed (04 F1.17); .frames marker   (prototype: <YYYY-MM-DD_HH-MM-SS[-n]>.jpg per interval, .interval; whole-second names still read)
    describe/<source>/events.tsv     one row per frame; state.txt; .llmframes/ (the frames sent, scaled to P.machine.describeFrameWidth)
    transcript/<source>/             transcript.fixed.tsv | commentary.fixed.tsv; subtitles.srt for video sources only
    transcript/session.tsv           the merged timeline (machine copy)
    transcript/session.txt           the timeline as sent to the cut model
    transcript/offsets.tsv           video, audio, offset seconds
    transcript/retakes.tsv           the marks
    transcript/final.txt             the words of the finished video (markingPass joins)
    same_sound.tsv                   ‹row›\t‹carrier›: a row whose words are another's and is not transcribed again ([04 F1.15](04-prepare.md#f115-a-video-hears-its-groups-sound-recordings-new))
    carried.tsv                      ‹camera›\t‹a›+‹b›: the recordings a camera plays in place of its own sound (F1.15)
    word_list.json                   F1.13's one session word list, read by retakes, joins, final.txt and subtitles
  cache/llm/<step>/<sha256>          cached model replies
  cache/waves/<lane>.wave            waveform envelopes
  cache/edges/                       mono envelopes for edge placement
  cache/svg/                         512 px preview copies of drawings, one png per source file
  cache/preview-cards/<card path>/   an animated card's frames for the Cut preview, one folder per card path with its `?key=value` (non-alphanumerics as `_`)
  cut/cut.json                       the cut (§3)
  cut/line.json                      {"t": <session second>} — the red line
  cut/zoom.txt                       the Cut page's last zoom, pixels a second
  narrate/narration.json             the lines (§4); narration.prev.json (one generation back)
  narrate/voice.txt, pitch.txt, takes.json, voice_ref_base.wav, voice_ref.wav; reference/ (ref_part_<n>.wav, ref_parts.txt: the levelled pieces and their concat list)
  narrate/tts/<16 hex>.wav           spoken lines; samples/<voice>_<12 hex>.wav
  produce/clips/                     per-clip encodes c<NNN>_<stamp>.mkv, footage and inserts alike, `<stamp>` a hash of the render's inputs shared by every clip of one render (so a leftover clip of an older cut never joins the list by name), with uncompressed sound (frame-exact clips, 08 S5b), joined.mkv, c<NNN>.srt burn cues, c<NNN>_t<i>.svg title documents, <card>-filled.svg filled cards, <card>.frames/ baked animations, final.srt, final.<code>.srt, concat.txt
  produce/final.<container>          the video; final.stamp; final[.<code>].srt/.vtt; final.jpg; final.html; <name>-thumbnail.jpg (the export's default name)
  produce/publish/publish.json       the upload text and thumbnail state (§5), used when produce/publish/ exists; else <name>.naivepost/publish/, read and written there, never migrated. Nothing in the app creates produce/publish/, so a project gets the second place unless the folder is made by hand
  produce/publish/thumbnail.png, thumbnail-plain.png, thumbnail.stamp, description.txt
  llm/<MMDD-HHMMSS>-<step>.html      one readable page per run
  requests.tsv                       every request sent outside, timed (new; [09 §10](09-llm-and-tools.md#10-every-request-timed-new))
```

Folders are made as the system's umask makes them (0755 with the usual 022, 0775 for a group that works at 002; the first rewrite's spec forced 0755, which no code did), files 0644, except prompts, the settings file and the machine's watchdog dumps (0700 / 0600). The settings folder's files are written whole: to a sibling made at the file's own mode, which then takes the name in one step (first rewrite: written in place and chmod-ed after, so a crash mid-write left half a file).

Paths written into any project file follow one rule: inside the project → `project:<slash-relative>`; under the application root → root-relative; else absolute. One reader resolves them.

## 2. naivepost.json

```json
{
  "sources": [{"path": "project:sources/a.mkv", "footage": true, "narrator": 1, "sepvoice": false, "tracks": [0, 1]}],
  "reference_sources": false,
  "context": "The weekly blockchain lecture …",
  "policy": { … },
  "produce": { … },
  "publish": { … }
}
```

| key | meaning | default |
|---|---|---|
| sources | in order; `footage` only on video; `narrator` 1..4 (P.policy.narratorSlots; on load 0 becomes 1, and past the last one becomes 1 and is logged), the voice that speaks in the recording, shared by every recording of that voice (an audio recording with one is a narrator microphone, [03 §4](03-shell.md#4-sources-list-lives-on-prepare-specified-here-because-the-shell-snapshots-it)); new rows start at 1; `sepvoice` is a wish cleared when granted; `tracks` = audio stream indices in the session (empty = first); `group` (new, written only when set) = the group the file is in, set on the sources list, under whose header the row is drawn ([03 §4](03-shell.md#4-sources-list-lives-on-prepare-specified-here-because-the-shell-snapshots-it) Groups): a string for one group, a list for several (a sound recording heard by several groups, 2026-11-27), and what a video of it hears follows from it ([04 F1.15](04-prepare.md#f115-a-video-hears-its-groups-sound-recordings-new)); `sound_off` and `sound_from` (2026-11-11 to 11-27: a video's own sound off, and the recordings it heard instead) are ignored on load and no longer written; `clip` (new, 2026-11-22, written only when set) = a clip from elsewhere, not a recording of the session: no place on the session's clock by its name (it sits at the session's start and is moved on its row on the Cut page), and Prepare takes only its frames ([04 §5](04-prepare.md#5-rules)) | [] |
| folded_groups | (new, written only when not empty) the groups folded shut in the sources list, by name ([03 §4](03-shell.md#4-sources-list-lives-on-prepare-specified-here-because-the-shell-snapshots-it) Groups) | [] |
| group_starts | (new, 2026-11-28, written only when not empty) the time each group was given in its header's ⋯, by group name, written "2026-11-27 14:59:17": where the group's files with no time in their names start ([03 §4](03-shell.md#4-sources-list-lives-on-prepare-specified-here-because-the-shell-snapshots-it) When a group starts) | {} |
| group_after | (new, 2026-11-28, written only when not empty) for each video with no time in its name that stands in a group, by stored path: the whole seconds after its group's start at which it begins, given once when the lengths of the videos before it were known, and kept | {} |
| tab | (new, 2026-12-03, written only when not empty) the tab that was open, one of Plan, Prepare, Cut, Narrate, Produce: the project opens on it again ([03 F0.6](03-shell.md#f06-open-at-start) S6) |
| interval | gone with Freq: ignored on load, never written (first rewrite: Freq, seconds between the frames sent to the describe model, 0.25 to 5; prototype: the extraction interval, 0 = every frame) | |
| frame_scale | prototype only: the Frame size preset; ignored on load, never written (frames are stored at the video's own size, [F1.7](04-prepare.md#f17-describe-per-footage-source-chunks-of-pmachinedescribeframesperreq--4) S1) | — |
| run_steps | prototype only: the chain's ticked pages; ignored on load, never written (the run bar has no step picker, [03 §2](03-shell.md#2-the-run-bar)) | — |
| language | prototype and first rewrite only: the Language box's code; read once into P.policy.language (unless the file's policy holds a language of its own, said in the log), never written at the top level | — |
| no_narration | gone: there is no narration switch ([07 §1](07-narrate.md#1-screen)); ignored on load, never written (first rewrite: the Narration tick, narration off) | |
| reference_sources | kept as stored, read by nothing: every added file is copied into `sources/` ([03 F0.12](03-shell.md#f012-add-sources-from-prepare) S2). A project made while files could be referenced keeps its rows where they point. First rewrite: the "copy into project" tick's state, inverted on purpose (absent = copy sources in) | false |
| context | the User Context, verbatim; with a profile, the template filled in (rebuilt on every field change) | "" |
| profile | new: the profile this project's context is made from and its own values, `{"name": "News show", "values": {"title": "…", "episode": "6"}, "produce_rows": "Preset: veryslow\n…"}` (`produce_rows`: the profile's produce rows as this project last took them, so only rows changed in Profiles since are taken again); new: `template`, the profile's whole text as this project last used it, so the project folder copied to another machine brings its profile with it (written only when there is one; [03 §5b](03-shell.md#5b-profiles-new) "Carried in the project") ([03 F0.14](03-shell.md#f014-profiles)); absent = free-text context | absent |
| policy | new, not in the prototype: the editing policy ([`10-parameters.md` §2](10-parameters.md#2-editing-policy-project-derived-from-the-user-context-by-f07-else-defaults)) with a `source` per field (user / model / default) | defaults |
| produce | encoder settings ([`08-produce.md` §2](08-produce.md#2-flows)), each option spelled as §A lists it (`"resolution": "original"`; the first rewrite wrote `Original`, which its own reader did not know, so the choice was lost on the next open; that spelling is still read); `out_file` is never stored; `vfr` is gone with the peak-rate tick ([08 §1](08-produce.md#1-screen)): ignored on load, never written (first rewrite: the Frame timing tick, `true` = the frame rate as a ceiling) | defaults |
| publish | upload text and thumbnail state ([§5](#5-producepublishpublishjson)) | absent |

Legacy keys read and migrated once, never written: `videos`, `audios` (first recording → narrator 1), `in_dir`, `out_dir`, `vid_dir`, `aud_dir` (the chooser folders: read past, since the one Add chooser starts where New project last chose, [03 F0.12](03-shell.md#f012-add-sources-from-prepare) S1; an `out_dir` that wrote outside the project is said once), `*_hints` and `prompts` (the load logs them as folded or adopted, and their text goes nowhere: prompts come only from a profile or the shipped wording); `style` ("read" → P.policy.markingPass joins and cutMode words, "" → retakes and model, as a `source: default` the context can still override); `language` (→ P.policy.language, as a `source: user` the context can still override); inside `publish`: `base` (an index, turned into the frames list) and `title_off` (the old spelling of "not printed"). An old `pitch` key is ignored (the field is gone).

Autosave: the project is marshalled every 2 s, written only when the bytes differ from the last write, and flushed on window close. A project just opened has had no write yet, so the first tick writes it, and an older file is on disk in today's format from then on (the user, 2026-11-23: "always autosave"). A write that worked says nothing; only a failure is logged ("autosave failed: …"; first rewrite: "saved — autosave" in the log at every write, two dozen lines while a project was set up). No "unsaved changes" prompt.

## 3. cut/cut.json

```json
{
  "segs": [{"s": 1.5, "e": 34.7, "cam": 0},
           {"s": 40.0, "e": 40.0, "ins": "assets/tier.svg?S=Dust II", "dur": 4.0, "mute": true},
           {"s": 60.0, "e": 65.0, "ins": "project:sources/lecture.mkv", "ss": 31.0, "lane": "cam0"}],
  "aspect": "9:16",
  "fx": [{"kind": "zoom", "t": 12.0, "dur": 3.0, "trans": 1, "tout": 1, "cx": 0.5, "cy": 0.5, "hf": 0.6}],
  "shift": {"cam2": -1.25},
  "rows": {"cam2": 1},
  "nrows": 2,
  "placed": {"intro": 1204.5},
  "folds": [[34.7, 40.0]]
}
```

Segment fields: `s`, `e` session seconds (`s == e` with `dur > 0` = spliced insert); `ins` asset path by the one path rule of [§1](#1-layout) (`project:…` for a file inside the project, a card in its `assets/` among them, root-relative for one under the application root, else absolute; may carry `?key=value&…`; `copy:<seconds>` = a pasted stretch of the session); `dur` (spliced length); `rate` (written only by the render planner); `ss` (start inside an inserted sound); `mute` (spliced: silent; overwriting: the footage's sound stays); `cam` (picture row); `lane` (a laid sound's piece: the recording it was copied from, drawn on the piece); `split` (starts at a Split border; never merged automatically).

Effects: see [`06-effects.md` §1](06-effects.md#1-record). `shift`/`rows`: hand corrections of where a recording sits and on which row. `nrows`: floor under the row count. `placed` (new, 2026-11-22): where each clip from elsewhere (`clip` in §2) starts on the session clock, by its base name, written by a drag of its grip on the Cut page ([05 F2.10](05-cut.md#f210-cameras-and-hearing) S5); a clip with no entry starts at 0:00, so an unplaced clip writes none. `folds`: view only, ignored by the render. `lanes`, `quiet` and the legacy `sound` (2026-11-22: the cut's sound lanes are gone, [05 F2.5](05-cut.md#f25-hush-and-mix-what-the-preview-hears)) are read past in an older file and not written again.

Existing segments unlock the Narrate and Produce ▶: the live editor's if it has any, else those parsed from `cut.json` — a file holding `{"segs":[]}` unlocks nothing, an unsaved editor with segments does; refusal: "no cut yet — build one on the Cut step first" (the tabs always open). One function writes `cut.json`.

## 4. narrate/narration.json

```json
{"entries": [{"s": 1.5, "e": 34.7, "at": 2.0, "text": "We start with …", "emotion": "calm", "pos": "", "roll": 0}],
 "silent": [{"s": 40.0, "e": 65.0}]}
```

`s`/`e` the clip's bounds, copied verbatim from the cut; `at` seconds from the clip's start **on the recording's own clock**, rate ignored: a line stays on the same picture whatever speed the clip plays at, and the render places it at `at / rate` of the clip's output seconds (prototype: read three ways — clamped against the on-screen length when written, a session offset when refitted, divided by the rate again in the render); `text` "" = deliberately silent; `emotion` a delivery tag; `pos` caption placement top/center/"" (bottom); `roll` re-roll count (salts the TTS cache). `silent` = clips whose last line was deleted on purpose, kept by bounds. Entries always sorted by (s, at).

TTS cache key (deliberately stable across versions): `25e<alpha>|[<roll>#][<voiceKey>|]<text>|<emotion or 8-float vector>`; file = first 8 bytes of SHA-1 as hex; seed = bytes 8..11.

## 5. produce/publish/publish.json

```json
{"frames": ["project:prepare/inputs/frames/a/2026-09-16_17-25-30.jpg"], "crop": {"x": 0.5, "y": 0.5}, "own": false,
 "title_box": {"cx": 0.5, "cy": 0.25, "wf": 1, "hf": 0.4}, "thumb_title": "…", "title_seeded": true,
 "texts": [{"cx": 0.3, "cy": 0.8, "wf": 0.4, "hf": 0.1, "text": "…"}],
 "title": "…", "prompt": "…", "negative": "…", "description": "…"}
```

The first frame is the base the image model edits; the rest are references. `own` = the thumbnail is a chosen frame, not drawn. An existing `publish.json` means the upload text is written; deleting the folder starts it over.

## 6. Text formats

- `transcript.tsv` / `*.fixed.tsv`: `start\tend\tspeaker\ttext`, times `%.2f`.
- `session.tsv`: `start\tend\tsource\tspeaker|EVENT\ttext` on the session clock.
- `events.tsv`: `start\tend\ttext` per frame; a `same` row extends the previous row when read.
- `retakes.tsv`: `S\tE\tAgain\tTo\tText[\tWhole]` (3- to 6-column files accepted); `Whole` = the recordings the mark takes out entire, base names comma-separated, empty or absent when none.
- `final.txt`: the surviving words as written, `|cut N|` or `|cut|` at every join.
- `requests.tsv` (new): one line per request sent outside, appended when it ends, a header line first: `started\trun\tstep\tjob\tservice\tmodel\tkind\tsent_bytes\timages\treceived_bytes\ttokens_in\ttokens_out\twait_s\tfirst_byte_s\ton_wire_s\tthinking_s\toutcome\tattempt`. `started` local time with milliseconds, when that try went out (each retry its own, never empty; first rewrite: a retry carried the first try's time and rows built without the stamp left it empty); `service` one of `llm`, `audio`, `image`, `web`; `kind` e.g. `chat`, `asr`, `align`, `diarize`, `tts`, `separate`, `upload`, `image`, `search`, `read`; seconds with two decimals, empty when not known; `outcome` one of `ok`, `cache`, `error <status or reason>`, `stalled`, `cancelled`. Kept across runs, never rewritten; moves with the project on Save As; a new project starts an empty one.
- `meta.env`: `KEY=VALUE` lines; its existence says the sources were read. Prototype: the only reader (`loadMeta`) looks in the old place, `inputs/meta.env`, and nothing calls it — the file is for humans and scripts; the rewrite MAY drop it.
- `words.json`: the ASR server's own document (`{"text", "words":[{word,start_sample,end_sample}]}`); `words.aligned.json`: `{"words":[…]}` from the aligner; `turns.json`: `[{start_sample,end_sample,speaker_id}]`; `asrchunks.json`: a bare array `[{"s","e","text"}]` — the seconds each ASR request covered and exactly what came back for them. A recording under P.policy.minTakeSeconds is written as silence, no server: `transcript.txt` = "\n", `words.json` = `{"text":""}`, `turns.json` = `[]`, no `asrchunks.json`.
- `.frames`: `<grid>|<scene threshold>` (frames are always the video's own size); `scenes.tsv`: `time\tscore` per scene change (prototype: `.interval` = `<interval>|<scale name>`, no scenes).
- `cache/waves/*.wave`: magic `AWV4`, header {chans u8, hz u16, count u32, size i64, mtime i64}, then peak bytes.

## 7. Machine files

- `~/.config/naivepost/llm.conf` (0600): bash-sourceable `KEY="value"`; keys in [`03-shell.md` §6](03-shell.md#6-the-settings-file). Also holds state: `PROJECT_<n>_ROOT` / `PROJECT_<n>_FILE` pairs (last project per root), sorted so an unchanged save is byte-identical.
- `~/.config/naivepost/settings.json`: legacy, read once (never written) on the launch after the merge into llm.conf, to recover remembered projects when the conf has no `PROJECT_*` keys.
- The voices folder (`AUDIOCPP_VOICES`): the one folder read outside a project; no GUI box; default `/mnt/models/audiocpp/voices` (the dev box), inside Flatpak `$XDG_DATA_HOME/naivepost/voices`.
- `~/.config/naivepost/servers.json` (0600): the Settings dialog's named server entries and the active one for Writing, Audio and Drawing; picking one writes its values to `llm.conf`, the one file flows read.
- `~/.config/naivepost/profiles/<name>.txt`: the profiles ([03 §5b](03-shell.md#5b-profiles-new)).
- `~/.config/naivepost/prompts/<key>.txt`: a prompt edited on this machine by an earlier build; no request reads it ([10 §4](10-parameters.md#4-prompts)).
- `~/.config/naivepost/hang-*.txt`: watchdog dumps.
- `$XDG_DATA_HOME/applications/ch.bocek.naivepost.desktop` and `$XDG_DATA_HOME/mime/packages/ch.bocek.naivepost.xml` (type `application/x-naivepost-project`, glob `*.naivepost`), followed by `update-mime-database` and `update-desktop-database` — installed unless the app runs from a build cache or a Flatpak (Flatpak exports both from the manifest; a file written from inside would point into the sandbox).

## 8. Session clock

Every source is placed by its file-name timestamp; the earliest is zero. Accepted spellings (year first, century 19/20): `2026-08-08 19-55-15`, `…-20260808-195900-0`, `VID_20250814_213311`, `20250814213311`, `2025.08.14 - 21.33.11.03`, `2026-08-08 at 7.55.15 PM`, `2026-08-08T19:55:15`, and bare unix seconds 2017–2033. An unstamped file sits at the session start (never at its mtime); its row shows a warning. Nothing stamped → everything starts at 0:00. A file with no time in its name that stands in a group is placed by the group instead (new, 2026-11-28; [03 §4](03-shell.md#4-sources-list-lives-on-prepare-specified-here-because-the-shell-snapshots-it) When a group starts): at the group's time, a video after the videos before it, and a group's time counts for the session's zero as a name's does. Every reader takes its places from that one rule over the whole project. The clock always spans the whole session; a subset would move zero. Frames are named by their exact second on the file's clock (`YYYY-MM-DD_HH-MM-SS.mmm`), never from a sorted position.

<!-- nav -->
---
[← 00 Principles and rewrite directives](00-principles.md) · [↑ top](#01--the-project-on-disk) · [↑ Contents](README.md) · [02 Services and the tool catalogue →](02-services.md)
<!-- /nav -->
