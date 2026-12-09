//! The shop logic, apart from Discord. Commands and buttons call it.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fazbotage_protocol::effect::{EffectId, EffectRequest, Key};
use fazbotage_protocol::message::ResultStatus;
use sqlx::SqlitePool;

use crate::db;
use crate::economy::config::EconomyConfig;
use crate::economy::decide::{Cooldowns, Deny, check_timing, decide, start_cooldowns, start_mercy};
use crate::economy::pool;
use crate::economy::wallet;
use crate::link::{AgentLink, LinkError};

/// How long a request stays valid on the way to the agent.
pub const REQUEST_TTL: Duration = Duration::from_secs(10);

/// Sends one effect to the agent. `AgentLink` is the real one. Tests use a
/// fake.
pub trait EffectSender: Send + Sync {
    fn send_effect(
        &self,
        req_id: u64,
        request: EffectRequest,
        by_user: String,
    ) -> impl Future<Output = Result<(ResultStatus, Option<String>), LinkError>> + Send;
}

impl EffectSender for AgentLink {
    fn send_effect(
        &self,
        req_id: u64,
        request: EffectRequest,
        by_user: String,
    ) -> impl Future<Output = Result<(ResultStatus, Option<String>), LinkError>> + Send {
        self.send(req_id, request, by_user, REQUEST_TTL)
    }
}

/// The parts of the shop that admins and events change.
#[derive(Debug, Clone, Default)]
pub struct ShopState {
    pub cooldowns: Cooldowns,
    pub paused: bool,
    /// Live cost overrides from `/admin cost`.
    pub overrides: HashMap<EffectId, i64>,
}

/// The shared state of the shop.
pub struct Shop<S: EffectSender = AgentLink> {
    pub sender: S,
    pub db: SqlitePool,
    pub economy: EconomyConfig,
    pub state: Mutex<ShopState>,
    next_req: AtomicU64,
}

/// The result of one purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The effect runs. The user paid `cost`.
    Applied { cost: i64 },
    /// A streamer shield blocked the effect. The user paid `cost`.
    Shielded { cost: i64 },
    /// The shop refused before any payment.
    Denied(Deny),
    /// The agent refused. The bot gave the tokens back.
    Refunded(ResultStatus, Option<String>),
    /// A parameter is outside its bound.
    Invalid(String),
    /// No agent is connected. The bot gave the tokens back.
    Offline,
    /// The agent did not answer in time. The bot gave the tokens back.
    Timeout,
}

/// The result of a full pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoolFire {
    Applied,
    Shielded,
    /// The effect did not run. Each user got the share back.
    Refunded(String),
}

/// Values from `/sabotage` that change the sample request.
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    pub duration_s: Option<u32>,
    pub key: Option<Key>,
    pub intensity: Option<u32>,
    pub strength: Option<u32>,
    pub delay_ms: Option<u32>,
    pub slot: Option<u32>,
    pub a: Option<u32>,
    pub b: Option<u32>,
}

/// Builds a request from the sample values and the overrides. Overrides
/// that the effect does not have do nothing.
pub fn build_request(id: EffectId, o: &Overrides) -> EffectRequest {
    let mut r = EffectRequest::sample(id);
    match &mut r {
        EffectRequest::ReverseArrows(p) => p.duration_s = o.duration_s.unwrap_or(p.duration_s),
        EffectRequest::LockKey(p) => {
            p.duration_s = o.duration_s.unwrap_or(p.duration_s);
            p.key = o.key.unwrap_or(p.key);
        }
        EffectRequest::InputDelay(p) => {
            p.duration_s = o.duration_s.unwrap_or(p.duration_s);
            p.delay_ms = o.delay_ms.unwrap_or(p.delay_ms);
        }
        EffectRequest::TvStatic(p) => {
            p.duration_s = o.duration_s.unwrap_or(p.duration_s);
            p.intensity = o.intensity.unwrap_or(p.intensity);
        }
        EffectRequest::ScreenShake(p) => {
            p.duration_s = o.duration_s.unwrap_or(p.duration_s);
            p.strength = o.strength.unwrap_or(p.strength);
        }
        EffectRequest::LowBattery(p) => p.duration_s = o.duration_s.unwrap_or(p.duration_s),
        EffectRequest::HealEnemy(p) | EffectRequest::OneHp(p) | EffectRequest::UnequipChip(p) => {
            p.slot = o.slot.unwrap_or(p.slot);
        }
        EffectRequest::SwapParty(p) => {
            p.a = o.a.unwrap_or(p.a);
            p.b = o.b.unwrap_or(p.b);
        }
        EffectRequest::Jumpscare
        | EffectRequest::RandomizeParty
        | EffectRequest::ForceEncounter
        | EffectRequest::HardMode => {}
    }
    r
}

/// Returns a short text about a time in milliseconds, in whole seconds.
fn secs(ms: u64) -> u64 {
    ms.div_ceil(1000)
}

/// Returns a short text for the user about an outcome.
pub fn outcome_text(o: &Outcome) -> String {
    match o {
        Outcome::Applied { cost } => {
            format!("Done for {cost} Faz-Tokens. The streamer feels it now.")
        }
        Outcome::Shielded { cost } => {
            format!("The streamer blocked it with a shield. You paid {cost} Faz-Tokens.")
        }
        Outcome::Denied(d) => match d {
            Deny::Paused => "The shop is paused.".into(),
            Deny::Banned => "You cannot use the shop.".into(),
            Deny::NotForSale => "That effect is not for sale.".into(),
            Deny::NeedsPool => "That is an ULTIMATE effect. Start a pool with /pool start.".into(),
            Deny::Mercy(ms) => format!(
                "Mercy rule: the streamer just wiped. Try again in {} s.",
                secs(*ms)
            ),
            Deny::GlobalCooldown(ms) => {
                format!("The shop cools down. Try again in {} s.", secs(*ms))
            }
            Deny::EffectCooldown(ms) => {
                format!("That effect cools down. Try again in {} s.", secs(*ms))
            }
            Deny::UserCooldown(ms) => format!("You cool down. Try again in {} s.", secs(*ms)),
            Deny::NotEnough { have, need } => {
                format!("You need {need} Faz-Tokens. You have {have}.")
            }
        },
        Outcome::Refunded(status, reason) => {
            let why = reason.as_deref().unwrap_or("no reason given");
            let what = match status {
                ResultStatus::Killswitch => {
                    "The streamer turned all sabotage off for now".to_string()
                }
                ResultStatus::Expired => "The request arrived too late".to_string(),
                ResultStatus::InvalidState => format!("Not possible now: {why}"),
                _ => format!("Refused: {why}"),
            };
            format!("{what}. You got your Faz-Tokens back.")
        }
        Outcome::Invalid(why) => format!("Bad value: {why}."),
        Outcome::Offline => {
            "The streamer's agent is not connected. You got your Faz-Tokens back.".into()
        }
        Outcome::Timeout => {
            "The streamer's agent did not answer. You got your Faz-Tokens back.".into()
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl<S: EffectSender> Shop<S> {
    pub fn new(sender: S, db: SqlitePool, economy: EconomyConfig) -> Shop<S> {
        Shop {
            sender,
            db,
            economy,
            state: Mutex::new(ShopState::default()),
            next_req: AtomicU64::new(now_ms()),
        }
    }

    /// Builds a request from the sample, the economy defaults and the
    /// overrides of the user, clamped to the effective bounds.
    pub fn request_for(&self, id: EffectId, o: &Overrides) -> EffectRequest {
        let mut req = build_request(id, o);
        let mut explicit = Vec::new();
        for (field, given) in [
            ("duration_s", o.duration_s.is_some()),
            ("intensity", o.intensity.is_some()),
            ("strength", o.strength.is_some()),
            ("delay_ms", o.delay_ms.is_some()),
            ("slot", o.slot.is_some()),
            ("a", o.a.is_some()),
            ("b", o.b.is_some()),
        ] {
            if given {
                explicit.push(field);
            }
        }
        crate::economy::config::apply_defaults_and_clamp(&self.economy, &mut req, &explicit);
        req
    }

    /// Returns the current price of an effect, with the admin override.
    pub fn price(&self, id: EffectId) -> Option<i64> {
        let over = self
            .state
            .lock()
            .ok()
            .and_then(|s| s.overrides.get(&id).copied());
        over.or_else(|| self.economy.cost(id))
    }

    /// Runs one purchase: decides, takes the tokens, sends the effect, and
    /// gives the tokens back if the effect does not run.
    pub async fn purchase(&self, user_id: &str, req: EffectRequest) -> Outcome {
        if let Err(e) = req.validate() {
            return Outcome::Invalid(e.to_string());
        }
        let now = now_ms();
        let effect = req.id();
        let user = match wallet::user(&self.db, user_id).await {
            Ok(u) => u,
            Err(e) => {
                tracing::error!("cannot read the wallet: {e}");
                return Outcome::Offline;
            }
        };

        // Decide and claim the cooldowns under one lock, so two purchases at
        // the same moment cannot both pass the global cooldown.
        let (cost, before) = {
            let Ok(mut st) = self.state.lock() else {
                return Outcome::Offline;
            };
            let over = st.overrides.get(&effect).copied();
            match decide(
                &self.economy,
                &st.cooldowns,
                &user,
                effect,
                now,
                st.paused,
                over,
            ) {
                Ok(cost) => {
                    let before = st.cooldowns.clone();
                    start_cooldowns(&mut st.cooldowns, &self.economy, user_id, effect, now);
                    (cost, before)
                }
                Err(d) => return Outcome::Denied(d),
            }
        };

        let reason = format!("buy {}", effect.as_str());
        match wallet::try_spend(&self.db, user_id, cost, &reason, now as i64).await {
            Ok(true) => {}
            Ok(false) => {
                self.restore(&before, user_id, effect);
                let have = wallet::user(&self.db, user_id)
                    .await
                    .map(|u| u.balance)
                    .unwrap_or(0);
                return Outcome::Denied(Deny::NotEnough { have, need: cost });
            }
            Err(e) => {
                tracing::error!("cannot take tokens: {e}");
                self.restore(&before, user_id, effect);
                return Outcome::Offline;
            }
        }

        let req_id = self.next_req.fetch_add(1, Ordering::Relaxed);
        let params = serde_json::to_string(&req).unwrap_or_default();
        let outcome = match self
            .sender
            .send_effect(req_id, req, user_id.to_string())
            .await
        {
            Ok((ResultStatus::Applied, _)) => Outcome::Applied { cost },
            Ok((ResultStatus::Shielded, _)) => Outcome::Shielded { cost },
            Ok((status, reason)) => Outcome::Refunded(status, reason),
            Err(LinkError::Timeout) => Outcome::Timeout,
            Err(_) => Outcome::Offline,
        };
        if !matches!(outcome, Outcome::Applied { .. } | Outcome::Shielded { .. }) {
            self.restore(&before, user_id, effect);
            let why = format!("refund {}", effect.as_str());
            if let Err(e) = wallet::refund(&self.db, user_id, cost, &why, now as i64).await {
                tracing::error!("cannot refund {cost} to {user_id}: {e}");
            }
        }

        let paid = match &outcome {
            Outcome::Applied { cost } | Outcome::Shielded { cost } => *cost,
            _ => 0,
        };
        let status = match &outcome {
            Outcome::Applied { .. } => "applied",
            Outcome::Shielded { .. } => "shielded",
            Outcome::Refunded(s, _) => s.as_str(),
            Outcome::Offline => "offline",
            Outcome::Timeout => "timeout",
            _ => "denied",
        };
        if let Err(e) = db::record_sabotage(
            &self.db,
            user_id,
            effect.as_str(),
            &params,
            status,
            paid,
            now as i64,
        )
        .await
        {
            tracing::error!("cannot log the sabotage: {e}");
        }
        outcome
    }

    /// Fires a full pool. If the effect does not run, it refunds each share.
    pub async fn fire_pool(&self, pool_id: i64) -> PoolFire {
        let now = now_ms();
        let row = match pool::get_pool(&self.db, pool_id).await {
            Ok(Some(r)) => r,
            _ => return PoolFire::Refunded("the pool is gone".into()),
        };
        let req: Option<EffectRequest> = serde_json::from_str(&row.params).ok();
        let Some(req) = req.filter(|r| r.validate().is_ok()) else {
            let _ = pool::refund_pool(&self.db, pool_id, "failed", now as i64).await;
            return PoolFire::Refunded("the pool has bad values".into());
        };
        let effect = req.id();
        // Decide under the lock, then release it before any await.
        let decision: Result<Cooldowns, Deny> = match self.state.lock() {
            Err(_) => Err(Deny::Paused),
            Ok(mut st) => {
                let timing = if st.paused {
                    Err(Deny::Paused)
                } else {
                    // A pool has many owners, so no user cooldown applies.
                    check_timing(&self.economy, &st.cooldowns, "", effect, now)
                };
                timing.map(|()| {
                    let before = st.cooldowns.clone();
                    start_cooldowns(&mut st.cooldowns, &self.economy, "", effect, now);
                    st.cooldowns.user_until.remove("");
                    before
                })
            }
        };
        let before = match decision {
            Ok(b) => b,
            Err(d) => {
                let _ = pool::refund_pool(&self.db, pool_id, "failed", now as i64).await;
                return PoolFire::Refunded(outcome_text(&Outcome::Denied(d)));
            }
        };
        let req_id = self.next_req.fetch_add(1, Ordering::Relaxed);
        let params = row.params.clone();
        let by = format!("pool:{pool_id}");
        let fired = match self.sender.send_effect(req_id, req, by.clone()).await {
            Ok((ResultStatus::Applied, _)) => PoolFire::Applied,
            Ok((ResultStatus::Shielded, _)) => PoolFire::Shielded,
            Ok((status, reason)) => {
                PoolFire::Refunded(outcome_text(&Outcome::Refunded(status, reason)))
            }
            Err(LinkError::Timeout) => PoolFire::Refunded(outcome_text(&Outcome::Timeout)),
            Err(_) => PoolFire::Refunded(outcome_text(&Outcome::Offline)),
        };
        let status = match &fired {
            PoolFire::Applied => "applied",
            PoolFire::Shielded => "shielded",
            PoolFire::Refunded(_) => "refunded",
        };
        if matches!(fired, PoolFire::Refunded(_)) {
            self.restore(&before, "", effect);
            if let Err(e) = pool::refund_pool(&self.db, pool_id, "failed", now as i64).await {
                tracing::error!("cannot refund pool {pool_id}: {e}");
            }
        } else if let Err(e) = pool::mark_fired(&self.db, pool_id).await {
            tracing::error!("cannot close pool {pool_id}: {e}");
        }
        if let Err(e) = db::record_sabotage(
            &self.db,
            &by,
            effect.as_str(),
            &params,
            status,
            0,
            now as i64,
        )
        .await
        {
            tracing::error!("cannot log the pool sabotage: {e}");
        }
        fired
    }

    /// Reacts to a wipe: it starts the mercy window and pays the loss bonus
    /// to the users that earn now.
    pub async fn on_wipe(&self, earners: &[String], now: u64) -> Result<(), sqlx::Error> {
        if let Ok(mut st) = self.state.lock() {
            start_mercy(&mut st.cooldowns, &self.economy, now);
        }
        wallet::credit(
            &self.db,
            earners,
            self.economy.loss_bonus,
            "loss bonus",
            now as i64,
        )
        .await
    }

    /// Puts back the cooldowns of one purchase that did not run.
    fn restore(&self, before: &Cooldowns, user_id: &str, effect: EffectId) {
        if let Ok(mut st) = self.state.lock() {
            let cd = &mut st.cooldowns;
            cd.global_until = before.global_until;
            match before.user_until.get(user_id) {
                Some(&v) => cd.user_until.insert(user_id.to_string(), v),
                None => cd.user_until.remove(user_id),
            };
            match before.effect_until.get(&effect) {
                Some(&v) => cd.effect_until.insert(effect, v),
                None => cd.effect_until.remove(&effect),
            };
        }
    }
}
