//! The game state that the agent reads from memory and sends to the bot.

use serde::{Deserialize, Serialize};

/// Where the game is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Battle,
    Overworld,
    /// A frame that is not a battle and not the overworld, such as a fade.
    Transition,
    /// The agent cannot read the frame.
    #[default]
    Unknown,
}

/// One party member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartyMember {
    pub id: i32,
    pub hp: i32,
    pub max_hp: i32,
}

/// One enemy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enemy {
    pub hp: i32,
    pub max_hp: i32,
}

/// A snapshot of the game. A field is `None` or empty when the agent cannot
/// read it or when its value is outside its range.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameState {
    pub attached: bool,
    pub build: Option<String>,
    pub mode: Mode,
    /// True when the frame did not change for 1000 ms.
    pub stable: bool,
    pub turn: Option<i32>,
    pub hard_mode: Option<bool>,
    pub party: Vec<PartyMember>,
    pub enemies: Vec<Enemy>,
    pub chips: Vec<i32>,
    pub battles_won: Option<i32>,
    pub wipes: Option<i32>,
    /// The number of shields that the streamer has.
    #[serde(default)]
    pub shields: u32,
    /// True when the streamer armed a shield for the next sabotage.
    #[serde(default)]
    pub shield_armed: bool,
}
