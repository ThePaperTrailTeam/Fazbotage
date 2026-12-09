//! Faz-Token balances. Each change writes one ledger row in the same
//! transaction.

use sqlx::SqlitePool;

/// One user row.
#[derive(Debug, Clone, PartialEq, Eq, Default, sqlx::FromRow)]
pub struct UserRow {
    pub user_id: String,
    pub balance: i64,
    pub earned: i64,
    pub spent: i64,
    pub banned: i64,
}

/// Returns the user row. A user with no row has a balance of 0.
pub async fn user(db: &SqlitePool, user_id: &str) -> Result<UserRow, sqlx::Error> {
    let row = sqlx::query_as::<_, UserRow>("SELECT * FROM users WHERE user_id = ?")
        .bind(user_id)
        .fetch_optional(db)
        .await?;
    Ok(row.unwrap_or(UserRow {
        user_id: user_id.to_string(),
        ..UserRow::default()
    }))
}

/// Gives `amount` to each user.
pub async fn credit(
    db: &SqlitePool,
    user_ids: &[String],
    amount: i64,
    reason: &str,
    now: i64,
) -> Result<(), sqlx::Error> {
    if amount <= 0 || user_ids.is_empty() {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    for id in user_ids {
        sqlx::query(
            "INSERT INTO users (user_id, balance, earned) VALUES (?, ?, ?) \
             ON CONFLICT(user_id) DO UPDATE SET balance = balance + excluded.balance, earned = earned + excluded.earned",
        )
        .bind(id)
        .bind(amount)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO ledger (user_id, delta, reason, created_at) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(amount)
            .bind(reason)
            .bind(now)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

/// Returns the ledger rows of a user, newest first.
pub async fn ledger(db: &SqlitePool, user_id: &str) -> Result<Vec<(i64, String)>, sqlx::Error> {
    sqlx::query_as::<_, (i64, String)>(
        "SELECT delta, reason FROM ledger WHERE user_id = ? ORDER BY id DESC",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}
