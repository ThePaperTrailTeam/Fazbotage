use fazbotage_bot::economy::config::{Category, Tier, load_economy};
use fazbotage_protocol::effect::EffectId;

fn base(effects: &str) -> String {
    format!(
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
{effects}
"#
    )
}

#[test]
fn loads_effect_with_tier_price() {
    let cfg = load_economy(&base(
        "[effects.tv_static]\ntier = \"cheap\"\ncategory = \"overlay\"\ncooldown_s = 30\n",
    ))
    .unwrap();
    assert_eq!(cfg.cost(EffectId::TvStatic), Some(25));
    assert_eq!(cfg.effects[&EffectId::TvStatic].tier, Tier::Cheap);
    assert_eq!(cfg.mercy_categories, vec![Category::Hp]);
}

#[test]
fn cost_override_wins() {
    let cfg = load_economy(&base(
        "[effects.tv_static]\ntier = \"cheap\"\ncategory = \"overlay\"\ncooldown_s = 30\ncost = 33\n",
    ))
    .unwrap();
    assert_eq!(cfg.cost(EffectId::TvStatic), Some(33));
}

#[test]
fn effect_not_listed_is_not_for_sale() {
    let cfg = load_economy(&base("")).unwrap();
    assert_eq!(cfg.cost(EffectId::Jumpscare), None);
}

#[test]
fn economy_rejects_unknown_effect() {
    assert!(
        load_economy(&base(
            "[effects.rm_rf]\ntier = \"cheap\"\ncategory = \"input\"\ncooldown_s = 1\n"
        ))
        .is_err()
    );
}

#[test]
fn economy_rejects_zero_tier_price() {
    assert!(load_economy(&base("").replace("cheap = 25", "cheap = 0")).is_err());
}

#[test]
fn shipped_economy_toml_loads() {
    // This test asks only if the shipped file parses. It reads no values.
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/economy.toml"
    ))
    .unwrap();
    load_economy(&text).unwrap();
}
