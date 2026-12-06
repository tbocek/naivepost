# Naivepost

A desktop editor for sessions that are already recorded — a lecture, a game, a build, a
conversation, captured once with a camera, a separate microphone and a screen capture. Local
models transcribe the audio, read the screen, propose a cut, write and speak a narration, and
draft the title, description, subtitles and thumbnail. The app does the arithmetic: every
proposal lands on a word edge, every one can be overruled, and nothing is deleted, only marked.

What it does, tab by tab: [`spec/overview.md`](spec/overview.md). The full specification:
[`spec/README.md`](spec/README.md). The web page: [`docs/index.html`](docs/index.html). Working on
the code with an agent: [`AGENT.md`](AGENT.md).

## What it needs

Naivepost computes nothing itself. Heavy work is a request to a local HTTP server — an
OpenAI-compatible LLM (default `:8731`,
[halogen-flash-server](https://github.com/peonist-ai/halogen-flash-server)'s own port), audio.cpp
(`:8765`) and sd.cpp (`:1234`) — or an ffmpeg subprocess. The app starts none of them, and nothing
leaves the machine unless an endpoint points at it. Endpoints, model ids and what waits for what:
[`spec/02-services.md`](spec/02-services.md); the settings live in `~/.config/naivepost/llm.conf`,
edited through the Settings dialog ([`spec/03-shell.md`](spec/03-shell.md) §5–6).

## Build

    cd rust && just build          # cargo build --release -> rust/target/release/naivepost

Rust, GTK 4 with libadwaita, GStreamer for the preview; the prototype in `go/` is not what ships.
The system packages differ by name: `gtk4.0-dev libadwaita-dev gstreamer-dev` on Alpine,
`libgtk-4-dev libadwaita-1-dev libgstreamer1.0-dev` on Debian/Ubuntu. `just build` prints the
triple it is building for first. The libc follows the toolchain and not a flag, so do not add a
`just` `os()` branch to pick one — the same recipe links musl on Alpine and glibc on Arch or
Debian. The binary is not static: it links that libc plus GTK 4, libadwaita, GStreamer and cairo,
so run it on a matching system rather than copying it across. Cross-compiling (a glibc host
wanting a musl binary, or the reverse) needs a second toolchain the dev container does not have:
`rustc` comes from the distribution's package and there is no `rustup`.

Every tab, row and transport icon is a named `-symbolic` icon looked up in the desktop's icon
theme — `go/icons/` ships the app icon only. The list is spelled once as
`icons::NAMED_SYMBOLIC_ICONS`, and `tests/suite/icon_theme_symbols.rs` fails if a widget asks for a
name outside it or if a tree cannot resolve one; the AppImage carries `adwaita-icon-theme` inside
for this reason.

## Run

    ./target/release/naivepost path/to/project.naivepost

A project is a folder ending in `.naivepost`; a path inside it is stored as `project:` plus a
root-relative path, absolute nowhere else. With no argument the last opened project is used, and
the desktop can hand a folder over directly (`*.naivepost` is registered as a MIME package).
`./target/release/naivepost --help` prints both modes without needing a display. The window opens
at 1240x740 and shrinks down to about 792x538: every page scrolls inside its own half of the
divider, so nothing in the shell pins the window's size (`tests/suite/window_shrinks.rs` keeps that
true). Sample data: `rust/fixtures/demo.naivepost` (a `naivepost.json` plus `cut/`) is what every
snapshot renders from; `rust/session.naivepost` is a fuller one with `prepare/` as well.

### On your own display, from a container

The container borrows the host's Wayland socket, GPU and font:

```Dockerfile
FROM alpine:3.24
RUN apk add --no-cache gtk4.0 libadwaita mesa-dri-gallium font-dejavu
ARG UID=1000
RUN adduser -D -u $UID user
USER user
```

    docker run --rm -it \
      -e XDG_RUNTIME_DIR=/tmp \
      -e WAYLAND_DISPLAY=$WAYLAND_DISPLAY \
      -e GDK_BACKEND=wayland \
      -v $XDG_RUNTIME_DIR/$WAYLAND_DISPLAY:/tmp/$WAYLAND_DISPLAY \
      --device /dev/dri \
      <image> naivepost <project.naivepost>

The Mesa DRI drivers plus `--device /dev/dri` give it the GPU, the font keeps text from rendering
as boxes, and matching UID makes the socket accessible. The image has to match the libc the binary
was built against (see Build): this one is for a musl build made on Alpine.

### Without a display: snapshots

The dev container has no display, so every screen is rendered headless instead:

    cd rust && just snapshot 05-cut        # -> rust/shots/05-cut.png

The accepted names are the match arms in `src/snapshot.rs` and its `snapshot_*` modules. Most stand
for a picture in `spec/img/` of the same name; the rest are program-side screens named after the
flow they record, and the worked states of a screen get their own name (`05-split`, `05-trim`,
`06-svg`, `06-volume`, `06-label`, `08-words`) — there is no `--do <widget>` flag. Where a spec
picture shows a subject rather than a page (a popover, the picker list, the lane, the framed
preview, the sources crop), that subject takes `<name>.png` and the page it was staged on goes
beside it as `<name>-page.png`. A screen that is really a dialog (`03-new-confirm`, `03-settings`,
`08-words`) paints the dialog itself rather than the window behind it; the settings dialog shows
blank badge cells but for the ffmpeg row, staged as passed the way the spec's picture shows it.
`03-log-link` shows the log expander open with a run's exchange-page line; `04-prepared` the shell
after a Prepare run ended; the effect screens whose spec picture shows a form (`06-zoom`,
`06-speed`, `06-text`, `06-svg`, `06-volume`, `06-label`) render it by driving the same doors the
dropdown rows do; `06-speeds` and `06-decorations` show the Cut page after a ⏩ Speeds or ✨
Decorations pass.

Headless work needs `GSK_RENDERER=cairo GDK_BACKEND=x11 GTK_A11Y=none GSETTINGS_BACKEND=memory`
on a virtual display — exactly what the `test` and `snapshot` recipes set, so prefer the recipes
to typing it.

## Test

    cd rust && just test > /tmp/test.log 2>&1     # a few minutes; then read the summary in the file
    cd rust && just test f1_13                    # only the test files whose name contains f1_13

Much of the suite pins *reasons* rather than outputs — the wording a prompt has to contain, the
order two things happen in, the fact that a particular mistake stayed fixed — and needs no
network, GPU or servers. Several tests build real GTK widgets, so they run on virtual displays.
All test files build into one binary, `tests/all.rs`, and `just test` runs each file in a process
of its own, side by side. Lint: `cargo clippy --all-targets --quiet` from `rust/`. The current
state and what is not done yet: [`spec/README.md`](spec/README.md#status).

## Release

`./release.sh` tags the next version (v0.1, v0.2, ...) and pushes the tag; GitHub Actions
(`.github/workflows/release.yml`) then runs the tests, builds a Flatpak and an AppImage and
attaches both to the release. The same builds run locally with `./release.sh flatpak`
(flatpak-builder needed, from `ch.bocek.naivepost.yml`) and `./release.sh appimage` (docker or
podman needed, built in a Debian testing container); both land in `dist/`. Prefer the Flatpak
where Flatpak exists: the GNOME runtime already carries GTK4, the GTK4 video sink, GStreamer and an
ffmpeg with h264, so nothing is bundled by hand and ffmpeg is inside the sandbox. The servers are
not in either; the app reaches them over HTTP wherever you run them. The AppImage carries the
Adwaita icon theme and expects what any desktop has: GL, the X11/Wayland and text libraries.
Inside Flatpak the app writes no desktop entry of its own and offers the model no web search.

## Where things are

- `rust/` — the application, one crate. The pipeline modules in `rust/src` (transcribe, align,
  describe, fix, translate, the LLM and image clients) build no widget; the pages are in
  `rust/src/ui`, reached from the pipeline mostly for the log (`ui::window::log_line`).
- `spec/` — what to build: one chapter per screen or flow, the shipped prompts, the decisions
  taken, the parameters, open questions and ideas. Start at [`spec/README.md`](spec/README.md).
- `go/` — the Go prototype the spec was written from; read it for observed behaviour.
- `docs/` — the web page and its pictures.
- `assets/` — the shipped cards and their contract, `CARDS.md`.
