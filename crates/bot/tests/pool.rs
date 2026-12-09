use std::sync::Arc;

use fazbotage_bot::db;
use fazbotage_bot::economy::pool::*;
use fazbotage_bot::economy::wallet::{credit, user};

async fn setup() -> sqlx::SqlitePool {
    let pool = db::open("sqlite::memory:").await.unwrap();
    credit(&pool, &["a".into(), "b".into(), "c".into()], 500, "gift", 0)
        .await
        .unwrap();
    pool
}

#[tokio::test]
async fn chip_in_caps_at_target() {
    let db = setup().await;
    let id = open_pool(&db, "hard_mode", "{}", 300, 0).await.unwrap();
    assert_eq!(
        chip_in(&db, id, "a", 250, 1).await.unwrap(),
        PoolState::Open {
            raised: 250,
            target: 300
        }
    );
    assert_eq!(
        chip_in(&db, id, "b", 250, 2).await.unwrap(),
        PoolState::Full
    );
    assert_eq!(
        user(&db, "b").await.unwrap().balance,
        450,
        "b paid only the 50 that was left"
    );
}

#[tokio::test]
async fn full_pool_takes_no_more() {
    let db = setup().await;
    let id = open_pool(&db, "hard_mode", "{}", 100, 0).await.unwrap();
    chip_in(&db, id, "a", 100, 1).await.unwrap();
    assert!(matches!(
        chip_in(&db, id, "b", 10, 2).await,
        Err(PoolError::NotOpen)
    ));
}

#[tokio::test]
async fn expired_pool_refunds_every_share() {
    let db = setup().await;
    let id = open_pool(&db, "hard_mode", "{}", 1000, 0).await.unwrap();
    chip_in(&db, id, "a", 100, 1).await.unwrap();
    chip_in(&db, id, "a", 50, 2).await.unwrap();
    chip_in(&db, id, "b", 200, 3).await.unwrap();
    assert!(expire_pools(&db, 119_999, 120).await.unwrap().is_empty());
    assert_eq!(expire_pools(&db, 120_000, 120).await.unwrap(), vec![id]);
    assert_eq!(user(&db, "a").await.unwrap().balance, 500);
    assert_eq!(user(&db, "b").await.unwrap().balance, 500);
    assert_eq!(get_pool(&db, id).await.unwrap().unwrap().status, "expired");
    // A second expiry does nothing.
    assert!(expire_pools(&db, 999_999, 120).await.unwrap().is_empty());
    assert_eq!(user(&db, "a").await.unwrap().balance, 500);
}

#[tokio::test]
async fn second_pool_for_same_effect_is_refused() {
    let db = setup().await;
    open_pool(&db, "hard_mode", "{}", 1000, 0).await.unwrap();
    assert!(matches!(
        open_pool(&db, "hard_mode", "{}", 1000, 1).await,
        Err(PoolError::AlreadyOpen)
    ));
    assert!(
        open_pool(&db, "randomize_party", "{}", 1000, 1)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn chip_in_without_tokens_fails() {
    let db = setup().await;
    let id = open_pool(&db, "hard_mode", "{}", 1000, 0).await.unwrap();
    assert!(matches!(
        chip_in(&db, id, "nobody", 10, 1).await,
        Err(PoolError::NotEnough { .. })
    ));
    assert!(matches!(
        chip_in(&db, id, "a", 600, 1).await,
        Err(PoolError::NotEnough { need: 600 })
    ));
    assert_eq!(get_pool(&db, id).await.unwrap().unwrap().raised, 0);
}

#[tokio::test]
async fn refund_after_failed_fire_gives_all_back() {
    let db = setup().await;
    let id = open_pool(&db, "hard_mode", "{}", 200, 0).await.unwrap();
    chip_in(&db, id, "a", 100, 1).await.unwrap();
    chip_in(&db, id, "c", 100, 2).await.unwrap();
    refund_pool(&db, id, "failed", 3).await.unwrap();
    assert_eq!(user(&db, "a").await.unwrap().balance, 500);
    assert_eq!(user(&db, "c").await.unwrap().balance, 500);
}

#[tokio::test]
async fn concurrent_chip_in_never_overfills() {
    let dir = std::env::temp_dir().join(format!("fzb-pool-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = db::open(&format!("sqlite://{}", dir.join("p.db").display()))
        .await
        .unwrap();
    let users: Vec<String> = (0..10).map(|i| format!("u{i}")).collect();
    credit(&db, &users, 100, "gift", 0).await.unwrap();
    let id = open_pool(&db, "hard_mode", "{}", 250, 0).await.unwrap();
    let db = Arc::new(db);
    let mut tasks = Vec::new();
    for u in users.clone() {
        let d = db.clone();
        tasks.push(tokio::spawn(
            async move { chip_in(&d, id, &u, 100, 1).await },
        ));
    }
    for t in tasks {
        let _ = t.await.unwrap();
    }
    let p = get_pool(&db, id).await.unwrap().unwrap();
    assert_eq!(p.raised, 250);
    let paid: i64 = shares(&db, id).await.unwrap().iter().map(|s| s.1).sum();
    assert_eq!(paid, 250);
    let mut left = 0;
    for u in &users {
        left += user(&db, u).await.unwrap().balance;
    }
    assert_eq!(left, 1000 - 250);
    db.close().await;
    std::fs::remove_dir_all(&dir).unwrap();
}
