//! Screen shake: it moves the game window in small random steps.
//!
//! The game must run in windowed mode. The revert puts the window back at
//! its first position.

use fazbotage_protocol::effect::EffectId;

use crate::effect::{Ctx, Effect, EffectError, Reject};
use crate::window_mover::{Rect, shake_offset};

pub struct ScreenShakeEffect {
    strength: u8,
    seed: u64,
    origin: Option<Rect>,
}

impl ScreenShakeEffect {
    pub fn new(strength: u8, seed: u64) -> ScreenShakeEffect {
        ScreenShakeEffect {
            strength,
            seed,
            origin: None,
        }
    }
}

impl Effect for ScreenShakeEffect {
    fn id(&self) -> EffectId {
        EffectId::ScreenShake
    }

    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        if ctx.mover.is_some() {
            Ok(())
        } else {
            Err(Reject::InvalidState(
                "the window mover is not running".into(),
            ))
        }
    }

    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        let mover = ctx
            .mover
            .as_mut()
            .ok_or_else(|| EffectError("the window mover is not running".into()))?;
        let rect = mover
            .find()
            .map_err(|Reject::InvalidState(why)| EffectError(why))?;
        self.origin = Some(rect);
        Ok(())
    }

    fn tick(&mut self, ctx: &mut Ctx, t_ms: u64) {
        if let (Some(o), Some(mover)) = (self.origin, ctx.mover.as_mut()) {
            let (dx, dy) = shake_offset(self.strength, t_ms, self.seed);
            mover.move_to(o.x + dx, o.y + dy);
        }
    }

    fn revert(&mut self, ctx: &mut Ctx) {
        if let (Some(o), Some(mover)) = (self.origin.take(), ctx.mover.as_mut()) {
            mover.move_to(o.x, o.y);
        }
    }
}
