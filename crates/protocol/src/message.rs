//! The messages on the WebSocket between the bot and the agent.

use serde::{Deserialize, Serialize};

use crate::effect::EffectRequest;
use crate::state::GameState;

/// The protocol version. The agent sends it in `Auth`.
pub const PROTOCOL_VERSION: u32 = 1;

/// The result of one effect request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultStatus {
    Applied,
    Rejected,
    InvalidState,
    Shielded,
    Killswitch,
    Expired,
}

impl ResultStatus {
    /// Returns the wire name of the status.
    pub fn as_str(self) -> &'static str {
        match self {
            ResultStatus::Applied => "applied",
            ResultStatus::Rejected => "rejected",
            ResultStatus::InvalidState => "invalid_state",
            ResultStatus::Shielded => "shielded",
            ResultStatus::Killswitch => "killswitch",
            ResultStatus::Expired => "expired",
        }
    }
}

/// A game or agent event that the agent reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    BattleWon,
    Wipe,
    ShieldUsed,
    ShieldEarned,
    KillswitchOn,
    KillswitchOff,
}

/// A message from the bot to the agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BotMsg {
    Challenge {
        nonce: String,
    },
    EffectRequest {
        req_id: u64,
        request: EffectRequest,
        by_user: String,
        /// Unix time in milliseconds.
        expires_at: u64,
    },
    Ping,
}

/// A message from the agent to the bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentMsg {
    Auth {
        hmac: String,
        protocol_version: u32,
    },
    EffectResult {
        req_id: u64,
        status: ResultStatus,
        reason: Option<String>,
    },
    EffectEnded {
        req_id: u64,
    },
    Event {
        kind: EventKind,
    },
    /// A snapshot of the game, about one time each second.
    State {
        state: GameState,
    },
    Pong,
}
