# Naivepost — rewrite specification

<!-- nav -->
<span>← start</span> · [↑ All flows](11-flow-index.md) · [00 Principles and rewrite directives →](00-principles.md)

**Prompts:** [captions](prompts/captions.md) · [cut](prompts/cut.md) · [describe](prompts/describe.md) · [effects](prompts/effects.md) · [fix](prompts/fix.md) · [narrate](prompts/narrate.md) · [policy](prompts/policy.md) · [retake](prompts/retake.md) · [speed](prompts/speed.md) · [system](prompts/system.md) · [textedit](prompts/textedit.md) · [textgate](prompts/textgate.md) · [tools](prompts/tools.md) · [translate](prompts/translate.md) · [youtube](prompts/youtube.md)

**Inventories:** [cut](inventory/cut.md) · [effects](inventory/effects.md) · [narrate](inventory/narrate.md) · [prepare](inventory/prepare.md) · [produce](inventory/produce.md) · [shell](inventory/shell.md)
<!-- /nav -->

Specifies Naivepost, the application in `rust/` (Rust, GTK4, libadwaita), fully enough to plan changes against it or to rebuild it. It began from the prototype in `go/` (Go, GTK4, ~106k lines), which the "Prototype:" notes refer to.

The spec is **UI driven**: each chapter starts from the screen, then its flows as numbered steps, then the data, rules and parameters behind them. Behaviour implicit in the prototype (a code constant, a parser heuristic) is named as a parameter with a proposed home; model calls are re-specified as tool-driven flows (see [`00-principles.md`](00-principles.md)).

## How to read

| File | Contents |
|---|---|
| [`overview.md`](overview.md) | What the app does, tab by tab, in prose: the place to start reading |
| [`00-principles.md`](00-principles.md) | Design rules, the three rewrite directives (no implicit constants; tools-first; components tested alone), the policy object, glossary |
| [`01-project-and-files.md`](01-project-and-files.md) | The project on disk: every folder, file and format |
| [`02-services.md`](02-services.md) | The four local servers, endpoints used, the tool catalogue the app offers the model, and what waits for what (parallelism, memory, re-runs) |
| [`03-shell.md`](03-shell.md) | Window, tabs, run bar, log, settings, project open/new/save — flows F0.x |
| [`04-prepare.md`](04-prepare.md) | Prepare tab and pipeline — flows F1.x |
| [`05-cut.md`](05-cut.md) | Cut tab: timeline, transport, editing, suggest, inserts — flows F2.x |
| [`06-effects.md`](06-effects.md) | Effects on the Cut page and their rendering — flows F3.x |
| [`07-narrate.md`](07-narrate.md) | Narrate tab — flows F4.x |
| [`08-produce.md`](08-produce.md) | Produce tab: render, subtitles, thumbnail, upload text — flows F5.x |
| [`09-llm-and-tools.md`](09-llm-and-tools.md) | LLM client contract, gate, cache, exchange log, stall watch, tool protocol |
| [`10-parameters.md`](10-parameters.md) | Every parameter the prototype held as a constant: value, meaning, proposed home |
| [`11-flow-index.md`](11-flow-index.md) | All flows in one table, plus the top-level UI flow map |
| [`12-decisions.md`](12-decisions.md) | What the model decides and what the app decides, job by job — the audit behind directive B |
| [`prompts/*.md`](prompts) | The fourteen shipped prompts, verbatim, and the web tools' wording (`tools.md`) |
| [`inventory/*.md`](inventory) | Raw inventories extracted from the code (source material; keep for cross-checking) |
| [`QUESTIONS.md`](QUESTIONS.md) | Questions the /spec loop needs answered, with the answers |
| [`ideas.md`](ideas.md) | Not specified yet: ideas with what was measured, a code-simplification list, suspected bugs found by reading the code |

## Conventions

- **Flows**: numbered `F<tab>.<n>` (F0 shell, F1 Prepare, F2 Cut, F3 Effects, F4 Narrate, F5 Produce, F6 LLM/tools); steps `S1, S2 …`; branches `S3a`, `S3b`.
- **Screens**: screenshots of the prototype on a real project (the ETH lecture), in `img/`, with numbered red markers and a key under each. A screen the prototype lacks is an SVG tagged "proposed". Arrangement normative (what sits left or right, above or below, in the header bar or under it, what is split and which way); sizes, spacing and colours indicative; widgets, their order, labels and tooltips normative. Staged states (demo narration lines, effects placed for a shot) are said so in the caption.
- **Navigation**: every page opens and closes with a bar — ← previous chapter · ↑ contents · next chapter → — and a chapter with flows opens with the list of them. Every flow heading carries ← previous flow · ↑ its chapter · all flows · next flow →, so flows read end to end across chapters. Every chapter, section (§), flow id and prompt named in the text is a link. The bars sit between `<!-- nav -->` markers; a chapter, section or flow added later needs its bars and its neighbours' bars edited to match.
- **Every flow is drawn and written**: under each `F<n>.<m>` heading, a Mermaid flowchart (red: a refusal; green: where the flow ends well), or real before/after screenshots for the editing verbs, then the numbered steps. Mermaid renders on GitHub and GitLab; other viewers show its source. Where a diagram and the steps disagree, the steps are normative.
- **Parameters**: `P.<area>.<name>`, the area being the value's home ([`00-principles.md` §3](00-principles.md#3-rewrite-directive-a--no-implicit-behaviour)): `P.policy.*` editing policy (project, derived from the User Context), `P.machine.*` machine settings, `P.project.*` project settings, `P.eng.*` engineering constants. Every cited name is a row in [`10-parameters.md`](10-parameters.md); a flow that reads one says so.
- **Tools** the model may call: `tool:<name>`, defined in [`02-services.md` §3](02-services.md#3-tool-catalogue-rewrite-directive-b) and [`09-llm-and-tools.md`](09-llm-and-tools.md).
- **Strings in quotes** ("…"): the prototype's user-visible text; keep unless the review changes it. Log strings are quoted with the prototype's prefix — `>>> ` progress, `!!! ` failure, four spaces detail — only to name their level. New: the log prints the text alone, no prefix and no indent; a failure shows in red, a detail line dimmed.
- **MUST / SHOULD / MAY** in their usual sense. "Prototype:" notes how the Go code did it where the spec proposes otherwise.

## Scope

In: everything the app does on its four tabs, the shell, the files it writes, the servers it talks to, the model calls it makes. Out: implementation details (widget classes, threads), packaging (Flatpak/AppImage), the marketing site.

## Status

Draft for review. Every chapter verified against the code a second time (tab chapters carry "Details confirmed against the code"; 01, 02, 09, 10 had corrections folded in; the fourteen prompts in [`prompts/`](prompts) diff clean against the shipped text). Every change from the prototype is stated as decided, with "Prototype:" saying what the code did and "New" what the code has not got at all. **REVIEW** marks the few decisions still open for the reviewer.

**302 items** are covered by named tests under `rust/tests` (names like `f1_13_s5_…` = flow, step, case). State on 2026-12-06: **768** `test result: ok` lines (the unit tests, then one per test file), **3690 passed**, **0 failed**; on 2026-12-03 `cargo clippy --all-targets --quiet` from `rust/` was clean but for three pre-existing `non_snake_case` test names in `tests/suite/joins_flow.rs`.

One item is not done:

- **§06-effects#3-flows** — waiting on the answer in [`QUESTIONS.md`](QUESTIONS.md): whether the
  captions/speeds/decorations passes offer the F3.9–F3.11 tools on the wire (as `02-services.md`
  §3.7 and each flow's "Tools:" line list them) or send no tools and parse one JSON reply, as §3's
  lead-in sentence reads to the audit. `QUESTIONS.md` already records that the prototype
  sends no tools for these three passes. The code today parses one JSON reply.

Gaps found and left open:

- **Prompts are read from the source tree, not installed beside the binary.**
  `prompts::shipped_file()`/`read_shipped()` walk up from the executable or the working directory
  and accept `<root>/prompts/<key>.md` or `<root>/spec/prompts/<key>.md`, so a checkout does read
  its shipped wording (that is what the bench shows and what `shipped_text` returns). Nothing
  copies `spec/prompts/` next to an installed binary, so an install must ship them there or the
  bench starts from the per-machine files under `~/.config/naivepost/prompts`. Needs a decision:
  vendor the prompts into the package, or declare them user-supplied.
- **Snapshot fidelity.** All 45 accepted names render (checked 2026-11-30; `06-flows` had placed no
  caption since captions became off by default, P.policy.captionsPass, and now asks for them as a
  context would), and every one of the 29 `img/*.png` pictures has a twin in `rust/shots/`.
  Remaining differences are content, not layout: the spec
  pictures show a lecture day (8 sources, thumbnails along the tape) while `fixtures/demo.naivepost`
  carries one source and a two-clip cut; `05-add`, `05-trim` and `05-remove` are drawn as
  before/after pairs in the spec while one snapshot writes one PNG (the after state plus the status
  sentence it logged); `04-prompt-picker`'s page twin stays dark on purpose, because the light-theme
  CSS pin is scoped to the picker subject alone. Sixteen names have no spec picture at all
  (`03-log-link`, `03-profiles`, `03-runbar`, `03-runbar-busy`, `04-prepared`, `05-as-is`, `05-copy`,
  `05-insert`, `05-insert-form`, `05-insert-still`, `05-suggest`, `05-words`, `06-decorations`,
  `06-flows`, `06-speeds`, `06-svg`), and `03-runbar.svg` and `04-edges.svg` are proposed-state
  drawings, not screens.

Checked and found sound, so recorded rather than fixed: every format the spec names has
both a reader and a writer (`naivepost.json`, `requests.tsv`, `cut/cut.json` — read at `cut.rs::load`,
written only by `cut.rs::save`; `retakes.tsv`, `transcript.txt`/`.tsv`, `narration.json`,
`takes.json`, `publish.json`, `scenes.tsv`, `voice_ref_base.wav`, `produce/final.stamp`, and the
`final[.<code>].srt`/`.vtt` sidecars); the shell draws every screen (§1's four tabs, the settings
window through `settings-button`, the log expander and the status line); and every header-bar and
run-bar badge §1 numbers exists as a named widget. The inventory files describe controls by their
visible label (＋ Add, ⇲ Lane, ✐ Captions) and never by widget name, so flow entry points cannot be
checked mechanically against them — they were checked by rendering each screen instead.

<!-- nav -->
---
<span>← start</span> · [↑ top](#naivepost--rewrite-specification) · [↑ All flows](11-flow-index.md) · [00 Principles and rewrite directives →](00-principles.md)
<!-- /nav -->
