use fazbotage_bot::economy::config::{EconomyConfig, load_economy};
use fazbotage_bot::economy::decide::{Cooldowns, Deny, decide, start_cooldowns, start_mercy};
use fazbotage_bot::economy::wallet::UserRow;
use fazbotage_protocol::effect::EffectId;

fn cfg() -> EconomyConfig {
    load_economy(
        r#"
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
[effects.heal_enemy]
tier = "expensive"
category = "hp"
cooldown_s = 120
[effects.hard_mode]
tier = "ultimate"
category = "world"
cooldown_s = 600
[effects.jumpscare]
tier = "medium"
category = "overlay"
cooldown_s = 5
cost = 90
"#,
    )
    .unwrap()
}

fn rich(id: &str) -> UserRow {
    UserRow {
        user_id: id.into(),
        balance: 10_000,
        ..UserRow::default()
    }
}

const NOW: u64 = 1_000_000;

#[test]
fn cost_comes_from_tier() {
    assert_eq!(
        decide(
            &cfg(),
            &Cooldowns::default(),
            &rich("u"),
            EffectId::TvStatic,
            NOW,
            false,
            None
        ),
        Ok(25)
    );
}

#[test]
fn cost_override_in_economy_wins() {
    assert_eq!(
        decide(
            &cfg(),
            &Cooldowns::default(),
            &rich("u"),
            EffectId::Jumpscare,
            NOW,
            false,
            None
        ),
        Ok(90)
    );
}

#[test]
fn admin_cost_override_wins() {
    assert_eq!(
        decide(
            &cfg(),
            &Cooldowns::default(),
            &rich("u"),
            EffectId::TvStatic,
            NOW,
            false,
            Some(5)
        ),
        Ok(5)
    );
}

#[test]
fn paused_comes_first() {
    let user = UserRow {
        banned: 1,
        ..rich("u")
    };
    assert_eq!(
        decide(
            &cfg(),
            &Cooldowns::default(),
            &user,
            EffectId::TvStatic,
            NOW,
            true,
            None
        ),
        Err(Deny::Paused)
    );
}

#[test]
fn banned_user_is_denied() {
    let user = UserRow {
        banned: 1,
        ..rich("u")
    };
    assert_eq!(
        decide(
            &cfg(),
            &Cooldowns::default(),
            &user,
            EffectId::TvStatic,
            NOW,
            false,
            None
        ),
        Err(Deny::Banned)
    );
}

#[test]
fn unlisted_effect_is_not_for_sale() {
    let r = decide(
        &cfg(),
        &Cooldowns::default(),
        &rich("u"),
        EffectId::LowBattery,
        NOW,
        false,
        None,
    );
    assert_eq!(r, Err(Deny::NotForSale));
}

#[test]
fn ultimate_needs_pool() {
    let r = decide(
        &cfg(),
        &Cooldowns::default(),
        &rich("u"),
        EffectId::HardMode,
        NOW,
        false,
        None,
    );
    assert_eq!(r, Err(Deny::NeedsPool));
}

#[test]
fn mercy_blocks_hp_only() {
    let c = cfg();
    let mut cd = Cooldowns::default();
    start_mercy(&mut cd, &c, NOW);
    assert_eq!(
        decide(
            &c,
            &cd,
            &rich("u"),
            EffectId::HealEnemy,
            NOW + 1000,
            false,
            None
        ),
        Err(Deny::Mercy(29_000))
    );
    assert_eq!(
        decide(
            &c,
            &cd,
            &rich("u"),
            EffectId::TvStatic,
            NOW + 1000,
            false,
            None
        ),
        Ok(25)
    );
    assert_eq!(
        decide(
            &c,
            &cd,
            &rich("u"),
            EffectId::HealEnemy,
            NOW + 30_000,
            false,
            None
        ),
        Ok(200)
    );
}

#[test]
fn global_cooldown_blocks_everyone() {
    let c = cfg();
    let mut cd = Cooldowns::default();
    start_cooldowns(&mut cd, &c, "a", EffectId::TvStatic, NOW);
    let r = decide(
        &c,
        &cd,
        &rich("b"),
        EffectId::Jumpscare,
        NOW + 4000,
        false,
        None,
    );
    assert_eq!(r, Err(Deny::GlobalCooldown(6000)));
}

#[test]
fn effect_cooldown_blocks() {
    let c = cfg();
    let mut cd = Cooldowns::default();
    start_cooldowns(&mut cd, &c, "a", EffectId::TvStatic, NOW);
    let r = decide(
        &c,
        &cd,
        &rich("b"),
        EffectId::TvStatic,
        NOW + 20_000,
        false,
        None,
    );
    assert_eq!(r, Err(Deny::EffectCooldown(40_000)));
}

#[test]
fn user_cooldown_blocks_only_that_user() {
    let c = cfg();
    let mut cd = Cooldowns::default();
    start_cooldowns(&mut cd, &c, "a", EffectId::Jumpscare, NOW);
    let later = NOW + 20_000;
    assert_eq!(
        decide(&c, &cd, &rich("a"), EffectId::TvStatic, later, false, None),
        Err(Deny::UserCooldown(10_000))
    );
    assert_eq!(
        decide(&c, &cd, &rich("b"), EffectId::TvStatic, later, false, None),
        Ok(25)
    );
}

#[test]
fn not_enough_tokens() {
    let user = UserRow {
        balance: 10,
        ..rich("u")
    };
    let r = decide(
        &cfg(),
        &Cooldowns::default(),
        &user,
        EffectId::TvStatic,
        NOW,
        false,
        None,
    );
    assert_eq!(r, Err(Deny::NotEnough { have: 10, need: 25 }));
}
