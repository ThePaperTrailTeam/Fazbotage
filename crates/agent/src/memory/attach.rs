//! Keeps the game process attached, and attaches again after it restarts.

use super::MemError;

/// Holds the memory of the game process while it runs.
pub struct Attacher<M> {
    mem: Option<M>,
}

impl<M> Default for Attacher<M> {
    fn default() -> Self {
        Attacher { mem: None }
    }
}

impl<M> Attacher<M> {
    pub fn new() -> Attacher<M> {
        Attacher::default()
    }

    /// Returns the attached memory. If none is attached, it calls `find`.
    pub fn poll(&mut self, find: impl FnOnce() -> Option<M>) -> Option<&mut M> {
        if self.mem.is_none() {
            self.mem = find();
        }
        self.mem.as_mut()
    }

    /// Reports a memory error. `ProcessGone` drops the handle, so the next
    /// poll looks for the process again.
    pub fn report(&mut self, e: &MemError) {
        if *e == MemError::ProcessGone {
            self.mem = None;
        }
    }

    pub fn is_attached(&self) -> bool {
        self.mem.is_some()
    }

    pub fn get(&mut self) -> Option<&mut M> {
        self.mem.as_mut()
    }
}
