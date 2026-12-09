//! The runner applies effects, ends them on time, and owns the kill switch.

use fazbotage_protocol::effect::{EffectId, EffectRequest};
use fazbotage_protocol::message::ResultStatus;

use crate::clock::Clock;
use crate::effect::{Ctx, Effect, EffectFactory, Reject};

struct Active {
    req_id: u64,
    effect: Box<dyn Effect>,
    started_at: u64,
    ends_at: u64,
}

/// The runner of all effects on the agent.
pub struct Runner {
    factory: Box<dyn EffectFactory>,
    clock: Box<dyn Clock>,
    active: Vec<Active>,
    killswitch: bool,
}

impl Runner {
    pub fn new(factory: Box<dyn EffectFactory>, clock: Box<dyn Clock>) -> Runner {
        Runner {
            factory,
            clock,
            active: Vec::new(),
            killswitch: false,
        }
    }

    /// Tries to start one effect.
    ///
    /// The order of checks is: kill switch, parameters, expiry, an active
    /// effect with the same ID, the effect check, and then `apply`.
    pub fn submit(
        &mut self,
        req_id: u64,
        req: EffectRequest,
        expires_at: u64,
        ctx: &mut Ctx,
    ) -> (ResultStatus, Option<String>) {
        if self.killswitch {
            return (ResultStatus::Killswitch, None);
        }
        if let Err(e) = req.validate() {
            return (ResultStatus::Rejected, Some(e.to_string()));
        }
        let now = self.clock.now_ms();
        if now > expires_at {
            return (ResultStatus::Expired, None);
        }
        if self.is_active(req.id()) {
            return (ResultStatus::Rejected, Some("already_active".to_string()));
        }
        let mut effect = self.factory.build(&req);
        if let Err(Reject::InvalidState(reason)) = effect.check(ctx) {
            return (ResultStatus::InvalidState, Some(reason));
        }
        if let Err(e) = effect.apply(ctx) {
            return (ResultStatus::InvalidState, Some(e.0));
        }
        let ends_at = now + req.duration().as_millis() as u64;
        self.active.push(Active {
            req_id,
            effect,
            started_at: now,
            ends_at,
        });
        (ResultStatus::Applied, None)
    }

    /// Reverts each effect whose time ended. Returns their request IDs.
    pub fn tick(&mut self, ctx: &mut Ctx) -> Vec<u64> {
        let now = self.clock.now_ms();
        let mut ended = Vec::new();
        let mut i = 0;
        while i < self.active.len() {
            if now < self.active[i].ends_at {
                let a = &mut self.active[i];
                a.effect.tick(ctx, now - a.started_at);
            }
            if now >= self.active[i].ends_at {
                let mut a = self.active.remove(i);
                a.effect.revert(ctx);
                ended.push(a.req_id);
            } else {
                i += 1;
            }
        }
        ended
    }

    /// Turns the kill switch on or off.
    ///
    /// On: the runner reverts all active effects at once and rejects new
    /// ones. Returns the request IDs of the reverted effects.
    pub fn set_killswitch(&mut self, on: bool, ctx: &mut Ctx) -> Vec<u64> {
        self.killswitch = on;
        if on { self.revert_all(ctx) } else { Vec::new() }
    }

    /// Reverts all active effects. Returns their request IDs.
    pub fn revert_all(&mut self, ctx: &mut Ctx) -> Vec<u64> {
        let mut ended = Vec::new();
        for mut a in self.active.drain(..) {
            a.effect.revert(ctx);
            ended.push(a.req_id);
        }
        ended
    }

    pub fn killswitch(&self) -> bool {
        self.killswitch
    }

    pub fn is_active(&self, id: EffectId) -> bool {
        self.active.iter().any(|a| a.effect.id() == id)
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }
}
