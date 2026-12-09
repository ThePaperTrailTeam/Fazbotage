use fazbotage_bot::db;

#[tokio::test]
async fn db_records_sabotage() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    let id = db::record_sabotage(
        &pool,
        "42",
        "tv_static",
        r#"{"intensity":2}"#,
        "applied",
        25,
        1000,
    )
    .await
    .unwrap();
    assert!(id > 0);
    let rows = db::recent_sabotages(&pool, 10).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].user_id, "42");
    assert_eq!(rows[0].effect, "tv_static");
    assert_eq!(rows[0].status, "applied");
    assert_eq!(rows[0].created_at, 1000);
}

#[tokio::test]
async fn recent_sabotages_newest_first() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    for (i, effect) in ["a", "b", "c"].iter().enumerate() {
        db::record_sabotage(&pool, "1", effect, "{}", "applied", 0, i as i64)
            .await
            .unwrap();
    }
    let rows = db::recent_sabotages(&pool, 2).await.unwrap();
    let names: Vec<&str> = rows.iter().map(|r| r.effect.as_str()).collect();
    assert_eq!(names, vec!["c", "b"]);
}

#[tokio::test]
async fn open_creates_file_database() {
    let dir = std::env::temp_dir().join(format!("fazbotage-db-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t.db");
    let url = format!("sqlite://{}", path.display());
    let pool = db::open(&url).await.unwrap();
    db::record_sabotage(&pool, "1", "x", "{}", "applied", 0, 1)
        .await
        .unwrap();
    pool.close().await;
    let pool = db::open(&url).await.unwrap();
    assert_eq!(db::recent_sabotages(&pool, 10).await.unwrap().len(), 1);
    pool.close().await;
    std::fs::remove_dir_all(&dir).unwrap();
}
