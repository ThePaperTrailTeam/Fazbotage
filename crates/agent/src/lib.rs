//! The Fazbotage agent library.
//!
//! The agent runs on the game PC. It accepts only effects on the protocol
//! allowlist. It never runs a command from the network.

pub mod cli;
pub mod clock;
pub mod config;
pub mod effect;
pub mod effects;
pub mod engine;
pub mod factory;
pub mod game;
pub mod input;
pub mod link;
pub mod memory;
pub mod obs;
pub mod overlay;
pub mod platform;
pub mod runner;
pub mod shield;
pub mod state;
pub mod window_mover;
#[cfg(windows)]
pub mod window_mover_windows;
