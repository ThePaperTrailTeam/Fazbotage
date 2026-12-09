//! The command line of the agent.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use fazbotage_protocol::effect::EffectId;

#[derive(Debug, Parser)]
#[command(
    name = "fazbotage-agent",
    about = "The Fazbotage agent for the game PC."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// One command of the agent.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// Runs each effect on this PC, one at a time, without Discord.
    Test {
        /// Runs only this effect.
        #[arg(long, value_parser = parse_effect)]
        effect: Option<EffectId>,
        /// The configuration file.
        #[arg(long, default_value = "config/agent.toml")]
        config: PathBuf,
    },
    /// Prints the SHA-256 of the game exe, for the address file.
    Hash {
        /// The exe file to hash. Without it, the agent hashes the running game.
        #[arg(long)]
        exe: Option<PathBuf>,
        /// The exe name of the running game.
        #[arg(long, default_value = "FNaF World.exe")]
        process: String,
    },
    /// Prints the game state each second, to check the address file.
    State {
        /// The configuration file.
        #[arg(long, default_value = "config/agent.toml")]
        config: PathBuf,
        /// Uses this address file in place of the one in the configuration.
        #[arg(long)]
        addresses: Option<PathBuf>,
        /// Uses this process name in place of the one in the configuration.
        #[arg(long)]
        process: Option<String>,
    },
    /// Connects to the bot and runs the effects that it sends.
    Run {
        /// The configuration file.
        #[arg(long, default_value = "config/agent.toml")]
        config: PathBuf,
        /// Turns off the OBS browser-source page.
        #[arg(long)]
        no_obs: bool,
    },
}

fn parse_effect(s: &str) -> Result<EffectId, String> {
    s.parse::<EffectId>().map_err(|e| {
        let names: Vec<&str> = EffectId::all().iter().map(|id| id.as_str()).collect();
        format!("{e}. Use one of: {}", names.join(", "))
    })
}

/// Parses the command line.
pub fn parse_args<I, T>(args: I) -> Result<Command, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    Cli::try_parse_from(args).map(|c| c.command)
}
