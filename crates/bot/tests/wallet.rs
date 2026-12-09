use std::sync::Arc;

use fazbotage_bot::db;
use fazbotage_bot::economy::wallet::{credit, ledger, refund, try_spend, user};

async fn file_pool(name: &str) -> (sqlx::SqlitePool, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("fzb-wallet-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("w.db").display());
    (db::open(&url).await.unwrap(), dir)
}

#[tokio::test]
async fn spend_takes_tokens_and_writes_ledger() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    credit(&pool, &["u".to_string()], 100, "gift", 1)
        .await
        .unwrap();
    assert!(try_spend(&pool, "u", 30, "tv_static", 2).await.unwrap());
    let u = user(&pool, "u").await.unwrap();
    assert_eq!((u.balance, u.spent), (70, 30));
    assert_eq!(
        ledger(&pool, "u").await.unwrap()[0],
        (-30, "tv_static".to_string())
    );
}

#[tokio::test]
async fn spend_fails_without_tokens() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    assert!(!try_spend(&pool, "nobody", 1, "x", 1).await.unwrap());
    credit(&pool, &["u".to_string()], 10, "gift", 1)
        .await
        .unwrap();
    assert!(!try_spend(&pool, "u", 11, "x", 2).await.unwrap());
    assert_eq!(user(&pool, "u").await.unwrap().balance, 10);
    assert_eq!(
        ledger(&pool, "u").await.unwrap().len(),
        1,
        "a failed spend writes no ledger row"
    );
}

#[tokio::test]
async fn concurrent_spend_never_negative() {
    let (pool, dir) = file_pool("concurrent").await;
    credit(&pool, &["u".to_string()], 100, "gift", 1)
        .await
        .unwrap();
    let pool = Arc::new(pool);
    let mut tasks = Vec::new();
    for i in 0..20 {
        let p = pool.clone();
        tasks.push(tokio::spawn(async move {
            try_spend(&p, "u", 25, "race", i).await.unwrap()
        }));
    }
    let mut ok = 0;
    for t in tasks {
        if t.await.unwrap() {
            ok += 1;
        }
    }
    assert_eq!(ok, 4);
    assert_eq!(user(&pool, "u").await.unwrap().balance, 0);
    pool.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn refund_writes_ledger_and_restores_balance() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    credit(&pool, &["u".to_string()], 50, "gift", 1)
        .await
        .unwrap();
    try_spend(&pool, "u", 50, "x", 2).await.unwrap();
    refund(&pool, "u", 50, "refund x", 3).await.unwrap();
    let u = user(&pool, "u").await.unwrap();
    assert_eq!((u.balance, u.spent), (50, 0));
    assert_eq!(
        ledger(&pool, "u").await.unwrap()[0],
        (50, "refund x".to_string())
    );
}

#[tokio::test]
async fn banned_user_cannot_spend() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    credit(&pool, &["u".to_string()], 50, "gift", 1)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET banned = 1 WHERE user_id = 'u'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!try_spend(&pool, "u", 10, "x", 2).await.unwrap());
}

#[tokio::test]
async fn top_orders_by_column() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    credit(&pool, &["a".to_string()], 10, "g", 1).await.unwrap();
    credit(&pool, &["b".to_string()], 30, "g", 1).await.unwrap();
    try_spend(&pool, "a", 5, "x", 2).await.unwrap();
    let rich = fazbotage_bot::economy::wallet::top(&pool, "balance", 10)
        .await
        .unwrap();
    assert_eq!(rich, vec![("b".to_string(), 30), ("a".to_string(), 5)]);
    let spent = fazbotage_bot::economy::wallet::top(&pool, "spent", 10)
        .await
        .unwrap();
    assert_eq!(spent, vec![("a".to_string(), 5)]);
}
