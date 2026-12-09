//! Pools: several users chip in Faz-Tokens for one ULTIMATE effect.
//!
//! A pool fires when it reaches its target. If it does not reach the target
//! in time, or if the effect does not run, each user gets the full share
//! back.

use sqlx::{Executor, SqliteConnection, SqlitePool};

/// The state of a pool after a chip-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolState {
    Open { raised: i64, target: i64 },
    Full,
}

/// A pool failure.
#[derive(Debug, thiserror::Error)]
pub enum PoolError {
    #[error("a pool for this effect is already open")]
    AlreadyOpen,
    #[error("this pool is not open")]
    NotOpen,
    #[error("you need {need} Faz-Tokens to chip in")]
    NotEnough { need: i64 },
    #[error("you cannot use the shop")]
    Banned,
    #[error("the shop is paused")]
    Paused,
    #[error("the amount must be 1 or more")]
    BadAmount,
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

/// One pool row.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PoolRow {
    pub id: i64,
    pub effect: String,
    pub params: String,
    pub target: i64,
    pub raised: i64,
    pub status: String,
    pub created_at: i64,
}

/// Opens a pool. Only one pool for each effect can be open.
pub async fn open_pool(
    db: &SqlitePool,
    effect: &str,
    params: &str,
    target: i64,
    now: i64,
) -> Result<i64, PoolError> {
    let mut conn = db.acquire().await?;
    conn.execute("BEGIN IMMEDIATE").await?;
    let r = open_in(&mut conn, effect, params, target, now).await;
    finish(&mut conn, r).await
}

async fn open_in(
    c: &mut SqliteConnection,
    effect: &str,
    params: &str,
    target: i64,
    now: i64,
) -> Result<i64, PoolError> {
    let open: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM pools WHERE effect = ? AND status = 'open'")
            .bind(effect)
            .fetch_optional(&mut *c)
            .await?;
    if open.is_some() {
        return Err(PoolError::AlreadyOpen);
    }
    let res =
        sqlx::query("INSERT INTO pools (effect, params, target, created_at) VALUES (?, ?, ?, ?)")
            .bind(effect)
            .bind(params)
            .bind(target)
            .bind(now)
            .execute(&mut *c)
            .await?;
    Ok(res.last_insert_rowid())
}

/// Commits on success and rolls back on failure.
async fn finish<T>(c: &mut SqliteConnection, r: Result<T, PoolError>) -> Result<T, PoolError> {
    match r {
        Ok(v) => {
            c.execute("COMMIT").await?;
            Ok(v)
        }
        Err(e) => {
            let _ = c.execute("ROLLBACK").await;
            Err(e)
        }
    }
}

/// Puts tokens of one user into an open pool. It takes at most what the
/// pool still needs. One transaction checks the pool, takes the tokens and
/// writes the share.
pub async fn chip_in(
    db: &SqlitePool,
    pool_id: i64,
    user_id: &str,
    amount: i64,
    now: i64,
) -> Result<PoolState, PoolError> {
    if amount < 1 {
        return Err(PoolError::BadAmount);
    }
    let mut conn = db.acquire().await?;
    conn.execute("BEGIN IMMEDIATE").await?;
    let r = chip_in_tx(&mut conn, pool_id, user_id, amount, now).await;
    finish(&mut conn, r).await
}

async fn chip_in_tx(
    c: &mut SqliteConnection,
    pool_id: i64,
    user_id: &str,
    amount: i64,
    now: i64,
) -> Result<PoolState, PoolError> {
    let pool: Option<(i64, i64, String, String)> =
        sqlx::query_as("SELECT target, raised, status, effect FROM pools WHERE id = ?")
            .bind(pool_id)
            .fetch_optional(&mut *c)
            .await?;
    let Some((target, raised, status, effect)) = pool else {
        return Err(PoolError::NotOpen);
    };
    if status != "open" || raised >= target {
        return Err(PoolError::NotOpen);
    }
    let banned: Option<(i64,)> = sqlx::query_as("SELECT banned FROM users WHERE user_id = ?")
        .bind(user_id)
        .fetch_optional(&mut *c)
        .await?;
    if banned.is_some_and(|b| b.0 != 0) {
        return Err(PoolError::Banned);
    }
    let take = amount.min(target - raised);
    let res = sqlx::query(
        "UPDATE users SET balance = balance - ?, spent = spent + ? WHERE user_id = ? AND balance >= ? AND banned = 0",
    )
    .bind(take)
    .bind(take)
    .bind(user_id)
    .bind(take)
    .execute(&mut *c)
    .await?;
    if res.rows_affected() == 0 {
        return Err(PoolError::NotEnough { need: take });
    }
    sqlx::query("INSERT INTO ledger (user_id, delta, reason, created_at) VALUES (?, ?, ?, ?)")
        .bind(user_id)
        .bind(-take)
        .bind(format!("pool {effect}"))
        .bind(now)
        .execute(&mut *c)
        .await?;
    sqlx::query("INSERT INTO pool_shares (pool_id, user_id, amount) VALUES (?, ?, ?)")
        .bind(pool_id)
        .bind(user_id)
        .bind(take)
        .execute(&mut *c)
        .await?;
    sqlx::query("UPDATE pools SET raised = raised + ? WHERE id = ?")
        .bind(take)
        .bind(pool_id)
        .execute(&mut *c)
        .await?;
    let raised = raised + take;
    Ok(if raised >= target {
        PoolState::Full
    } else {
        PoolState::Open { raised, target }
    })
}

/// Returns one pool.
pub async fn get_pool(db: &SqlitePool, pool_id: i64) -> Result<Option<PoolRow>, sqlx::Error> {
    sqlx::query_as::<_, PoolRow>("SELECT * FROM pools WHERE id = ?")
        .bind(pool_id)
        .fetch_optional(db)
        .await
}

/// Returns the total share of each user in a pool.
pub async fn shares(db: &SqlitePool, pool_id: i64) -> Result<Vec<(String, i64)>, sqlx::Error> {
    sqlx::query_as::<_, (String, i64)>(
        "SELECT user_id, SUM(amount) FROM pool_shares WHERE pool_id = ? GROUP BY user_id ORDER BY user_id",
    )
    .bind(pool_id)
    .fetch_all(db)
    .await
}

/// Marks a pool as fired.
pub async fn mark_fired(db: &SqlitePool, pool_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE pools SET status = 'fired' WHERE id = ?")
        .bind(pool_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Gives each share of a pool back and sets the pool status. It does
/// nothing to a pool that is already closed with this status.
pub async fn refund_pool(
    db: &SqlitePool,
    pool_id: i64,
    status: &str,
    now: i64,
) -> Result<(), PoolError> {
    let mut conn = db.acquire().await?;
    conn.execute("BEGIN IMMEDIATE").await?;
    let r = refund_tx(&mut conn, pool_id, status, now).await;
    finish(&mut conn, r).await
}

async fn refund_tx(
    c: &mut SqliteConnection,
    pool_id: i64,
    status: &str,
    now: i64,
) -> Result<(), PoolError> {
    let changed = sqlx::query("UPDATE pools SET status = ? WHERE id = ? AND status IN ('open')")
        .bind(status)
        .bind(pool_id)
        .execute(&mut *c)
        .await?;
    if changed.rows_affected() == 0 {
        return Err(PoolError::NotOpen);
    }
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT user_id, SUM(amount) FROM pool_shares WHERE pool_id = ? GROUP BY user_id",
    )
    .bind(pool_id)
    .fetch_all(&mut *c)
    .await?;
    for (user, amount) in rows {
        sqlx::query(
            "UPDATE users SET balance = balance + ?, spent = MAX(spent - ?, 0) WHERE user_id = ?",
        )
        .bind(amount)
        .bind(amount)
        .bind(&user)
        .execute(&mut *c)
        .await?;
        sqlx::query("INSERT INTO ledger (user_id, delta, reason, created_at) VALUES (?, ?, ?, ?)")
            .bind(&user)
            .bind(amount)
            .bind(format!("pool {pool_id} {status}"))
            .bind(now)
            .execute(&mut *c)
            .await?;
    }
    Ok(())
}

/// Closes each open pool that is older than the timeout, and refunds it.
/// Returns the closed pool IDs.
pub async fn expire_pools(
    db: &SqlitePool,
    now: i64,
    timeout_s: u64,
) -> Result<Vec<i64>, PoolError> {
    let cutoff = now - (timeout_s as i64) * 1000;
    let ids: Vec<(i64,)> =
        sqlx::query_as("SELECT id FROM pools WHERE status = 'open' AND created_at <= ?")
            .bind(cutoff)
            .fetch_all(db)
            .await?;
    let mut out = Vec::new();
    for (id,) in ids {
        match refund_pool(db, id, "expired", now).await {
            Ok(()) => out.push(id),
            Err(PoolError::NotOpen) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}
