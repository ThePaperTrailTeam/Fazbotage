//! The Fazbotage agent library.
//!
//! The agent runs on the game PC. It accepts only effects on the protocol
//! allowlist. It never runs a command from the network.

pub mod clock;
pub mod config;
pub mod effect;
pub mod effects;
pub mod input;
pub mod overlay;
pub mod runner;
pub mod window_mover;
#[cfg(windows)]
pub mod window_mover_windows;
