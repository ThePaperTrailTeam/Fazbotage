//! Watches the game process: it attaches, picks the address table for the
//! exe hash, and reads a state snapshot on each poll.

use std::collections::HashMap;

use fazbotage_protocol::message::EventKind;
use fazbotage_protocol::state::GameState;

use crate::memory::Memory;
use crate::memory::addresses::BuildTable;
use crate::memory::attach::Attacher;
use crate::state::{StateReader, diff_events};

/// Finds the game process. It returns `None` if the game is not running.
pub type FindFn = Box<dyn FnMut() -> Option<Box<dyn Memory>> + Send>;

/// The game process, its address table, and the last snapshot.
pub struct GameWatcher {
    attacher: Attacher<Box<dyn Memory>>,
    find: FindFn,
    tables: HashMap<String, BuildTable>,
    reader: StateReader,
    table_key: Option<String>,
    /// The last snapshot.
    pub state: GameState,
}

impl GameWatcher {
    pub fn new(find: FindFn, tables: HashMap<String, BuildTable>) -> GameWatcher {
        GameWatcher {
            attacher: Attacher::new(),
            find,
            tables,
            reader: StateReader::new(),
            table_key: None,
            state: GameState::default(),
        }
    }

    /// Reads a new snapshot. Returns the events since the last one.
    pub fn poll(&mut self, now_ms: u64) -> Vec<EventKind> {
        let find = &mut self.find;
        let Some(mem) = self.attacher.poll(find) else {
            self.table_key = None;
            self.state = GameState::default();
            return Vec::new();
        };
        if self.table_key.is_none() {
            self.table_key = match mem.exe_hash() {
                Ok(h) if self.tables.contains_key(&h) => Some(h),
                Ok(h) => {
                    tracing::warn!(
                        "no address table for the game exe {h}. Memory effects are off."
                    );
                    Some(String::new())
                }
                Err(e) => {
                    self.attacher.report(&e);
                    return Vec::new();
                }
            };
        }
        let table = self.table_key.as_ref().and_then(|k| self.tables.get(k));
        match self.reader.read(mem.as_ref(), table, now_ms) {
            Ok(next) => {
                let events = diff_events(&self.state, &next);
                self.state = next;
                events
            }
            Err(e) => {
                self.attacher.report(&e);
                if !self.attacher.is_attached() {
                    self.table_key = None;
                }
                self.state = GameState::default();
                Vec::new()
            }
        }
    }

    /// Returns the memory and the table, if the game is attached and a table
    /// matches its exe.
    pub fn mem_and_table(&mut self) -> Option<(&mut dyn Memory, &BuildTable)> {
        let table = self.table_key.as_ref().and_then(|k| self.tables.get(k))?;
        let mem = self.attacher.get()?;
        Some((mem.as_mut(), table))
    }

    /// Returns the address table of the attached build.
    pub fn table(&self) -> Option<&BuildTable> {
        self.table_key.as_ref().and_then(|k| self.tables.get(k))
    }

    /// Returns the frame value of the last snapshot.
    pub fn frame(&self) -> Option<i32> {
        self.reader.last_frame()
    }

    /// Reports a memory error from an effect.
    pub fn report(&mut self, e: &crate::memory::MemError) {
        self.attacher.report(e);
        if !self.attacher.is_attached() {
            self.table_key = None;
            self.state = GameState::default();
        }
    }
}
