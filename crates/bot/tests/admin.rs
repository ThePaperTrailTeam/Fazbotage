use fazbotage_bot::admin::{AdminError, give, set_banned};
use fazbotage_bot::db;
use fazbotage_bot::economy::config::load_economy;
use fazbotage_bot::economy::decide::Deny;
use fazbotage_bot::economy::pool::{PoolError, chip_in, open_pool, shares};
use fazbotage_bot::economy::wallet::{credit, user};
use fazbotage_bot::link::LinkError;
use fazbotage_bot::shop::{EffectSender, Outcome, Shop};
use fazbotage_protocol::effect::{EffectId, EffectRequest};
use fazbotage_protocol::message::ResultStatus;

struct Ok200;

impl EffectSender for Ok200 {
    async fn send_effect(
        &self,
        _: u64,
        _: EffectRequest,
        _: String,
    ) -> Result<(ResultStatus, Option<String>), LinkError> {
        Ok((ResultStatus::Applied, None))
    }
}

const ECON: &str = r#"
income_per_minute = 10
loss_bonus = 50
global_cooldown_s = 0
user_cooldown_s = 0
mercy_after_wipe_s = 30
mercy_categories = ["hp"]
pool_timeout_s = 120
shield_max = 3
[tiers]
cheap = 25
medium = 75
expensive = 200
ultimate = 1000
[effects.tv_static]
tier = "cheap"
category = "overlay"
cooldown_s = 0
[effects.hard_mode]
tier = "ultimate"
category = "world"
cooldown_s = 0
"#;

async fn shop_at(url: &str) -> Shop<Ok200> {
    let pool = db::open(url).await.unwrap();
    let s = Shop::new(Ok200, pool, load_economy(ECON).unwrap());
    s.load_admin_state().await.unwrap();
    s
}

#[tokio::test]
async fn paused_shop_denies_purchase() {
    let s = shop_at("sqlite::memory:").await;
    credit(&s.db, &["u".into()], 100, "g", 0).await.unwrap();
    s.set_paused(true).await.unwrap();
    assert_eq!(
        s.purchase("u", EffectRequest::sample(EffectId::TvStatic))
            .await,
        Outcome::Denied(Deny::Paused)
    );
    s.set_paused(false).await.unwrap();
    assert!(matches!(
        s.purchase("u", EffectRequest::sample(EffectId::TvStatic))
            .await,
        Outcome::Applied { .. }
    ));
}

#[tokio::test]
async fn paused_shop_denies_chip_in() {
    let s = shop_at("sqlite::memory:").await;
    credit(&s.db, &["u".into()], 100, "g", 0).await.unwrap();
    let id = open_pool(&s.db, "hard_mode", "{}", 1000, 0).await.unwrap();
    s.set_paused(true).await.unwrap();
    assert!(matches!(
        s.chip_in(id, "u", 25, 1).await,
        Err(PoolError::Paused)
    ));
}

#[tokio::test]
async fn banned_user_cannot_chip_in_but_share_stays() {
    let s = shop_at("sqlite::memory:").await;
    credit(&s.db, &["u".into()], 100, "g", 0).await.unwrap();
    let id = open_pool(&s.db, "hard_mode", "{}", 1000, 0).await.unwrap();
    s.chip_in(id, "u", 25, 1).await.unwrap();
    set_banned(&s.db, "u", true).await.unwrap();
    assert!(matches!(
        chip_in(&s.db, id, "u", 25, 2).await,
        Err(PoolError::Banned)
    ));
    assert_eq!(
        shares(&s.db, id).await.unwrap(),
        vec![("u".to_string(), 25)]
    );
}

#[tokio::test]
async fn banned_user_cannot_buy() {
    let s = shop_at("sqlite::memory:").await;
    credit(&s.db, &["u".into()], 100, "g", 0).await.unwrap();
    set_banned(&s.db, "u", true).await.unwrap();
    assert_eq!(
        s.purchase("u", EffectRequest::sample(EffectId::TvStatic))
            .await,
        Outcome::Denied(Deny::Banned)
    );
    set_banned(&s.db, "u", false).await.unwrap();
    assert!(matches!(
        s.purchase("u", EffectRequest::sample(EffectId::TvStatic))
            .await,
        Outcome::Applied { .. }
    ));
}

#[tokio::test]
async fn cost_override_applies_now() {
    let s = shop_at("sqlite::memory:").await;
    credit(&s.db, &["u".into()], 100, "g", 0).await.unwrap();
    s.set_cost(EffectId::TvStatic, Some(7)).await.unwrap();
    assert_eq!(
        s.purchase("u", EffectRequest::sample(EffectId::TvStatic))
            .await,
        Outcome::Applied { cost: 7 }
    );
    s.set_cost(EffectId::TvStatic, None).await.unwrap();
    assert_eq!(s.price(EffectId::TvStatic), Some(25));
}

#[tokio::test]
async fn cost_override_out_of_range_fails() {
    let s = shop_at("sqlite::memory:").await;
    assert!(matches!(
        s.set_cost(EffectId::TvStatic, Some(0)).await,
        Err(AdminError::BadCost)
    ));
    assert!(matches!(
        s.set_cost(EffectId::TvStatic, Some(100_001)).await,
        Err(AdminError::BadCost)
    ));
    assert!(matches!(
        s.set_cost(EffectId::Jumpscare, Some(5)).await,
        Err(AdminError::NotForSale)
    ));
}

#[tokio::test]
async fn overrides_and_pause_reload_after_restart() {
    let dir = std::env::temp_dir().join(format!("fzb-admin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("a.db").display());
    let s = shop_at(&url).await;
    s.set_cost(EffectId::TvStatic, Some(9)).await.unwrap();
    s.set_paused(true).await.unwrap();
    s.db.close().await;
    let s = shop_at(&url).await;
    assert_eq!(s.price(EffectId::TvStatic), Some(9));
    assert!(s.paused());
    s.db.close().await;
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn give_negative_stops_at_zero() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    assert_eq!(give(&pool, "u", 30, "admin", 1).await.unwrap(), 30);
    assert_eq!(give(&pool, "u", -50, "admin", 2).await.unwrap(), 0);
    assert_eq!(user(&pool, "u").await.unwrap().balance, 0);
}
