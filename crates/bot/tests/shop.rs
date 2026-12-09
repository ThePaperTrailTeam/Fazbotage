use std::sync::Mutex;

use fazbotage_bot::db;
use fazbotage_bot::economy::config::load_economy;
use fazbotage_bot::economy::decide::Deny;
use fazbotage_bot::economy::wallet::{credit, user};
use fazbotage_bot::link::LinkError;
use fazbotage_bot::shop::{
    EffectSender, Outcome, Overrides, Shop, build_request, now_ms, outcome_text,
};
use fazbotage_protocol::effect::{EffectId, EffectRequest, Key, LockKey, TvStatic};
use fazbotage_protocol::message::ResultStatus;

#[test]
fn build_uses_sample_when_no_overrides() {
    let r = build_request(EffectId::TvStatic, &Overrides::default());
    assert_eq!(r, EffectRequest::sample(EffectId::TvStatic));
}

#[test]
fn build_applies_overrides() {
    let o = Overrides {
        duration_s: Some(12),
        intensity: Some(3),
        ..Overrides::default()
    };
    assert_eq!(
        build_request(EffectId::TvStatic, &o),
        EffectRequest::TvStatic(TvStatic {
            intensity: 3,
            duration_s: 12
        })
    );
    let o = Overrides {
        key: Some(Key::Space),
        ..Overrides::default()
    };
    assert!(matches!(
        build_request(EffectId::LockKey, &o),
        EffectRequest::LockKey(LockKey {
            key: Key::Space,
            ..
        })
    ));
}

#[test]
fn build_ignores_overrides_that_do_not_apply() {
    let o = Overrides {
        strength: Some(3),
        ..Overrides::default()
    };
    assert_eq!(
        build_request(EffectId::Jumpscare, &o),
        EffectRequest::Jumpscare
    );
}

#[test]
fn outcome_text_names_cooldown_seconds() {
    assert!(outcome_text(&Outcome::Denied(Deny::GlobalCooldown(4_200))).contains("5 s"));
}

#[test]
fn outcome_text_names_reason_and_refund() {
    let t = outcome_text(&Outcome::Refunded(
        ResultStatus::InvalidState,
        Some("game window is minimized".into()),
    ));
    assert!(t.contains("game window is minimized"));
    assert!(t.contains("back"));
}

// The purchase flow, with a fake agent.

struct FakeSender {
    reply: Mutex<Result<(ResultStatus, Option<String>), &'static str>>,
    calls: Mutex<u32>,
}

impl FakeSender {
    fn new(reply: Result<(ResultStatus, Option<String>), &'static str>) -> FakeSender {
        FakeSender {
            reply: Mutex::new(reply),
            calls: Mutex::new(0),
        }
    }
}

impl EffectSender for FakeSender {
    fn send_effect(
        &self,
        _req_id: u64,
        _request: EffectRequest,
        _by_user: String,
    ) -> impl std::future::Future<Output = Result<(ResultStatus, Option<String>), LinkError>> + Send
    {
        *self.calls.lock().unwrap() += 1;
        let r = match &*self.reply.lock().unwrap() {
            Ok(v) => Ok(v.clone()),
            Err("timeout") => Err(LinkError::Timeout),
            Err(_) => Err(LinkError::NotConnected),
        };
        async move { r }
    }
}

const ECON: &str = r#"
income_per_minute = 10
loss_bonus = 50
global_cooldown_s = 10
user_cooldown_s = 30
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
cooldown_s = 60
"#;

async fn shop(
    reply: Result<(ResultStatus, Option<String>), &'static str>,
    balance: i64,
) -> Shop<FakeSender> {
    let pool = db::open("sqlite::memory:").await.unwrap();
    credit(&pool, &["u".to_string()], balance, "gift", 0)
        .await
        .unwrap();
    Shop::new(FakeSender::new(reply), pool, load_economy(ECON).unwrap())
}

fn tv() -> EffectRequest {
    EffectRequest::sample(EffectId::TvStatic)
}

#[tokio::test]
async fn applied_spends_and_starts_cooldown() {
    let s = shop(Ok((ResultStatus::Applied, None)), 100).await;
    assert_eq!(s.purchase("u", tv()).await, Outcome::Applied { cost: 25 });
    assert_eq!(user(&s.db, "u").await.unwrap().balance, 75);
    assert!(matches!(
        s.purchase("u", tv()).await,
        Outcome::Denied(Deny::GlobalCooldown(_))
    ));
    assert_eq!(*s.sender.calls.lock().unwrap(), 1);
}

#[tokio::test]
async fn rejected_refunds_and_clears_cooldown() {
    let s = shop(
        Ok((ResultStatus::InvalidState, Some("not now".into()))),
        100,
    )
    .await;
    assert!(matches!(
        s.purchase("u", tv()).await,
        Outcome::Refunded(ResultStatus::InvalidState, _)
    ));
    assert_eq!(user(&s.db, "u").await.unwrap().balance, 100);
    // No cooldown stays, so the user can try again at once.
    assert!(matches!(s.purchase("u", tv()).await, Outcome::Refunded(..)));
    assert_eq!(*s.sender.calls.lock().unwrap(), 2);
}

#[tokio::test]
async fn offline_refunds_without_cooldown() {
    let s = shop(Err("offline"), 100).await;
    assert_eq!(s.purchase("u", tv()).await, Outcome::Offline);
    assert_eq!(user(&s.db, "u").await.unwrap().balance, 100);
    assert_eq!(
        s.purchase("u", tv()).await,
        Outcome::Offline,
        "no cooldown after a failure"
    );
}

#[tokio::test]
async fn timeout_refunds() {
    let s = shop(Err("timeout"), 100).await;
    assert_eq!(s.purchase("u", tv()).await, Outcome::Timeout);
    assert_eq!(user(&s.db, "u").await.unwrap().balance, 100);
}

#[tokio::test]
async fn shielded_keeps_cost() {
    let s = shop(Ok((ResultStatus::Shielded, None)), 100).await;
    assert_eq!(s.purchase("u", tv()).await, Outcome::Shielded { cost: 25 });
    assert_eq!(user(&s.db, "u").await.unwrap().balance, 75);
}

#[tokio::test]
async fn denied_spends_nothing_and_sends_nothing() {
    let s = shop(Ok((ResultStatus::Applied, None)), 10).await;
    assert_eq!(
        s.purchase("u", tv()).await,
        Outcome::Denied(Deny::NotEnough { have: 10, need: 25 })
    );
    assert_eq!(user(&s.db, "u").await.unwrap().balance, 10);
    assert_eq!(*s.sender.calls.lock().unwrap(), 0);
}

#[tokio::test]
async fn admin_override_sets_price() {
    let s = shop(Ok((ResultStatus::Applied, None)), 100).await;
    s.state
        .lock()
        .unwrap()
        .overrides
        .insert(EffectId::TvStatic, 5);
    assert_eq!(s.price(EffectId::TvStatic), Some(5));
    assert_eq!(s.purchase("u", tv()).await, Outcome::Applied { cost: 5 });
}

#[tokio::test]
async fn full_pool_fires_once() {
    use fazbotage_bot::economy::pool::{chip_in, get_pool, open_pool};
    use fazbotage_bot::shop::PoolFire;
    let s = shop(Ok((ResultStatus::Applied, None)), 1000).await;
    let params = serde_json::to_string(&EffectRequest::HardMode).unwrap();
    let id = open_pool(&s.db, "hard_mode", &params, 300, 0)
        .await
        .unwrap();
    chip_in(&s.db, id, "u", 300, 1).await.unwrap();
    assert_eq!(s.fire_pool(id).await, PoolFire::Applied);
    assert_eq!(get_pool(&s.db, id).await.unwrap().unwrap().status, "fired");
    assert_eq!(user(&s.db, "u").await.unwrap().balance, 700);
    assert_eq!(*s.sender.calls.lock().unwrap(), 1);
}

#[tokio::test]
async fn rejected_pool_refunds_all_shares() {
    use fazbotage_bot::economy::pool::{chip_in, get_pool, open_pool};
    use fazbotage_bot::shop::PoolFire;
    let s = shop(
        Ok((ResultStatus::InvalidState, Some("in a battle".into()))),
        1000,
    )
    .await;
    credit(&s.db, &["v".to_string()], 200, "gift", 0)
        .await
        .unwrap();
    let params = serde_json::to_string(&EffectRequest::HardMode).unwrap();
    let id = open_pool(&s.db, "hard_mode", &params, 300, 0)
        .await
        .unwrap();
    chip_in(&s.db, id, "u", 150, 1).await.unwrap();
    chip_in(&s.db, id, "v", 150, 2).await.unwrap();
    assert!(matches!(s.fire_pool(id).await, PoolFire::Refunded(_)));
    assert_eq!(user(&s.db, "u").await.unwrap().balance, 1000);
    assert_eq!(user(&s.db, "v").await.unwrap().balance, 200);
    assert_eq!(get_pool(&s.db, id).await.unwrap().unwrap().status, "failed");
}

#[tokio::test]
async fn pool_fire_during_cooldown_refunds() {
    use fazbotage_bot::economy::pool::{chip_in, open_pool};
    use fazbotage_bot::shop::PoolFire;
    let s = shop(Ok((ResultStatus::Applied, None)), 1000).await;
    assert!(matches!(
        s.purchase("u", tv()).await,
        Outcome::Applied { .. }
    ));
    let params = serde_json::to_string(&EffectRequest::HardMode).unwrap();
    let id = open_pool(&s.db, "hard_mode", &params, 300, 0)
        .await
        .unwrap();
    chip_in(&s.db, id, "u", 300, 1).await.unwrap();
    assert!(matches!(s.fire_pool(id).await, PoolFire::Refunded(_)));
    assert_eq!(user(&s.db, "u").await.unwrap().balance, 975);
    assert_eq!(
        *s.sender.calls.lock().unwrap(),
        1,
        "the pool did not reach the agent"
    );
}

#[tokio::test]
async fn wipe_starts_mercy_and_pays_bonus() {
    let s = shop(Ok((ResultStatus::Applied, None)), 0).await;
    s.on_wipe(&["a".to_string(), "b".to_string()], now_ms())
        .await
        .unwrap();
    assert_eq!(user(&s.db, "a").await.unwrap().balance, 50);
    assert_eq!(user(&s.db, "b").await.unwrap().balance, 50);
    let mercy_until = s.state.lock().unwrap().cooldowns.mercy_until;
    assert!(mercy_until >= now_ms() + 29_000);
}
