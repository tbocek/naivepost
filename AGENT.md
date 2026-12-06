# naivepost

What the app is and how to build, run, snapshot and test it: [`README.md`](README.md).
`spec/` says what to build; this file says how to work here.

## Trees

`rust/` is the application, built against `spec/`. `go/` is the Go prototype the spec
was written from: read it for observed behaviour; new work goes in `rust/`.

## Environment

- Container: Arch Linux (`.devcontainer/`) with the Rust toolchain, GTK 4 and libadwaita
  dev packages, just and Xvfb. No display and no GPU: the app's window exists only in
  tests and in `just snapshot`, both under Xvfb. No Go toolchain; check `command -v go`
  before proposing a Go command.
- Heavy work is a request to a local HTTP server (endpoints and model ids in
  `spec/02-services.md`) or an ffmpeg/GStreamer subprocess.

## Layout

- `spec/`: one file per screen or flow; `spec/prompts/` the shipped prompt wording,
  `spec/inventory/` per-screen widget lists, `spec/12-decisions.md` decisions already
  taken: do not re-litigate them.
- `rust/src`: one module per concern. A tuning value lives in the module whose rule
  uses it, with its `P.*` id; `tests/common/params*.rs` catalogue them, each row built from
  the app constant, so the tests hold `spec/10-parameters.md` to the code.
- `rust/tests`: ONE test binary, `tests/all.rs`. Each test file is a module in
  `tests/suite/` and needs its `mod <name>;` line in `tests/suite/mod.rs`; never a
  `[[test]]` in Cargo.toml.
- `rust/fixtures/demo.naivepost`: the project snapshots render from.

## Commands

The recipes are in [`README.md`](README.md). Here:

- Run `just test` once into a file, then grep/tail the file instead of running it again;
  `just test <part>` runs only the test files whose name contains `<part>`.
- Tests only through `just`: never run the test binary directly. The recipe gives every
  file its own config, data and cache folders; run bare, it writes the real
  `~/.config/naivepost/llm.conf`.
- The window cannot be shown in this container: `just snapshot <name>` renders it.

## Conventions

- Every change to the cut goes through `ui::record_edit`, so one ↶ takes it back.
