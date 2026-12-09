//! The purchase decision. It reads the economy and the cooldowns, and it
//! changes nothing.

use std::collections::HashMap;

use fazbotage_protocol::effect::EffectId;

use super::config::{EconomyConfig, Tier};
use super::wallet::UserRow;

/// The cooldowns and the mercy window, in Unix milliseconds.
#[derive(Debug, Clone, Default)]
pub struct Cooldowns {
    pub global_until: u64,
    pub user_until: HashMap<String, u64>,
    pub effect_until: HashMap<EffectId, u64>,
    pub mercy_until: u64,
}

/// The reason the shop refuses a purchase. Times are milliseconds left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Deny {
    Paused,
    Banned,
    NotForSale,
    NeedsPool,
    Mercy(u64),
    GlobalCooldown(u64),
    EffectCooldown(u64),
    UserCooldown(u64),
    NotEnough { have: i64, need: i64 },
}

fn left(until: u64, now: u64) -> Option<u64> {
    (now < until).then(|| until - now)
}

/// Decides one purchase. Returns the cost if the user can buy now.
///
/// The order of checks: paused, banned, not for sale, needs a pool, mercy,
/// global cooldown, effect cooldown, user cooldown, balance.
pub fn decide(
    cfg: &EconomyConfig,
    cd: &Cooldowns,
    user: &UserRow,
    effect: EffectId,
    now_ms: u64,
    paused: bool,
    cost_override: Option<i64>,
) -> Result<i64, Deny> {
    if paused {
        return Err(Deny::Paused);
    }
    if user.banned != 0 {
        return Err(Deny::Banned);
    }
    let econ = cfg.effects.get(&effect).ok_or(Deny::NotForSale)?;
    if econ.tier == Tier::Ultimate {
        return Err(Deny::NeedsPool);
    }
    check_timing(cfg, cd, &user.user_id, effect, now_ms)?;
    let cost = cost_override
        .or_else(|| cfg.cost(effect))
        .ok_or(Deny::NotForSale)?;
    if user.balance < cost {
        return Err(Deny::NotEnough {
            have: user.balance,
            need: cost,
        });
    }
    Ok(cost)
}

/// Checks the mercy window and the cooldowns. Pools use it too, without the
/// user cooldown, when they fire.
pub fn check_timing(
    cfg: &EconomyConfig,
    cd: &Cooldowns,
    user_id: &str,
    effect: EffectId,
    now: u64,
) -> Result<(), Deny> {
    if let Some(econ) = cfg.effects.get(&effect)
        && cfg.mercy_categories.contains(&econ.category)
        && let Some(l) = left(cd.mercy_until, now)
    {
        return Err(Deny::Mercy(l));
    }
    if let Some(l) = left(cd.global_until, now) {
        return Err(Deny::GlobalCooldown(l));
    }
    if let Some(l) = cd.effect_until.get(&effect).and_then(|&u| left(u, now)) {
        return Err(Deny::EffectCooldown(l));
    }
    if let Some(l) = cd.user_until.get(user_id).and_then(|&u| left(u, now)) {
        return Err(Deny::UserCooldown(l));
    }
    Ok(())
}

/// Starts the global, the effect and the user cooldowns.
pub fn start_cooldowns(
    cd: &mut Cooldowns,
    cfg: &EconomyConfig,
    user_id: &str,
    effect: EffectId,
    now_ms: u64,
) {
    cd.global_until = now_ms + cfg.global_cooldown_s * 1000;
    if let Some(e) = cfg.effects.get(&effect) {
        cd.effect_until.insert(effect, now_ms + e.cooldown_s * 1000);
    }
    cd.user_until
        .insert(user_id.to_string(), now_ms + cfg.user_cooldown_s * 1000);
}

/// Starts the mercy window after a wipe.
pub fn start_mercy(cd: &mut Cooldowns, cfg: &EconomyConfig, now_ms: u64) {
    cd.mercy_until = now_ms + cfg.mercy_after_wipe_s * 1000;
}
