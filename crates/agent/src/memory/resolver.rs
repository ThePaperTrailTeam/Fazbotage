//! Walks a pointer chain, and reads or writes one typed value.

use super::addresses::{FieldDef, FieldType};
use super::{MemError, Memory};

/// Returns the address of item `index` of a field.
///
/// The address starts at the module base plus the first offset. For each
/// later offset, the resolver reads a 32-bit pointer at the address and
/// adds the offset. A null pointer gives `BadPointer`. The last step adds
/// `index * stride`.
pub fn resolve(
    mem: &dyn Memory,
    module: &str,
    def: &FieldDef,
    index: u32,
) -> Result<u32, MemError> {
    if index >= def.count {
        return Err(MemError::IndexOutOfRange(index));
    }
    let base = mem.module_base(module)?;
    let mut addr = base.wrapping_add(def.chain[0]);
    for off in &def.chain[1..] {
        let mut buf = [0u8; 4];
        mem.read(addr, &mut buf)?;
        let ptr = u32::from_le_bytes(buf);
        if ptr == 0 {
            return Err(MemError::BadPointer(addr));
        }
        addr = ptr.wrapping_add(*off);
    }
    Ok(addr.wrapping_add(index.wrapping_mul(def.stride)))
}

/// Reads item `index` of a field as a number.
pub fn read_value(
    mem: &dyn Memory,
    module: &str,
    def: &FieldDef,
    index: u32,
) -> Result<f64, MemError> {
    let addr = resolve(mem, module, def, index)?;
    let mut buf = [0u8; 8];
    let n = def.ty.size();
    mem.read(addr, &mut buf[..n])?;
    Ok(match def.ty {
        FieldType::I32 => f64::from(i32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]])),
        FieldType::U8 => f64::from(buf[0]),
        FieldType::F64 => f64::from_le_bytes(buf),
    })
}

/// Writes item `index` of a field. Integer types round the value.
pub fn write_value(
    mem: &mut dyn Memory,
    module: &str,
    def: &FieldDef,
    index: u32,
    value: f64,
) -> Result<(), MemError> {
    let addr = resolve(mem, module, def, index)?;
    match def.ty {
        FieldType::I32 => mem.write(addr, &(value.round() as i32).to_le_bytes()),
        FieldType::U8 => mem.write(addr, &[value.round().clamp(0.0, 255.0) as u8]),
        FieldType::F64 => mem.write(addr, &value.to_le_bytes()),
    }
}
