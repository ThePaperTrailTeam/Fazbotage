//! The bot configuration file, `config/bot.toml`.

use std::net::SocketAddr;

use fazbotage_protocol::auth::Secret;
use serde::Deserialize;

/// The error for a configuration that the bot cannot use.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("the configuration is not valid TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("{0}")]
    Secret(#[from] fazbotage_protocol::auth::AuthError),
    #[error("link_addr must be a loopback address such as 127.0.0.1:7878, got {0}")]
    NotLoopback(SocketAddr),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    discord_token: String,
    guild_id: u64,
    feed_channel_id: u64,
    secret: String,
    #[serde(default = "default_link_addr")]
    link_addr: SocketAddr,
    #[serde(default = "default_cooldown")]
    global_cooldown_s: u64,
    #[serde(default = "default_db")]
    database_url: String,
}

fn default_link_addr() -> SocketAddr {
    "127.0.0.1:7878".parse().expect("a valid address")
}
fn default_cooldown() -> u64 {
    10
}
fn default_db() -> String {
    "sqlite://fazbotage.db".into()
}

/// The checked bot configuration.
#[derive(Debug, Clone)]
pub struct BotConfig {
    pub discord_token: String,
    pub guild_id: u64,
    pub feed_channel_id: u64,
    pub secret: Secret,
    pub link_addr: SocketAddr,
    pub global_cooldown_s: u64,
    pub database_url: String,
}

/// Parses and checks the configuration text.
pub fn load(text: &str) -> Result<BotConfig, ConfigError> {
    let raw: Raw = toml::from_str(text)?;
    if !raw.link_addr.ip().is_loopback() {
        return Err(ConfigError::NotLoopback(raw.link_addr));
    }
    Ok(BotConfig {
        secret: Secret::from_text(&raw.secret)?,
        discord_token: raw.discord_token,
        guild_id: raw.guild_id,
        feed_channel_id: raw.feed_channel_id,
        link_addr: raw.link_addr,
        global_cooldown_s: raw.global_cooldown_s,
        database_url: raw.database_url,
    })
}
