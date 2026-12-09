//! A fake process memory for tests.

use std::collections::{BTreeMap, HashMap};

use super::{MemError, Memory};

/// A byte map with modules. Each `map` call adds one region.
#[derive(Debug, Clone, Default)]
pub struct FakeMemory {
    hash: String,
    modules: HashMap<String, u32>,
    regions: BTreeMap<u32, Vec<u8>>,
    /// If true, each write does nothing. Tests use it to fail a read-back.
    pub drop_writes: bool,
    /// If set, each call fails with this error.
    pub fail_with: Option<MemError>,
}

impl FakeMemory {
    pub fn new(hash: &str) -> FakeMemory {
        FakeMemory {
            hash: hash.to_string(),
            ..FakeMemory::default()
        }
    }

    pub fn add_module(&mut self, name: &str, base: u32) {
        self.modules.insert(name.to_string(), base);
    }

    /// Writes bytes at an address. It makes a region, or changes the bytes
    /// of the region that holds the address.
    pub fn map(&mut self, addr: u32, bytes: &[u8]) {
        if let Some((start, region)) = self.region_mut(addr, bytes.len()) {
            let off = (addr - start) as usize;
            region[off..off + bytes.len()].copy_from_slice(bytes);
        } else {
            self.regions.insert(addr, bytes.to_vec());
        }
    }

    fn region_mut(&mut self, addr: u32, len: usize) -> Option<(u32, &mut Vec<u8>)> {
        let (&start, region) = self.regions.range_mut(..=addr).next_back()?;
        let end = start as u64 + region.len() as u64;
        (addr as u64 + len as u64 <= end).then_some((start, region))
    }

    fn region(&self, addr: u32, len: usize) -> Option<&[u8]> {
        let (&start, region) = self.regions.range(..=addr).next_back()?;
        let off = (addr - start) as usize;
        region.get(off..off + len)
    }
}

impl Memory for FakeMemory {
    fn module_base(&self, name: &str) -> Result<u32, MemError> {
        if let Some(e) = &self.fail_with {
            return Err(e.clone());
        }
        self.modules
            .get(name)
            .copied()
            .ok_or_else(|| MemError::NoModule(name.to_string()))
    }

    fn read(&self, addr: u32, buf: &mut [u8]) -> Result<(), MemError> {
        if let Some(e) = &self.fail_with {
            return Err(e.clone());
        }
        let src = self
            .region(addr, buf.len())
            .ok_or(MemError::ReadFailed(addr))?;
        buf.copy_from_slice(src);
        Ok(())
    }

    fn write(&mut self, addr: u32, data: &[u8]) -> Result<(), MemError> {
        if let Some(e) = &self.fail_with {
            return Err(e.clone());
        }
        if self.region(addr, data.len()).is_none() {
            return Err(MemError::WriteFailed(addr));
        }
        if !self.drop_writes {
            self.map(addr, data);
        }
        Ok(())
    }

    fn exe_hash(&self) -> Result<String, MemError> {
        Ok(self.hash.clone())
    }
}

/// A `FakeMemory` that a test and the agent share. The test can change
/// values while the agent reads them.
#[derive(Debug, Clone, Default)]
pub struct SharedFake(pub std::sync::Arc<std::sync::Mutex<FakeMemory>>);

impl SharedFake {
    pub fn new(m: FakeMemory) -> SharedFake {
        SharedFake(std::sync::Arc::new(std::sync::Mutex::new(m)))
    }

    /// Runs a closure on the inner memory.
    pub fn with<R>(&self, f: impl FnOnce(&mut FakeMemory) -> R) -> R {
        f(&mut self.0.lock().expect("the fake memory lock"))
    }
}

impl Memory for SharedFake {
    fn module_base(&self, name: &str) -> Result<u32, MemError> {
        self.with(|m| m.module_base(name))
    }
    fn read(&self, addr: u32, buf: &mut [u8]) -> Result<(), MemError> {
        self.with(|m| m.read(addr, buf))
    }
    fn write(&mut self, addr: u32, data: &[u8]) -> Result<(), MemError> {
        self.with(|m| m.write(addr, data))
    }
    fn exe_hash(&self) -> Result<String, MemError> {
        self.with(|m| m.exe_hash())
    }
}
