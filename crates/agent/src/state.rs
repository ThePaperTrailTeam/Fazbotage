//! Reads a game-state snapshot from memory.

use fazbotage_protocol::message::EventKind;
use fazbotage_protocol::state::{Enemy, GameState, Mode, PartyMember};

use crate::memory::addresses::BuildTable;
use crate::memory::resolver::read_value;
use crate::memory::{MemError, Memory};

/// How long the frame must stay the same before the state is stable.
pub const STABLE_MS: u64 = 1000;

/// Reads snapshots, and tracks how long the frame stayed the same.
#[derive(Debug, Default)]
pub struct StateReader {
    last_frame: Option<i32>,
    frame_since: u64,
}

/// Reads all items of a field. Returns `None` if the field is missing, if a
/// read fails, or if any item is outside the range. `ProcessGone` is an
/// error, so the caller can detach.
fn read_field(
    mem: &dyn Memory,
    table: &BuildTable,
    name: &str,
) -> Result<Option<Vec<i32>>, MemError> {
    let Some(def) = table.fields.get(name) else {
        return Ok(None);
    };
    let mut out = Vec::with_capacity(def.count as usize);
    for i in 0..def.count {
        match read_value(mem, &table.module, def, i) {
            Ok(v) if v >= def.range.0 && v <= def.range.1 => out.push(v as i32),
            Ok(_) => return Ok(None),
            Err(MemError::ProcessGone) => return Err(MemError::ProcessGone),
            Err(_) => return Ok(None),
        }
    }
    Ok(Some(out))
}

fn one(v: Option<Vec<i32>>) -> Option<i32> {
    v.and_then(|v| v.first().copied())
}

impl StateReader {
    pub fn new() -> StateReader {
        StateReader::default()
    }

    /// Returns the frame value of the last read.
    pub fn last_frame(&self) -> Option<i32> {
        self.last_frame
    }

    /// Reads one snapshot. With no table, it reports only that the game is
    /// attached.
    pub fn read(
        &mut self,
        mem: &dyn Memory,
        table: Option<&BuildTable>,
        now_ms: u64,
    ) -> Result<GameState, MemError> {
        let mut s = GameState {
            attached: true,
            ..GameState::default()
        };
        let Some(t) = table else {
            self.last_frame = None;
            mem.exe_hash()?;
            return Ok(s);
        };
        s.build = Some(t.label.clone());

        let frame = one(read_field(mem, t, "frame")?);
        s.mode = match frame {
            None => Mode::Unknown,
            Some(f) if t.frame_battle.contains(&f) => Mode::Battle,
            Some(f) if t.frame_overworld.contains(&f) => Mode::Overworld,
            Some(_) => Mode::Transition,
        };
        if frame != self.last_frame {
            self.last_frame = frame;
            self.frame_since = now_ms;
        }
        s.stable = frame.is_some() && now_ms.saturating_sub(self.frame_since) >= STABLE_MS;

        s.turn = one(read_field(mem, t, "turn")?);
        s.hard_mode = one(read_field(mem, t, "hard_mode")?).map(|v| v != 0);
        s.battles_won = one(read_field(mem, t, "battles_won")?);
        s.wipes = one(read_field(mem, t, "wipes")?);
        s.chips = read_field(mem, t, "chip")?.unwrap_or_default();

        if let Some(hp) = read_field(mem, t, "party_hp")? {
            let ids = read_field(mem, t, "party_id")?;
            let max = read_field(mem, t, "party_max_hp")?;
            s.party = hp
                .iter()
                .enumerate()
                .map(|(i, &hp)| PartyMember {
                    id: ids
                        .as_ref()
                        .and_then(|v| v.get(i).copied())
                        .unwrap_or(i as i32),
                    hp,
                    max_hp: max.as_ref().and_then(|v| v.get(i).copied()).unwrap_or(hp),
                })
                .collect();
        }

        if let Some(hp) = read_field(mem, t, "enemy_hp")? {
            let max = read_field(mem, t, "enemy_max_hp")?;
            let n = one(read_field(mem, t, "enemy_count")?)
                .map(|n| n.max(0) as usize)
                .unwrap_or(hp.len());
            s.enemies = hp
                .iter()
                .take(n)
                .enumerate()
                .map(|(i, &hp)| Enemy {
                    hp,
                    max_hp: max.as_ref().and_then(|v| v.get(i).copied()).unwrap_or(hp),
                })
                .collect();
        }
        Ok(s)
    }
}

/// Returns the events between two snapshots: a battle won or a wipe.
pub fn diff_events(prev: &GameState, next: &GameState) -> Vec<EventKind> {
    let mut out = Vec::new();
    if let (Some(a), Some(b)) = (prev.battles_won, next.battles_won)
        && b > a
    {
        out.push(EventKind::BattleWon);
    }
    if let (Some(a), Some(b)) = (prev.wipes, next.wipes)
        && b > a
    {
        out.push(EventKind::Wipe);
    }
    out
}
