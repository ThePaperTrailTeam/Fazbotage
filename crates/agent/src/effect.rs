//! The common interface of all effects.

use std::sync::{Arc, Mutex};

use fazbotage_protocol::effect::{EffectId, EffectRequest};

use crate::effects::overlay::SoundSink;
use crate::game::GameWatcher;
use crate::input::KeySink;
use crate::input::filter::InputFilter;
use crate::overlay::OverlaySink;
use crate::window_mover::WindowMover;

/// The reason that an effect cannot start now.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Reject {
    /// The game or the PC is not in a state that allows the effect.
    #[error("{0}")]
    InvalidState(String),
}

/// A failure while an effect starts.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct EffectError(pub String);

/// The handles that effects use to change the PC.
///
/// Each field is optional, so a test fills only what it needs.
#[derive(Default)]
pub struct Ctx {
    /// The keyboard filter that the hook reads.
    pub input: Option<Arc<Mutex<InputFilter>>>,
    /// Injects key events, for example the key-ups on a revert.
    pub keys: Option<Box<dyn KeySink>>,
    /// Sends layers to the overlay window.
    pub overlay: Option<Box<dyn OverlaySink>>,
    /// Plays the jumpscare sound.
    pub sound: Option<Box<dyn SoundSink>>,
    /// Moves the game window.
    pub mover: Option<Box<dyn WindowMover>>,
    /// The game process, its address table and the last snapshot.
    pub game: Option<GameWatcher>,
}

/// One effect. The factory gives each effect its parameters.
///
/// The runner calls `check`, then `apply`. When the duration ends, or when
/// the kill switch fires, the runner calls `revert`.
pub trait Effect: Send {
    fn id(&self) -> EffectId;
    fn check(&self, ctx: &Ctx) -> Result<(), Reject>;
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError>;
    fn revert(&mut self, ctx: &mut Ctx);
    /// Runs on each runner tick while the effect is active. `t_ms` is the
    /// time since `apply`. Most effects do nothing here.
    fn tick(&mut self, _ctx: &mut Ctx, _t_ms: u64) {}
}

/// Builds an effect from a request that passed `validate`.
pub trait EffectFactory: Send {
    fn build(&self, req: &EffectRequest) -> Box<dyn Effect>;
}
