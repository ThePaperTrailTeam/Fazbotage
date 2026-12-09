use fazbotage_agent::memory::addresses::{FieldDef, FieldType};
use fazbotage_agent::memory::fake::FakeMemory;
use fazbotage_agent::memory::resolver::{read_value, resolve, write_value};
use fazbotage_agent::memory::{MemError, Memory};

const MODULE: &str = "FNaF World.exe";

fn def(chain: Vec<u32>, ty: FieldType) -> FieldDef {
    FieldDef {
        chain,
        ty,
        range: (0.0, 9999.0),
        count: 1,
        stride: 0,
    }
}

/// module base 0x400000. [base+0x100] = 0x10000. [0x10000+0x20] = 0x20000.
/// The value lives at 0x20000 + 0x8.
fn three_level() -> FakeMemory {
    let mut m = FakeMemory::new("hash");
    m.add_module(MODULE, 0x40_0000);
    m.map(0x40_0100, &0x1_0000u32.to_le_bytes());
    m.map(0x1_0020, &0x2_0000u32.to_le_bytes());
    m.map(0x2_0000, &[0u8; 64]);
    m
}

#[test]
fn resolves_three_level_chain() {
    let m = three_level();
    let d = def(vec![0x100, 0x20, 0x8], FieldType::I32);
    assert_eq!(resolve(&m, MODULE, &d, 0).unwrap(), 0x2_0008);
}

#[test]
fn single_offset_is_a_static_address() {
    let m = three_level();
    let d = def(vec![0x100], FieldType::I32);
    assert_eq!(resolve(&m, MODULE, &d, 0).unwrap(), 0x40_0100);
}

#[test]
fn null_pointer_is_bad_pointer() {
    let mut m = three_level();
    m.map(0x1_0020, &0u32.to_le_bytes());
    let d = def(vec![0x100, 0x20, 0x8], FieldType::I32);
    assert!(matches!(
        resolve(&m, MODULE, &d, 0),
        Err(MemError::BadPointer(_))
    ));
}

#[test]
fn unmapped_read_fails() {
    let m = three_level();
    let mut buf = [0u8; 4];
    assert!(matches!(
        m.read(0x9999_0000, &mut buf),
        Err(MemError::ReadFailed(_))
    ));
    // A read that starts inside a region and ends outside it also fails.
    assert!(m.read(0x2_0000 + 62, &mut buf).is_err());
}

#[test]
fn unknown_module_fails() {
    let m = three_level();
    let d = def(vec![0x100], FieldType::I32);
    assert!(resolve(&m, "other.exe", &d, 0).is_err());
}

#[test]
fn array_index_uses_stride() {
    let m = three_level();
    let mut d = def(vec![0x100, 0x20, 0x8], FieldType::I32);
    d.count = 4;
    d.stride = 4;
    assert_eq!(resolve(&m, MODULE, &d, 3).unwrap(), 0x2_0008 + 12);
}

#[test]
fn index_past_count_fails() {
    let m = three_level();
    let mut d = def(vec![0x100, 0x20, 0x8], FieldType::I32);
    d.count = 2;
    d.stride = 4;
    assert!(resolve(&m, MODULE, &d, 2).is_err());
}

#[test]
fn i32_f64_and_u8_round_trip() {
    let mut m = three_level();
    for (ty, value) in [
        (FieldType::I32, -42.0),
        (FieldType::F64, 12.5),
        (FieldType::U8, 200.0),
    ] {
        let d = def(vec![0x100, 0x20, 0x8], ty);
        write_value(&mut m, MODULE, &d, 0, value).unwrap();
        assert_eq!(read_value(&m, MODULE, &d, 0).unwrap(), value, "{ty:?}");
    }
}

#[test]
fn write_to_unmapped_fails() {
    let mut m = three_level();
    assert!(matches!(
        m.write(0x7777_0000, &[1]),
        Err(MemError::WriteFailed(_))
    ));
}
