//! The global cooldown of the shop.

/// One cooldown for all users and all effects.
#[derive(Debug, Clone)]
pub struct GlobalCooldown {
    len_ms: u64,
    until_ms: u64,
}

impl GlobalCooldown {
    pub fn new(len_ms: u64) -> GlobalCooldown {
        GlobalCooldown {
            len_ms,
            until_ms: 0,
        }
    }

    /// Starts the cooldown if it is over. Otherwise it returns the time
    /// that is left, in milliseconds.
    pub fn try_take(&mut self, now_ms: u64) -> Result<(), u64> {
        if now_ms < self.until_ms {
            return Err(self.until_ms - now_ms);
        }
        self.until_ms = now_ms + self.len_ms;
        Ok(())
    }

    /// Ends the cooldown at once. The shop calls this when a request fails.
    pub fn reset(&mut self) {
        self.until_ms = 0;
    }
}
