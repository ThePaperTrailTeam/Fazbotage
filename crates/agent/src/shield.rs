//! Streamer shields. The streamer earns one for each battle won, and arms
//! one with a hotkey. An armed shield blocks the next sabotage.

/// The shield count and the armed flag.
#[derive(Debug, Clone, Default)]
pub struct Shields {
    count: u32,
    max: u32,
    armed: bool,
}

impl Shields {
    pub fn new(max: u32) -> Shields {
        Shields {
            count: 0,
            max,
            armed: false,
        }
    }

    /// Adds one shield. Returns false at the maximum.
    pub fn earn(&mut self) -> bool {
        if self.count >= self.max {
            return false;
        }
        self.count += 1;
        true
    }

    /// Arms a shield for the next sabotage. Returns false with no shields.
    pub fn arm(&mut self) -> bool {
        if self.count == 0 {
            return false;
        }
        self.armed = true;
        true
    }

    /// Uses the armed shield. Returns true if a shield blocked a request.
    pub fn consume(&mut self) -> bool {
        if !self.armed || self.count == 0 {
            return false;
        }
        self.armed = false;
        self.count -= 1;
        true
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn armed(&self) -> bool {
        self.armed
    }
}
