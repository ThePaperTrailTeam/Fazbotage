//! The overlay: a transparent, click-through, topmost window over the game.

pub mod render;
#[cfg(windows)]
pub mod window_windows;

use render::Layer;

/// A command to the overlay thread.
#[derive(Debug, Clone)]
pub enum OverlayCmd {
    /// Shows a layer. The `u64` is the key that `Remove` uses.
    Add(u64, Layer),
    Remove(u64),
    Clear,
}

/// Sends commands to the overlay.
pub trait OverlaySink: Send {
    fn send(&mut self, cmd: OverlayCmd);
}

impl OverlaySink for std::sync::mpsc::Sender<OverlayCmd> {
    fn send(&mut self, cmd: OverlayCmd) {
        let _ = std::sync::mpsc::Sender::send(self, cmd);
    }
}
