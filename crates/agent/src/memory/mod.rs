//! Reads and writes the memory of the game process.
//!
//! The `Memory` trait hides the process. `ProcessMemory` on Windows reads a
//! real process. `FakeMemory` is a byte map for tests.

pub mod addresses;
pub mod attach;
pub mod fake;
pub mod resolver;
#[cfg(windows)]
pub mod windows;

/// A memory failure. Every state effect turns it into `invalid_state`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MemError {
    #[error("the game process is not attached")]
    NotAttached,
    #[error("the module {0} is not in the game process")]
    NoModule(String),
    #[error("a null pointer in the chain at 0x{0:08X}")]
    BadPointer(u32),
    #[error("cannot read memory at 0x{0:08X}")]
    ReadFailed(u32),
    #[error("cannot write memory at 0x{0:08X}")]
    WriteFailed(u32),
    #[error("the index {0} is past the end of the field")]
    IndexOutOfRange(u32),
    #[error("the game process is gone")]
    ProcessGone,
}

/// The memory of the game process. FNaF World is a 32-bit process, so each
/// address has 32 bits.
pub trait Memory: Send {
    fn module_base(&self, name: &str) -> Result<u32, MemError>;
    fn read(&self, addr: u32, buf: &mut [u8]) -> Result<(), MemError>;
    fn write(&mut self, addr: u32, data: &[u8]) -> Result<(), MemError>;
    /// Returns the SHA-256 of the game exe, in lowercase hex.
    fn exe_hash(&self) -> Result<String, MemError>;
}

/// Returns the SHA-256 of a file, in lowercase hex. The address file uses
/// this hash of the game exe as the key of each build.
pub fn hash_file(path: &std::path::Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    Ok(hex::encode(Sha256::digest(std::fs::read(path)?)))
}
