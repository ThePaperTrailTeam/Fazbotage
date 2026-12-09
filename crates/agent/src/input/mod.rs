//! Keyboard input: the platform-free filter and the Windows hook.

pub mod filter;
#[cfg(windows)]
pub mod hook_windows;

use filter::KeyEvent;

/// Injects key events into the PC.
pub trait KeySink: Send {
    fn send(&mut self, events: &[KeyEvent]);
}
