//! The live game-state embed in Discord, apart from Discord types.

use fazbotage_protocol::state::{GameState, Mode};

/// A plain embed: the bot turns it into a Discord embed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedSpec {
    pub title: String,
    pub description: String,
    pub color: u32,
    /// Each field: name, value, inline.
    pub fields: Vec<(String, String, bool)>,
}

const RED: u32 = 0xC0392B;
const GREEN: u32 = 0x27AE60;
const GRAY: u32 = 0x7F8C8D;
const AMBER: u32 = 0xE69A28;

/// Returns an HP bar of 10 characters. It rounds down.
pub fn hp_bar(hp: i32, max_hp: i32) -> String {
    let full = if max_hp <= 0 {
        0
    } else {
        (i64::from(hp.max(0)) * 10 / i64::from(max_hp)).clamp(0, 10) as usize
    };
    format!("{}{}", "#".repeat(full), ".".repeat(10 - full))
}

/// Builds the state embed.
pub fn render_state(s: &GameState) -> EmbedSpec {
    let mut e = EmbedSpec {
        title: String::new(),
        description: String::new(),
        color: GRAY,
        fields: Vec::new(),
    };
    if !s.attached {
        e.title = "Game not attached".into();
        e.description = "The agent waits for FNaF World to start.".into();
        return e;
    }
    if s.build.is_none() {
        e.title = "Game attached".into();
        e.description = "No address table matches this game build. Memory effects are off.".into();
        return e;
    }
    (e.title, e.color) = match s.mode {
        Mode::Battle => ("In battle".into(), RED),
        Mode::Overworld => ("Overworld".into(), GREEN),
        Mode::Transition | Mode::Unknown => ("Loading".into(), AMBER),
    };
    if !s.party.is_empty() {
        let lines: Vec<String> = s
            .party
            .iter()
            .enumerate()
            .map(|(i, m)| format!("`{i}` `{}` {}/{}", hp_bar(m.hp, m.max_hp), m.hp, m.max_hp))
            .collect();
        e.fields.push(("Party".into(), lines.join("\n"), false));
    }
    if s.mode == Mode::Battle && !s.enemies.is_empty() {
        let lines: Vec<String> = s
            .enemies
            .iter()
            .enumerate()
            .map(|(i, m)| format!("`{i}` `{}` {}/{}", hp_bar(m.hp, m.max_hp), m.hp, m.max_hp))
            .collect();
        e.fields.push(("Enemies".into(), lines.join("\n"), false));
    }
    e.fields
        .push(("Shields".into(), s.shields.to_string(), true));
    if let Some(h) = s.hard_mode {
        e.fields.push((
            "Hard mode".into(),
            if h { "on" } else { "off" }.into(),
            true,
        ));
    }
    if let Some(w) = s.battles_won {
        e.fields.push(("Battles won".into(), w.to_string(), true));
    }
    e
}
