//! The shop logic, apart from Discord. Commands and buttons call it.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fazbotage_protocol::effect::{EffectId, EffectRequest, Key};
use fazbotage_protocol::message::ResultStatus;
use sqlx::SqlitePool;

use crate::cooldown::GlobalCooldown;
use crate::db;
use crate::link::{AgentLink, LinkError};

/// How long a request stays valid on the way to the agent.
pub const REQUEST_TTL: Duration = Duration::from_secs(10);

/// The shared state of the shop.
pub struct Shop {
    pub link: AgentLink,
    pub db: SqlitePool,
    pub cooldown: Mutex<GlobalCooldown>,
    next_req: AtomicU64,
}

/// The result of one purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The agent answered.
    Agent(ResultStatus, Option<String>),
    /// The global cooldown is active. The value is the time left in ms.
    Cooldown(u64),
    /// A parameter is outside its bound.
    Invalid(String),
    /// No agent is connected.
    Offline,
    /// The agent did not answer in time.
    Timeout,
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

/// Returns a short text for the user about an outcome.
pub fn outcome_text(o: &Outcome) -> String {
    match o {
        Outcome::Agent(ResultStatus::Applied, _) => "Done. The streamer feels it now.".into(),
        Outcome::Agent(status, reason) => {
            let why = reason.as_deref().unwrap_or("no reason given");
            match status {
                ResultStatus::Killswitch => "The streamer turned all sabotage off for now.".into(),
                ResultStatus::Shielded => "The streamer blocked it with a shield.".into(),
                ResultStatus::Expired => "The request arrived too late. Try again.".into(),
                ResultStatus::InvalidState => format!("Not possible now: {why}."),
                _ => format!("Refused: {why}."),
            }
        }
        Outcome::Cooldown(ms) => {
            format!("The shop cools down. Try again in {} s.", ms.div_ceil(1000))
        }
        Outcome::Invalid(why) => format!("Bad value: {why}."),
        Outcome::Offline => "The streamer's agent is not connected.".into(),
        Outcome::Timeout => "The streamer's agent did not answer.".into(),
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Shop {
    pub fn new(link: AgentLink, db: SqlitePool, cooldown_s: u64) -> Shop {
        Shop {
            link,
            db,
            cooldown: Mutex::new(GlobalCooldown::new(cooldown_s * 1000)),
            next_req: AtomicU64::new(now_ms()),
        }
    }

    /// Runs one purchase: checks, sends to the agent, and logs the result.
    pub async fn purchase(&self, user_id: &str, req: EffectRequest) -> Outcome {
        if let Err(e) = req.validate() {
            return Outcome::Invalid(e.to_string());
        }
        let now = now_ms();
        if let Ok(mut c) = self.cooldown.lock()
            && let Err(left) = c.try_take(now)
        {
            return Outcome::Cooldown(left);
        }
        let req_id = self.next_req.fetch_add(1, Ordering::Relaxed);
        let effect = req.id();
        let params = serde_json::to_string(&req).unwrap_or_default();
        let outcome = match self
            .link
            .send(req_id, req, user_id.to_string(), REQUEST_TTL)
            .await
        {
            Ok((status, reason)) => Outcome::Agent(status, reason),
            Err(LinkError::Timeout) => Outcome::Timeout,
            Err(_) => Outcome::Offline,
        };
        let applied = matches!(outcome, Outcome::Agent(ResultStatus::Applied, _));
        if !applied && let Ok(mut c) = self.cooldown.lock() {
            c.reset();
        }
        let status = match &outcome {
            Outcome::Agent(s, _) => s.as_str(),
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
            now as i64,
        )
        .await
        {
            tracing::error!("cannot log the sabotage: {e}");
        }
        outcome
    }
}
