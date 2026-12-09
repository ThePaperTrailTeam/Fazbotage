use fazbotage_bot::db;
use fazbotage_bot::economy::pool::{chip_in, mark_fired, open_pool};
use fazbotage_bot::economy::wallet::credit;
use fazbotage_bot::session::*;

async fn log(pool: &sqlx::SqlitePool, user: &str, effect: &str, status: &str, cost: i64, at: i64) {
    db::record_sabotage(pool, user, effect, "{}", status, cost, at)
        .await
        .unwrap();
}

#[tokio::test]
async fn start_twice_is_refused() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    start_run(&pool, 0).await.unwrap();
    assert!(matches!(
        start_run(&pool, 1).await,
        Err(SessionError::AlreadyOpen)
    ));
}

#[tokio::test]
async fn end_without_run_fails() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    assert!(matches!(end_run(&pool, 1).await, Err(SessionError::NoRun)));
}

#[tokio::test]
async fn recap_counts_only_this_run() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    log(&pool, "old", "tv_static", "applied", 25, 0).await;
    start_run(&pool, 1_000).await.unwrap();
    log(&pool, "a", "tv_static", "applied", 25, 2_000).await;
    log(&pool, "a", "jumpscare", "applied", 75, 3_000).await;
    log(&pool, "b", "tv_static", "refunded", 0, 3_500).await;
    record_event(&pool, "wipe", 4_000).await.unwrap();
    record_event(&pool, "battle_won", 4_500).await.unwrap();
    record_event(&pool, "battle_won", 4_600).await.unwrap();
    let r = end_run(&pool, 61_000).await.unwrap();
    assert_eq!(r.duration_s, 60);
    assert_eq!(r.top_saboteurs, vec![("a".to_string(), 100)]);
    assert_eq!(
        r.effects,
        vec![("jumpscare".to_string(), 1), ("tv_static".to_string(), 1)]
    );
    assert_eq!((r.deaths, r.battles_won, r.shields_used), (1, 2, 0));
    assert_eq!(r.total_spent, 100);
    // After the end, events go nowhere.
    record_event(&pool, "wipe", 70_000).await.unwrap();
    assert_eq!(recap(&pool, r.run_id).await.unwrap().deaths, 1);
}

#[tokio::test]
async fn recap_top_saboteurs_sorted_by_spent_with_pools() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    credit(&pool, &["a".into(), "b".into(), "c".into()], 1000, "g", 0)
        .await
        .unwrap();
    start_run(&pool, 1_000).await.unwrap();
    log(&pool, "a", "tv_static", "applied", 25, 2_000).await;
    log(&pool, "b", "one_hp", "shielded", 200, 2_500).await;
    let id = open_pool(&pool, "hard_mode", "{}", 500, 3_000)
        .await
        .unwrap();
    chip_in(&pool, id, "c", 400, 3_100).await.unwrap();
    chip_in(&pool, id, "a", 100, 3_200).await.unwrap();
    mark_fired(&pool, id).await.unwrap();
    log(
        &pool,
        &format!("pool:{id}"),
        "hard_mode",
        "applied",
        0,
        3_300,
    )
    .await;
    let r = end_run(&pool, 10_000).await.unwrap();
    assert_eq!(
        r.top_saboteurs,
        vec![
            ("c".to_string(), 400),
            ("b".to_string(), 200),
            ("a".to_string(), 125)
        ]
    );
    assert_eq!(r.total_spent, 725);
}

#[tokio::test]
async fn open_run_survives_reconnect() {
    let dir = std::env::temp_dir().join(format!("fzb-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("r.db").display());
    let pool = db::open(&url).await.unwrap();
    let id = start_run(&pool, 0).await.unwrap();
    pool.close().await;
    let pool = db::open(&url).await.unwrap();
    assert_eq!(current_run(&pool).await.unwrap(), Some(id));
    pool.close().await;
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn recap_embed_lists_fields() {
    let r = Recap {
        run_id: 3,
        duration_s: 3_900,
        top_saboteurs: vec![("42".into(), 300)],
        effects: vec![("tv_static".into(), 4)],
        deaths: 2,
        battles_won: 5,
        shields_used: 1,
        total_spent: 300,
    };
    let e = render_recap(&r);
    assert_eq!(e.title, "Run 3 recap");
    assert!(e.description.contains("1 h 5 min"));
    assert!(e.fields.iter().any(|f| f.1.contains("TV static x4")));
    assert!(e.fields.iter().any(|f| f.0 == "Deaths" && f.1 == "2"));
}
