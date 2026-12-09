use fazbotage_agent::memory::addresses::{BuildTable, FieldDef, FieldType};
use fazbotage_agent::memory::fake::FakeMemory;
use fazbotage_agent::state::{StateReader, diff_events};
use fazbotage_protocol::message::EventKind;
use fazbotage_protocol::state::{GameState, Mode};

const MODULE: &str = "game.exe";
const BASE: u32 = 0x40_0000;
/// All fields are static addresses at BASE + offset, so the test can map
/// them directly.
const FRAME: u32 = 0x100;
const PARTY_HP: u32 = 0x200;
const PARTY_MAX: u32 = 0x240;
const BATTLES: u32 = 0x300;
const WIPES: u32 = 0x304;
const ENEMY_HP: u32 = 0x400;
const ENEMY_MAX: u32 = 0x420;
const ENEMY_COUNT: u32 = 0x440;

fn field(off: u32, range: (f64, f64), count: u32) -> FieldDef {
    FieldDef {
        chain: vec![off],
        ty: FieldType::I32,
        range,
        count,
        stride: if count > 1 { 4 } else { 0 },
    }
}

fn table() -> BuildTable {
    let mut fields = std::collections::HashMap::new();
    fields.insert("frame".into(), field(FRAME, (0.0, 200.0), 1));
    fields.insert("party_hp".into(), field(PARTY_HP, (0.0, 9999.0), 4));
    fields.insert("party_max_hp".into(), field(PARTY_MAX, (1.0, 9999.0), 4));
    fields.insert("battles_won".into(), field(BATTLES, (0.0, 1e6), 1));
    fields.insert("wipes".into(), field(WIPES, (0.0, 1e6), 1));
    fields.insert("enemy_hp".into(), field(ENEMY_HP, (0.0, 99999.0), 4));
    fields.insert("enemy_max_hp".into(), field(ENEMY_MAX, (1.0, 99999.0), 4));
    fields.insert("enemy_count".into(), field(ENEMY_COUNT, (0.0, 4.0), 1));
    BuildTable {
        label: "test".into(),
        module: MODULE.into(),
        fields,
        frame_battle: vec![5],
        frame_overworld: vec![3],
        party_id_range: (0, 47),
        chip_none: -1,
    }
}

fn put(m: &mut FakeMemory, off: u32, vals: &[i32]) {
    let bytes: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
    m.map(BASE + off, &bytes);
}

fn memory(frame: i32) -> FakeMemory {
    let mut m = FakeMemory::new("hash");
    m.add_module(MODULE, BASE);
    put(&mut m, FRAME, &[frame]);
    put(&mut m, PARTY_HP, &[100, 50, 0, 25]);
    put(&mut m, PARTY_MAX, &[100, 100, 100, 100]);
    put(&mut m, BATTLES, &[2]);
    put(&mut m, WIPES, &[0]);
    put(&mut m, ENEMY_HP, &[30, 40, 0, 0]);
    put(&mut m, ENEMY_MAX, &[60, 80, 1, 1]);
    put(&mut m, ENEMY_COUNT, &[2]);
    m
}

#[test]
fn battle_frame_gives_battle_mode() {
    let s = StateReader::new()
        .read(&memory(5), Some(&table()), 0)
        .unwrap();
    assert!(s.attached);
    assert_eq!(s.mode, Mode::Battle);
    assert_eq!(s.party.len(), 4);
    assert_eq!((s.party[1].hp, s.party[1].max_hp), (50, 100));
    assert_eq!(s.enemies.len(), 2);
    assert_eq!((s.enemies[1].hp, s.enemies[1].max_hp), (40, 80));
    assert_eq!(s.battles_won, Some(2));
}

#[test]
fn overworld_frame_gives_overworld_mode() {
    let s = StateReader::new()
        .read(&memory(3), Some(&table()), 0)
        .unwrap();
    assert_eq!(s.mode, Mode::Overworld);
}

#[test]
fn unknown_frame_gives_transition() {
    let s = StateReader::new()
        .read(&memory(9), Some(&table()), 0)
        .unwrap();
    assert_eq!(s.mode, Mode::Transition);
}

#[test]
fn stable_after_1000_ms_only() {
    let m = memory(5);
    let t = table();
    let mut r = StateReader::new();
    assert!(!r.read(&m, Some(&t), 0).unwrap().stable);
    assert!(!r.read(&m, Some(&t), 999).unwrap().stable);
    assert!(r.read(&m, Some(&t), 1000).unwrap().stable);
}

#[test]
fn frame_change_resets_stable() {
    let mut m = memory(5);
    let t = table();
    let mut r = StateReader::new();
    r.read(&m, Some(&t), 0).unwrap();
    assert!(r.read(&m, Some(&t), 1500).unwrap().stable);
    put(&mut m, FRAME, &[3]);
    assert!(!r.read(&m, Some(&t), 1600).unwrap().stable);
}

#[test]
fn out_of_range_hp_is_dropped() {
    let mut m = memory(5);
    put(&mut m, PARTY_HP, &[100, -7, 0, 25]);
    let s = StateReader::new().read(&m, Some(&table()), 0).unwrap();
    assert!(
        s.party.is_empty(),
        "an array with a bad item counts as missing"
    );
    assert_eq!(s.enemies.len(), 2, "other fields stay");
}

#[test]
fn out_of_range_frame_gives_unknown() {
    let m = memory(999);
    let s = StateReader::new().read(&m, Some(&table()), 0).unwrap();
    assert_eq!(s.mode, Mode::Unknown);
    assert!(!s.stable);
}

#[test]
fn no_table_gives_unknown_mode() {
    let s = StateReader::new().read(&memory(5), None, 0).unwrap();
    assert!(s.attached);
    assert_eq!(s.mode, Mode::Unknown);
    assert!(s.build.is_none());
}

#[test]
fn process_gone_is_an_error() {
    let mut m = memory(5);
    m.fail_with = Some(fazbotage_agent::memory::MemError::ProcessGone);
    assert!(StateReader::new().read(&m, Some(&table()), 0).is_err());
}

#[test]
fn battles_won_rise_gives_event() {
    let a = GameState {
        battles_won: Some(2),
        ..GameState::default()
    };
    let b = GameState {
        battles_won: Some(3),
        ..GameState::default()
    };
    assert_eq!(diff_events(&a, &b), vec![EventKind::BattleWon]);
}

#[test]
fn wipes_rise_gives_event() {
    let a = GameState {
        wipes: Some(0),
        ..GameState::default()
    };
    let b = GameState {
        wipes: Some(1),
        ..GameState::default()
    };
    assert_eq!(diff_events(&a, &b), vec![EventKind::Wipe]);
}

#[test]
fn missing_counter_gives_no_event() {
    let a = GameState {
        wipes: None,
        ..GameState::default()
    };
    let b = GameState {
        wipes: Some(4),
        ..GameState::default()
    };
    assert!(diff_events(&a, &b).is_empty());
}
