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

/// Takes `amount` from a user, only if the balance is high enough. One SQL
/// statement checks and changes the balance, so two purchases at the same
/// time cannot take the balance below 0. Returns false if the balance is
/// too low.
pub async fn try_spend(
    db: &SqlitePool,
    user_id: &str,
    amount: i64,
    reason: &str,
    now: i64,
) -> Result<bool, sqlx::Error> {
    let mut tx = db.begin().await?;
    let res = sqlx::query(
        "UPDATE users SET balance = balance - ?, spent = spent + ? WHERE user_id = ? AND balance >= ? AND banned = 0",
    )
    .bind(amount)
    .bind(amount)
    .bind(user_id)
    .bind(amount)
    .execute(&mut *tx)
    .await?;
    if res.rows_affected() == 0 {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query("INSERT INTO ledger (user_id, delta, reason, created_at) VALUES (?, ?, ?, ?)")
        .bind(user_id)
        .bind(-amount)
        .bind(reason)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

/// Gives back `amount` that `try_spend` took.
pub async fn refund(
    db: &SqlitePool,
    user_id: &str,
    amount: i64,
    reason: &str,
    now: i64,
) -> Result<(), sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query(
        "INSERT INTO users (user_id, balance, spent) VALUES (?, ?, 0) \
         ON CONFLICT(user_id) DO UPDATE SET balance = balance + excluded.balance, spent = MAX(spent - ?, 0)",
    )
    .bind(user_id)
    .bind(amount)
    .bind(amount)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO ledger (user_id, delta, reason, created_at) VALUES (?, ?, ?, ?)")
        .bind(user_id)
        .bind(amount)
        .bind(reason)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
