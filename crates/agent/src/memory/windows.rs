//! Reads and writes the memory of a real 32-bit process on Windows.

use std::collections::HashMap;
use std::sync::Mutex;

use sha2::{Digest, Sha256};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE};
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W,
    Process32FirstW, Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE, QueryFullProcessImageNameW,
};

use super::{MemError, Memory};

fn wide_to_string(w: &[u16]) -> String {
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

/// Returns the ID of the first process with this exe name. Case does not
/// matter.
pub fn find_process(exe_name: &str) -> Option<u32> {
    // SAFETY: the snapshot API with a zeroed entry of the documented size.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                if wide_to_string(&e.szExeFile).eq_ignore_ascii_case(exe_name) {
                    found = Some(e.th32ProcessID);
                    break;
                }
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

/// The memory of one process.
pub struct ProcessMemory {
    pid: u32,
    handle: HANDLE,
    bases: Mutex<HashMap<String, u32>>,
    hash: Mutex<Option<String>>,
}

// SAFETY: a process handle is a kernel handle that any thread can use.
unsafe impl Send for ProcessMemory {}

impl ProcessMemory {
    /// Opens the first process with this exe name.
    pub fn open_by_name(exe_name: &str) -> Option<ProcessMemory> {
        let pid = find_process(exe_name)?;
        let access = PROCESS_VM_READ
            | PROCESS_VM_WRITE
            | PROCESS_VM_OPERATION
            | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: a plain call. A null handle means failure.
        let handle = unsafe { OpenProcess(access, 0, pid) };
        if handle.is_null() {
            return None;
        }
        Some(ProcessMemory {
            pid,
            handle,
            bases: Mutex::new(HashMap::new()),
            hash: Mutex::new(None),
        })
    }

    fn alive(&self) -> bool {
        let mut code = 0u32;
        // SAFETY: a plain call with our handle and an out-parameter.
        let ok = unsafe { GetExitCodeProcess(self.handle, &mut code) };
        ok != 0 && code == STILL_ACTIVE as u32
    }

    fn fail(&self, e: MemError) -> MemError {
        if self.alive() {
            e
        } else {
            MemError::ProcessGone
        }
    }

    fn exe_path(&self) -> Result<String, MemError> {
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: the buffer and its length match.
        let ok = unsafe {
            QueryFullProcessImageNameW(self.handle, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
        };
        if ok == 0 {
            return Err(self.fail(MemError::NotAttached));
        }
        Ok(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

impl Drop for ProcessMemory {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

impl Memory for ProcessMemory {
    fn module_base(&self, name: &str) -> Result<u32, MemError> {
        if let Ok(b) = self.bases.lock()
            && let Some(base) = b.get(&name.to_ascii_lowercase())
        {
            return Ok(*base);
        }
        // SAFETY: the snapshot API with a zeroed entry of the documented size.
        let base = unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, self.pid);
            if snap == INVALID_HANDLE_VALUE {
                return Err(self.fail(MemError::NoModule(name.to_string())));
            }
            let mut e: MODULEENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
            let mut found = None;
            if Module32FirstW(snap, &mut e) != 0 {
                loop {
                    if wide_to_string(&e.szModule).eq_ignore_ascii_case(name) {
                        found = Some(e.modBaseAddr as usize);
                        break;
                    }
                    if Module32NextW(snap, &mut e) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
            found
        };
        let base = base.ok_or_else(|| MemError::NoModule(name.to_string()))?;
        let base = u32::try_from(base)
            .map_err(|_| MemError::NoModule(format!("{name} is not in a 32-bit process")))?;
        if let Ok(mut b) = self.bases.lock() {
            b.insert(name.to_ascii_lowercase(), base);
        }
        Ok(base)
    }

    fn read(&self, addr: u32, buf: &mut [u8]) -> Result<(), MemError> {
        let mut done = 0usize;
        // SAFETY: the buffer and its length match. The OS checks the address.
        let ok = unsafe {
            ReadProcessMemory(
                self.handle,
                addr as usize as *const _,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut done,
            )
        };
        if ok == 0 || done != buf.len() {
            return Err(self.fail(MemError::ReadFailed(addr)));
        }
        Ok(())
    }

    fn write(&mut self, addr: u32, data: &[u8]) -> Result<(), MemError> {
        let mut done = 0usize;
        // SAFETY: the data and its length match. The OS checks the address.
        let ok = unsafe {
            WriteProcessMemory(
                self.handle,
                addr as usize as *const _,
                data.as_ptr().cast(),
                data.len(),
                &mut done,
            )
        };
        if ok == 0 || done != data.len() {
            return Err(self.fail(MemError::WriteFailed(addr)));
        }
        Ok(())
    }

    fn exe_hash(&self) -> Result<String, MemError> {
        if let Ok(h) = self.hash.lock()
            && let Some(hash) = h.as_ref()
        {
            return Ok(hash.clone());
        }
        let path = self.exe_path()?;
        let bytes = std::fs::read(&path).map_err(|_| MemError::NotAttached)?;
        let hash = hex::encode(Sha256::digest(&bytes));
        if let Ok(mut h) = self.hash.lock() {
            *h = Some(hash.clone());
        }
        Ok(hash)
    }
}
