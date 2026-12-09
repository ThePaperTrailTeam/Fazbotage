//! The Windows overlay window.
//!
//! One thread owns a layered, click-through, topmost window over the
//! primary monitor. It reads `OverlayCmd` values from a channel, draws the
//! active layers with `render`, and shows the frame with
//! `UpdateLayeredWindow`. It draws only while a layer is active.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, GetDC, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetSystemMetrics, HWND_TOPMOST, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow, TranslateMessage, ULW_ALPHA,
    UpdateLayeredWindow, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::overlay::OverlayCmd;
use crate::overlay::render::{Layer, render};

const FRAME: Duration = Duration::from_millis(33);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Active {
    key: u64,
    layer: Layer,
    started: Instant,
}

/// Starts the overlay thread. It runs until the channel closes.
pub fn start(rx: Receiver<OverlayCmd>) -> Result<(), String> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    thread::Builder::new()
        .name("fazbotage-overlay".into())
        .spawn(move || overlay_thread(rx, ready_tx))
        .map_err(|e| e.to_string())?;
    ready_rx.recv().map_err(|e| e.to_string())?
}

struct Surface {
    hwnd: HWND,
    screen_dc: windows_sys::Win32::Graphics::Gdi::HDC,
    mem_dc: windows_sys::Win32::Graphics::Gdi::HDC,
    bits: *mut u8,
    w: u32,
    h: u32,
}

impl Surface {
    /// SAFETY: call only on the overlay thread.
    unsafe fn create() -> Result<Surface, String> {
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class = wide("FazbotageOverlay");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&wc) == 0 {
                return Err("cannot register the overlay window class".into());
            }
            let w = GetSystemMetrics(SM_CXSCREEN).max(1) as u32;
            let h = GetSystemMetrics(SM_CYSCREEN).max(1) as u32;
            let title = wide("Fazbotage overlay");
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                w as i32,
                h as i32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return Err("cannot create the overlay window".into());
            }
            let screen_dc = GetDC(std::ptr::null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                // A negative height gives rows from top to bottom.
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(
                mem_dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if dib.is_null() || bits.is_null() {
                return Err("cannot create the overlay bitmap".into());
            }
            SelectObject(mem_dc, dib);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(Surface {
                hwnd,
                screen_dc,
                mem_dc,
                bits: bits as *mut u8,
                w,
                h,
            })
        }
    }

    fn show(&self, bgra: &[u8]) {
        let len = (self.w as usize) * (self.h as usize) * 4;
        if bgra.len() != len {
            return;
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let origin = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: self.w as i32,
            cy: self.h as i32,
        };
        // SAFETY: `bits` points to the DIB of `w * h * 4` bytes that this
        // surface owns, and all handles belong to this thread.
        unsafe {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), self.bits, len);
            UpdateLayeredWindow(
                self.hwnd,
                self.screen_dc,
                &origin,
                &size,
                self.mem_dc,
                &origin,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    fn keep_on_top(&self) {
        // SAFETY: a plain call with this thread's window handle.
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

fn pump_messages() {
    // SAFETY: the standard message pump for this thread.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn overlay_thread(rx: Receiver<OverlayCmd>, ready: std::sync::mpsc::Sender<Result<(), String>>) {
    // SAFETY: this is the overlay thread.
    let surface = match unsafe { Surface::create() } {
        Ok(s) => s,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let _ = ready.send(Ok(()));

    let mut active: Vec<Active> = Vec::new();
    let mut shown_empty = false;
    let mut frame_no: u64 = 0;
    let mut last_top = Instant::now();
    loop {
        let tick = Instant::now();
        pump_messages();
        loop {
            match rx.try_recv() {
                Ok(OverlayCmd::Add(key, layer)) => {
                    active.retain(|a| a.key != key);
                    active.push(Active {
                        key,
                        layer,
                        started: Instant::now(),
                    });
                }
                Ok(OverlayCmd::Remove(key)) => active.retain(|a| a.key != key),
                Ok(OverlayCmd::Clear) => active.clear(),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        if active.is_empty() {
            if !shown_empty {
                surface.show(&render(surface.w, surface.h, &[]).bgra);
                shown_empty = true;
            }
        } else {
            frame_no = frame_no.wrapping_add(1);
            let layers: Vec<Layer> = active
                .iter()
                .map(|a| {
                    let t_ms = a.started.elapsed().as_millis() as u64;
                    match &a.layer {
                        Layer::Static { intensity, .. } => Layer::Static {
                            intensity: *intensity,
                            seed: frame_no,
                        },
                        Layer::LowBattery { .. } => Layer::LowBattery { t_ms },
                        Layer::Jumpscare { image, .. } => Layer::Jumpscare {
                            image: image.clone(),
                            t_ms,
                        },
                    }
                })
                .collect();
            surface.show(&render(surface.w, surface.h, &layers).bgra);
            shown_empty = false;
            if last_top.elapsed() > Duration::from_secs(1) {
                surface.keep_on_top();
                last_top = Instant::now();
            }
        }

        if let Some(rest) = FRAME.checked_sub(tick.elapsed()) {
            thread::sleep(rest);
        }
    }
}

/// Plays a WAV file with `PlaySoundW`. It does not wait for the end.
pub struct WindowsSound;

impl crate::effects::overlay::SoundSink for WindowsSound {
    fn play(&mut self, path: &std::path::Path) {
        use windows_sys::Win32::Media::Audio::{
            PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT,
        };
        let p = wide(&path.to_string_lossy());
        // SAFETY: `p` is a NUL-terminated UTF-16 path that lives for the call.
        unsafe {
            PlaySoundW(
                p.as_ptr(),
                std::ptr::null_mut(),
                SND_ASYNC | SND_FILENAME | SND_NODEFAULT,
            );
        }
    }
}
