use fazbotage_agent::memory::addresses::{FieldType, load_addresses};

const HASH: &str = "ab12";

fn sample() -> String {
    format!(
        r#"
[builds.{HASH}]
label = "Steam"
module = "FNaF World.exe"
frame_battle = [5, 6]
frame_overworld = [3]
party_id_range = [0, 47]
chip_none = -1

[builds.{HASH}.fields.frame]
chain = [0x0005A0C4, 0x1C, 0x8]
type = "i32"
range = [0, 200]

[builds.{HASH}.fields.party_hp]
chain = [0x0005A0C4, 0x40, 0x10]
type = "f64"
range = [0, 9999]
count = 8
stride = 8
"#
    )
}

#[test]
fn address_file_parses_hex_and_count() {
    let builds = load_addresses(&sample()).unwrap();
    let b = &builds[HASH];
    assert_eq!(b.label, "Steam");
    assert_eq!(b.frame_battle, vec![5, 6]);
    let frame = &b.fields["frame"];
    assert_eq!(frame.chain, vec![0x5A0C4, 0x1C, 0x8]);
    assert_eq!(frame.ty, FieldType::I32);
    assert_eq!(frame.count, 1);
    let hp = &b.fields["party_hp"];
    assert_eq!((hp.count, hp.stride, hp.ty), (8, 8, FieldType::F64));
    assert_eq!(hp.range, (0.0, 9999.0));
}

#[test]
fn hash_key_is_lowercased() {
    let text = sample().replace(HASH, "AB12");
    let builds = load_addresses(&text).unwrap();
    assert!(builds.contains_key("ab12"));
}

#[test]
fn address_file_rejects_unknown_type() {
    let text = sample().replace("type = \"f64\"", "type = \"string\"");
    assert!(load_addresses(&text).is_err());
}

#[test]
fn address_file_rejects_unknown_field_name() {
    let text = sample().replace("fields.party_hp]", "fields.run_command]");
    assert!(load_addresses(&text).is_err());
}

#[test]
fn address_file_rejects_empty_chain() {
    let text = sample().replace("chain = [0x0005A0C4, 0x1C, 0x8]", "chain = []");
    assert!(load_addresses(&text).is_err());
}

#[test]
fn address_file_rejects_array_with_no_stride() {
    let text = sample().replace("stride = 8", "stride = 0");
    assert!(load_addresses(&text).is_err());
}

#[test]
fn missing_field_is_allowed() {
    let builds = load_addresses(&sample()).unwrap();
    assert!(!builds[HASH].fields.contains_key("hard_mode"));
}

#[test]
fn empty_file_has_no_builds() {
    assert!(load_addresses("").unwrap().is_empty());
}
