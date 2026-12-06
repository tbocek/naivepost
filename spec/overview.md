# Native AI Video Editor for Post Processing (Naivepost)

A desktop video editor for sessions you have already recorded, where the
tedious half of the work is done by models running on your own machine.

You give it the files a session left behind — camera footage, a separate
microphone recording, a screen capture — and it transcribes them, works out
what is on screen, proposes a cut, writes and speaks a narration over it,
renders the video, and writes the title, description, subtitles and thumbnail
you upload with. Every one of those is a proposal you can overrule; none of
them is a black box you have to accept whole.

It is a GTK4 and libadwaita application in Rust (`rust/`), talking to three local
HTTP servers over the network — nothing is compiled in, nothing calls out to a
cloud service unless you point it at one.

---

## What it actually does

Four tabs, left to right, in the order the work happens. Each has one **▶** that
runs that step. The thumbnail and the
upload text live on Produce, beside the render they belong to. Per tab, ▶ means
([§2](11-flow-index.md)): Prepare runs Prepare; Cut runs Suggest until its
preview is started, then drives that preview until ⏹; Narrate writes and speaks,
always live (there is no narration switch); Produce renders — and Narrate and
Produce refuse without a cut rather than being locked away.

### Prepare

Add the session's files. Each row says what its file is *for*: a camera icon
means frames come out of it and it can be cut; a microphone tags who is
speaking, voice 1 being the one the narration is spoken in. One file can be
both.

Everything is placed on **one clock**, taken from the timestamp in the filename;
a file whose name carries none starts where the session does, never at its
mtime, and a drag on its row lines it up by ear. That is what puts a separate
recorder's words, waveform and sound where they belong against the footage. The
footage is the master: a recording is heard for exactly the part of it that was
running while the footage was.

Pressing ▶ answers before it runs. A session with no sources says
`add at least one source` in the status line and nothing starts; two inputs whose
file names would land in the same `inputs/<name>` folder refuse with
`A and B have the same name — rename one`, because the second would overwrite the
first's whole record. Both refusals happen before the run is opened, so ⏸ never
appears for work that never began.

A previous run that died inside Describe is cleaned up first: its `events.tsv` and
`state.txt` are removed and the log says so, while the scaled frames are kept —
they are correct no matter where the description stopped, and re-extracting them
costs a minute per video for nothing.

Pressing ▶ then does, in order:

1. **Optional voice separation** — a source flagged for it (✂) is decoded to 44.1 kHz
   stereo, sent to the separation model in pieces of at most 300 s cut at silences, and
   split into voice and everything else; the two halves replace it in the session. The
   run's stages are planned once at its start, with separation after frames and speech.
2. **Audio extraction and frames** — 16 kHz mono wav per source, and a JPEG out
   of the footage on a fixed quarter-second grid that restarts at every scene
   change, so a new slide's first picture is always among them. The scene pass
   looks at four frames a second over the whole video; frames are kept at the
   video's own size, and the text check decides which of them the model sees.
3. **Speech to text** — every source transcribed by `qwen3-asr` unless Settings names
   another model, with word-level times. A long
   recording is asked about in even pieces (60 s for the qwen3 family, 300 s
   otherwise), each cut moved to a silence where one is nearby, and an
   out-of-memory answer (the audio server's "Failed to allocate" counts as one)
   halves the piece size down to 20 s; hearing nothing at all
   is a real answer — an empty transcript, not a failure. A file
   under two seconds — a recorder opened and closed again — is written up as
   silence without asking any server, and a video shorter than the frame
   interval keeps its one frame.
4. **Forced alignment** — a second pass that times each word to within about
   20 ms. This matters more than it sounds: the best transcriber here returns no
   word times at all, ASR timestamps elsewhere run a third of a second late, and
   every cut point in the app is placed on a word edge. The aligner is given the
   recording one piece at a time, and each piece carries the words the ASR heard
   in exactly those seconds (`asrchunks.json`) whenever those pieces' texts make
   up the transcript word for word — only otherwise is the text shared out by an
   estimate. A forced aligner cannot decline the text it
   is handed, so a guess that runs high compresses real speech and leaves the
   rest of the recording with no words over it, which the cut then deletes as
   footage where nobody spoke. Digits have no sound the aligner knows, so a
   number is handed to it said as words and folded back into the digits after.
5. **Diarization** — who spoke when, merged into the transcript. The window it
   asks for shrinks until the server can hold it (90 s, then 45, then 25): the
   model permits 90 s, but the buffer grows with the window and a machine with
   an LLM's weights pinned beside it may have no 2.9 GB hole to put one in. When
   the server answers that it has no room, its audio models (the recogniser and
   aligner still loaded from the steps before) are unloaded and the window asked
   once more, which the log says.
6. **Text gate and Describe** — first the text gate: pairs of frames at most 20 s apart go
   to the decision model (the main model when none is set), which says whether the text on
   screen changed; a changed pair is halved down to a second, so the gate's changes become
   the scenes. Then the frames go to a vision model in small batches, each batch
   carrying the words heard in those seconds and a rolling summary of what has
   happened so far, so the answer is *what is happening* rather than *what is in
   this picture*. What the model actually sees is not every picture on disk: each
   scene's first frame, then one every 20 seconds until the next change, so a new
   slide's opening picture is always in the batch even when it falls between two of
   them. The gate and Describe run their recordings side by side, up to the `slots` the
   LLM server's `/health` reports; chunks inside one recording stay in order. Those copies are scaled to 896 px wide for sending while the frames the
   project keeps stay at the video's own size. A run that stopped mid-Describe
   resumes at the first unanswered chunk rather than re-describing what is already
   logged; a recording described without trouble says nothing in the log (the
   status line shows where the stage is). A folder extracted frame-by-frame is refused rather
   than described — without a fixed interval there is nothing to stamp or resume on.
   Output is one EVENT line per frame, stamped on that frame's
   second; a frame in which nothing changed says only `same` and is folded
   into the line before it when the log is read, so a change is dated to the
   second it happened and a brief still reads one line per thing that happened.
7. **Fix** — the raw transcripts are cleaned into publishable text, grounded in
   the event log and in what other microphones heard at the same moment, recordings
   side by side up to the same slots. Times and speaker labels pass through
   byte-identical, enforced.
8. **Merge** — everything above becomes one session timeline: every spoken line
   and every EVENT line on one clock.
9. **One word list for the session** — before anything is marked, the aligned (or,
   where there was no aligner, the recogniser's) word timings are glued into words on
   the session clock and saved once. A word put on almost no sound *and* landing well
   after the word before it — under a tenth of its recording's median loudness, more
   than a second late — is taken as placed on the wrong breath and timed at that
   previous word's end, so a clip ending there does not carry the silence with it;
   each one is named in the log. The list then carries the raw transcript's case and
   punctuation and the fix pass's spelling over the recogniser's bare words. Times
   stop changing here: from this point only how a word is written changes, never when
   it is, which is what lets the marks, the joins, `final.txt` and the captions all
   read the same words.
10. **Mark what was said twice** — the app asks whether any part of the talk is
   a retake of something said earlier, and marks those stretches abandoned
   rather than deleting them. Fewer than four spoken lines and there is nothing
   to compare, so nothing is marked — but the empty marks file is still written,
   because its presence is what tells the cut stage this question was asked. The
   brief the model is given numbers every line and flags each pause of 1.5 s or
   more, which is where a retake usually starts. The same question is put three
   times and the answers pooled and deduped, since one pass hears some repeats
   and misses others. A mark shorter than 0.3 s is treated as a breath and
   dropped, and a mark is trimmed back to the words the later take actually
   repeats rather than swallowing the sentence before it. If more than 40 % of
   the speech would be called abandoned, the whole thing is refused — that is a
   misreading, not an edit — and the refusal is the only line in the log.

Every stage is skipped if its output is already on disk, so a re-run resumes
rather than starting over. ⏸ parks the run between requests; ⏹ ends it.

The right-hand pane is what you want the editor to know about this session — who is
in it, how names are spelled, what has to end up in the video, how long it should
be — and every request this project makes carries it. Its heading offers a **Profile**:
choose one and the box becomes that profile's form. The prompts are not listed here: a
profile's sections replace a step's wording for a project using it. Nothing is saved by
a button: every keystroke goes to disk as you type it.

Along the bottom of the window, `Inputs:` counts what Prepare has read — frames
to the describe model and transcript lines to the fixer — with the same
arithmetic broken down per file on hover; `Outputs: Prepare:` counts what the
page has written, its folder button naming the three subfolders the count
covers; pressing it opens the app's own file dialog in the page's output folder,
and a file picked there opens as a log link does. Both refresh when you switch tabs.

What each step reads and writes. The first four rows are real output from a German lecture; the
others show each file's shape with made-up content.

| Step | Input | Output |
|---|---|---|
| Audio | `2026-11-01 10-58-42.mkv` | `inputs/<source>/voice16k.wav`, 16 kHz mono |
| Speech to text | that wav | `transcript.tsv`: `1.41  11.41  SPEAKER_00  wikipedia funktioniert im prinzip genauso …` |
| Alignment | the wav and the heard words | `words.aligned.json`: `{"word":"wikipedia","start_sample":22522,"end_sample":31482}` (22522 / 16000 = 1.41 s) |
| Text gate | two screenshots | `judge_text({"changed": true, "what": "Terminal now shows \"nano\" typed at the prompt (previously empty)"})` |
| Describe | the chosen frames, the words heard, the summary so far | `EVENT [+0s]: same`, `EVENT [+1s]: Calm; a new slide on server-side rendering appears.`, `STATE: A lecture on web architecture, now at server-side rendering.` |
| Fix | `wikipedia funktioniert im prinzip genauso` | `Wikipedia funktioniert im Prinzip genauso.`, with the same times and speaker |
| Merge | the fixed lines and the events | `session.txt`: `0:01 Wikipedia funktioniert im Prinzip genauso.` |
| Mark what was said twice | the numbered lines | `retakes.tsv`: the stretches said twice, marked abandoned rather than deleted |

### Video style

There is no dropdown: the policy fields `markingPass` and `cutMode`, set from the User
Context, choose **which pipeline runs**, not which wording is used. With no context they
are retakes and a model-chosen cut. The two ends of that choice:

**Joins, cut from the words** — a read to camera, where the speech *is* the video. Everything you
said goes in; only the mistakes in the saying come out. You stop the recording
when you stumble and say it again, so the mistakes are at the **joins**, and
that is what the model is asked about: one join at a time, the last words of
the take that was interrupted and the first words of the take that follows, as
they are written. It answers by one tool call, `remove_at_join`, with the words that come off each
side, quoted (`drop_before`, `drop_after`), so the two run on as one sentence, and
*nothing* else. Joins are asked one at a time, at temperature 0 rather than the 1.0
other thinking jobs run at, since a join has one right answer: the cut comes out
closer to the hand-made one and nearly the same every run. Two empty quotes
are a whole answer: a recording stopped to change a slide is not a stumble. The
side **before** the join is cut first and as far back as the repetition goes,
because what was said last is what you meant to keep.

Each removal becomes a cut whose edges are fenced by the surviving words on
either side: the cut can never touch a word that stays, and within that fence
the audio envelope picks the quietest moment to splice at. What survives is
written to `prepare/transcript/final.txt`, punctuated and readable — delete a
word there by hand, press Cut, and it is out of the video, with no model asked.

A join's answer is checked before anything is removed. It must leave out one
stretch, next to the join: an answer that cuts two separate stretches, or more
than forty words, or more than sixty percent of what it was shown, is refused
and the stumble stays in, with the reason on the log. A take given up whole may
go past forty words: one the take after says again, most of its words in order,
or one that opens where the take after starts again and says it shorter. Both limits count words
that were said: an entry the fixed transcript wrote out of the text is no word
on either side. A refused join is asked
once more; if that fails too, nothing is removed there. Where the take after a
cut opens by saying again five or more words already said in the sixty before
it, that is a restart the model trimmed only the tail of: the whole first
attempt goes, from where those words were first said, and the log says
`… started over after the cut -- the first attempt goes`. The same holds when the
model takes the repeat out of the later take instead: the later saying is the one
kept, and the earlier one goes through to the join. A take of twelve words or fewer
between two joins is a start given up, so the join before it is shown the take after
it too, where the speaker really started again. Where an earlier take starts within
the forty words before a join, the model is shown where, and a restart that goes back
into that take is removed from there through the join. An answer that removes both
sayings of the same words, at the end of one take and the start of the next, is asked
about once more, as given or with the take after left whole, since neither saying
would stay. And when a join takes
out every word of a recording, that recording is not silently dropped — it is
flagged yellow on the Cut page as gone whole, worth a look.

**Retakes, cut by the model** — a session where the interesting moments have to be *chosen*. The
cut model reads the whole session timeline and answers with the segments worth
keeping, to a target length if the context names one.

Both describe the frames, because the thumbnail is picked by what is on
one.

### Cut

The session on a timeline: thumbnails per camera row, each with its waveform strip
below, everything the cut keeps tinted green. Time nobody filmed takes no width
at all, so two recordings meet with a striped amber border each.

One toolbar runs across the page in six groups, left to right: transport (▶ the
recording, ▶✂ the cut, ▶✂✂ every cut, and the frame steps), the preview volume,
the verbs (＋ Add, | Split, － Remove, ⧉ Copy, ⧉ Paste, Insert), the
**✚ Effect** dropdown, history (↶ Undo `Ctrl+Z`, ↷ Redo `Ctrl+Shift+Z` or
`Ctrl+Y`, Revert, ✗ Clear) and zoom (**− +**). Each press scales by a quarter-step
and stops at both ends — in at 240 px a second, out where the whole session
fits, so you can never scroll past the end of your own recording. Drag the bottom edge
of a picture row (the pointer turns into an up-down arrow there) to make the
thumbnails bigger or smaller, between 40 and 160 px; the page opens at 64 px. The
line above a row's sound strip sizes the strip the same way.

Picking an entry under **✚ Effect** adds that kind of effect at the red line with its kind's own
default: a bare caption lands in the lower third, a drawing in the middle, a volume on the whole bed.
It starts two seconds wide — drag it to the length you want — and
**↶ Undo** takes it back.

**🔊 Volume** opens a form instead — "Volume a – b", named for the seconds it is about: your marked
stretch if you have one, else two seconds from the red line. In it: **Volume %** (0–1000; 100 is as
recorded, 0 silent), **Length** (at least 0.1 s), **Fade in**, **Fade out** and **Curve**. Volumes that
overlap multiply rather than replace each other, and the gain is already audible when the preview is
paused, so you can park the line inside a raised passage and hear what it will do before playing. The
status ends "— the picture is untouched": a volume changes what you hear and no pixel. With neither a
marked stretch nor a placed line it says so instead of opening anything.

**🏷 Label** opens "Label at m:ss" — the moment it marks, named for where the line stands. Two fields: a
**Name**, which is what you call that moment ("the reveal", "boss fight"), and a **Length** of at least 0.4 s,
how wide the marked moment is drawn. A label changes nothing in the video: the tag shows on the effects lane and
is never rendered, and the narration writer is told about it as MARKED. A label with no name is not placed —
type one and it is marked.

Once an effect is on the lane (F3.8) you work with the band itself rather than the menu. A **click** opens its
form again, titled for the moment it belongs to; a **drag of the middle** moves the whole thing, both ends
snapping to clip borders, other effects' ends and the red line within 8 px; a **drag of either end**
resizes it, stopping at 0.1 s so a band can never be squeezed out of existence. The **round ✕ at its right
end** takes it out — only bands wide enough to show one clearly away from their own grips offer it — and **Esc**
drops whatever you are holding and cancels. Every form is live: the first answer you accept costs one undo
entry, keystrokes land as you type rather than per character, and the footer says so — *kept as you type, ↶
Undo takes the whole edit back*. Editing a band you already picked up re-reads the effect as it now stands,
so a box or length changed elsewhere shows up in the form instead of being overwritten by what was there
when you opened it.

**✐ Captions** (F3.9) is the one effect you don't place at all: after the cut, it asks the model over the
kept clips in batches of five, showing each clip's length and what was said over it as offsets inside that
clip. Captions come back as text on the lane; ones too short to read or with no words are dropped without a
fuss, a batch that names a clip it wasn't shown loses that whole reply and is asked once more, and if it fails
again you get a `!!! captions: clips a–b skipped -- the cut stands without them` line rather than a failed
run. **↶ Undo** takes the entire pass back in one step, and the button is greyed out when the Captions policy
is off.

**⏩ Speeds** (F3.10) asks the model once, over the whole cut — its total length and where the captions sit —
which stretches run dull. A clip carrying a caption won't be hurried, and the app says so out loud rather than
dropping the request quietly; a rate of about 1 is ignored as if it had not been said. Two fast stretches at the
same rate that come within four seconds of each other merge into one, so the tempo change reads as a single move
instead of a stutter. If the answer is unusable after a second try you get `!!! speed: no usable answer — every
clip plays at 1` rather than a failed run. **↶ Undo** takes the whole pass back, and the button is greyed when
the Speeds policy is off. There is no minimum length for a clip to be sped up.

**✨ Decorations** (F3.11) asks the model once, over every kept clip, told what each clip's
captions and speed already do to it — because a caption rules a zoom out, and a clip already
running at ×4 wants a different decoration. It asks for the three kinds you can place by hand:
a zoom, one stop, and volume for a level change, a duck or a mute. A decoration on a clip you
were never shown is refused outright and the whole answer is thrown away; one whose kind isn't a
zoom, stop or volume, or whose span is empty, is skipped and the reason is said rather than lost.
What lands is decorated with the app's own defaults, not the model's: a zoom centred in the
frame at 60 % of its height, a stop that holds the picture still for the seconds it named, a
volume that ramps in and out over the second or the quarter-clip, whichever is shorter. A volume
asked for at gain 1 changes nothing and is ignored; a gain of 0 is kept, because silence is
something you can mean. `>>> effects: 3 decoration(s)` is what the log says when it answers, and
`!!! effects: no usable answer -- the cut stands without them` when the second try fails too.
**↶ Undo** takes the whole pass back in one step, and the button is greyed when the Decorations
policy is off.

Every effect is held to the cut as it will actually play (F3.12). Once edge snapping, dead-air
removal, mark removal and coalescing have moved the timeline — or once you press － Remove — an
effect aimed at the seconds that went away goes with them: a band trimmed to what survives is dropped
if less than 1 s of it is left (`P.eng.effectMinSurvivingSeconds`), while a longer survivor keeps
its new place and length, its fades shrinking with it. The status line says `effects clamped to the
cut — N dropped`, the log carries `>>> N effect(s) pointed at footage the final cut does not keep —
dropped`, and one ↶ takes the clamp back together with the edit that caused it. A cut whose effects
already sit inside kept footage changes nothing at all: `nothing to clamp — every effect sits inside
the footage the cut keeps`, and no undo step is spent on it.

**⊕ Zoom** is the one entry that does not add anything when you pick it — it waits for you to draw
the box. The picture's camera layer steps aside so you can see the whole source, and you drag a
rectangle wherever the close-up should be; let go and the form opens, titled with the second it
belongs to, where you say how long the move lasts and how it ends: **Pull back** for a passing
close-up that opens out again on its own, or **Stay on it** for a reframing that keeps that region
from there on (that is how a vertical short is cut out of widescreen footage). A camera that stays has
no way back, so its fade-out is greyed out rather than left for you to get wrong. Press Esc before
drawing anything and nothing happens at all. Every other effect still lands straight away.

**Aspect ratio** in the form column is the shape of the finished video: the footage's own, or 9:16,
1:1, 4:5 and 16:9. Picking a shape nobody has framed yet does two things at once — it stores that
shape and puts a whole-frame zoom at the very start, so the video has a framing from its first frame
instead of opening on bars. If the lane already holds a zoom that stays inside the new shape, your
zooms are left alone and keep deciding what shows; the shape still changes. One **↶ Undo** takes the
shape and the starting zoom back together. The outline drawn on the preview is what the finished video
shows, not a guide line.

**⏩ Speed** works on whatever you marked, as long as the mark is at least a fifth of a second — then the
effect's seconds are your seconds and it opens at half speed. With no mark but the red line down, it
becomes a two-second stop right there. The form asks six things: the rate, what the sound does, how
long, the fade in, the fade out, and the curve. **×0 means a hold**, not a very slow clip: the picture
stands still while the clock runs, and the footage underneath keeps running normally. If you marked a
stretch too short for a rate to fit without going under what the render can cut, the **rate gives way
instead of your mark moving** — your seconds stay where you put them. Under the sound choice a note tells
you what that answer costs: how many seconds the sound ends up behind the picture, and that going back in
sync skips those seconds. Esc or Cancel leaves everything alone. One **↶ Undo** takes the whole effect
back. Where a fast stretch and a slow one overlap, they don't fight — the two rates average across each
span, so overlapping effects blend rather than one winning outright.

**▨ Image** (it was called ▨ SVG) is the other entry that adds nothing when you pick it — it takes an SVG
drawing or a picture (png, jpg, webp, gif, bmp), keeps its shape inside its box in the preview and in the
finished video alike, and unlike ⊕ Zoom it asks for the drawing *first*: a chooser opens in the shared `assets/` folder, because arming you to place a drawing
you haven't chosen would put the box down for nothing. Close that chooser without picking anything and
nothing happens. Once you have picked one, its name appears in what the app says next: drag the box it
goes in anywhere on the picture, any shape — the drawing keeps its own shape inside whatever you draw —
or just click, which puts it across the middle — the drawing is on the picture as you let go. The form
that opens is titled with the second it belongs to and leads with the file, so **Choose…** swaps the
drawing without losing the box or the seconds you had typed; after that it's Length, the two fades and
the curve like every other effect, and every change you make there lands at once (there is no Apply).
A drawing with no file is never placed, and a length too short for one is refused by name, right in
the form. Esc or the form's ✕ closes it, and one **↶ Undo** takes the placed drawing and all its edits back.

Below the camera rows, the **effects lane** shows one row per group of effects that overlap in time,
each kind in its own colour so a zoom never looks like a caption, and a staying zoom is coloured apart
from a passing one. The lane keeps its height even when nothing is on it: an empty lane is the ordinary
state, not a collapsed one. In the paused preview everything outside the camera rect is dimmed, the
overlays draw at the see-through-ness their fades give them, and the one you are holding draws full with
a dashed violet outline so you can tell it apart from what is already placed. While a delayed sound
answer is still running behind the picture, a plate reads `sound 2.0 s behind` (or `ahead`) on the bar —
but only where the bar is wide enough to hold the words; a narrow bar says nothing rather than truncating.

History answers for what you changed on the page. **↶ Undo** walks back one step and
says how many kept stretches are left; **↷ Redo** walks forward again, and `Ctrl+Z`,
`Ctrl+Shift+Z` and `Ctrl+Y` all reach the same walk as the buttons do. **Revert** goes
back to the last suggestion — or, if nothing has been suggested this session, to what the
page opened with — and your own edits come back with Undo afterwards. When there is
nothing to go back to, both of them say so plainly instead of pretending to move: "nothing
to undo", "nothing to revert". **✗ Clear** takes every kept stretch and every effect off
in one step, and leaves your recordings, rows and shifts exactly where you put
them; it refuses when there is nothing on the page to clear. The walk holds its last 50
states, so a long session loses its earliest steps first, never the whole history.

The page opens as soon as there is footage — you can lay the session out, see
where takes fall against each other, shift a recording by hand and listen,
before anything has been transcribed.

▶ asks the model for a cut — or, when your policy says **cut by the words**, builds it from your marks
with no model at all. It refuses before asking anything when it cannot do the job: while another run is
going, while you have hand edits ("press Revert first for a fresh suggestion"), or before Describe has
produced a session timeline. With a target length it aims the cut at that window; with none it keeps what
is worth keeping, and it only asks for the captions, speed and decoration passes your policy switched on.
A join where the clip before ends on an inhale and the clip after opens with one gets one breath, not two:
the first clip ends where its breath begins, and the log names each such join.
Whatever comes back lands as one Undo, keeps the inserts you placed by hand, and replaces the effects with
the ones that still sit on footage the cut actually keeps.

The page also carries its own **▶ Play the recording** control: it plays from the red line and lets
every second through, cuts and all; where a recording ends it walks on to the next one rather than
stopping there. Pressing it again pauses; ⏹ ends what it started. Reopening the project
brings the red line back to where you left it, read from `cut/line.json` beside the cut — unless the
footage no longer covers that second, in which case the page simply starts at the beginning. And
closing the window always saves the line, even a moment after the last automatic save,
so the position you closed on is the position you open on. Beside it sits **▶✂ Play the cut**, which
plays the finished video instead: removed stretches are skipped, the line jumps to
the next clip's first playable second and stops past the last one, speed effects
hold their flat rate, a stop shows its still and volume applies; the sound is
silenced past each kept stretch's end, so a clip ends where the render cuts it
rather than letting the next word's start through — and the clock
reads the cut's own time, not the session's. Pressing it while the preview is the
recording switches over and snaps the line onto kept material ("preview is the cut —
the clock reads the finished video"); pressing it during a review ends the review
and carries on as the plain cut. With no clips there is nothing to skip to, so the
button is greyed and every other way in (Space, a click on the picture, the run
bar) answers "the cut is empty — add a clip to play it, or press ▶ to play the
recording instead". And **▶✂✂ Review every cut** hears every splice in one sitting without watching the
minutes between them: ten seconds of the finished video before each join and ten after it, one join
after the other, pausing with "reviewed all N cuts" once the last has been heard. It starts wherever
the red line stands — inside a join's window it plays on, between windows it seeks to the next run-up,
past the last join it wraps to the first — and it ends if you move the line by hand ("the line was
moved — the cut review is over; ▶✂✂ starts it again"). With fewer than two clips there is no join to
hear, so it says "nothing to review — a cut needs two clips to have a join between them". Each of the
three buttons wears ⏸ only while its own thing runs; pressing another switches the preview without
stopping it, and exactly one is lit at a time.

Under them sits the **preview volume** slider, labelled and 0–100. It is one setting for the whole app: every place
it is shown mirrors the same number, and it changes nothing that gets rendered — the render mixes what
each scene hears at recorded levels, so how loud your preview was is never in the file. What you hear
per second follows the scene under the red line: the sound of the camera it is shown from — its own, or the
separate recording ▶ Prepare put into it — unless that scene silences it, and a muted picture goes quiet by
mute, not by stopping anything. Music or a sound from elsewhere goes in through Insert. Volume effects
and speed over the line raise the gain and set the rate as you play over them.

Below that is where you **select**: a left-drag draws a band scoped to whatever ground it was drawn on —
that row's footage, or one recording's sound — and the `Selection:` readout under it follows the band live.
Where the drag STARTS is what decides what you get: pressing on a picture row selects that camera's footage,
pressing on the ruler selects the whole timeline's footage, and pressing on the effects lane takes no
selection at all — it puts down the effect you were holding. Once started, a drag keeps that ground even if
the pointer wanders across another band, so the readout never changes its mind about what you drew. The band's
ends resize, its middle moves, and **✕ Clear selection** takes the selection away and nothing else; the cut
keeps every clip. Ends snap to clip borders, recording ends, effect ends and the red line when released
near one. A selection of *sound* rather than pictures greys ＋ Add, | Split and － Remove and points ⧉ Copy
at the sound instead, which comes back as laid-over sound rather than a cut.

Under the readout sit those three verbs. **＋ Add** keeps the selected stretch as scenes — one per filmed
run, each end snapped to a clip edge (or, with no aligner, the edge of a silence) within 8 px of
where you let go, never further — and takes that span
off every other camera; the status line says whether anything was taken from another camera, and
↶ Undo (Ctrl+Z) gives it back. **| Split** puts a border at each end of the band and removes nothing:
the band stays up so you can see what you asked for, and the right half is marked so no automatic pass
joins it back. With nothing selected, | Split cuts once at the red line and hands you the second half.
**— Remove** drops exactly the selection; remainders of at least a frame survive either side. Every one of
them answers in words when it cannot act — a band under one second is too short to add, a sound selection
cannot be added to, split or removed, and a stretch the cut already keeps none of has nothing to drop.

**⌦ / Delete / BackSpace** works on whatever is in hand, in this order: a held effect, then a held clip
(the only way to remove a spliced card), then the selection, then the scene under the red line — and if
none of those is there it says so rather than guessing.

**⧉ Copy** takes the selected stretch into hand, where it stays until you use it or let go of it. A band
under a second is refused — there is nothing worth copying that short — and taking a copy leaves the band on
screen, because copying is reading, not editing. **⧉ Paste** puts what is in hand at the red line. Copied
*footage* comes in as a spliced `copy:<seconds>` card and the video gets longer, with the status line
naming both totals: what the cut is now and what it was. Copied *sound* is laid over the kept footage as
one piece per kept stretch, and refused outright when the cut keeps no picture under it rather than being
hung in silence. Either way the paste consumes the copy, so the same seconds cannot be pasted twice.
**Esc** drops whatever is in hand, and only that key, so
typing anywhere else is untouched.

The toolbar has three ▶s of its own: plain ▶ plays
the recording, every second of it; ▶✂ plays the cut, removed stretches skipped,
with the clock on the finished video's time; ▶✂✂ reviews the cuts — ten seconds
of the finished video before each join and ten after it, one join after the
other, stopping after the last — so every splice is heard in one sitting
without watching the minutes between them.

From then on the cut is yours: drag to select, ＋ Add,
✕ to drop, ⌦ for whatever is in hand, Revert to go back to the suggestion.
**Trim a clip edge by dragging it** — with the left button, on the pictures, on the
row's sound strip under them or on the green bar above them — or ‹f and f› a frame
at a time once it is a clip in hand.
The strip you drag on shows the ruler along the top, its ticks counting seconds of
footage on a spacing that follows the zoom, so a night between two recordings is no
jump in the numbers; under it the kept stretches of the cut as one green bar
with a visible border where each clip starts and ends. A press takes a border when
it lands within 6 px of it; that is how near you have to aim. Everything snaps to word edges,
silences and visual cuts, with the pointer showing what a press would grab.

Trimming stops where the cut would break: an end won't go below a second of scene, past the next clip, or
past the recording's end, and a start won't go above a second short or before the previous clip. Drop a
border flush against a neighbour (within about a frame) and the two join back into one scene — same camera
only, never a card — with **↶ Undo** putting the border back; otherwise the clip simply lands on the edge
you left it at, and the status line reads "clip N: 00:40 – 01:24 (43.5 s)".

The right button drags nothing on the Cut page: a recording is placed by the time stamp in its name and
lined up against the others by ▶ Prepare's sound sync, and a right click never moves the red line.

You can also splice in cards, stills and sounds, switch which camera a scene is
shown from, silence a scene's sound, and add effects — zoom, hold, speed,
volume, captions, drawings — each proposed by its own model pass after the cut
and each editable by hand.

Each camera of the session gets its own coloured row, and two recordings that overlap in time never share
one: an overlapping recording gets a row of its own. Clicking a row makes the preview watch that camera —
the picture comes from there until you press ▶, which hands playback back to the cut itself. The row's name plate carries the shift correction between
its clock and the cut's (so `cam1 -19.00 s` reads as "camera 2 sits 19 seconds earlier"), and while a
row is watched the status line says so once when the red line reaches a scene kept from another camera.
On each row, the 🔍 badge picks which camera shows the scene under the red line; the 🔈 badge silences
that camera's sound for this scene only, and the row's gutter switch silences it for every scene shown from
that row. Silencing a sound takes it out of what you hear and the video, but never a scene out of the cut.

Time the cut throws away can be folded out of the way too. Press **−** over a stretch the cut drops — a hole
between two kept clips, or the head or tail of what was filmed — and it collapses to a seam, the clips either
side meeting where the gap used to be. Press **+** on that seam and it opens again. The gutter badge does every
gap at once: one press folds them all, the next unfolds them all. A gap too narrow to fit the badge gets none,
so you are never offered a control wider than the thing it folds. Folding changes nothing about the cut — it is
a view, not an edit, so undo leaves it alone and nothing measured with it moves — but the page remembers it:
reopen the project and the same stretches are still folded. An emptied bottom row stays on screen until you press
its ✕.

**Insert** puts something the session never recorded into the cut — a sting, a still, a tier board, a song.
Click where it goes (a red line or a marked band answers "where"; with neither, Insert says so rather than
guessing) and the chooser opens in `assets/`, where the built-in cards are written the first time you ask.
Two ways to place it: **BETWEEN** the footage cuts the clip open for the card, so the video grows by the
card's own seconds while costing no session time; **OVER** takes exactly the seconds it runs, the same as
－ Remove, and only the picture changes if you leave the sound running under it. A sound is laid over the kept
footage, one piece per stretch, each resuming where that piece stands, and it refuses where there is no
picture under it. A card's own holes come out of the file, so the form asks for each declared field by name
(with a Logo… picker where the card wants a mark), and what you type rides on the end of the path, which
makes one file a different card every time. A **still picture** is placed by what it is made of: a logo
with see-through pixels opens on a third way, **ON the picture** — an ▨ Image overlay in the top-right corner,
a bar with its start and stop on the effects lane, its box movable on the preview — and an opaque picture (a
screenshot) opens on **OVER** the selection or the next 4 s, the camera's sound playing on under it in the
preview and in the finished video; BETWEEN is still there to pick. Every insert carries a name plate on the
band: click it to re-open that card's form (Apply puts the new answer in its place, one ↶), right-click it to
take the insert out — one laid over gives its seconds back to the camera. If the card left the cut while the
form was open, it says so plainly instead of editing a ghost. The same goes for every item on the band: point
at an effect's bar or badge or an insert's plate and it is outlined white and named; a
right-click removes it, and ↶ Undo brings it back.

### Narrate

An editable line per clip: what is said over it, in which voice, with what
emotion. ▶ writes the lines the cut does not have and speaks the ones not
already in the cache; rewriting every existing line too is a choice you turn on
(`P.policy.narrationRewrite`, in the project file; the model does not set it), never the default — off, only a clip with no line
gets one. The list of clips you marked as playing their own audio is yours, not the
model's: it survives a rewrite of the lines. Before anything is overwritten the
previous record is kept as `narrate/narration.prev.json`. A clip grows, or the speech
speeds up, when a line does not fit — both are logged. The row's warning is the same rule read early: it runs
the render's own fitting ladder over every line of that clip together, so the row never promises a fix the
render would not apply — 'moved earlier' where sliding is enough, 'moved earlier and sped up' where the
speech also has to run faster. The writing itself is one long
call, tried up to three times: it thinks first, and stops thinking after an attempt that
wrote nothing. While it runs the bar reads `writing N/M clips` and only ever moves
forward, so a retry looks like work redone rather than undone; if all three attempts
fail, nothing is written. The narration is never answered from the reply cache — the
words are cheap to redo and the voice is the expensive part, so the synthesis cache is
the cache. There is no narration switch: when a video needs a narration you work on
this page, and when it does not you leave it alone. A video is narrated exactly when
its narration has lines with words; Produce speaks those, and with none it renders
without a voice and its Inputs say "no narration".

The page itself splits into a working column and the lines. Top left: the **Original audio** slider, the preview
with its transport (back 3 s · ▶ · forward 3 s) and ＋ to start a line at this second, a slider on the
cut's own clock with the readout `session · cut/length`, and the shared volume. Below it: the voice
picker — *No audio — captions only*, then Narrator 1..4 (up to the highest voice a
source on Prepare is tagged with), then every `.wav` in the voices folder — with
**Add file…** beside it, the take band — its waveform shows only once the voice on offer has a recording
on disk (`narrate/voice_ref_base.wav`), since there is nothing to select from otherwise; an empty voice
means *captions only*, so no band and nothing to clone — and answers to `＋` (make a take of what you
dragged), `－` (take those seconds back out) and `▶` (play them from the red bar); the sample sentence with `▶ ⏹ ⟳`, and the pitch slider from
−6 to +6 semitones. On the right, one row per line, sorted by clip then position: its time, what happens
at the end (`– mm:ss`, `(~)` while the take is still a guess, `(no line — this clip plays on its own
audio)`, `(caption — the viewer reads it; never spoken)`), the fit warning when a line runs past its
clip, and `▶` speak this line · `↻` a new take · `＋` a line below · `🗑` remove. A row's `▶` is heard, not
just spoken: the take lands in `narrate/tts/` and plays from its lead-in (three seconds ahead where those
seconds are the line's own) on the voice player at the game-audio level, over the cut's own picture when a
recording covers the clip; a take already on disk replays without dialling the synthesis server again. The text box carries
`[emotion] words`, or `[top|center|bottom] words` for a caption; a tag may name the second too
(`[excited @65] Weee` moves the line), but the box never prints that number back — the time field owns
it. At the bottom: the Inputs readout (`N clip(s) · mm:ss`, plus how many clips are unwritten and how
many lines sit off the cut) and Outputs (`narrate/ — narration.json, the voice reference and the
synthesis cache`). Where the prototype drew the row's plus sign as the full-width CJK character U+FF0B,
which shows as a missing-glyph box on machines without such a font, the rewrite uses the ordinary
list-add icon.

### Produce

Renders the video. Every clip is encoded once from its own recording, joined by
stream copy, loudness-normalized over the whole thing so the joins do not pump.
Container, codec, preset, quality, resolution, frame rate, audio bitrate, mono, frame
edges — all here.

**webm is its own answer**: picking it forces vp9 and turns "track in file"
into "none in the video", and the page says so on the status line rather than
changing your choice quietly. The **images row** takes up to eight pictures:
the first is the base the image model edits, the rest are references your
instruction can name — a ninth is refused, never silently dropped. Each slot's
**Change…** swaps that one picture for another file and leaves the slot where it
is: the row keeps its order, only the picture moves, so changing a reference
never makes a different picture the base. Over the thumbnail you **drag a box**
to put words on it; they print to fill the box, like a Text effect in Cut, and
pressing the box's **✎** opens "Words on the thumbnail" to reword it or remove
it — emptying the box and saving removes it too, since a box with no words has
nothing to print. The **title** is printed across the thumbnail, and reprinted when its
text changes, until you edit the picture by hand.

▶ over an unchanged project costs nothing: the render keeps `produce/final.stamp`
beside the video, a hash of what it reads — the encoder settings (not where the
file goes), the segments, each narration line with its take's size and mtime, each
recording's path, size and mtime, the aspect, the voice,
and the effects drawn over the segments and
the frame size they are drawn onto.
The same hash means the encode is skipped, and the skip is said out loud:
">>> the video is already what this page describes — not encoding it again
(↻ beside Transcode encodes anyway)". A skip writes no new stamp. Anything in those
groups makes the video stale and it encodes: a narration line added or reworded, a
take re-synthesised (its size or mtime moved), an encoder tick flipped, a recording
re-pointed at another file. The title, description, thumbnail and upload record are
not in it, so re-drawing a picture never makes a video stale; deleting
`produce/publish/` starts the upload text over without touching the video.

**Subtitles** come from Prepare's aligned words, not from a second transcription
and not from reading the finished video back: the words that survive the cut,
in each clip's own seconds, spelled the way the **fixed** transcript spells
them — so the sentence in your context asking for the script's spelling of a
name or a number reaches the subtitles too, whichever speech model heard it. A
clip with no narration line under it captions its own speech; an inserted sound,
a freeze or a clip with no video gets no cues. A caption ends where the speaker
breathed, when two rows of 42 characters are full, or after six seconds on
screen; a gap shorter than 1.2 s holds the caption already up instead of going
blank, and words too brief to read are folded into the caption that follows. The
cue times are moved onto the encoded clips' measured lengths after the join, since a
clip's picture ends on a whole frame and over a hundred clips that drift is seconds. An `.srt` **and** a `.vtt` are written beside the video on every
render, one pair per language, whatever else you asked for — the video itself
can carry them burned into the picture, as a track inside the file, or not at
all. The `.vtt` is there because a browser reads no other subtitle format and
ignores the tracks muxed into the file; a `<video>` tag pointing at the poster
and every track is written out beside them, ready to paste into a page. A
`produce/final.html` is written with them — a bare `<video poster controls src
preload="none">`, its `poster=` the thumbnail as `final.jpg` and one `<track>`
per `.vtt`, your own language first and default — because a browser shows none
of the tracks muxed into the file. Open it over http rather than by
double-clicking: a `file://` page is refused every `<track>`. An mkv or an h265
says so in the log, since no browser plays them. **Translate**
takes the same cues into other languages — the track goes over in requests of
150 numbered lines, the batches side by side up to the LLM server's slots, answered one line at a time, and a number that never comes
back is asked for once more by its original number before the line ships in the
source language with a warning naming it. A track is never dropped for one bad
line, and your own language is never translated into itself.

The **thumbnail** is either drawn by an image model from real frames of your
video, or — where your context asks for a picture the video already contains
("use the frame that shows the title slide") — the frame itself, cropped, with
the title printed on it locally. The title, the description and the thumbnail
instruction come from one model call that reads your context.

That call is the run's **words half**: it reads a brief of the finished video —
"THE FINISHED VIDEO: N clips, m:ss long", then what each clip is and what was
seen and said in it, then the narration at its time in the video (or the plain
statement that none has been written). It carries no caption
lines, and a clip's decorations as `MARKED:` lines; a long session's brief is bounded at
120 kB, folding each clip to its first lines and events and leaving the model to
read more with `get_lines`. Each tool answers what it actually did rather than
just "ok": a picked frame tells you the frame taken **and how far it sits from
the moment asked for** (frames exist only every interval, so the nearest is
taken at any distance) and that nothing will be drawn; setting an instruction
after a frame was picked is refused instead of silently clearing the frame; a
title answers the size it prints at, or warns that over seven words it will
overflow the band — and keeps the words either way. `publish.json` and
`description.txt` are written **before** anything is drawn, so a draw that fails
keeps the thinking rather than losing it. With nothing chosen and no frame named,
three frames spread over the kept footage fill the row. The drawing request
carries your instruction plus "Do not write any words, letters, titles, logos or
captions into the picture. Keep the upper/middle/lower part calm and uncluttered:
a title will be printed across it afterwards", at your video's aspect over 1280,
and it is skipped when the picture's own stamp says these images and this
instruction were already drawn. The marked texts print first, then the title, and
the title is reprinted whenever its text changes — until you edit the picture by
hand, after which it is yours. A reply missing the title, the instruction or the
description keeps last run's value.

Under the picture, the page's runs cost very different things. **↻** over the
picture asks the model for the picture again, as the prompt says: a frame of the
video is taken as it is with nothing drawn, an instruction is drawn with one
drawing call; one model call either way, and the title and description stay.
**↻ beside Title** is the only thing that rewrites text — one model call for its
three answers — and it does not touch the picture at all. Marking your own image
as the thumbnail copies it rather than referencing it, so it survives reopening,
and printing words on it costs no model call at all: they go over the drawn
picture, and the preview shows the text, width and position the export will use.
Every one of them refuses before it starts when there is nothing to work on, in
its own sentence: no cut, no picture, no rendered video. **⤓** offers a JPEG at
the first of 92, 85, 75, 60, 40 that fits 2 MiB, writes the last attempt even
if none of them did, and never rescales; **⤓ Save video** announces itself
("saving …", then "saved … — size") and copies the render out without making it
stale, since the stamp describes the file ▶ wrote; and **↻ Transcode** encodes
the rendered video again with the settings on the row — no model call. (It reads
and writes the same file today, so it fails; see 08 F5.7.)

What ▶ actually does, end to end: it clears `produce/clips/`, speaks every line
that has no take yet (nothing is spoken when the voice is "captions only" — those
lines ride the subtitle track alone), plans one clip per segment and fits each
narration line to its clip, writes `produce/clips/final.srt` on the produced
clock, encodes each clip with the seek before the input, the effect chain, the
narration mixed over the bed at the Game-audio level and then a limiter — each
clip cut to whole frames on the video's running clock, so the video never drifts
more than half a frame off the cut however many clips there are, its sound kept
uncompressed in an `.mkv` until the mux, and the bar filling by each clip's time on
screen as ffmpeg reports how far it got — joins
the clips by stream copy, moves the cues onto the clips' measured lengths, translates them only after the encodes so the
encoder never idles behind the model, then loudness-normalises and muxes with the
subtitle tracks and the mp4 faststart flag, and writes the `.srt` and `.vtt`
pair beside the video for each language. It asks at four points between its
subprocesses — before each line spoken, after each clip encoded, before the join,
and before the translate and mux — and a stop
leaves no stamp, so the next press does the whole thing rather than trusting
half a render.

---

## What it needs, and where the rest is

Three HTTP servers and ffmpeg, all local by default; the app starts none of them. The vision model
has to be able to read images, or Describe is the one job that cannot run.

- The servers, their defaults and what each is asked: [02 §1](02-services.md#1-the-servers); which job
  asks which: [02 §2](02-services.md#2-model-roles-which-job-asks-which-server); what waits for what, what
  runs side by side, memory and re-runs: [02 §6](02-services.md#6-what-waits-for-what).
- The Settings dialog and the settings file: [03 §5](03-shell.md#5-settings-dialog) and
  [03 §6](03-shell.md#6-the-settings-file).
- A project on disk, every folder, file and format: [01](01-project-and-files.md); the model cache and
  `requests.tsv`: [09 §6](09-llm-and-tools.md#6-cache) and [09 §10](09-llm-and-tools.md#10-every-request-timed-new).
- The rules the code holds to: [00 §2](00-principles.md#2-rules-the-prototype-holds-to-keep-them).
- Building, running, testing and releasing it: [`README.md`](../README.md) at the top of the tree.
