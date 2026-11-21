# 06 — Effects

<!-- nav -->
[← 05 Cut](05-cut.md) · [↑ Contents](README.md) · [07 Narrate →](07-narrate.md)

**Flows:** [F3.1](#f31-zoom-by-hand) · [F3.2](#f32-aspect-ratio) · [F3.3](#f33-speed-and-stop-by-hand) · [F3.4](#f34-text-caption-by-hand) · [F3.5](#f35-image-by-hand-svg-drawing-or-raster-picture) · [F3.6](#f36-volume-by-hand) · [F3.7](#f37-label-by-hand) · [F3.8](#f38-hold-move-resize-edit-remove) · [F3.9](#f39-captions-proposed-by-the-model-after-the-cut) · [F3.10](#f310-speeds-proposed-by-the-model) · [F3.11](#f311-decorations-proposed-by-the-model) · [F3.12](#f312-clamp-to-the-cut-as-applied) · [F3.13](#f313-audio-shift-by-hand-new-2026-11-19)
<!-- /nav -->

Zoom, speed (incl. stop), text, image (an SVG drawing or a raster picture; ▨ Image, called SVG until 2026-11-19), volume, label, audio shift (new). Each: one record in `cut.json`'s `fx` list, a bar on the effects lane, placed by hand (preview or lane) or proposed by the model after the cut. Preview and render share the functions turning an effect into a camera path, fitted title, fade or gain.

## 1. Record

| field | zoom | speed/stop | text | svg (▨ Image) | volume | label | audio shift (new) |
|---|---|---|---|---|---|---|---|
| t, dur | session second; total length incl. fades (the bar) | ✓ | ✓ | ✓ | ✓ | ✓ | the marker (where its reach starts); `dur` a 1 s mark, drawn as a badge |
| trans, tout, ease | glide in/out | ramp in/out (or the still's fades) | fade in/out | fade in/out | ramp in/out | – | – |
| cx, cy, hf | rect centre + height as fractions of the SOURCE frame (width follows the aspect) | – | box centre + height as fractions of the OUTPUT frame | same | – | – | – |
| wf | – | – | box width / output width | same | – | – | – |
| stay | pull back (false) or reframe until the next zoom (true) | – | – | – | – | – | – |
| rate, snd | – | rate (1 own clock; 0 = stop); sound answer "" / pitch / own / scene / mute | – | – | – | – | – |
| gain | – | – | – | – | linear gain, 0 = silence | – | – |
| text / src | – | – | the words | the file: an svg drawing or a raster picture (png, jpg, jpeg, webp, gif, bmp; 2026-11-19) | – | the name | – |
| cam (new) | the camera row it was framed on | – | – | – | – | – | the camera row whose sound it moves |
| lane (new) | – | – | – | – | "" = the whole bed; a lane's name = that lane only | – | – |
| delay (new) | – | – | – | – | – | – | seconds the sound is moved: + later than the picture, − earlier |
| reach (new) | – | – | – | – | – | – | "on" from `t` to the end of the video, "scene" the whole scene of the camera at `t` (or the next one), "rest" from `t` to that scene's end. Older "all", "start", "end" read as "on", "" as "scene" (`t` kept); only the new spellings are written (2026-11-19) |

Kind `audioshift`. `fill` (new, 2026-11-19, an ▨ Image only): the box is painted black behind the picture — the full-frame still Insert places ([05 F2.12](05-cut.md#f212-insert-a-card-still-video-or-sound) S5, box {0.5, 0.5, 1, 1}); written only when true. `delay` and `reach` are written only when set, so a file without an audio shift saves byte for byte as before. Legacy: `view` → zoom; `mute` → `snd: "mute"`. `ease` stores "" for linear, keeping old files byte-identical. Text/svg with no box → its kind's default (text: lower third; svg: middle); model-proposed captions carry no box → lower third. An image laid on the picture by Insert ([05 F2.12](05-cut.md#f212-insert-a-card-still-video-or-sound) S5) is written with its box: the top-right corner, a fifth of the width, its own shape kept.

## 2. The lane and the preview

![The effects lane with a zoom, a text, a speed, a volume and a label](img/06-lane.png)

**Badges (new, 2026-11-19).** On the band's effects lane a point in time (an audio shift) is always drawn as a round badge, and any other effect is when its bar would be narrower than the lane row is tall at the band's scale (at the page's opening zoom of 4 px a second that is anything under about 6.5 s; zoom in and it is a bar with its start and its stop): a disc of the kind's colour with the kind's mark on it, standing at the effect's start, placed, painted, hovered and pressed as the band's other badges are (05 §1: the pointing hand over it; a click opens its form under the pinned heading "edit ‹kind›"). An audio shift belongs to ONE camera and its badge stands on that camera's row of the band, in the lower part of its pictures at its point (stepping right past a lens or speaker badge it would cover, and beside another shift at the same point), not on the effects lane over every camera, where it takes no row (2026-11-20: the person could not tell which camera a shift was on — "it only goes to the first lane. Or is it applied to both?" — and two shifts on the lower camera stood stacked above the upper one's pictures); a camera with no row of its own leaves it on the effects lane. It is shown on the band only, never in the strip under the preview (first build: a square icon, and the shift also stood in that strip). The marks are written through Pango, so a glyph the UI font lacks comes from one that has it (first build: cairo's own text call, one font and no fallback, drew every kind's mark as an empty box; and an effect of a second or two was clipped to a pixel or two on an hour's band).

**Every item on the band, one rule (2026-11-19; the badges' hover and right-click came first, the rest followed the same day).** The items are an effect's badge, an effect's bar on the effects lane, an insert's name plate ([05 §1](05-cut.md#1-screen): along the top of its violet frame — one frame however many scenes it covers —, a spliced card's beside its hatched marker) and a cut lane's file on its own row. **Hover:** the item under the pointer is outlined white — a badge by a 2 px ring 2 px outside its plate (`spec/img/06-audioshift-hover.png`), a bar, a plate or a lane's file by a 2 px white rectangle just outside its box (`spec/img/06-image.png`); the band repaints only when the hovered item changes, and leaving the band clears it (first build: only the cursor changed, and only over badges). The band's tooltip names it in one shape, "‹what› ‹name› ‹when› — ‹what a click does› · right-click to remove": an effect "‹Kind› ‹caption› m:ss–m:ss — click to edit · right-click to remove" (the lane's caption of that kind; an audio shift is a point, "Audio shift +5s from here on at 00:15 — …"), an insert "Insert ‹file› m:ss–m:ss — click to edit · …" (one laid over: from its first piece's start to its last one's end) ("Insert ‹file› spliced in at m:ss for X s — …" when spliced; a pasted stretch "Insert the copy of m:ss … — a pasted copy has no form · …"), a lane "Lane ‹name› m:ss–m:ss — select on its row and ＋ Add cuts to it · right-click to remove". The pointer is the hand over a badge, a bar and a plate (a clip border at a plate's edge, and a bar's own two ends, show resize arrows first). **Click:** a badge or a bar opens its form (with an effect in hand the press puts that one down instead), a plate the insert's form on that card ([05 F2.12](05-cut.md#f212-insert-a-card-still-video-or-sound) S6); a lane's file keeps its row's meaning. A badge on a box keeps its own press. **Right-click** takes the item out through the door that already removes its kind, closing a form open on it first, and one ↶ brings it back: an effect through F3.8 S3's removal ("removed ‹Kind› — ↶ Undo takes it back"), an insert through its own taking-out (a spliced card goes, one laid over gives its seconds back to the camera's footage: "removed ‹file› — the footage under it is back — ↶ Undo takes it back"), a lane through its gutter ✕'s door. A right-click on a control (a ✕, a fold, a switch, a lens) or on nothing takes nothing. **The strip under the preview is gone (2026-11-20):** it repeated the band's effects lane in a second place, its own bars, its own ✕ and its own drag; every effect is on the band's effects lane alone, and the preview fills its pane. What only the strip did is on the band now: a drag on a bar's middle picks the effect up and moves it (F3.8 S1/S2: a click under 4 px of travel opens the form, past it the effect is in hand, slides with the hand snapped within 8 px to scene ends and other effects' ends, one ↶ per drag, "‹Kind› moved — ↶ Undo takes it back", said once in the log at the release), and a speed whose sound runs to the scene's end still shows its debt as the bar's right end dashed in violet while the line is inside it. **Ends and ✕ (2026-11-20):** a bar (and an insert laid over the footage, one frame however many scenes it covers) at least 32 px wide carries a round ✕ at its right end, 16 px in, clear of the end's grip: a dark disc with a white cross, the same badge a scene's ✕ is, ringed white under the pointer and named "remove ‹Kind› ‹caption› — ↶ Undo takes it back" ("remove Insert ‹file› — …"); a click takes the thing out through the same door its right-click uses, closing a form open on it, one ↶ back. The bar's caption stops short of it (first build: a thin cross drawn across the middle of the bar's words, with no hover and no press of its own on the band). **Ends:** an effect's bar on the band's effects lane at least 30 px wide is resized by its two ends, as its bar under the preview is ([F3.8](#f38-hold-move-resize-edit-remove) S2): within 6 px of an end the pointer shows the resize arrows; a drag moves that end by what the hand moved (a press a few px inside does not make it jump), landing on a scene border, the selection's edge, another effect's end or the red line within 8 px (S2's marks), the other end holds, never shorter than 0.1 s, kept on the tape; the status says "‹Kind› resized — ↶ Undo takes it back" and one ↶ takes the drag back; the press opens no form, and a form standing open on that effect closes first. An effect cuts no scene: its bar runs over section boundaries and gaps, and no section begins or ends where it does (first build: the band's bars had no grips, so a full-frame screenshot could be resized only in the strip under the preview).

<sub>Screenshot of the prototype on the ETH lecture project.</sub> Effects placed by hand for the shot: zoom and text at 1:21, speed ×0.5 at 2:23 (the rose wash on the pictures), volume at 3:55, label at 4:32. The picture shows the lane in its place among the tracks, and what surrounds it is the Cut page's, specified there and not here: the gutter with its fold-all badge and its lane and row sound switches, the selection band and the picture rows with their sound strips in [05 §1](05-cut.md#1-screen), and the 🔈 speaker badges on the rows in [05 F2.10](05-cut.md#f210-cameras-and-hearing).

![The preview during the zoom and the caption](img/06-preview.png)

<sub>Screenshot of the prototype on the ETH lecture project.</sub> At 1:22: the zoom frames the lecturer, the caption is fitted into its box — the same functions the render uses.

![The Effect menu](img/06-effect-menu.png)

<sub>Screenshot of the prototype on the ETH lecture project.</sub>

Colours: zoom (0.25,0.72,0.82), staying zoom (0.95,0.62,0.15), speed/stop (0.92,0.42,0.6), text (0.6,0.55,0.95), image (0.4,0.8,0.5), volume (0.95,0.85,0.2), label grey-white, audio shift (0.85,0.45,0.3). Rows (stacked top to bottom inside the lane, which sits between the selection band above and the picture rows below): first-fit by seconds, an effect going on the topmost row where it fits; a bar under 0.4 s is drawn on row 0 and claims no seconds there; a bar is drawn at least 48 px wide; lane one row deep even when empty.

Preview (paused): outside the camera rect dimmed black 0.45; rect stroked white with a plate (measured on the picture as the panel shows it: contained and centred, so on a panel wider or taller than the footage the rect and every mark are drawn on the centred picture, not from the panel's corner); visible overlays at real alpha, the held one full with a dashed violet outline; a box being drawn dashed. Playing: only the black mask over what the finished frame hides, plus titles; camera layer on the smoothed live clock. A stop's still: rendered from the scene's own camera, fitted on the footage's transform.

Preview vs render, deliberately different: preview runs speed at one flat rate (a rate change is a flushing seek); render follows ramps and averages overlaps; the two 1× sound answers cannot be previewed. Only "1× to the scene's end" draws the dashed debt tail ("1× to the effect's end" closes its gap on the effect's last frame); tail suppressed under 0.05 s of debt; "sound X s behind|ahead" plate once wider than 60 px.

## 3. Flows

**Tools, for [F3.9](#f39-captions-proposed-by-the-model-after-the-cut)–[F3.11](#f311-decorations-proposed-by-the-model):** each pass offers its tools and reads the calls. A server refusing the `tools` field gets the same body without it and the reply is parsed as JSON; a reply carrying a document instead of calls while tools are on the wire is asked again once. The passes run after the cut in the order captions, speeds, decorations, each only where the policy lets it run (a pass ruled out says e.g. "decorations are off — the context ruled them out"); each pass that places something is its own Undo step.

### F3.1 Zoom by hand

<sub><!-- back -->[← F2.15](05-cut.md#f215-the-camera-follows-the-speaker-new) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.2 →](#f32-aspect-ratio)</sub>

![Zoom: the box drawn on the preview and its form](img/06-zoom.png)

<sub>Screenshot of the prototype on the ETH lecture project.</sub> A free rectangle, not the cut's shape the arm's words promise (S2).

```mermaid
flowchart TD
  A(["Effect ▾ → Zoom"]) --> L{"a line?"}
  L -- no --> R["“click a track first — the effect needs a moment to happen at”"]:::refuse
  L -- yes --> ARM["armed · the camera layer goes down so the whole source shows"]
  ARM --> D["drag a box on the preview · under 12 px on either axis: disarmed, “too small to zoom — …”"]
  D --> DEF["defaults: glide 1 s in and out · 3 s<br/>stay when an aspect is set and no staying zoom exists"]
  DEF --> F["form “Zoom at m:ss”: Length · Pull back / Stay on it · Fade in · Fade out · Curve"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

S1 ✚ Effect ▾ → ⊕ Zoom arms a drag (no line → "click a track first — the effect needs a moment to happen at"; same entry again disarms: "zoom disarmed — the picture stops waiting for a box"; Esc: "zoom released — no box was drawn"). Status/panel text: "Drag a box on the video: the picture zooms there and comes back out on its own, or stays on it — the form that opens is where that is said. The box keeps the cut's shape; let go near the full width or height to snap to it. It starts at the red line and runs 3 s; the form that opens says how long." The armed path always names and uses 3 s, whatever is marked. Camera layer goes down; whole source visible. S2 Drag a box on the preview (under 12 px on either axis: the arm goes, "too small to zoom — a box has to be at least 12 px"). The gesture is a free rectangle, though the words above still promise the cut's shape and a snap: neither happens, for zoom, text or svg. Only the box's centre and height are stored; the window's width follows the aspect. The pointer is measured on the PICTURE, not on the panel around it: its position less the letterbox bars, divided by the picture's displayed size (the same contain-fit the preview paints with), so the stored `cx`, `cy`, `hf` are the fractions of the rectangle drawn; and a box drawn, moved or sized on the preview stays inside the picture — its height at most the picture's, its centre half a box from every edge (2026-11-19: the panel's px were divided by a pinned 240 × 135 picture, so a box drawn with a real drag on a 650 px preview stored `cx` 2.0, off the picture, and the bars shifted every box down). S3 Defaults: glide 1 s in and out, length 3 s; `stay` when an aspect is set and no staying zoom exists yet (then no glides). S4 Form "Zoom at m:ss": Length (s); At the end: Pull back / Stay on it (the answer in force listed first); Fade in (s); Fade out (s) (greyed when staying: "A camera that stays has no way back, so no fade out."); Curve (Ease in-out | Linear: a choice, the zoom's own shown, landing at once; "Ease in-out", stored as `ease: "inout"`, is what a new zoom that glides gets — drawn, proposed by the model, or placed by the app (one with no glide, as F3.2's staying shape at 0:00, writes no key) — and a record with no `ease` key reads as Linear; 2026-11-20, the person: "why zoom so slow?" — the glide went at one speed, starting at full speed and stopping dead, and the Curve was a label reading "Linear" whose answers flattened any other curve). A length under 0.4 is refused inside the form ("a camera move of 0.30 s is shorter than the shortest one this form takes (0.4 s)"). S5 The drawn box is the first answer: it places the record at once and says "zoom at m:ss — ↶ Undo takes it back" (or "… — the video shows this region from here on; ↶ Undo takes it back"), and every answer of the form that opens with it rewrites that same record ([F3.8](#f38-hold-move-resize-edit-remove) S5) (2026-11-19: Apply and Cancel are gone; a form opened on an effect appended a copy at Apply, and nothing was heard or seen until then). A band crossing to another camera row is trimmed as each answer lands ([§9](#9-where-recordings-overlap)).
Nothing armed (an effect in hand is not an arm — first rewrite: with one held the click was refused, "no zoom armed"): a click on the preview picture (press and release without passing GTK's drag threshold) only plays and pauses, whatever is placed under it ([05 F2.1](05-cut.md#f21-play-the-recording-) S2). Framing needs travel. On a paused preview a drag that starts inside a zoom's box takes that zoom (moves or sizes it, [F3.8](#f38-hold-move-resize-edit-remove) S3; under 12 px it only takes it in hand: "zoom at m:ss re-framed — ↶ Undo takes it back", nothing written); a drag clear of every box draws a new rectangle and opens its form "Zoom at m:ss", whatever zoom stands there, saying "zoom at m:ss — ↶ Undo takes it back" before anything is placed; a marked stretch covering the line sets the length, while the start stays the line. Under 12 px on either axis, past the click threshold: "no zoom armed — pick ⊕ Zoom first". First rewrite: one click ran both, the toggle and the framing press, so a click over a placed zoom started play and took the zoom, a click where no zoom stood opened a zoom form instead of playing, and a drag clear of every box under a placed zoom was refused.
Camera path: from the centred full-fill slice; each zoom glides from the camera's position at its start to its rect, holds, and (unless staying) glides back; a staying zoom becomes the new settled frame; nothing reaches backwards; fade-in wins overlaps. Rect clamp hf ∈ [0.02, 12], centre ∈ [−2, 3].

### F3.2 Aspect ratio

<sub><!-- back -->[← F3.1](#f31-zoom-by-hand) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.3 →](#f33-speed-and-stop-by-hand)</sub>

```mermaid
flowchart TD
  A(["Aspect ratio ▾"]) --> K{"which?"}
  K -- source --> S["“aspect: the source's own — …”"]:::done
  K -- "9:16 · 1:1 · 4:5 · 16:9" --> Z{"a staying zoom already?"}
  Z -- no --> ADD["a staying zoom at 0:00 holds the whole frame for 1 s, same Undo step<br/>“aspect 9:16 — a ⊕ zoom at 0:00 holds the whole frame, centred”"]:::done
  Z -- yes --> KEEP["“aspect ‹s› — the zooms on the lane decide the framing”"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

Dropdown source / 9:16 / 1:1 / 4:5 / 16:9 in the form column ("the shape of the finished video — source is the footage's own, 9:16 is a vertical short. The whole frame fits inside it (bars either side) until ▭ View frames a region; the outline on the preview is what the finished video shows"). Non-source aspect, no staying zoom → a staying zoom appended at 0:00 holding the whole frame for 1 s, same Undo step ("aspect 9:16 — a ⊕ zoom at 0:00 holds the whole frame, centred"); one already there → "aspect <s> — the zooms on the lane decide the framing"; source → "aspect: the source's own — the video comes out the shape it was filmed".

### F3.3 Speed and stop by hand

<sub><!-- back -->[← F3.2](#f32-aspect-ratio) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.4 →](#f34-text-caption-by-hand)</sub>

![Speed ×0.5 on a selected stretch](img/06-speed.png)

<sub>Screenshot of the prototype on the ETH lecture project.</sub>

```mermaid
flowchart TD
  A(["Effect ▾ → Speed"]) --> S{"a selection ≥ 0.2 s?"}
  S -- yes --> SL["t and dur from it · rate 0.5"]
  S -- no --> L{"a line?"}
  L -- yes --> ST["a stop · 2 s · 0.5 s fades · form opens at 0:00"]
  L -- no --> R["“click a track or mark a stretch first — …”"]:::refuse
  SL --> F["form “Speed a – b”: Speed × · Sound · Length · Fade in · Fade out · Curve"]
  ST --> F
  F --> Z{"rate 0?"}
  Z -- yes --> STOP["a stop · length ≥ 0.5 · no clamp"]:::done
  Z -- no --> CL["clampSpeed: rate into P.eng.minRate … maxRate<br/>on screen ≥ P.eng.minClipSeconds, the rate gives way"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

S1 ⏩ Speed: selection ≥ 0.2 s (every effect's floor for a band to count as marked) → t/dur from it, rate 0.5; only a line → a stop at the line, 2 s, 0.5 s fades, as a volume or a label at the line (first rewrite: its form opened at 0:00, whatever second the line stood on); neither → "click a track or mark a stretch first — speed needs seconds to work on". S2 Form "Speed a – b": Speed × (×0 — stop, ×0.25, ×0.5, ×0.75, ×1 — as filmed, ×1.5, ×2, ×4, ×8, ×20, ×100, Custom…, with a rate entry beside it greyed until Custom… is picked); Sound (With the picture / With the picture, pitched / 1× to the effect's end / 1× to the scene's end / Silent); under Sound a cost note, worded when the form opens ("N s on screen: the sound ends N s behind the picture, and going back in sync skips those seconds."; for a stop "A stop's footage runs on at 1× under the held frame, so every answer but Silent sounds the same here."); Length (s); Fade in (s) ("…A ramp needs about 0.6s of footage for every × of the rate…"); Fade out (s); Curve. S3 Rate 0 → stop, length ≥ 0.5, no clamp; else clampSpeed: rate ∈ [P.eng.minRate 0.05, P.eng.maxRate 100], on-screen length ≥ P.eng.minClipSeconds (0.5); the rate gives way. S4 The press says "Speed a – b — say the rate; it lands as you choose" and places nothing; the form's first answer places the record and every later one rewrites it ([F3.8](#f38-hold-move-resize-edit-remove) S5) (2026-11-19: Apply and Cancel are gone; a form opened on an effect appended a copy at Apply, and nothing was heard or seen until then); an answer that puts a stop on a second the cut does not keep is refused ([§9](#9-where-recordings-overlap)). Status "… — the footage plays at that rate there and the cut gets longer or shorter to match; ↶ Undo takes it back" / "… — the picture stands still there while the clock runs…". ▶✂ holds the player on that frame when a stop begins and plays on when it ends, its own length later as in the render (first rewrite: held at least 2 s, so a 0.5 s stop stood four times as long as in the video), and hands a speed's rate to the player on every other tick (first rewrite: the page resumed the player on every tick outside a stop and called it a release, the tick held the rate back on a release, and every sped-up clip played at 1×; 11-news, 2026-11-21).
Arithmetic: overlapping rates average per span; spans rendering under 0.5 s heal into the longer neighbour; ramps are geometric staircases, each stair ≥ P.eng.rampStepSeconds (0.6) on screen, built whole or not at all; footage under a still runs at 1×.

### F3.4 Text (caption) by hand

<sub><!-- back -->[← F3.3](#f33-speed-and-stop-by-hand) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.5 →](#f35-image-by-hand-svg-drawing-or-raster-picture)</sub>

![A caption placed by a click in the lower third](img/06-text.png)

<sub>Screenshot of the prototype on the ETH lecture project.</sub>

```mermaid
flowchart TD
  A(["Effect ▾ → Text"]) --> ARM["armed · the camera layer stays up"]
  ARM --> K{"drag or click?"}
  K -- drag --> BOX["the box as drawn"]
  K -- click --> LT["the lower third 0.5, 0.78, 0.8, 0.16"]
  BOX --> S{"a line or a selection?"}
  LT --> S
  S -- no --> R["“click a track first — the effect needs a moment to happen at”"]:::refuse
  S -- yes --> F["form “Text at m:ss”: the words · Length · fades 0.3 · Curve"]
  F --> W{"any words?"}
  W -- no --> N["not placed · “type the words and they go on the picture — …”"]:::refuse
  W -- yes --> FIT["fitted: the largest size where ≤ 12 lines fit, floor 7 pt<br/>bold sans, white with a dark edge · preview = render"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

S1 ❝ Text arms: "Drag the box the words go in — anywhere on the picture, any shape. A click puts one across the lower third.", then ⊕ Zoom's tail ("It starts at the red line and runs 3 s; the form that opens says how long."); same entry again disarms ("text disarmed — the picture stops waiting for a box"). Camera layer stays up (box is on the output frame). S2 Drag or click (default box: lower third {0.5, 0.78, 0.8, 0.16}); under 12 px on either axis counts as the click; t/dur from the line (3 s) or selection; fades 0.3; neither a line nor a selection → "click a track first — the effect needs a moment to happen at", no form. The drag says "Text at m:ss — type the words; they land on the picture as you type"; the caption is placed by the first answer with words and rewritten by every later one ([F3.8](#f38-hold-move-resize-edit-remove) S5) (2026-11-19: Apply and Cancel are gone; a form opened on an effect appended a copy at Apply, and nothing was heard or seen until then). S3 Form "Text at m:ss": Words (3-line box, the column's full width, above the other fields; Enter = new line), Length, Fade in, Fade out, Curve; a length under 0.3 is refused inside the form ("a caption of 0.20 s is shorter than the shortest one this form takes (0.3 s)"). Empty words not placed ("type the words and they go on the picture — the form applies as you type it"). A landed answer says "Text recorded — ↶ Undo takes it back". S4 Fitting: largest size where ≤ 12 lines of 0.58 em per character fit the box (min 7 pt); bold sans-serif, white, dark dilated edge; same function for preview and render. On a clip played at another rate a caption's, an image's and a stop's window and fades run on the clip's clock, the record's seconds divided by the rate, as a volume's do (first rewrite: the fades kept the record's seconds, so at ×2 a caption faded twice as long in the video as in the preview). S5 The pointer is measured on the picture exactly as for a zoom's box ([F3.1](#f31-zoom-by-hand) S2): past the letterbox bars, at the picture's displayed scale; a drawn, moved or resized caption box stays inside the picture, each side at most the picture's (2026-11-19: drawing and editing measured the pointer against a pinned 240 × 135 frame at the panel's corner, so on a real preview the box landed far from the hand and a press on a placed box missed it). On the preview a placed caption's box (travel ≥ 12 px on one axis; within 8 px of an edge it resizes — that edge travels as far as the hand — inside it moves) moves — snapping within 10 px to the finished frame's left edge, centre, right edge (and top, middle, bottom); a moved box offers all three of its own lines, a dragged edge only itself — and resizes (independent axes, 16 px floor); a press without travel toggles play/pause wherever it lands.

### F3.5 Image by hand (SVG drawing or raster picture)

<sub><!-- back -->[← F3.4](#f34-text-caption-by-hand) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.6 →](#f36-volume-by-hand)</sub>

```mermaid
flowchart TD
  A(["Effect ▾ → Image"]) --> L{"a line?"}
  L -- no --> R1["“click a track first — the drawing needs a moment to appear at”"]:::refuse
  L -- yes --> CH["“Choose a picture or drawing to lay over the video” · svg png jpg jpeg webp gif bmp · opens in the project's assets/, the folder Insert opens"]
  CH --> F{"a file chosen?"}
  F -- no --> R2["“choose a picture or drawing and it goes on the video”"]:::refuse
  F -- yes --> ARM["drag the box, or click: the middle 0.5, 0.5, 0.6, 0.6"]
  ARM --> FORM["form “Image at m:ss”: file + Choose… · Length · fades · Curve<br/>preview copy 512 px, cached per file"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

![▨ Image: a see-through logo inserted at the line, on the picture in the top-right corner with its form open; an opaque slide inserted over 0:26–0:44 FILLS the frame — its bar on the effects lane across the second scene's end, the gap and the third scene, no scene cut; a video laid OVER 0:04–0:14 is one violet frame with its name plate across two scenes, a violet bar (no section) on the kept bar; the pointer on the logo's bar, outlined white](img/06-image.png)

▨ Image's chooser (and its form's Choose…) opens on the open project's `assets/`, the one Insert opens and seeds its cards in (first rewrite: the `assets/` of the folder the app was launched from). ▨ Image (2026-11-19: ▨ SVG, generalised; the record keeps `kind: "svg"` on disk, so older files load and save unchanged) lays an SVG drawing or a raster picture (png, jpg, jpeg, webp, gif, bmp) over the video in a box. It asks for the file first ("Choose a picture or drawing to lay over the video", from `assets/`, the filter "Pictures and drawings": svg and the raster kinds, by suffix in any case; first rewrite: `.svg` alone), then arms ("Drag the box <file> goes in — … the image keeps its own shape inside it. A click puts one across the middle."). Default box: middle {0.5, 0.5, 0.6, 0.6}; a picture placed by Insert opens in the top-right corner instead ([05 F2.12](05-cut.md#f212-insert-a-card-still-video-or-sound) S5), or — an opaque still (2026-11-19) — FILLS the frame: box {0.5, 0.5, 1, 1} with `fill`, the still fitted inside with its own shape kept and the rest of the box black, so no camera picture shows past its edges (preview: the box painted black at the image's alpha under it; render: the still scaled to fit, padded to the box with black and laid on black where it is see-through, then faded as one); fades 0, no scene cut, the camera's sound playing on. The form does not show `fill`; every answer, a box drag and a bar move or resize keep it. The drawn box places the image at once and says "Image at m:ss — the drawing is on the picture; the form changes it as you type"; the form's answers (and a new file from Choose…) rewrite that record ([F3.8](#f38-hold-move-resize-edit-remove) S5) (2026-11-19: Apply and Cancel are gone; a form opened on an effect appended a copy at Apply, and nothing was heard or seen until then). Form "Image at m:ss": File + Choose… (a new file keeps the box and the seconds), Length, fades, Curve, then the preview copy's picture with its note ("preview raster 512 px, ready — one per file"); the box is the preview's: drawn by the drag, and a placed image's box moves and resizes on the paused picture as a caption's does ([F3.4](#f34-text-caption-by-hand) S5, [F3.8](#f38-hold-move-resize-edit-remove) S3; 2026-11-19: a placed drawing had no drag on the picture). The pointer is measured on the picture as for a zoom's box ([F3.1](#f31-zoom-by-hand) S2) and the box stays inside it. The preview draws the image from a 512 px copy, transparent, cached per file and made on a worker (new, [03 §1](03-shell.md#1-the-window)): a drawing rasterised by ffmpeg, a raster picture scaled by gdk-pixbuf with its shape and alpha kept (so the preview never decodes a full-size screenshot a frame); asked for when the file is chosen, when a form opens on the record and when the preview first paints a record without one (a loaded project, an Insert); the form says "being made" and the preview and the form get the picture when it lands. Paused and playing alike the image is drawn in its box with its own shape kept, centred on the box's short axis, at its fades' alpha — the same fit the render makes (§4). No file → not placed. A landed answer says "Image recorded — ↶ Undo takes it back"; the kind's word in every hold, move, resize and remove status is "Image".

### F3.6 Volume by hand

<sub><!-- back -->[← F3.5](#f35-image-by-hand-svg-drawing-or-raster-picture) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.7 →](#f37-label-by-hand)</sub>

![The volume form](img/06-volume.png)

<sub>Screenshot of the prototype on the ETH lecture project.</sub> Defaults: 200 %, 2 s, ramps of 0.2–0.25 s.

```mermaid
flowchart TD
  A(["Effect ▾ → Volume"]) --> S{"a selection, or a line?"}
  S -- neither --> R["“click a track or mark a stretch first — volume needs seconds to work on”"]:::refuse
  S -- yes --> F["form “Volume a – b”: Volume % 0…1000 · Length ≥ 0.1 · Fade in · Fade out · Curve"]
  F --> OK["overlapping gains multiply · applied in the preview even while paused<br/>“… — the picture is untouched”"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

🔊 Volume: selection or line..+2 s ("click a track or mark a stretch first — volume needs seconds to work on"); defaults gain 200 %, ramps 0.25 s; the press says "Volume a – b — say the percent; it lands as you type" and places nothing; the form's first answer places the record and every later one rewrites it ([F3.8](#f38-hold-move-resize-edit-remove) S5) (2026-11-19: Apply and Cancel are gone; a form opened on an effect appended a copy at Apply, and nothing was heard or seen until then). Form "Volume a – b": Volume % (0..1000; "…up to 1000 for a passage recorded too quietly to hear — though a passage lifted that far brings its hiss up with it"), Length (≥ 0.1), Fade in ("0 is the hard step, which on a big change is audible as a click"), Fade out, Curve. Overlapping gains multiply; preview applies gain even paused. Status "m:ss louder|quieter|silent at N% for X.Xs — the picture is untouched".

### F3.7 Label by hand

<sub><!-- back -->[← F3.6](#f36-volume-by-hand) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.8 →](#f38-hold-move-resize-edit-remove)</sub>

![The label form](img/06-label.png)

<sub>Screenshot of the prototype on the ETH lecture project.</sub>

```mermaid
flowchart TD
  A(["Effect ▾ → Label"]) --> S{"a selection, or a line?"}
  S -- neither --> R["“click a track or mark a stretch first — a label names a moment, …”"]:::refuse
  S -- yes --> F["form “Label at m:ss”: Name · Length ≥ 0.4"]
  F --> N{"a name?"}
  N -- no --> NO["“type a name and it is marked — nothing is placed until then”"]:::refuse
  N -- yes --> TAG["a tag on the lane · never rendered · the narration brief lists it as MARKED"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

🏷 Label: selection or line..+2 s ("click a track or mark a stretch first — a label names a moment, so it needs one"); Form "Label at m:ss" (Length floor 0.4 s): Name (at most 10 characters, held at the keyboard; "what you call this moment -- "the reveal", "boss fight". It changes nothing in the video: it is written into the brief the narration writer is given…"), Length (the stretch a clip must overlap). Empty name not placed ("type a name and it is marked — nothing is placed until then"). A landed answer says "label “…” at m:ss — nothing changes in the video; the narration is told about it"; the first places the mark, every later one rewrites it ([F3.8](#f38-hold-move-resize-edit-remove) S5) (2026-11-19: Apply and Cancel are gone; a form opened on an effect appended a copy at Apply, and nothing was heard or seen until then). Drawn as a tag; never rendered; narration brief lists it as MARKED.

### F3.8 Hold, move, resize, edit, remove

<sub><!-- back -->[← F3.7](#f37-label-by-hand) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.9 →](#f39-captions-proposed-by-the-model-after-the-cut)</sub>

```mermaid
flowchart TD
  P(["press a band"]) --> T{"moved under 4 px?"}
  T -- yes --> FORM["a click: the form opens"]:::done
  T -- no --> PU["picked up: the line moves to its start · “‹label› picked up”"]
  PU --> K{"where did the drag start?"}
  K -- "the middle" --> MV["the band moves · both ends snap within 8 px"]
  K -- "an end, band ≥ 30 px" --> RS["that end moves · length ≥ 0.1 s"]
  MV --> H["held until the line walks 1/24 s off it · Esc drops it"]
  RS --> H
  H --> X["✕ or ⌦: “removed ‹label› — ↶ Undo takes it back”"]
  H --> E["✎ Edit: found by kind and start · the box from the live effect"]
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

S1 A drag on a band picks it up (line moves to its start; status "<label> picked up", where <label> in this flow is the kind's word: Zoom, Speed, Text, Image (SVG until 2026-11-19), Volume, Label, Audio shift; Insert becomes ✎ Edit); ends are grips (6 px reach) when the band is ≥ 30 px; 4 px of travel or less is a click → opens the form, the column's pinned heading reading "edit <Kind>". S2 Drag moves the whole band (clamped inside the timeline; both ends offered to snap marks: segment ends, other effects' ends, the red line and the marked selection's two edges, 8 px; never the effect's own ends) or an end (length ≥ 0.1 s, the fades shared to fit inside the new length and back as it grows again — first rewrite: a bar shortened under its fades kept them longer than itself; the end snaps to the same marks, 2026-11-20: until then only a moved band snapped, and neither snapped to the selection's edges), saying "<label> moved — ↶ Undo takes it back" (an end: "<label> resized — ↶ Undo takes it back"). Frame steps and ←/→ nudge a held effect unsnapped ("<label> moved — …"). Hold drops when the line walks > 1/24 s off the band. S3 The round ✕ at the bar's right end on the band (≥ 32 px; 2026-11-20, see [§2](#2-the-lane-and-the-preview) **Ends and ✕**; until then a cross in the middle of the bar in the strip under the preview) or ⌦ removes it ("removed <label> — ↶ Undo takes it back", said once in the log; a pick-up is said on the status line only, first rewrite: ⌦ and the ✕ logged the removal twice and every drag logged its pick-up). A caption's, drawing's or zoom's box dragged on the picture ends with "<label> moved — ↶ Undo takes it back" or "<label> resized — …", written once at release when travel is ≥ 12 px on one axis; a camera rect's top or bottom edge (8 px) sizes its height (the edge travels as far as the hand, the opposite edge stays), its left or right edge and its interior slide it, unsnapped; the pointer maps onto the picture and the box is kept inside it exactly as when it was drawn ([F3.1](#f31-zoom-by-hand) S2, 2026-11-19). The same rule holds for all three box kinds (zoom, caption, drawing): with the record's form open the gesture is one of the form's answers: it lands through the form (the form holds the new box at once, and the visit's one ↶ takes it back with the rest); with no form open each gesture is its own ↶. A gesture that moves the box nowhere (already against the edge it was pushed at) writes nothing. A band drag on the lane spends its one Undo on its first move. Esc drops the hold and disarms ("cancelled"). S4 Edit re-finds the effect by kind and start (|Δt| < 1 ms; "that effect is no longer in the cut — nothing was changed"); box always from the live effect, never the form's snapshot. S5 Forms (in the Cut page's form column, right of the preview, in place of the idle readings; label + box pairs in the order listed, one to a line, except that the text form puts Fade in and Fade out on one line, the volume form Volume % and Length on one and Fade in, Fade out and Curve on the next, and the label form Name and Length on one; Curve is a dropdown in the volume form and the plain word Linear elsewhere) are live: every answer lands in the cut — a typed field after a 300 ms pause, a toggle, a dropdown, a check or a step of the stepper at once — and the lane, the band and the preview show it (an audio shift is heard at once, playing or paused). A form opened on a placed effect (a click on its bar or badge, ✎ Edit) rewrites THAT record in place, re-found by kind and start if the list moved under it; a form opened for a new effect (✚ Effect, a drawn box) places the record on its first valid answer (a drawn zoom or drawing box is one) and rewrites that same record after. The first answer a visit writes pushes ONE Undo step; every later one rides on it, so one ↶ takes the whole edit back (once anything else moved the cut, the next answer takes a step of its own). The form follows its record: a drag, a nudge, a resize or a trim that moves the record from outside the form re-draws the form on it where it now stands, so its fields say the new start and length, and ⌦ or its ✕ closes the form with it. One effect form stands at a time: opening another kind's closes the first, landing what it still had inside its typing pause (first rewrite: the form kept the old record, so its next answer added a second copy at the old start or brought a removed effect back, and a second kind's form left the first on screen with every answer typed into it lost). A refused answer (a length under the form's floor names the floor; an empty name or words; an audio shift of nought) writes nothing, replaces the note at the form's foot with the reason in the error colour and puts it on the status line; the form stays open. The Insert form ([05 F2.12](05-cut.md#f212-insert-a-card-still-video-or-sound) S4) is live through the same door, its record whatever its mode makes (2026-11-19). There is no Apply and no Cancel: the pinned heading's ✕ and Esc close the form with the record as last written ("<kind> kept — ↶ Undo takes the whole edit back", "<kind> form closed — left as it was" or "… — nothing placed"), and ↶ Undo is the way back. Each form ends with the note "Kept as you type — ↶ Undo takes the whole edit back." (2026-11-19: Apply and Cancel are gone; a form opened on an effect appended a copy at Apply, and nothing was heard or seen until then). A play press lands what is pending: ▶, ▶✂, ▶✂✂, a click on the picture, the run bar's ▶ (which presses the lit one of the three) and Space first land every answer still inside its typing pause (a typed field, the stepper's typed time), so the preview plays the edited value. ↶ does the same before it walks back, so the pending answer joins the visit's step and that one ↶ takes the whole edit back, typing included — never an older edit in its place — and nothing lands after it; ↷, ⟲ Revert and the cut's clear forget a pending answer instead (2026-11-19: a press inside the pause played the value from before the typing, and a ↶ inside it was followed by the typed answer landing anyway).

### F3.9 Captions proposed by the model (after the cut)

A batch that runs out of [09 §2](09-llm-and-tools.md#2-tool-protocol-f61)'s rounds keeps what it placed, as the speeds and decorations passes do: ">>> captions: ran out of rounds after N placed -- they stand"; with nothing placed the pass says §2 S4's no answer once (first rewrite: the batch was thrown away and the no-answer line logged twice, once as "captions: !!! captions: …"; 11-news, 2026-11-21, lost its second batch to a model writing one caption a round). In the three passes the round lines are said as each round goes, a refused call is said with its reason (">>> ‹pass›: ‹tool› refused -- ‹reason›") and an answered one is not, the exchange page holding every call (first rewrite: every call logged as its "[tool call …]" note), and the speeds and decorations lines are said once (first rewrite: twice, the runner after the cut repeating what the pass had said).

<sub><!-- back -->[← F3.8](#f38-hold-move-resize-edit-remove) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.10 →](#f310-speeds-proposed-by-the-model)</sub>

```mermaid
flowchart TD
  A(["after the cut"]) --> B["clips in batches of P.machine.captionBatch · layout below"]
  B --> T["tools: add_caption · finish"]
  T --> V{"the clip one of this batch?"}
  V -- no --> RJ["the whole reply rejected, retried once"]:::refuse
  V -- yes --> L{"≥ P.policy.captionMinSeconds, with words?"}
  L -- no --> SK["skipped"]
  L -- yes --> OK["placed · fades min 0.3, d/4"]:::done
  RJ -. still failing .-> FB["“!!! captions: clips a–b skipped -- the cut stands without them”"]
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

```text
User Context
THE CLIPS, AND WHAT WAS SAID OVER EACH:
CLIP 1: 14.2 s long
  [+0.4s] …   (offsets inside the clip, never session seconds)
CLIP 2: …
```

Batches of P.machine.captionBatch (5) clips (the cut's kept runs, touching scenes merged, numbered from 1 in play order); message = User Context + "THE CLIPS, AND WHAT WAS SAID OVER EACH:" + "CLIP n: X s long" + the lines as offsets. **Tools**: `add_caption(clip, start, end, text)`, `finish` ([`02-services.md` §3.7](02-services.md#37-captions--speed--decorations-per-clip)). Validated in the tool: clip must be one given; the span is clamped into the clip, then end−start ≥ P.policy.captionMinSeconds (0.3). Prototype, kept by the rewrite: a clip number outside the batch rejects the **whole** reply ("clip N is not one of the clips given (a to b)") and costs a retry; a caption under the floor or with no words is silently skipped. Prompt rules: captions only if the context asks; clean like a subtitler (no ehm, no stutters, sentence case, swearing kept, never a paraphrase); never caption an aside to the editor. Fades min(0.3, d/4). A rejection is logged (">>> captions: <reason>"); a batch rejected twice is skipped ("!!! captions: clips a–b skipped -- the cut stands without them"); an ask failing at the wire logs "!!! captions: <reason>" and places nothing for its batch. The pass says "N caption(s) placed", each skipped batch's line appended (no kept scene: "nothing kept to caption"). A caption lands at its clip's session second plus its offset: the pass is given each clip's real start, as the speeds and decorations passes are (new, 2026-11-21; first rewrite: lengths only, the start summed inside the batch, so a caption for a clip at 37.2 s landed at about 1 s and every batch after the first started again from 0).

### F3.10 Speeds proposed by the model

An ask no answer reached (no address, the server down, ⏹) is the pass's sentence, logged red, and its status line, not an answer of nothing: "speed: no answer came back (…) — the cut stands as it was", and the same for the decorations, "effects: …" (first rewrite: the failure was logged, then the status read "nothing runs fast" or "nothing proposed — the cut stands as it is", as if the model had answered).

<sub><!-- back -->[← F3.9](#f39-captions-proposed-by-the-model-after-the-cut) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.11 →](#f311-decorations-proposed-by-the-model)</sub>

```mermaid
flowchart TD
  A(["one call · the captions and the footage total"]) --> T["tools: set_clip_speed · finish"]
  T --> C{"rate over 1 on a captioned clip?"}
  C -- yes --> R["refused"]:::refuse
  C -- no --> N{"rate ≈ 1?"}
  N -- yes --> IG["ignored"]
  N -- no --> OK["a speed effect over the clip"]
  OK --> M["same-rate stretches nearer than P.policy.speedGapSeconds merged<br/>“>>> speed: N clip(s) run fast — …”"]:::done
  T -. two rounds fail .-> F["“!!! speed: no usable answer — every clip plays at 1”"]:::refuse
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

One call over the cut's scenes in session order, numbered from 1; briefs note captions ("…, N caption(s) -- runs at 1") and the footage total. **Tools**: `set_clip_speed(clip, rate)` (rate > 1 on a captioned clip refused; rate ≈ 1 ignored), `finish`. Up to two rounds (fault appended and logged ">>> speed rejected: <fault>", call put again), then "!!! speed: no usable answer — every clip plays at 1". Prompt rules: longer dull stretch → higher rate; a clip with speech plays at 1 unless the context asks for more; slow motion only on a short clip the video is about; one rate per clip. A rate ≤ 0 is ignored like one ≈ 1; a refusal is said in the status and the log and costs no round. Same-rate stretches nearer than P.policy.speedGapSeconds (4) merge. Log ">>> speed: N clip(s) run fast — a of video from b of footage" (N counts clips at any rate but 1, slowed ones too), or "nothing runs fast — every clip plays at 1" when nothing was placed. No length gate.

### F3.11 Decorations proposed by the model

<sub><!-- back -->[← F3.10](#f310-speeds-proposed-by-the-model) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.12 →](#f312-clamp-to-the-cut-as-applied)</sub>

```mermaid
flowchart TD
  A(["one call over every clip · told the captions and speeds"]) --> T["tools: add_effect zoom · stop · volume · finish"]
  T --> V{"a clip in the list?"}
  V -- no --> RJ["the whole reply rejected"]:::refuse
  V -- yes --> K{"a known kind, a real span?"}
  K -- no --> SK["refused, the sentence said"]
  K -- yes --> D["a zoom as the answer styles it (closer · glide · keep top), else centred at 60 % · eased in and out · on its scene's camera · held into a cut<br/>volume ramps min 1, d/4 · gain 1 ignored, 0 kept"]:::done
  T -. two rounds fail .-> F["“!!! effects: no usable answer -- the cut stands without them”"]:::refuse
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

One call over every clip, told captions and speeds, with the User Context at the top of the brief (2026-11-20: it was left out, so the system message's "USER CONTEXT … outranks" pointed at nothing). Under each clip's line, the camera it is shown from ("SHOWN: camera N (<recording>) — <person>", the person from `prepare/who.json`) and each transcript line over it, once, as "[+<s>s] <speaker>: <its first ten words> …" (2026-11-20: a clip was its number and length only, so a context saying whose answers come closer could not be followed). **Tools**: `add_effect(clip, kind zoom|stop|volume, start, end, gain?, closer?, glide?, keep?)`, `finish`. A zoom's `closer` is how much closer the camera comes (1.3 shows the middle 1/1.3 of the picture; held to 1.05–3), `glide` the seconds it comes in and, ending inside its scene, goes out (at most half the zoom), `keep: "top"` hangs the window from the picture's top edge (the face stays, the table goes); left out, the defaults below. The brief asks for every call in one answer, then `finish`. An answer that only reads (`get_frames`) is answered and the model asked on, through the captions' loop (§09 S2), until it places something or calls `finish` (2026-11-20: the interview's model looked first and the pass ended with nothing placed); an answer that places something still ends the ask in one request; a call repeated in the answer is placed once; what a loop gathered is cached as one answer. Each proposed zoom is set on the camera of the scene it starts in, and one that runs to its scene's end where the picture cuts away (to another camera, or footage that does not follow on) does not glide out (2026-11-20: every proposed zoom took row 0, so on a two-camera cut a zoom on the second camera's scenes was never drawn). A clip outside the list rejects the whole reply ("clip N is not one of the clips given (1 to M)"); an unknown kind or a span empty after clamping into the clip → the tool's sentence, appended to the pass's status and logged, costing no round; a volume with gain 1 or none is dropped in silence. A reply proposing over P.machine.maxProposedEffects (1000) is unusable ("the reply proposes N effects, over P.machine.maxProposedEffects (1000)"). Clips as [F3.10](#f310-speeds-proposed-by-the-model)'s. Up to two rounds (fault logged ">>> effects rejected: <fault>"), then "!!! effects: no usable answer -- the cut stands without them". Otherwise ">>> effects: N decoration(s)" or "nothing proposed — the cut stands as it is", with " — past the guide: three or four across five minutes of finished video (a-b for m:ss)" when the count passes the scaled density. Prompt: few and deliberate (about three or four per five minutes unless the context says otherwise); zoom 2–4 s; one stop per video; volume for level, ducking or muting; never zoom past captions. App-applied defaults: zoom centre, 60 % height, glides min(1, d/3); stop fades min(0.3, d/4); volume ramps min(1, d/4); gain of 1 or none ignored, 0 kept.

### F3.12 Clamp to the cut as applied

<sub><!-- back -->[← F3.11](#f311-decorations-proposed-by-the-model) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F3.13 →](#f313-audio-shift-by-hand-new-2026-11-19)</sub>

```mermaid
flowchart TD
  A(["after snapping, dead air, marks, coalescing · or a hand edit of the scenes"]) --> K{"what kind?"}
  K -- "a point effect" --> P{"a footage clip under it?"}
  P -- no --> DR["dropped"]
  P -- yes --> KP["kept"]:::done
  K -- "zoom · text · svg · volume" --> TR["trimmed only where footage is gone: crosses scene and Split borders"]
  TR --> S{"≥ P.eng.effectMinSurvivingSeconds?"}
  S -- no --> DR
  S -- yes --> KP
  K -- speed --> SP["trimmed like the rest, then re-clamped unless a stop"]:::done
  K -- label --> DL["trimmed like the rest<br/>prototype: dropped outright"]
  DR --> LOG["“>>> N effect(s) pointed at footage the final cut does not keep — dropped”"]
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

After snapping, dead-air and mark removal, coalescing: a point effect needs a footage clip under it; a zoom/text/svg/volume band crosses scene and Split borders freely and is trimmed only to the first and last footage second it still covers, dropped when under P.eng.effectMinSurvivingSeconds (1.0) of it is left in the cut (a band the cut keeps whole stays, however short); a trimmed speed is re-clamped unless a stop; a label is trimmed like the rest (prototype: dropped outright, never trimmed — yet it marks a moment for the narration brief, and the moment may still be in the cut); fades shrink proportionally; ">>> N effect(s) pointed at footage the final cut does not keep — dropped", then a line naming up to six of them, and a dropped stop's own "there is no frame at m:ss — that second is not in the cut, so nothing can be held on it". Suggested effects replace the list, same Undo step as the segments; the three passes then add to it.
The same clamp runs after every hand edit that rewrites the scenes (a verb, a scene's ✕, a trim's release), amended onto that edit's Undo step, with the same log lines and the status "effects clamped to the cut — N dropped" (only trimmed: "effects trimmed to the cut — N kept"); when nothing changes it writes nothing.
An audio shift ([F3.13](#f313-audio-shift-by-hand-new-2026-11-19)) is never clamped, trimmed or dropped: it names a camera and a marker, not footage seconds, and whichever seconds of that camera the cut keeps inside its stretch are the ones it moves.

### F3.13 Audio shift by hand (new, 2026-11-19)

<sub><!-- back -->[← F3.12](#f312-clamp-to-the-cut-as-applied) · [↑ 06 Effects](#06--effects) · [all flows](11-flow-index.md#3-all-flows) · [F4.1 →](07-narrate.md#f41--write-and-speak)</sub>

```mermaid
flowchart TD
  A(["Effect ▾ → Audio shift"]) --> S{"a held scene, a marked stretch on a scene, or the line on one?"}
  S -- none --> R["“click a scene or put the line on one first — an audio shift takes its camera from that scene”"]:::refuse
  S -- yes --> F["form “Audio shift, camera N”: From here on / This scene / Rest of this scene · Start · Shift (− +) · Moves: The picture / The sound"]
  F --> Z{"shift 0?"}
  Z -- yes --> NIL["that camera plays as filmed from the marker: the shift before it ends there (2026-11-20)"]:::done
  Z -- no --> M{"Moves?"}
  M -- "The picture (default)" --> P["that camera's PICTURE over the stretch is read d on: at session second x the file's x + d,<br/>its sound the file's x — in step with every other camera"]:::done
  M -- "The sound" --> OK["that camera's SOUND over the stretch is moved: at picture second x the file's x − d<br/>in the preview (a second, sound-only pipeline) and the render; the scene's length unchanged"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

A camera file carries the recorder's sound muxed in ([04 F1.15](04-prepare.md#f115-a-video-whose-own-sound-is-off-hears-the-separate-recording-new)), and a camera whose picture lags its sound plays out of step. The audio shift brings one camera's sound and picture into step; by default it moves the picture and leaves the sound on the session clock (2026-11-20), or, as a choice, it moves the sound. It is not a recording's shift correction (`shift`, [05 F2.8](05-cut.md#f28-trim)), which moves picture and sound together.

S1 ✚ Effect ▾ → ⇆ Audio shift takes its camera (`cam`, the row the scene is shown from) from the held scene, else the scene under a marked stretch's start, else the scene under the line; a stretch marked on a camera's own row of pictures names THAT camera, whichever one the cut shows there (2026-11-20); with none of them: "click a scene or put the line on one first — an audio shift takes its camera from that scene", and no form opens. Nothing is recorded on the press; it says "Audio shift, camera N — step the shift; it is heard as you step" (N counted from one), and the form's first valid answer places the record. S2 The form opens with its marker at the marked stretch's start or the line when that lies in the scene, else at the scene's first second; From here on, no shift (first build: always the scene's first second). S3 Form "Audio shift, camera N", opened in the form column at the top right INSTEAD of the readings, under the pinned heading "new Audio shift" with its ✕, as every effect form a ✚ Effect pick opens (a form closing puts the readings back, for every effect form). The form is one grid, the keys in a narrow column on the left and the answers filling the column's width (`spec/img/06-audioshift.png`): Camera (the file the row shows, as its name plate names it; with two or more camera rows one choice of them, linked toggles named by their files, the pressed one lit — a pick moves the shift to that camera and lands at once, 2026-11-20: until then the camera was only the shown scene's, so a camera could not be shifted where the other one is shown); Applies to, the reach, one choice of three as ONE row of linked toggles, each as wide as its words: **From here on** (`reach: "on"`: from the marker to the end of the video — every second of that camera from `t` on), **This scene** (`"scene"`: the whole scene of that camera the marker lies in, or the next one of it when the marker is between its scenes, first second to last), **Rest of this scene** (`"rest"`: from the marker to the end of that scene). (2026-11-19: the person replaced the four choices counted in scenes — From the beginning / Every scene / Start of current scene / Current scene, laid two by two — with these three, all starting at the marker; first build before that: two pairs in one row.) Then Start (the marker, typed by hand; mm:ss.s on the session clock); Shift, a stepper: an entry showing the time ("20ms" under 100 ms either side of nought, else seconds, "0.12s"), then − and +, linked. A step moves the value's leading digit (1 ms steps under 10 ms, 10 ms to 90 ms, 100 ms under a second, whole seconds after; an off-band value rounds onto the band in the direction pressed, so down from 100 ms is 90 ms), and nought is a boundary like the rest: − at 0 is −1 ms, and a negative value steps as the mirror of a positive one. ↑ and ↓ step it, and the scroll wheel does while the entry has the focus (a touchpad's fractions add up to whole steps). Typing commits after the forms' 300 ms pause or at once on Enter; "300ms", "0.3s", "0,3s" and a bare "300" all read as 300 ms; text that is not a time keeps the last good value. The shift is held to ±5 s (`effects.audioShiftMaxMs`, 5000): further off is a sync to redo in Prepare, not a lag. Then Moves (2026-11-20), two linked toggles: **The picture** (lit for a new shift and for every record without `moves`) and **The sound** (`moves: "sound"`, written only then); a pick lands at once. The shift's sign means the same either way — + the sound later than its picture. S4 A shift of nought is an answer like any other (2026-11-20, the person: "I want to set a new time, and cancel the other one, so 0 is valid here"; until then it was refused, "a shift of 0 ms moves nothing", and the person typed +0.001 s to end a shift): it takes over from its marker as every later shift does (below), so the camera plays as filmed from there, and it says "camera N plays as filmed from m:ss on|in the scene at m:ss|from m:ss to the end of its scene — a shift before it on this camera ends there — ↶ Undo takes it back". The press still places nothing, so a form opened and closed ends no shift: a 0 lands when it is answered (Enter in the shift's field, a step back to it, a reach, a start). An answer is refused, for This scene and Rest of this scene, when no scene of its camera lies at or after the marker ("no scene shown from camera N lies at or after mm:ss.s — move the start onto one"); From here on needs only some scene of the camera. A refusal writes nothing, says why inside the form and leaves it open. Otherwise the answer lands — the first places the record, every later one (a step, a typed shift, a reach, a start) rewrites it in place, and the preview's moved sound is re-read from the cut at once — and says, moving the picture, "the picture of camera N shows 0.12s earlier|later than its sound from m:ss on|in the scene at m:ss|from m:ss to the end of its scene, the sound in step with the other cameras — ↶ Undo takes it back", moving the sound "the sound of camera N plays 0.12s later|earlier than its picture … — ↶ Undo takes it back". The record stands at the marker, `dur` 1 s (`effects.audioShiftMarkSeconds`). On the band's effects lane it is a round badge at that point (§2 Badges: ringed under the pointer, its tooltip "Audio shift +5s from here on — click to edit · right-click to remove", a right-click removes it); it is not in the strip under the preview. Lane glyph ⇆, caption the signed shift and the reach words ("+0.12s from here on", "-40ms this scene", "+1s rest of this scene"). A click on the badge opens the form ON that record, and its answers rewrite it in place ([F3.8](#f38-hold-move-resize-edit-remove) S5). ✕ and Esc close the form: "audio shift kept — ↶ Undo takes the whole edit back".

**Coverage and which one wins (2026-11-19).** Each shift covers a stretch of session seconds `[from, to)` on its camera: From here on `[t, end of the video)`, This scene `[scene start, scene end)`, Rest of this scene `[t, scene end)`. A second x of camera c plays the delay of the shift on c whose stretch covers x and is the SHORTEST (two From here on: the later marker); of equal stretches the later record in the list (the last placed); 0 where none covers x. A later shift on a camera therefore takes over from its marker (two From here on: the later marker wins from there; two at one marker: the one placed last) — a 0 there ends the one before. A shift never moves another camera's sound, a card's or an insert's. (Older records load as From here on for "all", "start" and "end", as This scene for "" — the 10-interview project's two shifts at 2:17.5, reach "all", are From here on, and of the two the later one, +5 s, is heard.)

**The picture moves by default (2026-11-20).** The person's report on the first build, which only moved the sound: at every cut to or from the shifted camera the sound jumped by the shift, repeated or skipped, because the other camera's sound runs on the session clock. Moving the picture keeps every sound on that clock: with delay d the camera's picture shown at session second x is its file's x + d and its sound the file's x, the same lip sync as moving the sound by d. Where a stretch starts or ends inside a scene the picture skips or repeats d seconds there, as a cut does. Before the file's first second the first frame is held, past its last second the last frame (render: `tpad`, cut back to the clip's own seconds), so a scene keeps its length. Preview: the picture pipeline is cued at the file's x + d (the session-to-file mapping of the picture moves by d, so the line still follows session seconds and the end of the file comes d sooner), and the moved-sound pipeline below plays the camera's sound at picture − d, which is the session's own second; where the lead changes while one file plays (a stretch's start or end) the picture is cued again. The paused still is the file's x + d too. Render: the clip list is cut where a picture shift starts or ends inside a piece, so each clip reads its picture at one lead (the file seek + d; a stop's held frame from the same read), and its camera sound is read by the moved-sound pieces below at (seek + d) + t − d, i.e. its own session seconds. Narrate's preview reads the same answer through the same player (before, it applied no shift at all, and a delay left by the Cut page's player could linger); its fallback external player, which plays picture and sound as one process, shows the picture unmoved. Every reader asks one rule (`fx_audio_shift::player_at`: picture lead, sound delay behind the picture — (d, d) moving the picture, (0, d) moving the sound).

**The sound is MOVED, not delayed (2026-11-19; with Moves: The sound since 2026-11-20).** With delay d (+ later), the camera's sound heard at session second x is its file's second x − d: +d plays sound from d seconds earlier in the file, −d from d seconds later. Silence comes ONLY where that file second does not exist (before the file's first second, past its last) — never at a scene's start or after a seek (first build: the sound was padded with d seconds of silence at the head of every clip in the render and after every seek in the preview, because both only delayed the stream from where it was opened). Where a stretch starts or ends inside a scene (Rest of this scene; From here on with its marker mid-scene) the sound switches at that second; a +d switch repeats d seconds of sound, as asked.

Preview: the built-in player's picture pipeline keeps playing the picture, its own sound muted, and a second playbin of the same file, sound only, plays from picture − d. Both run on the picture pipeline's clock; the sound pipeline is seeked to (the picture's seek second − d) whenever the picture seeks (a cue, a rate change, a swap at a join), and its base time is set from the picture's — equal, or later by the seconds the file does not have before its start — so its running time maps the picture's: sound second y is due with picture second y + d. A pause holds it, a resume plays it on the picture's new base time, a rate change seeks it at that rate, the volume is the picture's, ▶✂'s silence second is the picture's less d, a stop drops it. The delay is re-read for the second the picture shows at every cue, swap and follow tick, on the camera the preview shows: a change rebuilds the line-up there (another file: a new sound pipeline), and where no shift covers the second there is no second pipeline and the picture's own sound plays as before. A sound pipeline that cannot play is dropped with one log line, and the camera's own sound is heard unmoved. (First build: playbin's `av-offset`, which cannot play sound from before the seek point.) The picture's own sound is silenced in the app's own sound filter while the moved sound plays, never with playbin's `mute`, and the moved sound's pipeline is never left muted (2026-11-19: `mute` is handed on to the sound server, which remembers it per application, so the moved sound's own pipeline came up muted and the shifted camera played silent; measured on a null sink, RMS 0 with `mute`, the sound back once unmuted).
Render ([§4](#4-render-how-each-effect-becomes-ffmpeg)): each clip's camera sound is read from the file at [s − d, e − d) per stretch of one delay, the clip's length exact; with a speed effect the stretches are file seconds and the rate's chain follows. The narration brief lists it like every kind, as AUDIO SHIFT ("the picture of camera N is moved +0.12s to match its sound", or "the sound of camera N is moved +0.12s to match its picture").

## 4. Render (how each effect becomes ffmpeg)

**A zoom where the output's shape is not the recording's** (a 9:16 short from 16:9 footage; decided 2026-11-21, answer A): the zoom looks at a part of the PICTURE in the output's shape — `hf` of the picture's height, narrowed to its width, centred on (cx, cy) and kept inside the picture — and that part fills the frame; it never zooms into the bars the letterboxed frame carries. At rest the frame is the whole letterboxed picture, and the window moves there from it linearly as the zoom deepens to hf 0.75, so a glide never jumps. The preview frames the same window on the picture it shows (`render_fx::window_on_picture`, one rule for both). A project in the recording's shape zooms as before (first rewrite: the render measured the window on the letterboxed frame, bars included, and the preview drew a box in the recording's shape, so the two disagreed).

- **Speed**: the only effect changing the clip list: clips split at rate boundaries, the middle carries the rate (`setpts=PTS/rate`; sound by atempo chain, asetrate when pitched, a mute expression when silent, or a planned 1× read head with 0.15 s dips at run ends for own/scene). Inserts and spliced cards keep their own clock.
- **Stop**: a still of the frame at t (scene's own camera) overlaid with alpha fades for the frozen spans; footage runs on at 1×.
- **Zoom**: sampled at clip ends and every zoom's breakpoints — each breakpoint also 2 ms before it, so a camera that jumps there (no glide in, or held to its end with no glide out) jumps between two samples (2026-11-20: a push-in held to its scene's end is wide at its end second, and the straight line drawn from "in" to that sample crept back out across the whole hold, "slowly up/down like staircases") — and inside every glide each 1/30 s, straight lines between; the camera at each sample is the preview's (F3.1's glide: along its curve, eased or not, the window's size geometric so each frame comes the same share closer, its centre in step so the window scales about one point and a zoom that keeps the top keeps it; the glide out runs from the region back to the frame before it — until 2026-11-20 it ran backwards in the preview, jumping wide and closing in again), and only that walk settles a staying zoom, so its own glide in and every zoom after it render as the preview draws them (first rewrite: every sample at or after any staying zoom's start was forced to that zoom's rect, so on a 9:16 cut, whose staying zoom F3.2 places at 0:00, a close-up drawn at 1:00 showed in the preview and rendered as the plain frame); static → crop + scale; moving, its rectangles inside the picture → ONE `perspective` warp on the clip's frame grid, the rectangle's four corners at every frame from piecewise-linear expressions of the frame's second (`in`/fps), sampled between pixels (cubic), the frame's second read as (in−1)/fps because the filter counts frames from 1 (2026-11-20, the person: "I can see the picture going left right / shaking horizontally, which I cannot see in the preview … why is it going slowly up/down like staircases?" — `zoompan` places its window on whole source pixels, so a glide stalled on every fifth frame and jumped: measured on a line, 0.0, 2.5, 2.0, 2.5, 2.6, 0.0 px a frame where an even 2.0 … 2.4 was asked; `perspective` moves it within 0.13 px of even, and runs faster than the encoder); moving with a rectangle reaching past the picture by more than half a pixel (a box stored to six places that touches an edge is inside it: the interview's top-kept push-ins reached 0.0005 px past the top and all fell back to `zoompan` until 2026-11-20), or on a grid not known → pad black as needed, crop to the union box, `zoompan` with piecewise-linear expressions at fixed fps (default 30); > 10× capped and logged.
- **Text/Image**: composited after the camera and burned subtitles — the cues are printed on the picture the camera has framed, so a zoom neither magnifies nor crops them (first rewrite: `subtitles=` ran before the camera, and a close-up on the middle cut the cues off the bottom of the frame) —, each from a looped input (title: generated transparent SVG the size of its box, laid out by the preview's fitting, a black round-joined stroke painted under the white fill; image: the user's file — a raster read by the image2 reader, `-f image2 -loop 1`, so a gif is a still too — scaled to the largest size its box holds with its own shape kept, `scale=W:H:force_original_aspect_ratio=decrease:force_divisible_by=2`, and centred in the box, `overlay=x=X+(W-overlay_w)/2:y=Y+(H-overlay_h)/2`, alpha kept), with alpha fades and an enable window. (2026-11-19: the file was stretched to the box's shape, while the preview kept its shape.)
- **A still filling the frame** ([05 F2.12](05-cut.md#f212-insert-a-card-still-video-or-sound) S5, second rewrite 2026-11-19): an ▨ Image with `fill`, laid over every clip it reaches as any image is — `scale=…:force_original_aspect_ratio=decrease`, `pad` to its box with black, `premultiply=inplace=1` (see-through pixels go black), opaque again, then its fades — so the box is the still on black and the clip's own sound is untouched.
- **A still laid OVER the footage** (a segment an older file carries; read as the full frame above since 2026-11-19 — [05 F2.12](05-cut.md#f212-insert-a-card-still-video-or-sound) S5): its clip's picture is the still, looped; its sound is the footage's under it — the recording the clip stands on, read from the clip's second (`-ss <s> -i <recording>`, the clip's sound input) — unless its sound tick silenced it. Before, a picture brought a silent track (`anullsrc`).
- **Volume**: one `volume=<expr>:eval=frame` per cue, in turn: a whole-bed cue after the lane mix and before the narration, on every clip including a card; a lane-named cue before the mix, only where that lane is heard.
- **Label**: nothing.
- **Audio shift** (2026-11-19: moved, not padded): per clip, the delay's steps over the seconds its picture reads (on the cut before the speed split, so a split keeps them; a step where a stretch starts or ends inside the clip). Each step is one more input of the clip's own file, after every other input: `-ss <s − d> -t <its seconds> -vn -i <file>` (sought to 0 when s − d < 0), through `asetpts=PTS-STARTPTS[,adelay=delays=<ms before the file's start>:all=1],apad,atrim=end=<its seconds>` and, for two or more, `concat=n=N:v=0:a=1`, into `[cam]`, which replaces the clip's `0:a` before any rate or other filter: silence only before the file's first second or past its last, the clip's length exact. The picture's own read (`-t`) is not lengthened. A card's or a sound insert's sound is not moved. (First build: `adelay` padding — d seconds of silence at every clip head.)
Frame box for every clip: no aspect → the footage's own; with an aspect the resolution tier names the short side (1080p on 9:16 = 1080×1920), even sides.

## 5. Cards (SVG inserts)

An insert path may carry `?key=value&…` (order matters; escapes `% & = ?` only). Documents declare inputs as `<!-- Input: key[flags] | Label | hint -->` (flags `keep`, `logo`) and holes as `{{name}}` / `{{name|fallback}}` (outside comments). Two shipped cards: **tier** (a board of rows S A B C D F with items "Name|logo.png" and a `new` list of arrivals with per-item timing) and **badge** (one big letter with a caption); seeds `s a b c d f .svg`, `tier.svg` and `CARDS.md` written into `assets/` on first use, never overwriting. Canvas 1920×1080, dark background, 2.2 s stillness at the end. Every animation starts at 0 and waits inside `keyTimes`, so the static file is the finished card. Render bakes SMIL (animate/set/animateTransform on numbers, lengths, colours; values/keyTimes; repeat; freeze; additive) and a CSS subset (opacity, transform, fill; simple selectors; animation longhands; standard easings) to frames at the render fps (default 25). Card length = last moving moment, offered as the insert's length.

## 6. Parameters used

Parameters ([10](10-parameters.md)): minRate, maxRate, minClipSeconds, rampStepSeconds, maxGain (10), speedGapSeconds, captionBatch, captionMinSeconds, effectMinSurvivingSeconds, default lengths (zoom/text/svg 3 s; label/speed/volume 2 s), default fades (text/svg 0.3; volume 0.25; stop 0.5; zoom 1), default gain 2, default rate 0.5, suggested zoom hf 0.6, maxProposedEffects (1000), forms' typed floors (zoom 0.4, text/svg 0.3, speed 0.5 for a stop else clampSpeed, volume 0.1, label 0.4), the 0.2 s floor under which a band is not a marked stretch, decorations density (prompt). Engineering: lane height 26, grip/kill widths, snap 8/10 px, form debounce 300 ms, text metrics (0.58, 1.25, 0.95, 7 pt, 12 lines), edge dilation, svg preview 512 px, card constants, bake fps.

## 7. Rules

One list, one owner; every item on the band hovers, names itself and is right-clicked away alike (§2); preview and render fit an image into its box the same way; nothing reaches backwards; dur is the bar for every kind; one fade rule (both fades ≥ 0, together ≤ dur, trimmed proportionally); rates average, gains multiply, sound answers do not merge; a stop is not a rate; staircases are built whole or not at all; slivers are healed, not dropped; only speed touches the clip list; camera windows have no width, overlay boxes do; the box belongs to the picture not the form; forms find effects by value; one Undo per visit, drag or hold; empty effects are never placed; a click is not a drag; framing is done paused; with an effect held or anything armed a picture drag edits no placed box; otherwise a text box (first in list order, grown by 8 px) goes before the framing zoom; snapping is pixel-constant and nudging unsnapped; effects cannot leave the timeline; the lane draws what the render does; static card files are finished pictures; a path with `?` is not a file; suggested effects are clamped against the cut as applied.

## 8. Details confirmed against the code (verification pass)

- ▨ Image with no line: "click a track first — the drawing needs a moment to appear at"; no file chosen: "choose a picture or drawing and it goes on the video"; failed preview raster logs ">>> the drawing <file> cannot be shown: <err>" once; unrenderable still ">>> the stop frame at m:ss cannot be shown in the preview: <err>"; neither stops the effect.
- A cut-model rate for a whole segment is a speed effect spanning it, not counted against any decorations ceiling.
- **Cards**: a shipped card carries `data-naivepost=<kind>` and `data-naivepost-args=<defaults>` on its root; as an insert it is redrawn from the generator with the path's parameters merged over those defaults; an unstamped file only gets its holes filled. Logged per render, how a card was arrived at: "drawn by the built-in <name> card[, except that <note>]", "filled in", or "has no {{placeholders}} and was not drawn by a card, so its parameters were ignored". The `CARDS.md` contract is normative: 1920×1080, opaque background; self-contained (images as `data:` URLs — the render folder resolves no relative href, refuses an absolute one); machine fonts as a family list, no `@font-face`; ~0.58 em per character for sizing by eye; placeholders in content and attributes, values XML-escaped, never left in the picture; `<!-- Input: key[flags] | Label | hint -->` declares the insert form. Seeds written badges first, then the board (embeds badge files as logos; default `new` "A[1.2s]: a.svg, B[1.8s]: b.svg") as its template; nothing overwritten; what was written logged. An indefinitely repeating document has no own length: takes the default insert length, loops for its slot; the bake writes one static SVG per frame (`f%05d.svg`). A CSS animation with no `@keyframes` is drawn as a still ("<file>: a CSS animation with no @keyframes in the file — drawn as a still").
- The 1× sound read head opens only where debt ≥ 0.05 s; a card, held frame or clip on no recording closes it, the dip half on each side of the join.

## 9. Where recordings overlap

Two cameras can film the same seconds ([05 F2.10](05-cut.md#f210-cameras-and-hearing)), and several sounds can run at once ([05 F2.5](05-cut.md#f25-hush-and-mix-what-the-preview-hears)). A zoom carries the camera row it was framed on and a volume its lane; every other effect has neither, and the clip it lands on decides. Each kept scene shows one camera (its lens) and hears the lanes its badges allow. The other cameras' own sound is never in the mix.

| effect | where it started (first rewrite: the prototype's render) | now |
|---|---|---|
| Zoom | the box is fractions of the scene's lens camera, per clip. After a lens switch the same fractions land on the other camera's frame ("effects stay"). Across a cut to another camera the box goes on in the new frame and jumps. Over inserts: none. | A zoom carries `cam`, the row it was framed on, and the render draws it only on clips shown from that camera, never over an insert. As each answer of the form lands a band reaching another camera's clip is trimmed there and says "the zoom at m:ss was framed on camera N — it no longer applies here" on the status line, unless under 1 s would be left, when it is not trimmed. The preview draws it the same way: at every second it reads only the zooms the scene there carries — the paused frame, the playing mask, a stop's still, the box a press can take and the zoom's plate — so after a lens switch, or past its scene into another camera's, the picture is shown whole as the render shows it (first rewrite: the preview walked every zoom whatever its `cam`, and kept zooming the other camera's picture). With no row watched a box drawn on the preview is framed on the camera it shows, the scene's under the line ([05 F2.10](05-cut.md#f210-cameras-and-hearing) S4; first rewrite: row 0, so a zoom drawn on a scene shown from camera 1 was never rendered). |
| Stop (rate 0) | the frame at `t` from the lens of the scene holding `t`, resolved at render time, so it follows a lens switch. A stop reaching into a clip from another camera is scaled to that clip. At a second the cut drops: no frame (skipped in the render, a failure in the preview). | Kept. A stop at a second the cut does not keep is refused as the answer lands, inside the form, form left open: "there is no frame at m:ss — that second is not in the cut, so nothing can be held on it". |
| Speed, sound "" or pitch | the lens camera's sound and every heard lane are sped together (tempo held, or pitch shifted). | Kept. The form's first landed answer logs "the preview plays this sound the way the render does" for "" and pitch. |
| Speed, sound own or scene | the lens camera's sound and every heard lane read at 1×, with a 0.15 s dip where they rejoin the picture. | Kept. The preview plays sound at picture speed here and says "sound at 1× in the render only". |
| Speed, sound mute; Stop | the render silences only the lens camera's sound: the hush runs before the lanes are mixed in, so separate recordings and extra tracks stay audible. The preview mutes everything. | MUST: silence the whole bed, as the preview does. |
| Volume | one gain on the bed (the lens camera's sound plus every heard lane), after the mix, before the narration. No way to reach one lane. Over a card or a freeze the preview applies it, the render does not. | A volume carries `lane`: "" the whole bed, or one lane's name, gained before the mix; a NEW volume takes the lane when its seconds lie inside exactly one, and a placed one keeps its own answer when its form opens. The preview hears it the same way: the footage under the whole bed's volumes only, a lane under the bed's times its own (first rewrite: every volume ducked the whole bed in the preview, and opening the form on a whole-bed volume over a lane's seconds made its first answer lane-only). The render applies a whole-bed volume over a card's own sound, as the preview does. |
| Text, Image | the output frame, after the camera: no camera, no lane. Over an insert or freeze: all or nothing, by the clip's start second. | Keep. |
| Label | read only by the model briefs ("MARKED"); nothing rendered. | Keep. |
| Audio shift (new) | – | carries `cam`; moves only the sound of scenes shown from that camera (its file's own sound), never a lane, a card or another camera. |

Preview and render agree on two more things:

- **Which camera a zoom is framed on.** The preview frames on the watched row when one is watched; the render uses the scene's lens. While a zoom, speed, volume or text form is open, the preview shows the lens camera.
- **The output frame under aspect "source".** With cameras of different shapes, both use the first footage clip's frame (the preview falls back to the playing camera's shape when there is none).

Suggested zooms are centred at height 0.6 unless the answer styles them (F3.11's `closer`, `keep`), and take the camera of the scene they start in; any other proposed effect names no camera or lane, so a proposed volume hits the whole bed. With more than one camera row or lane the cut, speed and decoration briefs carry a line "SHOWN FROM: camera …, HEARD LANES: …" (the caption brief does not), and a suggested scene keeps a row it names that the session has, else row 0; a card the suggestion carries over is no suggested scene and keeps its own row ([05 F2.14](05-cut.md#f214-suggest-a-cut) S3).

<!-- nav -->
---
[← 05 Cut](05-cut.md) · [↑ top](#06--effects) · [↑ Contents](README.md) · [07 Narrate →](07-narrate.md)
<!-- /nav -->
