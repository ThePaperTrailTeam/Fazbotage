//! The Windows window mover. It finds the game window by its title.

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowRect, IsIconic, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
};

use crate::effect::Reject;
use crate::window_mover::{Rect, WindowMover};

pub struct WindowsMover {
    title: Vec<u16>,
    title_text: String,
    hwnd: HWND,
}

// SAFETY: a window handle is a plain value that any thread can pass to
// SetWindowPos.
unsafe impl Send for WindowsMover {}

impl WindowsMover {
    pub fn new(title: &str) -> WindowsMover {
        WindowsMover {
            title: title.encode_utf16().chain(std::iter::once(0)).collect(),
            title_text: title.to_string(),
            hwnd: std::ptr::null_mut(),
        }
    }
}

impl WindowMover for WindowsMover {
    fn find(&mut self) -> Result<Rect, Reject> {
        // SAFETY: plain Win32 calls with a NUL-terminated title and an
        // out-parameter on the stack.
        unsafe {
            let hwnd = FindWindowW(std::ptr::null(), self.title.as_ptr());
            if hwnd.is_null() {
                return Err(Reject::InvalidState(format!(
                    "no window with the title {:?}",
                    self.title_text
                )));
            }
            if IsIconic(hwnd) != 0 {
                return Err(Reject::InvalidState("the game window is minimized".into()));
            }
            let mut r: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut r) == 0 {
                return Err(Reject::InvalidState(
                    "cannot read the game window position".into(),
                ));
            }
            self.hwnd = hwnd;
            Ok(Rect {
                x: r.left,
                y: r.top,
                w: r.right - r.left,
                h: r.bottom - r.top,
            })
        }
    }

    fn move_to(&mut self, x: i32, y: i32) {
        if self.hwnd.is_null() {
            return;
        }
        // SAFETY: a plain call. A stale handle makes the call fail and do nothing.
        unsafe {
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}
