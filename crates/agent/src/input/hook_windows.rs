//! The Windows keyboard hook and the global hotkeys.
//!
//! One thread installs `WH_KEYBOARD_LL`, registers the hotkeys, and runs a
//! message loop. A second thread injects the replacement events and the
//! delayed events with `SendInput`. Each injected event carries
//! `INJECT_TAG`, so the hook lets it pass.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    MAPVK_VK_TO_VSC, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, MapVirtualKeyW,
    RegisterHotKey, SendInput, UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG,
    PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_HOTKEY, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

use crate::clock::{Clock, SystemClock};
use crate::config::{Hotkey, HotkeyKey};
use crate::input::KeySink;
use crate::input::filter::{INJECT_TAG, InputFilter, KeyEvent, Verdict, vk};

struct HookShared {
    filter: Arc<Mutex<InputFilter>>,
    inject: Mutex<Sender<Vec<KeyEvent>>>,
}

static SHARED: OnceLock<HookShared> = OnceLock::new();

/// The handle of the running hook. Drop it to stop the hook.
pub struct HookHandle {
    thread_id: u32,
}

impl Drop for HookHandle {
    fn drop(&mut self) {
        // SAFETY: posting a message to a thread ID has no memory effects.
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
    }
}

/// Starts the hook and registers the hotkeys.
///
/// Each press of a hotkey sends its index in `hotkeys` on `pressed`.
/// The hook can start only one time in a process.
pub fn start(
    filter: Arc<Mutex<InputFilter>>,
    hotkeys: Vec<Hotkey>,
    pressed: Sender<usize>,
) -> Result<HookHandle, String> {
    let (inject_tx, inject_rx) = mpsc::channel::<Vec<KeyEvent>>();
    SHARED
        .set(HookShared {
            filter: filter.clone(),
            inject: Mutex::new(inject_tx),
        })
        .map_err(|_| "the keyboard hook is already running".to_string())?;

    thread::Builder::new()
        .name("fazbotage-inject".into())
        .spawn(move || inject_loop(filter, inject_rx))
        .map_err(|e| e.to_string())?;

    let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
    thread::Builder::new()
        .name("fazbotage-hook".into())
        .spawn(move || hook_thread(hotkeys, pressed, ready_tx))
        .map_err(|e| e.to_string())?;

    let thread_id = ready_rx.recv().map_err(|e| e.to_string())??;
    Ok(HookHandle { thread_id })
}

fn hook_thread(hotkeys: Vec<Hotkey>, pressed: Sender<usize>, ready: Sender<Result<u32, String>>) {
    // SAFETY: plain Win32 calls on this thread. The hook procedure is a
    // `extern "system"` function with the signature that Windows expects.
    unsafe {
        for (i, hk) in hotkeys.iter().enumerate() {
            let (mods, code) = hotkey_parts(hk);
            if RegisterHotKey(
                std::ptr::null_mut(),
                i as i32 + 1,
                mods | MOD_NOREPEAT,
                code,
            ) == 0
            {
                let _ = ready.send(Err(format!(
                    "cannot register the hotkey {hk}. Another program can use it."
                )));
                return;
            }
        }
        let hook = SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(hook_proc),
            GetModuleHandleW(std::ptr::null()),
            0,
        );
        if hook.is_null() {
            let _ = ready.send(Err("cannot install the keyboard hook".into()));
            return;
        }
        let _ = ready.send(Ok(GetCurrentThreadId()));

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                let index = msg.wParam as usize;
                if index >= 1 {
                    let _ = pressed.send(index - 1);
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        UnhookWindowsHookEx(hook);
        for i in 0..hotkeys.len() {
            UnregisterHotKey(std::ptr::null_mut(), i as i32 + 1);
        }
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && let Some(shared) = SHARED.get()
    {
        {
            // SAFETY: for WH_KEYBOARD_LL, lparam points to a KBDLLHOOKSTRUCT.
            let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
            let down = wparam == WM_KEYDOWN as usize || wparam == WM_SYSKEYDOWN as usize;
            let ev = KeyEvent {
                vk: info.vkCode as u16,
                down,
                extra: info.dwExtraInfo,
                at_ms: SystemClock.now_ms(),
            };
            let verdict = match shared.filter.lock() {
                Ok(mut f) => f.on_event(ev),
                Err(_) => Verdict::Pass,
            };
            match verdict {
                Verdict::Pass => {}
                Verdict::Swallow => return 1,
                Verdict::Replace(events) => {
                    if let Ok(tx) = shared.inject.lock() {
                        let _ = tx.send(events);
                    }
                    return 1;
                }
            }
        }
    }
    // SAFETY: the documented way to pass an event to the next hook.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

fn inject_loop(filter: Arc<Mutex<InputFilter>>, rx: Receiver<Vec<KeyEvent>>) {
    loop {
        match rx.recv_timeout(Duration::from_millis(4)) {
            Ok(events) => send_inputs(&events),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let due = match filter.lock() {
            Ok(mut f) => f.due(SystemClock.now_ms()),
            Err(_) => Vec::new(),
        };
        if !due.is_empty() {
            send_inputs(&due);
        }
    }
}

fn is_extended(code: u16) -> bool {
    matches!(code, vk::LEFT | vk::RIGHT | vk::UP | vk::DOWN)
}

/// Injects key events with `SendInput`. Each event carries `INJECT_TAG`.
pub fn send_inputs(events: &[KeyEvent]) {
    let mut inputs: Vec<INPUT> = events
        .iter()
        .map(|e| {
            let mut flags = 0;
            if !e.down {
                flags |= KEYEVENTF_KEYUP;
            }
            if is_extended(e.vk) {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            // SAFETY: MapVirtualKeyW only reads its arguments.
            let scan = unsafe { MapVirtualKeyW(u32::from(e.vk), MAPVK_VK_TO_VSC) } as u16;
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: e.vk,
                        wScan: scan,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: INJECT_TAG,
                    },
                },
            }
        })
        .collect();
    if inputs.is_empty() {
        return;
    }
    // SAFETY: the pointer and the count describe the vector above.
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_mut_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

/// A `KeySink` that injects with `SendInput`.
pub struct WindowsKeySink;

impl KeySink for WindowsKeySink {
    fn send(&mut self, events: &[KeyEvent]) {
        send_inputs(events);
    }
}

fn hotkey_parts(hk: &Hotkey) -> (u32, u32) {
    let mut mods = 0;
    if hk.ctrl {
        mods |= MOD_CONTROL;
    }
    if hk.alt {
        mods |= MOD_ALT;
    }
    if hk.shift {
        mods |= MOD_SHIFT;
    }
    if hk.win {
        mods |= MOD_WIN;
    }
    let code = match hk.key {
        HotkeyKey::F(n) => 0x70 + u32::from(n) - 1,
        HotkeyKey::Char(c) => c as u32,
    };
    (mods, code)
}
