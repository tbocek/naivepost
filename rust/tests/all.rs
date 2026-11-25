//! The one integration test binary: every test file is a module under `suite/`. `just test` still runs each file in
//! a process of its own (`all suite::<file>::`), since a widget test leaves process-wide state behind.

mod common;
mod suite;
