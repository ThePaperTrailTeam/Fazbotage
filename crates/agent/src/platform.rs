//! Starts the parts that touch the PC, and builds the effect context.
//!
//! On Windows this starts the keyboard hook, the hotkeys, the overlay
//! window, the sound player and the window mover. On other systems the
//! context is empty, so each effect returns `invalid_state`.

use std::sync::mpsc::Receiver;

use crate::config::AgentConfig;
use crate::effect::Ctx;
use crate::game::GameWatcher;
use crate::memory::addresses::load_addresses;

/// Loads the address file. A missing file gives no tables, so the memory
/// effects stay off.
pub fn load_tables(
    cfg: &AgentConfig,
) -> std::collections::HashMap<String, crate::memory::addresses::BuildTable> {
    match std::fs::read_to_string(&cfg.addresses) {
        Ok(text) => match load_addresses(&text) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("{}: {e}. Memory effects are off.", cfg.addresses.display());
                Default::default()
            }
        },
        Err(_) => {
            println!(
                "No address file at {}. Memory effects are off.",
                cfg.addresses.display()
            );
            Default::default()
        }
    }
}

/// Makes the game watcher for this system. On Windows it opens the game
/// process by its exe name. On other systems it never finds a game.
pub fn game_watcher(cfg: &AgentConfig) -> GameWatcher {
    let tables = load_tables(cfg);
    #[cfg(windows)]
    {
        let name = cfg.game_process.clone();
        GameWatcher::new(
            Box::new(move || {
                crate::memory::windows::ProcessMemory::open_by_name(&name)
                    .map(|m| Box::new(m) as Box<dyn crate::memory::Memory>)
            }),
            tables,
        )
    }
    #[cfg(not(windows))]
    {
        GameWatcher::new(Box::new(|| None), tables)
    }
}

/// The index of each hotkey in the hotkey channel.
pub const HOTKEY_KILLSWITCH: usize = 0;
/// The index of the shield hotkey.
pub const HOTKEY_SHIELD: usize = 1;

/// The running platform parts.
pub struct Platform {
    pub ctx: Ctx,
    /// Each hotkey press sends its index, such as `HOTKEY_KILLSWITCH`.
    pub hotkeys: Receiver<usize>,
    /// Keep this value alive. Dropping it stops the keyboard hook.
    pub guard: PlatformGuard,
}

/// Holds the keyboard hook open.
pub struct PlatformGuard {
    #[cfg(windows)]
    _hook: crate::input::hook_windows::HookHandle,
    #[cfg(not(windows))]
    _hotkey_tx: std::sync::mpsc::Sender<usize>,
}

#[cfg(windows)]
pub fn start(cfg: &AgentConfig) -> Result<Platform, String> {
    use std::sync::{Arc, Mutex, mpsc};

    use crate::input::filter::InputFilter;
    use crate::input::hook_windows::{self, WindowsKeySink};
    use crate::overlay::window_windows::{self, WindowsSound};
    use crate::window_mover_windows::WindowsMover;

    // SAFETY: a plain call at startup, before any window exists.
    unsafe {
        use windows_sys::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
        };
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let filter = Arc::new(Mutex::new(InputFilter::new()));
    let (hk_tx, hk_rx) = mpsc::channel();
    let hook = hook_windows::start(
        filter.clone(),
        vec![cfg.killswitch_hotkey, cfg.shield_hotkey],
        hk_tx,
    )?;

    let (ov_tx, ov_rx) = mpsc::channel();
    window_windows::start(ov_rx)?;

    let ctx = Ctx {
        input: Some(filter),
        keys: Some(Box::new(WindowsKeySink)),
        overlay: Some(Box::new(ov_tx)),
        sound: Some(Box::new(WindowsSound)),
        mover: Some(Box::new(WindowsMover::new(&cfg.game_window_title))),
        game: Some(game_watcher(cfg)),
    };
    Ok(Platform {
        ctx,
        hotkeys: hk_rx,
        guard: PlatformGuard { _hook: hook },
    })
}

#[cfg(not(windows))]
pub fn start(cfg: &AgentConfig) -> Result<Platform, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    Ok(Platform {
        ctx: Ctx {
            game: Some(game_watcher(cfg)),
            ..Ctx::default()
        },
        hotkeys: rx,
        guard: PlatformGuard { _hotkey_tx: tx },
    })
}
