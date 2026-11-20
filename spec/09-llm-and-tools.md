# 09 — The LLM client, tools, gate, cache, log

<!-- nav -->
[← 08 Produce](08-produce.md) · [↑ Contents](README.md) · [10 Parameters →](10-parameters.md)

**Flows:** [F6.1](#2-tool-protocol-f61) · [F6.2](#3-retries-f62) · [F6.3](#4-liveness-and-the-gate-f63)
<!-- /nav -->

## 1. Request contract

- `POST <server>/v1/chat/completions`, bearer key when set; model id required ("no LLM model configured -- use the gear button").
- Body: `model`, `messages` (text parts and `image_url` data URLs), sampling `top_p 0.95, top_k 20, min_p 0, presence_penalty 0`; thinking mode `temperature 1.0, max_tokens 65536, enable_thinking true` (the join pass at 0.6, P.machine.joinTemperature); execute mode `temperature 0.6, max_tokens 8192, enable_thinking false`; thinking switch sent top-level and in `chat_template_kwargs` (llama.cpp reads one, other servers the other), `preserve_thinking true`; `tools` when offered; `stream true` when the caller streams.
- Response: `choices[0].message.{content, reasoning_content, tool_calls}` and `finish_reason`. Streaming only when the response is `text/event-stream`: `data:` chunks, `[DONE]`, tool calls reassembled by index; reasoning kept apart and never returned as the answer; EOF without `[DONE]` keeps what arrived.
- Every request rides the run's cancel context.

## 2. Tool protocol (F6.1)

<sub><!-- back -->[← F5.7](08-produce.md#f57-page-runs) · [↑ 09 The LLM client, tools, gate, cache, log](#09--the-llm-client-tools-gate-cache-log) · [all flows](11-flow-index.md#3-all-flows) · [F6.2 →](#3-retries-f62)</sub>

```mermaid
flowchart TD
  A(["request with the job's tools"]) --> R["round i of P.eng.llmToolRounds"]
  R --> C{"tool calls?"}
  C -- yes --> RUN["append the assistant turn · run each tool · one tool message per call<br/>“>>> ‹step›: round i of 8 — the model asked for name{args}”"]
  RUN --> R
  C -- no --> F{"finish called?"}
  F -- yes --> DONE["the flow is complete"]:::done
  F -- no --> ONCE["asked once to call finish · then taken as finished"]:::done
  R -. rounds exhausted .-> EX["“!!! ‹step›: still calling tools after 8 rounds — …”"]:::refuse
  A -. round 0 errors, not a stop .-> NT["asked again without the tools field"]
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

**Prototype:** only tools offered: `web_search` and `web_read`, to three jobs — client step names `suggest` (prompt key `cut`), `narrate`, `publish` (key `youtube`); no `finish`, no job-specific tool; a round without calls just returns its content. Log lines and exchange-page names use the step names, not the prompt keys (`suggest`/cut, `publish`/youtube, `transcript`/fix). S1–S3: the rewrite; S4–S7: the prototype's loop, kept.
**Who runs the loop:** the model cut, retakes, narrate, the upload text and the policy derivation. Captions, effects and speeds send one request with their tools, plus one correction turn when the reply calls none; Describe, the text gate and translation also send tools on single requests. Fix and the join repair offer no tools. The web tools go to the cut, narrate and the upload text only.
S1 Offer the job's tools ([`02-services.md` §3](02-services.md#3-tool-catalogue-rewrite-directive-b)) with JSON schemas; descriptions are the instructions. S2 Loop up to P.eng.llmToolRounds (8): a round with calls appends the assistant turn, carrying the calls it made (`tool_calls`, each with an id), and one `tool` message per call with its result, in the order asked and carrying that call's id (`tool_call_id`) — first rewrite: the turn went back as empty text and the answers untagged, so the model read anonymous answers to calls it was never shown making; 11-scaling's upload text (2026-11-20) asked for `get_context` six times and ran out of rounds with no answer; log ">>> <step>: round i of 8 — the model asked for name{args}" — name directly followed by the raw arguments JSON cut at 60 bytes plus "…"; several calls per round joined by ", " ("…asks for the same thing again — …" when identical: the tell for a loop). S3 Round without calls: job's `finish` called → flow complete; else ask once "Call finish when you are done, or continue with the tools.", then treat as finished with what was produced. S4 Rounds exhausted → "!!! <step>: still calling tools after 8 rounds — the step gets no answer from this call". Prototype defect the rewrite MUST NOT keep: the last round's calls still run (a web search up to 45 s each), their results never sent, logged or recorded; the loop MUST stop before running tools it cannot deliver. S5 A first-round error that names tools, is not a stop and is not a transport death is read as a server refusing a `tools` field: identical request resent without the field, logged (">>> <step>: the server refused the request with tools (…) -- asked again without them"). The refusal is remembered per server until the app closes, so later requests to that server carry no `tools` and the line is not said again. Prototype: the only test was "an error on round 0 that is not a stop", so a transport death or 500 on the first round was misread as a refusal, and the refusal was not remembered. The "Your answer failed validation: … Return corrected strict JSON only." turns and three-attempt validation loops are caller-side code, same with or without tools. A transport retry re-runs the whole tool loop from the original messages. S6 Tool errors go back to the model as text, never failing the job. S7 Every call and result goes to the exchange page (a call as "[tool call name(args)]" text appended to the reply, its arguments cut as in the round line, a result as the `tool` message of the next round's request — see [§7](#7-exchange-log)).
Web tools (where offered; descriptions verbatim in [`prompts/tools.md`](prompts/tools.md)): `web_search(broad, medium, narrow)` drives headless Firefox over WebDriver BiDi (a WebSocket on `--remote-debugging-port`: `session.new`, `browsingContext.navigate`, `script.evaluate`; Firefox has no `--dump-dom`, which is Chrome's, and a launch that relies on it never answers) against DuckDuckGo's result page, reading the result anchors by script (`a[data-testid="result-title-a"]`, and the older `a.result__a`), deduping by URL; the ladder climbs while the web answers (an erroring query is skipped; a narrower query finding nothing after a wider one that did ends the climb with the wider hits; only a ladder finding nothing anywhere reports the error); results: header `Results for "<query>":`, then up to 8 hits (P.eng.searchHits) numbered `N. title / url / snippet`, or "No results for any of the three queries."; `web_read(url)` returns up to 6000 bytes cut back to a UTF-8 character boundary, " …" appended when clipped; refuses "the page had no text", "the page is behind a bot wall (<phrase>)" and "the page had almost no text (blocked, or not loaded)" under 200 characters, all as "web_read failed: <reason>". Whether tools are offered: logged once per step with the reason (">>> <step>: no web search inside Flatpak" / "…(web search is off)" / "…(no firefox found -- name one in the settings, or set it to off)" / "…(firefox: <stat error>)" for a missing named binary); firefox setting → the named binary, else firefox/firefox-esr/firefox-bin on PATH, else the usual install paths; each search and read logs one line (">>> <step>: searched a / b / c -- N result(s) for <used>", ">>> <step>: read <url> (N characters)"). 45 s per call: one budget over the whole search ladder (three queries share it) and over a read, including browser boot (15 s) and render wait (15 s); one headless browser launched and killed per tool call, each on a debugging port it chooses itself (`--remote-debugging-port=0`, read back from the `WebDriverBiDiServer.json` it writes into its own throwaway profile), so two browsers, or two copies of the app, never meet on one port (prototype: ports from 9223 upward, counted per process, which two processes share).

## 3. Retries (F6.2)

<sub><!-- back -->[← F6.1](#2-tool-protocol-f61) · [↑ 09 The LLM client, tools, gate, cache, log](#09--the-llm-client-tools-gate-cache-log) · [all flows](11-flow-index.md#3-all-flows) · [F6.3 →](#4-liveness-and-the-gate-f63)</sub>

```mermaid
flowchart TD
  E(["a call fails"]) --> K{"a transport death?"}
  K -- yes --> W["wait 5 s → 20 s → 1 min → 2 min → 4 min, each cancellable by ⏹<br/>“!!! ‹step›: the server went away mid-call … (i of 5)”"]
  W --> AGAIN["the same request again"]
  K -- no --> O{"the first failure?"}
  O -- yes --> TWO["one retry after 2 s"]
  O -- no --> FAIL["the step fails"]:::refuse
  AGAIN --> OK["answer"]:::done
  TWO --> OK
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

- Transport death (EOF, reset, refused, broken pipe, unreachable, or the words eof/connection reset/connection refused/broken pipe/server closed/no such host/transport is closing) from a server that has answered at least once since the app started (one that never answered takes the short retry below and is reported as down, so a box nobody started does not hold a run for eight minutes): wait 5 s, 20 s, 1 min, 2 min, 4 min (past a container restart and weight load), each cancellable by ⏹; log "!!! <step>: the server went away mid-call (…) -- waiting T and asking again (i of 5)".
- Anything else (a 4xx/5xx, an unusable answer): one retry after 2 s, first failure only (">>> <step>: asked again after 2 s (…)"). A status code is never "the server went away", with one exception: a 5xx whose body names a device or memory failure (out of memory, oom, allocate, alloc, cuda, vram, gpu) backs off like a transport death, not resent at once.
- Content repair in degraded (JSON) mode: `noAnswer` (whole reply was reasoning), `cutOff` (unexpected end of JSON → "answer again with far fewer items"), `thinkAgain` (empty answer → thinking off for the retry), `retryTurn`. With tools these become tool results.

## 4. Liveness and the gate (F6.3)

<sub><!-- back -->[← F6.2](#3-retries-f62) · [↑ 09 The LLM client, tools, gate, cache, log](#09--the-llm-client-tools-gate-cache-log) · [all flows](11-flow-index.md#3-all-flows) · last flow →</sub>

```mermaid
flowchart TD
  S(["a step wants a server"]) --> G{"is that server free?"}
  G -- no --> WAIT["waits its turn, first come first served · “>>> ‹step›: waiting for ‹server› -- busy with ‹steps›”<br/>said once · cancellable by ⏹"]
  WAIT --> G
  G -- yes --> CALL["the call takes the server · the watch starts"]
  CALL --> HB["every minute: “nothing yet, T in” / “X thinking, Y reply, T in — …tail”"]
  HB --> ST{"streamed?"}
  ST -- yes --> Q{"no byte for P.eng.llmStallMinutes?"}
  Q -- yes --> GIVE["“>>> ‹step›: nothing for T — giving up”"]:::refuse
  Q -- no --> HB
  ST -- no --> CEIL{"past P.eng.llmWholeMinutes?"}
  CEIL -- yes --> GIVE
  CEIL -- no --> HB
  CALL --> DONE["the reply · the server given back"]:::done
  classDef refuse fill:#fde2e1,stroke:#c01c28,color:#1a1a1a
  classDef done fill:#e3f1e6,stroke:#2e7d32,color:#1a1a1a
  classDef ask fill:#e8eefc,stroke:#3a63c8,color:#1a1a1a
```

- A streamed call is given up after P.eng.llmStallMinutes (5) without a byte — any byte off the wire counts, including keep-alives the event parser never sees; the guard looks four times per heartbeat; an unstreamed call is held to P.eng.llmWholeMinutes (10). Heartbeat every minute, three shapes: ">>> <step>: nothing yet, T in"; ">>> <step>: X thinking, Y reply, T in"; the same plus " — \"…tail\"" (last 90 bytes of the answer, else of the reasoning, trimmed forward to a character boundary, whitespace-collapsed, Go-quoted). The guard also ticks for an unstreamed call, where X and Y stay 0: it logs "nothing yet" every minute and is never given up for silence — only the 10-minute ceiling ends it. Giving up: ">>> <step>: nothing for T — giving up", cancellation reported as "nothing arrived in 5m0s" or "stopped answering after T -- nothing more for 5m0s". Every chat call is streamed, so the stall rule holds for all and the 10-minute ceiling reaches none today (prototype: two thinking jobs were unstreamed and sat under the 10-minute ceiling with no stall rule — the upload text, and textedit).
- **One request per server** (new): every server the app talks to (the LLM server, the audio.cpp server, the sd.cpp server, each by its address) is given one of this app's requests at a time; requests to different servers run side by side, so a narration speaks on audio.cpp while the LLM writes a title, and two LLM jobs take turns. Two models behind one address share its turn: a GPU shared between them is not two GPUs. A request takes its server before it goes on the wire and gives it back when the reply is in (or the call is given up); while the server is busy it waits, first come first served, and says so once: ">>> ‹step›: waiting for ‹server› -- busy with ‹steps›". A step queued behind its own earlier request waits silently. The wait is cancellable by ⏹ and is not the stall watch's business: the watch starts once the request is on the wire. Held across the HTTP call only, so a step thinking between tool rounds holds nothing. No count to set: Settings has no request-count box (an earlier version of this spec gave each model one; it is gone).
- **Independent rows use the server's slots** (new): the text gate, Describe and Fix run their recordings side by side and translation its batches, up to the `slots` the LLM server's `/health` reports (held to 1..16), because none of them reads another's answer; for that stretch the server's gate opens to that many requests and closes back to one when the stretch ends. The chunks inside one recording still chain, and join repair stays in order because each join sees what the last one left. A server that reports one slot or none runs them in turn, every other job still takes turns, and each row running beside others keeps its own exchange page.
- Prototype: one chat request on the wire per application, taken before the watch starts, released after the reply; a queued step logs once ">>> <step>: waited for the LLM -- it was busy with <other>; one request at a time" — only when the holder was a different step; queued behind its own earlier call, a step waits silently. Wait cancellable by ⏹. Produce runs its translation after the encodes so the encoder never idles behind the gate.

## 5. Context budgets (new)

The prototype sent whole sessions (a 64-minute lecture made a 451 kB upload brief and a 778-line translation call, and the server lost its GPU). The rewrite MUST bound every prompt: P.machine.promptMaxChars (120 000 characters of text, images not counted) per request, judged where every chat body is built, so a request over it is refused with an error naming the size and never sent; jobs over it read the rest via `get_lines`/`get_events` tools or run in batches (captions 5 clips; translation P.machine.translateBatch lines; cut brief folded per clip). The app log records the size sent (">>> <step>: N kB of text and M image(s) went to the LLM"; not on the exchange page). A tool's answer is held to the same bound: before it joins the conversation, an answer longer than what the request has left under P.machine.promptMaxChars is replaced by an error naming both sizes and what to ask instead (a narrower `from`/`to`; for `get_context`, that the User Context is already in the conversation's first messages), and one line says so (">>> <step>: <tool>'s answer (N chars) has no room in the request (M chars left) -- the model was told to ask for less"). The run goes on: one oversized read never costs the job its answer (11-scaling, 2026-11-20: `get_context` handed back the 44 637-char User Context the request already carried, the next round came to 132 837 chars and was refused, and the upload text and thumbnail were lost).

## 6. Cache

`<project>/cache/llm/<step>/<sha256 of the JSON-encoded parts, each followed by a NUL byte>`; the key holds what decides the answer (system prompt, user text, rolling state, speech, context, image data URLs, run index for pooled calls, model id, thinking flag; for a join also its temperature, P.machine.joinTemperature), so changing the model in Settings asks again. One exception: the transcript fixer's key leaves the model id out (its slot holds "", its thinking flag false), so a changed model replays its cached fix blocks (prototype: no step's key held the model or the flag). Every step's key holds the system prompt it sends, the profile's section for the step included, and the User Context, so a changed prompt or context asks again and the same ones replay (first rewrite: the transcript fixer keyed on its rows alone and describe left its system prompt out, so a rule added to a profile's `## fix` or `## describe` section never reached an answer already cached). Only usable answers stored (not a join not at the seam, an incomplete translation), with one exception, an outcome that is the same for the same input: a fix block refused on every try is stored as the ASR lines it keeps, and a join refused on every try as "nothing removed", so an unchanged input asks nothing again; a call that never reached the model is not stored (first rewrite: neither was stored, so a block or join the model could not get right was asked again, every try of it, on every run although nothing had changed); an uncomputable key is no key (nothing read or stored); an empty reply is never stored; an unwritable cache makes a slower step, never a failed one. Used by the text gate, describe, transcript, textedit, retake, captions, effects, speed, translate and the policy derivation; not by the cut, narration or upload text. One irregularity: translate stores the reconstructed numbered text, not the reply, and never caches its gap-filling second call. An answer accepted after a retry is cached under the job's own input, as the first answer would have been: the transcript fixer under the block's rows, a join under its first ask's request; it is validated again whenever it is read back, as every cached answer is, and an answer just read back is not written again (first rewrite: the fixer cached only its first attempt and a join's retry was filed under the retry's own slot, so every block or join the model answered right only on its retry was asked again on every run; the user's model often answers a fix block's first ask with the text alone, without its times). A cache hit is answered before the gate and the exchange log, so a resumed run's page holds only uncached calls. With tools, the cached unit is the finished item list of a job with identical inputs.

## 7. Exchange log

`<project>/llm/<MMDD-HHMMSS>-<first step>.html`, one page per run (a run = the calls between two queue resets; a call outside a run gets its own page). Sections: an `h1` "N. step"; a meta line (time, model, thinking/execute, "reply pending" until the answer is in, then the outcome); each message as an `h2` role, text in `pre` (images inline); the reply, reasoning in a `details` block; notes for cut-off and empty answers. Tool calls: "[tool call name(args)]" text appended to the reply; tool results: the `tool` messages of the next round's request. Page written when the request goes out, streamed reply appended into an open `pre`, whole file rewritten when the call is done. App log: sizes sent, the verdict ("X came back in T, after Y of thinking"; "— cut off at the model's token limit"; "— the model answered nothing at all"; "the call failed after T: …"), ">>>   the reply begins: " with the first 110 characters after the last `</think>`, and once per run the clickable page link. Recording never fails the call.

## 8. Prompt assembly

System message = the "system" prompt cut to the job's sections by a per-job table (describe/fix/retake: THE ANSWER, THE MATERIAL, THE CLOCKS, the jobs list, NEVER INVENT; textedit/translate: THE ANSWER, the jobs list, NEVER INVENT; cut/narrate/youtube additionally THE FOUR STEPS and TOOLS; cut/captions/effects/speed THE CUT; speed only THE ANSWER, THE CUT and the jobs list; jobs list cut to this job's own line, its example indented under it; an unknown heading and anything before the first heading go to every job; a job with no table row gets the whole system prompt) + "\n\n" + the job's prompt (+ for narrate its no-microphone note and captions addendum, [`07-narrate.md`](07-narrate.md)) + (User Context non-empty) the precedence rule, whose second half says a context instruction naming another step is that step's, not this job's, to act on. User message = the User Context block (+ the speech rule for cut and narrate) + the job's material. The fourteen prompts: [`prompts/`](prompts); the policy-derivation prompt ([F0.7](03-shell.md#f07-derive-the-editing-policy-new)) and the text gate's ([textgate](prompts/textgate.md)) are new.

## 9. Model list and tests

`GET /v1/models` (15 s) fills the Settings dropdown. The Settings tests send one completion and one red-square vision probe ([`03-shell.md`](03-shell.md) [F0.13](03-shell.md#f013-tests)).

## 10. Every request timed (new)

Every request the app sends outside — to the LLM, to audio.cpp (ASR, alignment, diarization, TTS, separation, uploads), to the image server, and the web tools' searches and page reads — is measured and written down in the open project's folder, `requests.tsv` ([01 §6](01-project-and-files.md#6-text-formats)): one line per request, appended the moment it ends, whether it succeeded, failed, was given up by the stall watch or cancelled by ⏹. A retry is a line of its own. A reply served from the cache is a line too, marked as such with no time on the wire, so the file shows what a re-run saved. Nothing in the file is ever rewritten; a line is written before the reply is used, so a step that then fails still leaves its requests behind.

What a line holds: when it started; the run it belongs to (the name of that run's `llm/` page, empty outside a run); the step and the job; the service and the model; the kind of request; what went out (bytes, images) and what came back (bytes; tokens in and out when the server says); how long it **waited for its server** ([§4](#4-liveness-and-the-gate-f63)); how long until the first byte came back; how long it was **on the wire** in all; for a thinking model, how much of that was thinking; the outcome; the attempt number.

At the end of every run the log says it in one line per service: ">>> requests: llm 57 in 2h 13m on the wire, 4m waiting its turn; audio 38 in 6m 10s; web 3 in 12s". Local work — ffmpeg and the other subprocesses — is not in the file; it is logged as the commands it ran.

It shows how long requests waited for their server against their time on the wire, what a prompt or a model is compared by, and where numbers like "a thinking join takes three to fifteen minutes" come from rather than from someone's memory of a run.

Prototype: only model calls are timed, and only for reading — the log line ">>> ‹step›: X kB came back in T" and the run's `llm/` page ("took T"). Audio, image and web requests are not timed at all, and nothing is kept in a form a program can read.

<!-- nav -->
---
[← 08 Produce](08-produce.md) · [↑ top](#09--the-llm-client-tools-gate-cache-log) · [↑ Contents](README.md) · [10 Parameters →](10-parameters.md)
<!-- /nav -->
