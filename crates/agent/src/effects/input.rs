//! The input effects: reverse arrows, lock a key, and input delay.
//!
//! Each effect changes the shared `InputFilter`. Each revert turns its mode
//! off and injects a key-up for each key that the agent still holds down.

use fazbotage_protocol::effect::{EffectId, Key};

use crate::effect::{Ctx, Effect, EffectError, Reject};
use crate::input::filter::InputFilter;

fn need_hook(ctx: &Ctx) -> Result<(), Reject> {
    if ctx.input.is_some() {
        Ok(())
    } else {
        Err(Reject::InvalidState(
            "the keyboard hook is not running".into(),
        ))
    }
}

fn with_filter(ctx: &mut Ctx, f: impl FnOnce(&mut InputFilter)) -> Result<(), EffectError> {
    let filter = ctx
        .input
        .as_ref()
        .ok_or_else(|| EffectError("the keyboard hook is not running".into()))?;
    let mut guard = filter
        .lock()
        .map_err(|_| EffectError("the keyboard filter lock is poisoned".into()))?;
    f(&mut guard);
    Ok(())
}

fn revert_with(ctx: &mut Ctx, f: impl FnOnce(&mut InputFilter)) {
    let mut ups = Vec::new();
    let _ = with_filter(ctx, |filter| {
        f(filter);
        ups = filter.release_all();
    });
    if let Some(keys) = ctx.keys.as_mut()
        && !ups.is_empty()
    {
        keys.send(&ups);
    }
}

/// Swaps Left with Right, Up with Down, A with D, and W with S.
pub struct ReverseArrowsEffect;

impl ReverseArrowsEffect {
    pub fn new() -> ReverseArrowsEffect {
        ReverseArrowsEffect
    }
}

impl Default for ReverseArrowsEffect {
    fn default() -> Self {
        ReverseArrowsEffect::new()
    }
}

impl Effect for ReverseArrowsEffect {
    fn id(&self) -> EffectId {
        EffectId::ReverseArrows
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_hook(ctx)
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        with_filter(ctx, |f| f.set_reverse(true))
    }
    fn revert(&mut self, ctx: &mut Ctx) {
        revert_with(ctx, |f| f.set_reverse(false));
    }
}

/// Blocks one key.
pub struct LockKeyEffect {
    key: Key,
}

impl LockKeyEffect {
    pub fn new(key: Key) -> LockKeyEffect {
        LockKeyEffect { key }
    }
}

impl Effect for LockKeyEffect {
    fn id(&self) -> EffectId {
        EffectId::LockKey
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_hook(ctx)
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        let key = self.key;
        with_filter(ctx, |f| f.set_locked(key, true))
    }
    fn revert(&mut self, ctx: &mut Ctx) {
        let key = self.key;
        revert_with(ctx, |f| f.set_locked(key, false));
    }
}

/// Holds each game key for a number of milliseconds.
pub struct InputDelayEffect {
    delay_ms: u32,
}

impl InputDelayEffect {
    pub fn new(delay_ms: u32) -> InputDelayEffect {
        InputDelayEffect { delay_ms }
    }
}

impl Effect for InputDelayEffect {
    fn id(&self) -> EffectId {
        EffectId::InputDelay
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_hook(ctx)
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        let ms = self.delay_ms;
        with_filter(ctx, |f| f.set_delay(Some(ms)))
    }
    fn revert(&mut self, ctx: &mut Ctx) {
        revert_with(ctx, |f| f.set_delay(None));
    }
}
