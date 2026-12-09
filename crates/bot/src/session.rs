//! Run sessions: the streamer starts and ends a run, and the bot posts a
//! recap of the sabotage in that run.

use sqlx::SqlitePool;

use crate::state_embed::EmbedSpec;

/// A session failure.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("a run is already open")]
    AlreadyOpen,
    #[error("no run is open")]
    NoRun,
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

/// The summary of one run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Recap {
    pub run_id: i64,
    pub duration_s: i64,
    /// User ID and Faz-Tokens spent, most first.
    pub top_saboteurs: Vec<(String, i64)>,
    /// Effect name and times it ran, most first.
    pub effects: Vec<(String, i64)>,
    pub deaths: i64,
    pub battles_won: i64,
    pub shields_used: i64,
    pub total_spent: i64,
}

/// Starts a run. It refuses if a run is open.
pub async fn start_run(db: &SqlitePool, now: i64) -> Result<i64, SessionError> {
    if current_run(db).await?.is_some() {
        return Err(SessionError::AlreadyOpen);
    }
    let res = sqlx::query("INSERT INTO runs (started_at) VALUES (?)")
        .bind(now)
        .execute(db)
        .await?;
    Ok(res.last_insert_rowid())
}

/// Returns the open run. It reads SQLite, so a restart keeps the run.
pub async fn current_run(db: &SqlitePool) -> Result<Option<i64>, sqlx::Error> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM runs WHERE ended_at IS NULL ORDER BY id DESC LIMIT 1")
            .fetch_optional(db)
            .await?;
    Ok(row.map(|r| r.0))
}

/// Logs a game event in the open run. With no open run, it does nothing.
pub async fn record_event(db: &SqlitePool, kind: &str, now: i64) -> Result<(), sqlx::Error> {
    if let Some(run) = current_run(db).await? {
        sqlx::query("INSERT INTO run_events (run_id, kind, created_at) VALUES (?, ?, ?)")
            .bind(run)
            .bind(kind)
            .bind(now)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// Ends the open run and returns its recap.
pub async fn end_run(db: &SqlitePool, now: i64) -> Result<Recap, SessionError> {
    let run = current_run(db).await?.ok_or(SessionError::NoRun)?;
    sqlx::query("UPDATE runs SET ended_at = ? WHERE id = ?")
        .bind(now)
        .bind(run)
        .execute(db)
        .await?;
    Ok(recap(db, run).await?)
}

/// Builds the recap of a run.
pub async fn recap(db: &SqlitePool, run: i64) -> Result<Recap, sqlx::Error> {
    let (started, ended): (i64, Option<i64>) =
        sqlx::query_as("SELECT started_at, ended_at FROM runs WHERE id = ?")
            .bind(run)
            .fetch_one(db)
            .await?;
    let end = ended.unwrap_or(started);

    // Direct purchases in the run, plus shares of pools that fired in it.
    let top_saboteurs: Vec<(String, i64)> = sqlx::query_as(
        "SELECT user_id, SUM(c) AS total FROM ( \
             SELECT user_id, cost AS c FROM sabotages \
             WHERE run_id = ? AND status IN ('applied', 'shielded') AND user_id NOT LIKE 'pool:%' \
             UNION ALL \
             SELECT s.user_id, s.amount FROM pool_shares s JOIN pools p ON p.id = s.pool_id \
             WHERE p.status = 'fired' AND p.created_at BETWEEN ? AND ? \
         ) GROUP BY user_id ORDER BY total DESC, user_id LIMIT 5",
    )
    .bind(run)
    .bind(started)
    .bind(end)
    .fetch_all(db)
    .await?;

    let effects: Vec<(String, i64)> = sqlx::query_as(
        "SELECT effect, COUNT(*) AS n FROM sabotages WHERE run_id = ? AND status = 'applied' \
         GROUP BY effect ORDER BY n DESC, effect",
    )
    .bind(run)
    .fetch_all(db)
    .await?;

    let count = |kind: &'static str| async move {
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM run_events WHERE run_id = ? AND kind = ?")
            .bind(run)
            .bind(kind)
            .fetch_one(db)
            .await
            .map(|r| r.0)
    };
    let deaths = count("wipe").await?;
    let battles_won = count("battle_won").await?;
    let shields_used = count("shield_used").await?;

    let total_spent = top_saboteurs.iter().map(|t| t.1).sum::<i64>();
    Ok(Recap {
        run_id: run,
        duration_s: (end - started).max(0) / 1000,
        top_saboteurs,
        effects,
        deaths,
        battles_won,
        shields_used,
        total_spent,
    })
}

fn duration_text(s: i64) -> String {
    let (h, m) = (s / 3600, (s % 3600) / 60);
    if h > 0 {
        format!("{h} h {m} min")
    } else {
        format!("{m} min")
    }
}

/// Builds the recap embed.
pub fn render_recap(r: &Recap) -> EmbedSpec {
    let list = |rows: &[(String, i64)], f: &dyn Fn(&str, i64) -> String| {
        if rows.is_empty() {
            "None".to_string()
        } else {
            rows.iter()
                .enumerate()
                .map(|(i, (k, v))| format!("{}. {}", i + 1, f(k, *v)))
                .collect::<Vec<_>>()
                .join("\n")
        }
    };
    let saboteurs = list(&r.top_saboteurs, &|id, n| format!("<@{id}> {n} Faz-Tokens"));
    let effects = list(&r.effects, &|name, n| {
        let label = name
            .parse::<fazbotage_protocol::effect::EffectId>()
            .map(|e| e.label())
            .unwrap_or(name);
        format!("{label} x{n}")
    });
    EmbedSpec {
        title: format!("Run {} recap", r.run_id),
        description: format!(
            "{} of sabotage. {} Faz-Tokens spent.",
            duration_text(r.duration_s),
            r.total_spent
        ),
        color: 0x8E44AD,
        fields: vec![
            ("Top saboteurs".into(), saboteurs, false),
            ("Effects used".into(), effects, false),
            ("Deaths".into(), r.deaths.to_string(), true),
            ("Battles won".into(), r.battles_won.to_string(), true),
            ("Shields used".into(), r.shields_used.to_string(), true),
        ],
    }
}
