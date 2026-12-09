use std::collections::HashSet;

use fazbotage_agent::clock::FakeClock;
use fazbotage_agent::effect::Ctx;
use fazbotage_agent::factory::RealFactory;
use fazbotage_agent::game::GameWatcher;
use fazbotage_agent::memory::Memory;
use fazbotage_agent::memory::addresses::load_addresses;
use fazbotage_agent::memory::fake::{FakeMemory, SharedFake};
use fazbotage_agent::runner::Runner;
use fazbotage_protocol::effect::{EffectRequest, Slot, SwapParty};
use fazbotage_protocol::message::ResultStatus;

const BASE: u32 = 0x40_0000;
const FRAME: u32 = 0x100;
const PARTY_ID: u32 = 0x200;
const PARTY_HP: u32 = 0x220;
const PARTY_MAX: u32 = 0x240;
const ENEMY_HP: u32 = 0x300;
const ENEMY_MAX: u32 = 0x310;
const ENEMY_COUNT: u32 = 0x320;
const CHIP: u32 = 0x400;
const ENCOUNTER: u32 = 0x410;
const HARD: u32 = 0x414;
const BATTLE: i32 = 5;
const OVERWORLD: i32 = 3;

fn addresses(extra_fields: bool) -> String {
    let mut t = String::from(
        r#"
[builds.good]
label = "test"
module = "game.exe"
frame_battle = [5]
frame_overworld = [3]
party_id_range = [10, 25]
chip_none = -1
[builds.good.fields.frame]
chain = [0x100]
type = "i32"
range = [0, 200]
[builds.good.fields.party_id]
chain = [0x200]
type = "i32"
range = [0, 100]
count = 4
stride = 4
[builds.good.fields.party_hp]
chain = [0x220]
type = "i32"
range = [0, 9999]
count = 4
stride = 4
[builds.good.fields.party_max_hp]
chain = [0x240]
type = "i32"
range = [1, 9999]
count = 4
stride = 4
[builds.good.fields.enemy_hp]
chain = [0x300]
type = "i32"
range = [0, 99999]
count = 4
stride = 4
[builds.good.fields.enemy_max_hp]
chain = [0x310]
type = "i32"
range = [0, 99999]
count = 4
stride = 4
[builds.good.fields.enemy_count]
chain = [0x320]
type = "i32"
range = [0, 4]
[builds.good.fields.chip]
chain = [0x400]
type = "i32"
range = [-1, 100]
count = 4
stride = 4
"#,
    );
    if extra_fields {
        t.push_str(
            r#"
[builds.good.fields.encounter_counter]
chain = [0x410]
type = "i32"
range = [0, 10000]
[builds.good.fields.hard_mode]
chain = [0x414]
type = "i32"
range = [0, 1]
"#,
        );
    }
    t
}

fn put(m: &SharedFake, off: u32, vals: &[i32]) {
    let bytes: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
    m.with(|f| f.map(BASE + off, &bytes));
}

fn get(m: &SharedFake, off: u32, n: usize) -> Vec<i32> {
    let mut buf = vec![0u8; n * 4];
    m.read(BASE + off, &mut buf).unwrap();
    buf.chunks(4)
        .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn memory(hash: &str, frame: i32) -> SharedFake {
    let mut f = FakeMemory::new(hash);
    f.add_module("game.exe", BASE);
    let m = SharedFake::new(f);
    put(&m, FRAME, &[frame]);
    put(&m, PARTY_ID, &[1, 2, 3, 4]);
    put(&m, PARTY_HP, &[100, 80, 60, 1]);
    put(&m, PARTY_MAX, &[100, 120, 140, 160]);
    put(&m, ENEMY_HP, &[50, 0, 0, 0]);
    put(&m, ENEMY_MAX, &[300, 200, 0, 0]);
    put(&m, ENEMY_COUNT, &[2]);
    put(&m, CHIP, &[7, -1, 3, -1]);
    put(&m, ENCOUNTER, &[400]);
    put(&m, HARD, &[0]);
    m
}

struct Rig {
    mem: SharedFake,
    runner: Runner,
    ctx: Ctx,
    next: u64,
}

impl Rig {
    fn new(mem: SharedFake, extra_fields: bool, stable: bool) -> Rig {
        let tables = load_addresses(&addresses(extra_fields)).unwrap();
        let shared = mem.clone();
        let mut watcher = GameWatcher::new(
            Box::new(move || Some(Box::new(shared.clone()) as Box<dyn Memory>)),
            tables,
        );
        watcher.poll(0);
        if stable {
            watcher.poll(1000);
        }
        let runner = Runner::new(
            Box::new(RealFactory::new(None, "a".into(), "b".into())),
            Box::new(FakeClock::new(0)),
        );
        Rig {
            mem,
            runner,
            ctx: Ctx {
                game: Some(watcher),
                ..Ctx::default()
            },
            next: 0,
        }
    }

    fn run(&mut self, req: EffectRequest) -> (ResultStatus, Option<String>) {
        self.next += 1;
        let r = self.runner.submit(self.next, req, u64::MAX, &mut self.ctx);
        // State effects are instant. One tick ends them.
        self.runner.tick(&mut self.ctx);
        r
    }

    fn repoll(&mut self, at: u64) {
        let g = self.ctx.game.as_mut().unwrap();
        g.poll(at);
    }
}

fn slot(s: u32) -> Slot {
    Slot { slot: s }
}

#[test]
fn heal_enemy_sets_hp_to_max() {
    let mut r = Rig::new(memory("good", BATTLE), false, true);
    assert_eq!(
        r.run(EffectRequest::HealEnemy(slot(0))),
        (ResultStatus::Applied, None)
    );
    assert_eq!(get(&r.mem, ENEMY_HP, 1), vec![300]);
}

#[test]
fn heal_dead_enemy_is_invalid() {
    let mut r = Rig::new(memory("good", BATTLE), false, true);
    assert_eq!(
        r.run(EffectRequest::HealEnemy(slot(1))).0,
        ResultStatus::InvalidState
    );
    assert_eq!(get(&r.mem, ENEMY_HP, 2), vec![50, 0]);
}

#[test]
fn heal_missing_enemy_slot_is_invalid() {
    let mut r = Rig::new(memory("good", BATTLE), false, true);
    assert_eq!(
        r.run(EffectRequest::HealEnemy(slot(3))).0,
        ResultStatus::InvalidState
    );
}

#[test]
fn one_hp_sets_one() {
    let mut r = Rig::new(memory("good", BATTLE), false, true);
    assert_eq!(
        r.run(EffectRequest::OneHp(slot(2))).0,
        ResultStatus::Applied
    );
    assert_eq!(get(&r.mem, PARTY_HP, 4), vec![100, 80, 1, 1]);
}

#[test]
fn one_hp_on_member_at_one_is_invalid() {
    let mut r = Rig::new(memory("good", BATTLE), false, true);
    assert_eq!(
        r.run(EffectRequest::OneHp(slot(3))).0,
        ResultStatus::InvalidState
    );
}

#[test]
fn state_effect_in_wrong_mode_is_invalid() {
    let mut r = Rig::new(memory("good", OVERWORLD), false, true);
    let (status, reason) = r.run(EffectRequest::HealEnemy(slot(0)));
    assert_eq!(status, ResultStatus::InvalidState);
    assert!(reason.unwrap().contains("battle"));
    let mut r = Rig::new(memory("good", BATTLE), false, true);
    assert_eq!(
        r.run(EffectRequest::SwapParty(SwapParty { a: 0, b: 1 })).0,
        ResultStatus::InvalidState
    );
}

#[test]
fn unstable_state_is_invalid() {
    let mut r = Rig::new(memory("good", BATTLE), false, false);
    let (status, reason) = r.run(EffectRequest::HealEnemy(slot(0)));
    assert_eq!(status, ResultStatus::InvalidState);
    assert!(reason.unwrap().contains("transition"));
    assert_eq!(get(&r.mem, ENEMY_HP, 1), vec![50]);
}

#[test]
fn frame_change_before_write_aborts() {
    let mut r = Rig::new(memory("good", BATTLE), false, true);
    // The game leaves the battle after the last snapshot.
    put(&r.mem, FRAME, &[9]);
    let (status, reason) = r.run(EffectRequest::HealEnemy(slot(0)));
    assert_eq!(status, ResultStatus::InvalidState);
    assert!(reason.unwrap().contains("changed screen"));
    assert_eq!(get(&r.mem, ENEMY_HP, 1), vec![50]);
}

#[test]
fn swap_party_swaps_three_fields() {
    let mut r = Rig::new(memory("good", OVERWORLD), false, true);
    assert_eq!(
        r.run(EffectRequest::SwapParty(SwapParty { a: 0, b: 2 })).0,
        ResultStatus::Applied
    );
    assert_eq!(get(&r.mem, PARTY_ID, 4), vec![3, 2, 1, 4]);
    assert_eq!(get(&r.mem, PARTY_HP, 4), vec![60, 80, 100, 1]);
    assert_eq!(get(&r.mem, PARTY_MAX, 4), vec![140, 120, 100, 160]);
}

#[test]
fn swap_same_slot_is_rejected() {
    let mut r = Rig::new(memory("good", OVERWORLD), false, true);
    assert_eq!(
        r.run(EffectRequest::SwapParty(SwapParty { a: 1, b: 1 })).0,
        ResultStatus::Rejected
    );
}

#[test]
fn unequip_chip_writes_chip_none() {
    let mut r = Rig::new(memory("good", OVERWORLD), false, true);
    assert_eq!(
        r.run(EffectRequest::UnequipChip(slot(2))).0,
        ResultStatus::Applied
    );
    assert_eq!(get(&r.mem, CHIP, 4), vec![7, -1, -1, -1]);
    assert_eq!(
        r.run(EffectRequest::UnequipChip(slot(1))).0,
        ResultStatus::InvalidState
    );
}

#[test]
fn randomize_party_ids_are_distinct_and_in_range() {
    let mut r = Rig::new(memory("good", OVERWORLD), false, true);
    for i in 0..200 {
        assert_eq!(
            r.run(EffectRequest::RandomizeParty).0,
            ResultStatus::Applied,
            "run {i}"
        );
        let ids = get(&r.mem, PARTY_ID, 4);
        let set: HashSet<i32> = ids.iter().copied().collect();
        assert_eq!(set.len(), 4, "run {i}: {ids:?}");
        assert!(
            ids.iter().all(|id| (10..=25).contains(id)),
            "run {i}: {ids:?}"
        );
        // The next snapshot must see the new party.
        r.repoll(2000 + i);
    }
    assert_eq!(
        get(&r.mem, PARTY_HP, 4),
        vec![100, 120, 140, 160],
        "full HP"
    );
}

#[test]
fn readback_mismatch_is_invalid() {
    let mut r = Rig::new(memory("good", BATTLE), false, true);
    r.mem.with(|f| f.drop_writes = true);
    let (status, reason) = r.run(EffectRequest::OneHp(slot(0)));
    assert_eq!(status, ResultStatus::InvalidState);
    assert!(reason.unwrap().contains("did not change"));
}

#[test]
fn missing_field_disables_only_its_effect() {
    let mut r = Rig::new(memory("good", OVERWORLD), false, true);
    let (status, reason) = r.run(EffectRequest::ForceEncounter);
    assert_eq!(status, ResultStatus::InvalidState);
    assert!(reason.unwrap().contains("encounter_counter"));
    assert_eq!(
        r.run(EffectRequest::UnequipChip(slot(0))).0,
        ResultStatus::Applied
    );
}

#[test]
fn force_encounter_and_hard_mode_write() {
    let mut r = Rig::new(memory("good", OVERWORLD), true, true);
    assert_eq!(
        r.run(EffectRequest::ForceEncounter).0,
        ResultStatus::Applied
    );
    assert_eq!(get(&r.mem, ENCOUNTER, 1), vec![0]);
    assert_eq!(r.run(EffectRequest::HardMode).0, ResultStatus::Applied);
    assert_eq!(get(&r.mem, HARD, 1), vec![1]);
    r.repoll(3000);
    assert_eq!(r.run(EffectRequest::HardMode).0, ResultStatus::InvalidState);
}

#[test]
fn unknown_build_is_invalid_with_reason() {
    let mut r = Rig::new(memory("other-build", BATTLE), false, true);
    assert_eq!(
        r.run(EffectRequest::HealEnemy(slot(0))),
        (
            ResultStatus::InvalidState,
            Some("unknown_game_build".into())
        )
    );
    assert_eq!(get(&r.mem, ENEMY_HP, 1), vec![50]);
}

#[test]
fn game_not_running_is_invalid() {
    let tables = load_addresses(&addresses(false)).unwrap();
    let mut watcher = GameWatcher::new(Box::new(|| None), tables);
    watcher.poll(0);
    let mut ctx = Ctx {
        game: Some(watcher),
        ..Ctx::default()
    };
    let mut runner = Runner::new(
        Box::new(RealFactory::new(None, "a".into(), "b".into())),
        Box::new(FakeClock::new(0)),
    );
    assert_eq!(
        runner
            .submit(1, EffectRequest::HardMode, u64::MAX, &mut ctx)
            .0,
        ResultStatus::InvalidState
    );
}
