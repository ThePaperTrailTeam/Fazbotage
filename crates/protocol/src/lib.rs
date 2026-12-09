//! Shared types for the bot and the agent.
//!
//! This crate holds the effect allowlist, the parameter bounds and the
//! messages. Both sides use it, so the allowlist exists in one place.

pub mod auth;
pub mod effect;
pub mod message;
pub mod state;

pub use message::PROTOCOL_VERSION;
