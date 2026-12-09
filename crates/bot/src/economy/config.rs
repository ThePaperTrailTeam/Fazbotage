//! The economy file, `config/economy.toml`.

use std::collections::HashMap;

use fazbotage_protocol::effect::EffectId;
use serde::Deserialize;

/// The price tier of an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Cheap,
    Medium,
    Expensive,
    /// An ULTIMATE effect needs a pool of several users.
    Ultimate,
}

impl Tier {
    pub fn label(self) -> &'static str {
        match self {
            Tier::Cheap => "cheap",
            Tier::Medium => "medium",
            Tier::Expensive => "expensive",
            Tier::Ultimate => "ULTIMATE",
        }
    }
}

/// The group of an effect, for mercy rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Input,
    Overlay,
    Hp,
    Party,
    World,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tiers {
    pub cheap: i64,
    pub medium: i64,
    pub expensive: i64,
    pub ultimate: i64,
}

/// The economy of one effect.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectEconomy {
    pub tier: Tier,
    pub category: Category,
    pub cooldown_s: u64,
    /// Overrides the tier price.
    #[serde(default)]
    pub cost: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    income_per_minute: i64,
    loss_bonus: i64,
    global_cooldown_s: u64,
    user_cooldown_s: u64,
    mercy_after_wipe_s: u64,
    mercy_categories: Vec<Category>,
    pool_timeout_s: u64,
    shield_max: u32,
    tiers: Tiers,
    #[serde(default)]
    effects: HashMap<String, EffectEconomy>,
}

/// The checked economy.
#[derive(Debug, Clone, PartialEq)]
pub struct EconomyConfig {
    pub income_per_minute: i64,
    pub loss_bonus: i64,
    pub global_cooldown_s: u64,
    pub user_cooldown_s: u64,
    pub mercy_after_wipe_s: u64,
    pub mercy_categories: Vec<Category>,
    pub pool_timeout_s: u64,
    pub shield_max: u32,
    pub tiers: Tiers,
    /// The effects for sale. An effect that is not here is not for sale.
    pub effects: HashMap<EffectId, EffectEconomy>,
}

/// The error for an economy file that the bot cannot use.
#[derive(Debug, thiserror::Error)]
pub enum EconomyError {
    #[error("the economy file is not valid TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("{0}")]
    Invalid(String),
}

impl EconomyConfig {
    /// Returns the base price of an effect: the override, else the tier.
    pub fn cost(&self, id: EffectId) -> Option<i64> {
        let e = self.effects.get(&id)?;
        Some(e.cost.unwrap_or(match e.tier {
            Tier::Cheap => self.tiers.cheap,
            Tier::Medium => self.tiers.medium,
            Tier::Expensive => self.tiers.expensive,
            Tier::Ultimate => self.tiers.ultimate,
        }))
    }
}

/// Parses and checks the economy text.
pub fn load_economy(text: &str) -> Result<EconomyConfig, EconomyError> {
    let raw: Raw = toml::from_str(text)?;
    let bad = |s: String| EconomyError::Invalid(s);
    if raw.income_per_minute < 0 || raw.loss_bonus < 0 {
        return Err(bad(
            "income_per_minute and loss_bonus must be 0 or more".into()
        ));
    }
    let t = raw.tiers;
    if [t.cheap, t.medium, t.expensive, t.ultimate]
        .iter()
        .any(|&c| c < 1)
    {
        return Err(bad("each tier price must be 1 or more".into()));
    }
    let mut effects = HashMap::new();
    for (name, e) in raw.effects {
        let id: EffectId = name
            .parse()
            .map_err(|_| bad(format!("unknown effect {name:?} in [effects]")))?;
        if let Some(c) = e.cost
            && c < 1
        {
            return Err(bad(format!("the cost of {name} must be 1 or more")));
        }
        effects.insert(id, e);
    }
    Ok(EconomyConfig {
        income_per_minute: raw.income_per_minute,
        loss_bonus: raw.loss_bonus,
        global_cooldown_s: raw.global_cooldown_s,
        user_cooldown_s: raw.user_cooldown_s,
        mercy_after_wipe_s: raw.mercy_after_wipe_s,
        mercy_categories: raw.mercy_categories,
        pool_timeout_s: raw.pool_timeout_s,
        shield_max: raw.shield_max,
        tiers: raw.tiers,
        effects,
    })
}
