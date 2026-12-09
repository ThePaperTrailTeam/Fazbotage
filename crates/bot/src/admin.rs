//! Admin actions: pause the shop, change costs live, ban users, and give
//! Faz-Tokens. Each change goes to SQLite, so it stays after a restart.

use fazbotage_protocol::effect::EffectId;
use sqlx::SqlitePool;

use crate::economy::pool::{PoolError, PoolState};
use crate::shop::{EffectSender, Shop};

/// The lowest and the highest cost that an admin can set.
pub const COST_RANGE: (i64, i64) = (1, 100_000);

/// An admin failure.
#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("the cost must be from {} to {}", COST_RANGE.0, COST_RANGE.1)]
    BadCost,
    #[error("that effect is not for sale in economy.toml")]
    NotForSale,
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

impl<S: EffectSender> Shop<S> {
    /// Loads the pause flag and the cost overrides from SQLite.
    pub async fn load_admin_state(&self) -> Result<(), sqlx::Error> {
        let paused: Option<(String,)> =
            sqlx::query_as("SELECT value FROM settings WHERE key = 'paused'")
                .fetch_optional(&self.db)
                .await?;
        let rows: Vec<(String, i64)> = sqlx::query_as("SELECT effect, cost FROM cost_overrides")
            .fetch_all(&self.db)
            .await?;
        if let Ok(mut st) = self.state.lock() {
            st.paused = paused.is_some_and(|p| p.0 == "1");
            st.overrides.clear();
            for (name, cost) in rows {
                if let Ok(id) = name.parse::<EffectId>() {
                    st.overrides.insert(id, cost);
                }
            }
        }
        Ok(())
    }

    /// Pauses or opens the shop.
    pub async fn set_paused(&self, on: bool) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO settings (key, value) VALUES ('paused', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
            .bind(if on { "1" } else { "0" })
            .execute(&self.db)
            .await?;
        if let Ok(mut st) = self.state.lock() {
            st.paused = on;
        }
        Ok(())
    }

    pub fn paused(&self) -> bool {
        self.state.lock().map(|s| s.paused).unwrap_or(true)
    }

    /// Sets a live cost for one effect. `None` removes the override.
    pub async fn set_cost(&self, effect: EffectId, cost: Option<i64>) -> Result<(), AdminError> {
        if !self.economy.effects.contains_key(&effect) {
            return Err(AdminError::NotForSale);
        }
        match cost {
            Some(c) if !(COST_RANGE.0..=COST_RANGE.1).contains(&c) => {
                return Err(AdminError::BadCost);
            }
            Some(c) => {
                sqlx::query("INSERT INTO cost_overrides (effect, cost) VALUES (?, ?) ON CONFLICT(effect) DO UPDATE SET cost = excluded.cost")
                    .bind(effect.as_str())
                    .bind(c)
                    .execute(&self.db)
                    .await?;
            }
            None => {
                sqlx::query("DELETE FROM cost_overrides WHERE effect = ?")
                    .bind(effect.as_str())
                    .execute(&self.db)
                    .await?;
            }
        }
        if let Ok(mut st) = self.state.lock() {
            match cost {
                Some(c) => st.overrides.insert(effect, c),
                None => st.overrides.remove(&effect),
            };
        }
        Ok(())
    }

    /// Chips in to a pool, if the shop is open.
    pub async fn chip_in(
        &self,
        pool_id: i64,
        user_id: &str,
        amount: i64,
        now: i64,
    ) -> Result<PoolState, PoolError> {
        if self.paused() {
            return Err(PoolError::Paused);
        }
        crate::economy::pool::chip_in(&self.db, pool_id, user_id, amount, now).await
    }
}

/// Bans or unbans a user from the shop.
pub async fn set_banned(db: &SqlitePool, user_id: &str, on: bool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO users (user_id, banned) VALUES (?, ?) ON CONFLICT(user_id) DO UPDATE SET banned = excluded.banned",
    )
    .bind(user_id)
    .bind(i64::from(on))
    .execute(db)
    .await?;
    Ok(())
}

/// Gives or takes Faz-Tokens. A balance never goes below 0. Returns the
/// new balance.
pub async fn give(
    db: &SqlitePool,
    user_id: &str,
    delta: i64,
    reason: &str,
    now: i64,
) -> Result<i64, sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query("INSERT INTO users (user_id) VALUES (?) ON CONFLICT(user_id) DO NOTHING")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    let (before,): (i64,) = sqlx::query_as("SELECT balance FROM users WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    let after = (before + delta).max(0);
    let applied = after - before;
    sqlx::query("UPDATE users SET balance = ?, earned = earned + MAX(?, 0) WHERE user_id = ?")
        .bind(after)
        .bind(applied)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    if applied != 0 {
        sqlx::query("INSERT INTO ledger (user_id, delta, reason, created_at) VALUES (?, ?, ?, ?)")
            .bind(user_id)
            .bind(applied)
            .bind(reason)
            .bind(now)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(after)
}
