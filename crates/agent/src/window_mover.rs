//! Moves the game window. Screen shake uses it.

use crate::effect::Reject;

/// The position and the size of a window, in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Finds and moves the game window.
pub trait WindowMover: Send {
    /// Returns the game window position. It returns `InvalidState` if no
    /// window has the game title, or if the window has the minimized state.
    fn find(&mut self) -> Result<Rect, Reject>;
    /// Moves the game window. It keeps the size.
    fn move_to(&mut self, x: i32, y: i32);
}

fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Returns the shake offset at a time. The largest offset is
/// `strength * 8` pixels on each axis. A new offset comes each 30 ms.
pub fn shake_offset(strength: u8, t_ms: u64, seed: u64) -> (i32, i32) {
    let amp = i64::from(strength.clamp(1, 3)) * 8;
    let r = hash(seed ^ (t_ms / 30));
    let span = (2 * amp + 1) as u64;
    let dx = (r % span) as i64 - amp;
    let dy = ((r >> 32) % span) as i64 - amp;
    (dx as i32, dy as i32)
}
