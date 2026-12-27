//! AeroEdits' recorder. It came from AeroShoot (27 Dec 2026) and records the screen, a camera, a
//! microphone and computer sound as separate tracks, plus mouse and key telemetry, into a `.aero`
//! folder.
//!
//! It always runs in a process of its own, `aeroedits record --from-editor`, driven by the Record
//! page over a private pipe ([`control`], contract in `docs/architecture.md#recorder-control`). A game that
//! records must not lose frames to the editor, and an editor that hangs or closes must never cost
//! a recording.
// Style lints the code had when it came from AeroShoot, allowed as the app allows its own four.
#![allow(
    clippy::too_many_arguments,
    clippy::field_reassign_with_default,
    clippy::type_complexity,
    clippy::needless_range_loop,
    clippy::nonminimal_bool,
    clippy::items_after_test_module,
    clippy::drop_non_drop
)]
pub mod capture;
pub mod commands;
pub mod control;
#[cfg(windows)]
pub mod editor;
pub mod fixtures;
pub mod gameplay;
#[cfg(target_os = "windows")]
pub mod hotkeys;
pub mod hud;
pub mod look;
pub mod project;
pub mod session;
pub mod telemetry;
