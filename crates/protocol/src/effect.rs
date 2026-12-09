//! The effect allowlist, the parameter types and the parameter bounds.
//!
//! The agent accepts only the effects in `EffectId`. Each parameter has a
//! bound in `BOUNDS`. The bot and the agent use the same table.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The identifier of each effect on the allowlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectId {
    ReverseArrows,
    LockKey,
    InputDelay,
    TvStatic,
    ScreenShake,
    LowBattery,
    Jumpscare,
    HealEnemy,
    OneHp,
    SwapParty,
    UnequipChip,
    RandomizeParty,
    ForceEncounter,
    HardMode,
}

impl EffectId {
    /// Returns each effect on the allowlist.
    pub fn all() -> &'static [EffectId] {
        use EffectId::*;
        &[
            ReverseArrows,
            LockKey,
            InputDelay,
            TvStatic,
            ScreenShake,
            LowBattery,
            Jumpscare,
            HealEnemy,
            OneHp,
            SwapParty,
            UnequipChip,
            RandomizeParty,
            ForceEncounter,
            HardMode,
        ]
    }

    /// Returns the wire name of the effect.
    pub fn as_str(self) -> &'static str {
        match self {
            EffectId::ReverseArrows => "reverse_arrows",
            EffectId::LockKey => "lock_key",
            EffectId::InputDelay => "input_delay",
            EffectId::TvStatic => "tv_static",
            EffectId::ScreenShake => "screen_shake",
            EffectId::LowBattery => "low_battery",
            EffectId::Jumpscare => "jumpscare",
            EffectId::HealEnemy => "heal_enemy",
            EffectId::OneHp => "one_hp",
            EffectId::SwapParty => "swap_party",
            EffectId::UnequipChip => "unequip_chip",
            EffectId::RandomizeParty => "randomize_party",
            EffectId::ForceEncounter => "force_encounter",
            EffectId::HardMode => "hard_mode",
        }
    }

    /// Returns a short name for people.
    pub fn label(self) -> &'static str {
        match self {
            EffectId::ReverseArrows => "Reverse arrows",
            EffectId::LockKey => "Lock a key",
            EffectId::InputDelay => "Input delay",
            EffectId::TvStatic => "TV static",
            EffectId::ScreenShake => "Screen shake",
            EffectId::LowBattery => "Low battery",
            EffectId::Jumpscare => "Jumpscare",
            EffectId::HealEnemy => "Heal the enemy",
            EffectId::OneHp => "Party member to 1 HP",
            EffectId::SwapParty => "Swap two party members",
            EffectId::UnequipChip => "Unequip a chip",
            EffectId::RandomizeParty => "Randomize the party",
            EffectId::ForceEncounter => "Force an encounter",
            EffectId::HardMode => "Hard mode",
        }
    }
}

impl EffectId {
    /// True for the effects that read or write game memory.
    pub fn is_state_effect(self) -> bool {
        matches!(
            self,
            EffectId::HealEnemy
                | EffectId::OneHp
                | EffectId::SwapParty
                | EffectId::UnequipChip
                | EffectId::RandomizeParty
                | EffectId::ForceEncounter
                | EffectId::HardMode
        )
    }
}

impl fmt::Display for EffectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The error for an effect name that is not on the allowlist.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown effect: {0}")]
pub struct UnknownEffect(pub String);

impl FromStr for EffectId {
    type Err = UnknownEffect;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        EffectId::all()
            .iter()
            .copied()
            .find(|id| id.as_str() == s)
            .ok_or_else(|| UnknownEffect(s.to_string()))
    }
}

/// The keys that `lock_key` can lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    W,
    A,
    S,
    D,
    Enter,
    Space,
}

impl Key {
    /// Returns each key that `lock_key` can lock.
    pub fn all() -> &'static [Key] {
        use Key::*;
        &[Up, Down, Left, Right, W, A, S, D, Enter, Space]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReverseArrows {
    pub duration_s: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockKey {
    pub key: Key,
    pub duration_s: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputDelay {
    pub delay_ms: u32,
    pub duration_s: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TvStatic {
    pub intensity: u32,
    pub duration_s: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenShake {
    pub strength: u32,
    pub duration_s: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LowBattery {
    pub duration_s: u32,
}

/// One slot: a party slot in a battle, an enemy slot, or a chip slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub slot: u32,
}

/// Two slots of the party, from 0 to 7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwapParty {
    pub a: u32,
    pub b: u32,
}

/// One effect with its parameters, as it goes on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "effect",
    content = "params",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum EffectRequest {
    ReverseArrows(ReverseArrows),
    LockKey(LockKey),
    InputDelay(InputDelay),
    TvStatic(TvStatic),
    ScreenShake(ScreenShake),
    LowBattery(LowBattery),
    Jumpscare,
    HealEnemy(Slot),
    OneHp(Slot),
    SwapParty(SwapParty),
    UnequipChip(Slot),
    RandomizeParty,
    ForceEncounter,
    HardMode,
}

/// The error for a parameter outside its bound.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParamError {
    #[error("{field} must be from {min} to {max}, got {got}")]
    OutOfRange {
        field: &'static str,
        min: u32,
        max: u32,
        got: u32,
    },
    #[error("the two slots must be different")]
    SameSlot,
}

/// One parameter bound: the effect, the field, the minimum and the maximum.
pub struct Bound {
    pub effect: EffectId,
    pub field: &'static str,
    pub min: u32,
    pub max: u32,
}

const fn b(effect: EffectId, field: &'static str, min: u32, max: u32) -> Bound {
    Bound {
        effect,
        field,
        min,
        max,
    }
}

/// The bounds of all parameters. This table is the only place for them.
pub const BOUNDS: &[Bound] = &[
    b(EffectId::ReverseArrows, "duration_s", 5, 60),
    b(EffectId::LockKey, "duration_s", 5, 30),
    b(EffectId::InputDelay, "delay_ms", 100, 800),
    b(EffectId::InputDelay, "duration_s", 5, 30),
    b(EffectId::TvStatic, "intensity", 1, 3),
    b(EffectId::TvStatic, "duration_s", 3, 20),
    b(EffectId::ScreenShake, "strength", 1, 3),
    b(EffectId::ScreenShake, "duration_s", 2, 10),
    b(EffectId::LowBattery, "duration_s", 5, 30),
    b(EffectId::HealEnemy, "slot", 0, 3),
    b(EffectId::OneHp, "slot", 0, 3),
    b(EffectId::SwapParty, "a", 0, 7),
    b(EffectId::SwapParty, "b", 0, 7),
    b(EffectId::UnequipChip, "slot", 0, 3),
];

/// The fixed length of a jumpscare.
pub const JUMPSCARE_MS: u64 = 1200;

/// Returns the bound of one parameter, if the parameter exists.
pub fn bound(effect: EffectId, field: &str) -> Option<&'static Bound> {
    BOUNDS
        .iter()
        .find(|b| b.effect == effect && b.field == field)
}

impl EffectRequest {
    /// Returns the identifier of the effect.
    pub fn id(&self) -> EffectId {
        match self {
            EffectRequest::ReverseArrows(_) => EffectId::ReverseArrows,
            EffectRequest::LockKey(_) => EffectId::LockKey,
            EffectRequest::InputDelay(_) => EffectId::InputDelay,
            EffectRequest::TvStatic(_) => EffectId::TvStatic,
            EffectRequest::ScreenShake(_) => EffectId::ScreenShake,
            EffectRequest::LowBattery(_) => EffectId::LowBattery,
            EffectRequest::Jumpscare => EffectId::Jumpscare,
            EffectRequest::HealEnemy(_) => EffectId::HealEnemy,
            EffectRequest::OneHp(_) => EffectId::OneHp,
            EffectRequest::SwapParty(_) => EffectId::SwapParty,
            EffectRequest::UnequipChip(_) => EffectId::UnequipChip,
            EffectRequest::RandomizeParty => EffectId::RandomizeParty,
            EffectRequest::ForceEncounter => EffectId::ForceEncounter,
            EffectRequest::HardMode => EffectId::HardMode,
        }
    }

    /// Returns each numeric parameter with its field name.
    pub fn numeric_params(&self) -> Vec<(&'static str, u32)> {
        match *self {
            EffectRequest::ReverseArrows(p) => vec![("duration_s", p.duration_s)],
            EffectRequest::LockKey(p) => vec![("duration_s", p.duration_s)],
            EffectRequest::InputDelay(p) => {
                vec![("delay_ms", p.delay_ms), ("duration_s", p.duration_s)]
            }
            EffectRequest::TvStatic(p) => {
                vec![("intensity", p.intensity), ("duration_s", p.duration_s)]
            }
            EffectRequest::ScreenShake(p) => {
                vec![("strength", p.strength), ("duration_s", p.duration_s)]
            }
            EffectRequest::LowBattery(p) => vec![("duration_s", p.duration_s)],
            EffectRequest::HealEnemy(p)
            | EffectRequest::OneHp(p)
            | EffectRequest::UnequipChip(p) => {
                vec![("slot", p.slot)]
            }
            EffectRequest::SwapParty(p) => vec![("a", p.a), ("b", p.b)],
            EffectRequest::Jumpscare
            | EffectRequest::RandomizeParty
            | EffectRequest::ForceEncounter
            | EffectRequest::HardMode => vec![],
        }
    }

    /// Sets one numeric parameter. Returns false if the effect has no
    /// parameter with that name. It does not check the bound.
    pub fn set_param(&mut self, field: &str, value: u32) -> bool {
        let slot = match (self, field) {
            (EffectRequest::ReverseArrows(p), "duration_s") => &mut p.duration_s,
            (EffectRequest::LockKey(p), "duration_s") => &mut p.duration_s,
            (EffectRequest::InputDelay(p), "duration_s") => &mut p.duration_s,
            (EffectRequest::InputDelay(p), "delay_ms") => &mut p.delay_ms,
            (EffectRequest::TvStatic(p), "duration_s") => &mut p.duration_s,
            (EffectRequest::TvStatic(p), "intensity") => &mut p.intensity,
            (EffectRequest::ScreenShake(p), "duration_s") => &mut p.duration_s,
            (EffectRequest::ScreenShake(p), "strength") => &mut p.strength,
            (EffectRequest::LowBattery(p), "duration_s") => &mut p.duration_s,
            (
                EffectRequest::HealEnemy(p)
                | EffectRequest::OneHp(p)
                | EffectRequest::UnequipChip(p),
                "slot",
            ) => &mut p.slot,
            (EffectRequest::SwapParty(p), "a") => &mut p.a,
            (EffectRequest::SwapParty(p), "b") => &mut p.b,
            _ => return false,
        };
        *slot = value;
        true
    }

    /// Checks each parameter against its bound in `BOUNDS`.
    pub fn validate(&self) -> Result<(), ParamError> {
        let id = self.id();
        for (field, got) in self.numeric_params() {
            let bd = bound(id, field).expect("each numeric parameter has a bound");
            if got < bd.min || got > bd.max {
                return Err(ParamError::OutOfRange {
                    field: bd.field,
                    min: bd.min,
                    max: bd.max,
                    got,
                });
            }
        }
        if let EffectRequest::SwapParty(p) = self
            && p.a == p.b
        {
            return Err(ParamError::SameSlot);
        }
        Ok(())
    }

    /// Returns how long the effect stays active. State effects are instant.
    pub fn duration(&self) -> Duration {
        match self {
            EffectRequest::Jumpscare => Duration::from_millis(JUMPSCARE_MS),
            _ => {
                let secs = self
                    .numeric_params()
                    .into_iter()
                    .find(|(f, _)| *f == "duration_s")
                    .map(|(_, v)| v)
                    .unwrap_or(0);
                Duration::from_secs(u64::from(secs))
            }
        }
    }

    /// Returns a valid request with short values, for tests and the test mode.
    pub fn sample(id: EffectId) -> EffectRequest {
        match id {
            EffectId::ReverseArrows => {
                EffectRequest::ReverseArrows(ReverseArrows { duration_s: 10 })
            }
            EffectId::LockKey => EffectRequest::LockKey(LockKey {
                key: Key::Right,
                duration_s: 8,
            }),
            EffectId::InputDelay => EffectRequest::InputDelay(InputDelay {
                delay_ms: 400,
                duration_s: 8,
            }),
            EffectId::TvStatic => EffectRequest::TvStatic(TvStatic {
                intensity: 2,
                duration_s: 5,
            }),
            EffectId::ScreenShake => EffectRequest::ScreenShake(ScreenShake {
                strength: 2,
                duration_s: 3,
            }),
            EffectId::LowBattery => EffectRequest::LowBattery(LowBattery { duration_s: 8 }),
            EffectId::Jumpscare => EffectRequest::Jumpscare,
            EffectId::HealEnemy => EffectRequest::HealEnemy(Slot { slot: 0 }),
            EffectId::OneHp => EffectRequest::OneHp(Slot { slot: 0 }),
            EffectId::SwapParty => EffectRequest::SwapParty(SwapParty { a: 0, b: 1 }),
            EffectId::UnequipChip => EffectRequest::UnequipChip(Slot { slot: 0 }),
            EffectId::RandomizeParty => EffectRequest::RandomizeParty,
            EffectId::ForceEncounter => EffectRequest::ForceEncounter,
            EffectId::HardMode => EffectRequest::HardMode,
        }
    }
}
