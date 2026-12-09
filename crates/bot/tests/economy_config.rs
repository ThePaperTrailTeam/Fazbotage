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

const STATIC_WITH: &str =
    "[effects.tv_static]\ntier = \"cheap\"\ncategory = \"overlay\"\ncooldown_s = 30\n";

#[test]
fn narrower_bound_is_used() {
    use fazbotage_bot::economy::config::effective_bounds;
    let cfg = load_economy(&base(&format!(
        "{STATIC_WITH}bounds = {{ duration_s = [4, 8] }}\n"
    )))
    .unwrap();
    assert_eq!(
        effective_bounds(&cfg, EffectId::TvStatic, "duration_s"),
        Some((4, 8))
    );
    assert_eq!(
        effective_bounds(&cfg, EffectId::TvStatic, "intensity"),
        Some((1, 3))
    );
}

#[test]
fn wider_bound_is_rejected() {
    assert!(
        load_economy(&base(&format!(
            "{STATIC_WITH}bounds = {{ duration_s = [1, 8] }}\n"
        )))
        .is_err()
    );
    assert!(
        load_economy(&base(&format!(
            "{STATIC_WITH}bounds = {{ duration_s = [4, 99] }}\n"
        )))
        .is_err()
    );
}

#[test]
fn bound_on_unknown_parameter_is_rejected() {
    assert!(
        load_economy(&base(&format!(
            "{STATIC_WITH}bounds = {{ strength = [1, 2] }}\n"
        )))
        .is_err()
    );
}

#[test]
fn default_outside_bound_is_rejected() {
    let t = format!(
        "{STATIC_WITH}bounds = {{ duration_s = [4, 8] }}\ndefaults = {{ duration_s = 9 }}\n"
    );
    assert!(load_economy(&base(&t)).is_err());
}

#[test]
fn defaults_apply_and_values_clamp() {
    use fazbotage_bot::economy::config::apply_defaults_and_clamp;
    use fazbotage_protocol::effect::{EffectRequest, TvStatic};
    let t = format!(
        "{STATIC_WITH}bounds = {{ duration_s = [4, 8] }}\ndefaults = {{ duration_s = 6, intensity = 3 }}\n"
    );
    let cfg = load_economy(&base(&t)).unwrap();
    let mut r = EffectRequest::sample(EffectId::TvStatic);
    apply_defaults_and_clamp(&cfg, &mut r, &[]);
    assert_eq!(
        r,
        EffectRequest::TvStatic(TvStatic {
            intensity: 3,
            duration_s: 6
        })
    );
    // A user value wins over the default, but the bound clamps it.
    let mut r = EffectRequest::TvStatic(TvStatic {
        intensity: 1,
        duration_s: 20,
    });
    apply_defaults_and_clamp(&cfg, &mut r, &["duration_s", "intensity"]);
    assert_eq!(
        r,
        EffectRequest::TvStatic(TvStatic {
            intensity: 1,
            duration_s: 8
        })
    );
}
