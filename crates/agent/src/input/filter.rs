//! The keyboard filter. It has no Win32 code, so it runs in tests on any OS.
//!
//! The Windows hook gives each key event to `InputFilter::on_event` and acts
//! on the `Verdict`. The filter changes only the game keys. All other keys,
//! such as the kill switch hotkey, always pass.

use std::collections::{HashMap, HashSet, VecDeque};

use fazbotage_protocol::effect::Key;

/// The `dwExtraInfo` value of each event that the agent injects.
/// The hook passes these events through, so no loop starts.
pub const INJECT_TAG: usize = 0x4641_5A42;

/// Windows virtual-key codes.
pub mod vk {
    pub const ENTER: u16 = 0x0D;
    pub const CONTROL: u16 = 0x11;
    pub const SPACE: u16 = 0x20;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const A: u16 = 0x41;
    pub const D: u16 = 0x44;
    pub const S: u16 = 0x53;
    pub const W: u16 = 0x57;
    pub const F12: u16 = 0x7B;
}

/// The keys that the filter can change.
pub const GAME_KEYS: [u16; 10] = [
    vk::UP,
    vk::DOWN,
    vk::LEFT,
    vk::RIGHT,
    vk::W,
    vk::A,
    vk::S,
    vk::D,
    vk::ENTER,
    vk::SPACE,
];

/// Returns the virtual-key code of a protocol key.
pub fn key_vk(key: Key) -> u16 {
    match key {
        Key::Up => vk::UP,
        Key::Down => vk::DOWN,
        Key::Left => vk::LEFT,
        Key::Right => vk::RIGHT,
        Key::W => vk::W,
        Key::A => vk::A,
        Key::S => vk::S,
        Key::D => vk::D,
        Key::Enter => vk::ENTER,
        Key::Space => vk::SPACE,
    }
}

fn reversed(code: u16) -> u16 {
    match code {
        vk::LEFT => vk::RIGHT,
        vk::RIGHT => vk::LEFT,
        vk::UP => vk::DOWN,
        vk::DOWN => vk::UP,
        vk::A => vk::D,
        vk::D => vk::A,
        vk::W => vk::S,
        vk::S => vk::W,
        other => other,
    }
}

/// One key event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub vk: u16,
    pub down: bool,
    pub extra: usize,
    pub at_ms: u64,
}

impl KeyEvent {
    /// Makes an event to inject. It carries `INJECT_TAG`.
    pub fn injected(vk: u16, down: bool) -> KeyEvent {
        KeyEvent {
            vk,
            down,
            extra: INJECT_TAG,
            at_ms: 0,
        }
    }
}

/// What the hook does with one event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Let the event go to the game unchanged.
    Pass,
    /// Drop the event.
    Swallow,
    /// Drop the event and inject these events in its place.
    Replace(Vec<KeyEvent>),
}

/// The keyboard filter state.
#[derive(Debug, Default)]
pub struct InputFilter {
    reverse: bool,
    locked: HashSet<u16>,
    delay_ms: Option<u32>,
    /// For each physical key that is down: the key that the game got.
    pairs: HashMap<u16, u16>,
    /// The keys that the agent injected as down and not yet as up.
    synth_down: Vec<u16>,
    queue: VecDeque<(u64, KeyEvent)>,
}

impl InputFilter {
    pub fn new() -> InputFilter {
        InputFilter::default()
    }

    pub fn set_reverse(&mut self, on: bool) {
        self.reverse = on;
    }

    pub fn set_locked(&mut self, key: Key, on: bool) {
        let code = key_vk(key);
        if on {
            self.locked.insert(code);
        } else {
            self.locked.remove(&code);
        }
    }

    pub fn set_delay(&mut self, ms: Option<u32>) {
        self.delay_ms = ms;
    }

    /// Decides what happens to one event from the hook.
    pub fn on_event(&mut self, ev: KeyEvent) -> Verdict {
        if ev.extra == INJECT_TAG || !GAME_KEYS.contains(&ev.vk) {
            return Verdict::Pass;
        }
        let sent = if ev.down {
            if self.locked.contains(&ev.vk) {
                return Verdict::Swallow;
            }
            let mapped = if self.reverse { reversed(ev.vk) } else { ev.vk };
            *self.pairs.entry(ev.vk).or_insert(mapped)
        } else {
            // A key-up goes to the key that got the key-down.
            self.pairs.remove(&ev.vk).unwrap_or(ev.vk)
        };
        let out = KeyEvent::injected(sent, ev.down);
        if let Some(delay) = self.delay_ms {
            self.queue.push_back((ev.at_ms + u64::from(delay), out));
            return Verdict::Swallow;
        }
        if sent == ev.vk {
            return Verdict::Pass;
        }
        self.track(out);
        Verdict::Replace(vec![out])
    }

    /// Returns the delayed events that are due, in their order.
    pub fn due(&mut self, now_ms: u64) -> Vec<KeyEvent> {
        let mut out = Vec::new();
        while let Some(&(at, ev)) = self.queue.front() {
            if at > now_ms {
                break;
            }
            self.queue.pop_front();
            self.track(ev);
            out.push(ev);
        }
        out
    }

    /// Returns a key-up for each key that the agent holds down, and drops
    /// the delayed events. The caller injects the result.
    pub fn release_all(&mut self) -> Vec<KeyEvent> {
        self.queue.clear();
        let released: Vec<u16> = std::mem::take(&mut self.synth_down);
        self.pairs.retain(|_, sent| !released.contains(sent));
        released
            .into_iter()
            .map(|code| KeyEvent::injected(code, false))
            .collect()
    }

    fn track(&mut self, ev: KeyEvent) {
        if ev.down {
            if !self.synth_down.contains(&ev.vk) {
                self.synth_down.push(ev.vk);
            }
        } else {
            self.synth_down.retain(|&c| c != ev.vk);
        }
    }
}
