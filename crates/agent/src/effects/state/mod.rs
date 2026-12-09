//! The game-state effects. Each one writes game memory through the guard.
//!
//! All state effects are instant: `apply` does the write, and `revert`
//! does nothing.

pub mod guard;

use fazbotage_protocol::effect::EffectId;
use fazbotage_protocol::state::Mode;
use rand::seq::SliceRandom;

use crate::effect::{Ctx, Effect, EffectError, Reject};
use guard::{guarded_write, need_fields, ready};

fn need_mode(ctx: &Ctx, mode: Mode) -> Result<(), Reject> {
    let game = ready(ctx)?;
    if game.state.mode != mode {
        let name = match mode {
            Mode::Battle => "a battle",
            _ => "the overworld",
        };
        return Err(Reject::InvalidState(format!(
            "this effect works only in {name}"
        )));
    }
    Ok(())
}

fn state(ctx: &Ctx) -> &fazbotage_protocol::state::GameState {
    &ctx.game.as_ref().expect("checked by ready").state
}

/// Sets one enemy to full HP.
pub struct HealEnemy {
    pub slot: u32,
}

impl Effect for HealEnemy {
    fn id(&self) -> EffectId {
        EffectId::HealEnemy
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_mode(ctx, Mode::Battle)?;
        need_fields(ctx, &["enemy_hp", "enemy_max_hp"])?;
        let enemy = state(ctx)
            .enemies
            .get(self.slot as usize)
            .ok_or_else(|| Reject::InvalidState(format!("no enemy in slot {}", self.slot)))?;
        if enemy.hp <= 0 {
            return Err(Reject::InvalidState("that enemy is already down".into()));
        }
        if enemy.hp >= enemy.max_hp {
            return Err(Reject::InvalidState(
                "that enemy already has full HP".into(),
            ));
        }
        Ok(())
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        let max = state(ctx).enemies[self.slot as usize].max_hp;
        guarded_write(ctx, "enemy_hp", self.slot, f64::from(max))
    }
    fn revert(&mut self, _: &mut Ctx) {}
}

/// Sets one party member to 1 HP.
pub struct OneHp {
    pub slot: u32,
}

impl Effect for OneHp {
    fn id(&self) -> EffectId {
        EffectId::OneHp
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_mode(ctx, Mode::Battle)?;
        need_fields(ctx, &["party_hp"])?;
        let m = state(ctx).party.get(self.slot as usize).ok_or_else(|| {
            Reject::InvalidState(format!("no party member in slot {}", self.slot))
        })?;
        if m.hp <= 1 {
            return Err(Reject::InvalidState(
                "that party member has 1 HP or less".into(),
            ));
        }
        Ok(())
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        guarded_write(ctx, "party_hp", self.slot, 1.0)
    }
    fn revert(&mut self, _: &mut Ctx) {}
}

/// Swaps two party members: their IDs and their HP.
pub struct SwapParty {
    pub a: u32,
    pub b: u32,
}

impl Effect for SwapParty {
    fn id(&self) -> EffectId {
        EffectId::SwapParty
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_mode(ctx, Mode::Overworld)?;
        need_fields(ctx, &["party_id", "party_hp"])?;
        let n = state(ctx).party.len() as u32;
        if self.a >= n || self.b >= n {
            return Err(Reject::InvalidState(format!("the party has {n} slots")));
        }
        Ok(())
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        let party = state(ctx).party.clone();
        let (pa, pb) = (party[self.a as usize], party[self.b as usize]);
        let has_max = ctx
            .game
            .as_mut()
            .is_some_and(|g| guard::has_field(g, "party_max_hp"));
        guarded_write(ctx, "party_id", self.a, f64::from(pb.id))?;
        guarded_write(ctx, "party_id", self.b, f64::from(pa.id))?;
        guarded_write(ctx, "party_hp", self.a, f64::from(pb.hp))?;
        guarded_write(ctx, "party_hp", self.b, f64::from(pa.hp))?;
        if has_max {
            guarded_write(ctx, "party_max_hp", self.a, f64::from(pb.max_hp))?;
            guarded_write(ctx, "party_max_hp", self.b, f64::from(pa.max_hp))?;
        }
        Ok(())
    }
    fn revert(&mut self, _: &mut Ctx) {}
}

/// Removes the chip in one slot.
pub struct UnequipChip {
    pub slot: u32,
}

impl Effect for UnequipChip {
    fn id(&self) -> EffectId {
        EffectId::UnequipChip
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_mode(ctx, Mode::Overworld)?;
        need_fields(ctx, &["chip"])?;
        let none = ctx
            .game
            .as_ref()
            .and_then(|g| g.table())
            .map(|t| t.chip_none)
            .unwrap_or(0);
        match state(ctx).chips.get(self.slot as usize) {
            None => Err(Reject::InvalidState(format!("no chip slot {}", self.slot))),
            Some(&c) if c == none => Err(Reject::InvalidState(
                "that chip slot is already empty".into(),
            )),
            Some(_) => Ok(()),
        }
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        let none = ctx
            .game
            .as_ref()
            .and_then(|g| g.table())
            .map(|t| t.chip_none)
            .unwrap_or(0);
        guarded_write(ctx, "chip", self.slot, f64::from(none))
    }
    fn revert(&mut self, _: &mut Ctx) {}
}

/// Puts random, different characters in each party slot, at full HP.
pub struct RandomizeParty;

impl Effect for RandomizeParty {
    fn id(&self) -> EffectId {
        EffectId::RandomizeParty
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_mode(ctx, Mode::Overworld)?;
        need_fields(ctx, &["party_id"])?;
        let (lo, hi) = ctx
            .game
            .as_ref()
            .and_then(|g| g.table())
            .map(|t| t.party_id_range)
            .unwrap_or((0, 0));
        let need = state(ctx).party.len().max(1) as i32;
        if hi - lo + 1 < need {
            return Err(Reject::InvalidState(
                "party_id_range in the address file is too small".into(),
            ));
        }
        Ok(())
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        let (lo, hi) = ctx
            .game
            .as_ref()
            .and_then(|g| g.table())
            .map(|t| t.party_id_range)
            .unwrap_or((0, 0));
        let party = state(ctx).party.clone();
        let mut ids: Vec<i32> = (lo..=hi).collect();
        ids.shuffle(&mut rand::rng());
        let has_hp = ctx
            .game
            .as_mut()
            .is_some_and(|g| guard::has_field(g, "party_hp"));
        for (i, m) in party.iter().enumerate() {
            guarded_write(ctx, "party_id", i as u32, f64::from(ids[i]))?;
            if has_hp {
                guarded_write(ctx, "party_hp", i as u32, f64::from(m.max_hp))?;
            }
        }
        Ok(())
    }
    fn revert(&mut self, _: &mut Ctx) {}
}

/// Sets the step counter to 0, so a battle starts on the next steps.
pub struct ForceEncounter;

impl Effect for ForceEncounter {
    fn id(&self) -> EffectId {
        EffectId::ForceEncounter
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_mode(ctx, Mode::Overworld)?;
        need_fields(ctx, &["encounter_counter"])
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        guarded_write(ctx, "encounter_counter", 0, 0.0)
    }
    fn revert(&mut self, _: &mut Ctx) {}
}

/// Turns on Hard mode.
pub struct HardMode;

impl Effect for HardMode {
    fn id(&self) -> EffectId {
        EffectId::HardMode
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_mode(ctx, Mode::Overworld)?;
        need_fields(ctx, &["hard_mode"])?;
        if state(ctx).hard_mode == Some(true) {
            return Err(Reject::InvalidState("Hard mode is already on".into()));
        }
        Ok(())
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        guarded_write(ctx, "hard_mode", 0, 1.0)
    }
    fn revert(&mut self, _: &mut Ctx) {}
}
