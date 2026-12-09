//! The SQLite store of the bot.

use std::str::FromStr;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};

/// One logged sabotage.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct SabotageRow {
    pub id: i64,
    pub user_id: String,
    pub effect: String,
    pub params: String,
    pub status: String,
    pub created_at: i64,
    pub run_id: Option<i64>,
    pub cost: i64,
}

/// Opens the database, makes the file if it does not exist, and runs the
/// migrations.
pub async fn open(url: &str) -> Result<SqlitePool, sqlx::Error> {
    let opts = SqliteConnectOptions::from_str(url)?
        .create_if_missing(true)
        .busy_timeout(std::time::Duration::from_secs(5));
    // Each connection to ":memory:" is a new database, so use one.
    let max = if url.contains(":memory:") { 1 } else { 4 };
    let pool = SqlitePoolOptions::new()
        .max_connections(max)
        .connect_with(opts)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

/// Logs one sabotage in the open run, if one is open. Returns the row ID.
#[allow(clippy::too_many_arguments)]
pub async fn record_sabotage(
    pool: &SqlitePool,
    user_id: &str,
    effect: &str,
    params: &str,
    status: &str,
    cost: i64,
    created_at: i64,
) -> Result<i64, sqlx::Error> {
    let res = sqlx::query(
        "INSERT INTO sabotages (user_id, effect, params, status, cost, created_at, run_id) \
         VALUES (?, ?, ?, ?, ?, ?, (SELECT id FROM runs WHERE ended_at IS NULL ORDER BY id DESC LIMIT 1))",
    )
    .bind(user_id)
    .bind(effect)
    .bind(params)
    .bind(status)
    .bind(cost)
    .bind(created_at)
    .execute(pool)
    .await?;
    Ok(res.last_insert_rowid())
}

/// Returns the newest sabotages first.
pub async fn recent_sabotages(
    pool: &SqlitePool,
    limit: i64,
) -> Result<Vec<SabotageRow>, sqlx::Error> {
    sqlx::query_as::<_, SabotageRow>("SELECT * FROM sabotages ORDER BY id DESC LIMIT ?")
        .bind(limit)
        .fetch_all(pool)
        .await
}
