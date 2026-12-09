//! The agent configuration file, `config/agent.toml`.

use std::fmt;
use std::path::PathBuf;

use fazbotage_protocol::auth::Secret;
use serde::Deserialize;

/// The error for a configuration that the agent cannot use.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("the configuration is not valid TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("{0}")]
    Secret(#[from] fazbotage_protocol::auth::AuthError),
    #[error("bot_url must be a ws:// address on this PC (127.0.0.1, ::1 or localhost), got {0}")]
    NotLoopback(String),
    #[error("hotkey {0:?} is not valid: {1}")]
    Hotkey(String, String),
}

/// The key part of a hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyKey {
    /// A function key, F1 to F24.
    F(u8),
    /// A letter or a digit, in upper case.
    Char(char),
}

/// A global hotkey, such as Ctrl+Alt+F12.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: HotkeyKey,
}

impl Hotkey {
    /// Parses text such as "Ctrl+Alt+F12". Spaces and case do not matter.
    pub fn parse(text: &str) -> Result<Hotkey, ConfigError> {
        let err = |why: &str| ConfigError::Hotkey(text.to_string(), why.to_string());
        let (mut ctrl, mut alt, mut shift, mut win) = (false, false, false, false);
        let mut key = None;
        for part in text.split('+').map(|p| p.trim().to_ascii_uppercase()) {
            match part.as_str() {
                "CTRL" | "CONTROL" => ctrl = true,
                "ALT" => alt = true,
                "SHIFT" => shift = true,
                "WIN" | "SUPER" => win = true,
                "" => return Err(err("a part is empty")),
                p => {
                    if key.is_some() {
                        return Err(err("it has more than one key"));
                    }
                    key = Some(
                        parse_key(p)
                            .ok_or_else(|| err("the key is not F1 to F24, A to Z or 0 to 9"))?,
                    );
                }
            }
        }
        let key = key.ok_or_else(|| err("it has no key"))?;
        Ok(Hotkey {
            ctrl,
            alt,
            shift,
            win,
            key,
        })
    }
}

fn parse_key(p: &str) -> Option<HotkeyKey> {
    if let Some(n) = p.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then_some(HotkeyKey::F(n));
    }
    let mut chars = p.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => Some(HotkeyKey::Char(c)),
        _ => None,
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
            (self.win, "Win+"),
        ] {
            if on {
                f.write_str(name)?;
            }
        }
        match self.key {
            HotkeyKey::F(n) => write!(f, "F{n}"),
            HotkeyKey::Char(c) => write!(f, "{c}"),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    bot_url: String,
    secret: String,
    #[serde(default = "default_killswitch")]
    killswitch_hotkey: String,
    #[serde(default = "default_shield_hotkey")]
    shield_hotkey: String,
    #[serde(default = "default_shield_max")]
    shield_max: u32,
    #[serde(default = "default_title")]
    game_window_title: String,
    #[serde(default = "default_image")]
    jumpscare_image: PathBuf,
    #[serde(default = "default_sound")]
    jumpscare_sound: PathBuf,
    #[serde(default = "default_process")]
    game_process: String,
    #[serde(default = "default_addresses")]
    addresses: PathBuf,
    #[serde(default = "default_obs")]
    obs_addr: std::net::SocketAddr,
}

fn default_killswitch() -> String {
    "Ctrl+Alt+F12".into()
}
fn default_shield_hotkey() -> String {
    "Ctrl+Alt+F11".into()
}
fn default_shield_max() -> u32 {
    3
}
fn default_title() -> String {
    "FNaF World".into()
}
fn default_image() -> PathBuf {
    "assets/jumpscare.png".into()
}
fn default_sound() -> PathBuf {
    "assets/jumpscare.wav".into()
}
fn default_process() -> String {
    "FNaF World.exe".into()
}
fn default_obs() -> std::net::SocketAddr {
    "127.0.0.1:7879".parse().expect("a valid address")
}
fn default_addresses() -> PathBuf {
    "config/addresses.toml".into()
}

/// The checked agent configuration.
#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub bot_url: String,
    pub secret: Secret,
    pub killswitch_hotkey: Hotkey,
    /// This hotkey arms a shield for the next sabotage.
    pub shield_hotkey: Hotkey,
    /// The most shields that the streamer can hold.
    pub shield_max: u32,
    pub game_window_title: String,
    pub jumpscare_image: PathBuf,
    pub jumpscare_sound: PathBuf,
    /// The exe name of the game process.
    pub game_process: String,
    /// The address file for the memory effects.
    pub addresses: PathBuf,
    /// The address of the OBS page. It must be a loopback address.
    pub obs_addr: std::net::SocketAddr,
}

/// Parses and checks the configuration text.
pub fn load(text: &str) -> Result<AgentConfig, ConfigError> {
    let raw: Raw = toml::from_str(text)?;
    check_loopback(&raw.bot_url)?;
    Ok(AgentConfig {
        secret: Secret::from_text(&raw.secret)?,
        killswitch_hotkey: Hotkey::parse(&raw.killswitch_hotkey)?,
        shield_hotkey: Hotkey::parse(&raw.shield_hotkey)?,
        shield_max: raw.shield_max,
        bot_url: raw.bot_url,
        game_window_title: raw.game_window_title,
        jumpscare_image: raw.jumpscare_image,
        jumpscare_sound: raw.jumpscare_sound,
        game_process: raw.game_process,
        addresses: raw.addresses,
        obs_addr: raw.obs_addr,
    })
}

fn check_loopback(bot_url: &str) -> Result<(), ConfigError> {
    let bad = || ConfigError::NotLoopback(bot_url.to_string());
    let url = url::Url::parse(bot_url).map_err(|_| bad())?;
    if url.scheme() != "ws" {
        return Err(bad());
    }
    let ok = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        None => false,
    };
    if ok { Ok(()) } else { Err(bad()) }
}
