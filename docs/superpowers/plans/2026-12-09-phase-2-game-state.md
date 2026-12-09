# Phase 2: Game-State Effects Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The agent reads and writes FNaF World memory through address tables. Seven state effects use it, and the bot shows a live state embed.

**Architecture:** A `Memory` trait hides the process. The Windows version uses `ReadProcessMemory`. The test version is a byte map. A resolver walks pointer chains from `addresses.toml`. A `GameState` reader builds a snapshot each 250 ms. Each state effect checks the snapshot, reads, checks ranges, writes, and reads back.

**Tech Stack:** Phase 1 stack, plus `sha2` for the exe hash.

**Spec:** `docs/superpowers/specs/2026-12-09-fazbotage-design.md`

## Global Constraints

- All Phase 1 constraints apply.
- FNaF World is a 32-bit process. Pointers in a chain are 4 bytes. The agent is 64-bit and reads the process through WoW64.
- The agent hashes the game exe with SHA-256. The address table key is that hash in lowercase hex.
- With no matching table, every state effect returns `invalid_state` with the reason `unknown_game_build`. Input and overlay effects still operate.
- A state effect writes only when the snapshot is `Stable`. `Stable` means the frame value did not change for 1000 ms.
- The agent reads back each value that it writes. A mismatch logs an error, and the effect returns `invalid_state`.

## Address file format

```toml
# One table for each exe hash.
[builds.<sha256>]
label = "Steam 1.2"
module = "FNaF World.exe"

[builds.<sha256>.fields.frame]
chain = [0x0005A0C4, 0x1C, 0x8]   # first entry: offset from module base
type = "i32"                        # i32 | u8 | f64
range = [0, 200]

[builds.<sha256>.fields.party_hp]
chain = [0x0005A0C4, 0x40, 0x10]
type = "i32"
range = [0, 9999]
count = 8          # optional: an array
stride = 4         # the step on the last offset
```

The fields are: `frame`, `in_battle`, `turn`, `hard_mode`, `party_id`, `party_hp`, `party_max_hp`, `enemy_hp`, `enemy_max_hp`, `enemy_count`, `chip`, `encounter_counter`, `battles_won`, `wipes`.
`frame_battle` (list of i32) and `frame_overworld` (list of i32) name the frame values for each mode.
`party_id_range` and `chip_none` (the value of an empty chip slot) are build values.
A missing field disables only the effects that need it.

## Review Focus

1. The game closes while an effect writes. Expected: the read fails, the effect returns `invalid_state`, and the agent detaches and polls for the process again. Test in Task 2.
2. A pointer in the chain is null or points to unmapped memory. Expected: the read returns `MemError::BadPointer` and nothing writes. Test in Task 2.
3. A read value is outside its `range`, for example after a game update. Expected: the snapshot marks the field `Invalid`, and the effects that need it return `invalid_state`. Test in Task 3.
4. The frame changes between the check and the write. Expected: the effect reads `frame` again just before it writes and aborts on a change. Test in Task 4.
5. `randomize_party` picks two of the same character. Expected: the effect picks distinct IDs. Test in Task 4.

---

### Task 1: Memory trait, resolver and address file

**Files:**
- Create: `crates/agent/src/memory/mod.rs`, `memory/fake.rs`, `memory/resolver.rs`, `memory/addresses.rs`, `config/addresses.example.toml`
- Test: `crates/agent/tests/memory_resolver.rs`, `crates/agent/tests/addresses.rs`

**Interfaces:**
- Produces:
  - `pub trait Memory: Send { fn module_base(&self, name: &str) -> Result<u32, MemError>; fn read(&self, addr: u32, buf: &mut [u8]) -> Result<(), MemError>; fn write(&mut self, addr: u32, data: &[u8]) -> Result<(), MemError>; fn exe_hash(&self) -> Result<String, MemError>; }`
  - `pub enum MemError { NotAttached, BadPointer(u32), ReadFailed(u32), WriteFailed(u32), ProcessGone }`
  - `pub struct FakeMemory` with `fn new(hash: &str) -> Self`, `fn map(&mut self, addr: u32, bytes: &[u8])` and `fn add_module(&mut self, name: &str, base: u32)`.
  - `pub enum FieldType { I32, U8, F64 }` and `pub struct FieldDef { chain: Vec<u32>, ty: FieldType, range: (f64, f64), count: u32, stride: u32 }`
  - `pub struct BuildTable { label, module, fields: HashMap<String, FieldDef>, frame_battle: Vec<i32>, frame_overworld: Vec<i32>, party_id_range: (i32, i32), chip_none: i32 }`
  - `pub fn load_addresses(text: &str) -> Result<HashMap<String, BuildTable>, ConfigError>`
  - `pub fn resolve(mem: &dyn Memory, module: &str, def: &FieldDef, index: u32) -> Result<u32, MemError>`. The address is `base + chain[0]`. For each later offset except the last, read a u32 and add the offset. A null pointer gives `BadPointer`. The last offset adds `index * stride`.
  - `pub fn read_value(..) -> Result<f64, MemError>` and `pub fn write_value(.., v: f64) -> Result<(), MemError>`

- [ ] **Step 1: Write the failing tests:**
  - `resolves_three_level_chain`
  - `null_pointer_is_bad_pointer`
  - `unmapped_read_fails`
  - `array_index_uses_stride`
  - `f64_and_u8_round_trip`
  - `address_file_parses_hex_and_count`
  - `address_file_rejects_unknown_type`
  - `missing_field_is_allowed`

  Build each address text and each FakeMemory inside the test.
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test memory_resolver --test addresses`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `feat: add the memory trait and the pointer-chain resolver`

### Task 2: Windows process memory and a fake game for the VM

**Files:**
- Create: `crates/agent/src/memory/windows.rs`, `crates/fakegame/Cargo.toml`, `crates/fakegame/src/main.rs`
- Test: `crates/agent/tests/memory_attach.rs` (only the platform-free `Attacher` logic)

**Interfaces:**
- Produces:
  - `pub struct ProcessMemory`, which implements `Memory`. It uses `OpenProcess(PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_LIMITED_INFORMATION)`, `CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32)` for the module base, and `QueryFullProcessImageNameW` with SHA-256 for the hash. Any failed call after the process exits gives `ProcessGone`.
  - `pub struct Attacher<M>` with `fn poll(&mut self, find: impl Fn() -> Option<M>) -> Option<&mut M>`. It drops the handle on `ProcessGone` and tries again on the next poll.
  - `fakegame.exe` is a 32-bit Windows test program, built for `i686-pc-windows-msvc`. It holds the Task 1 layout in a static struct behind two pointers. It prints the struct address and changes the frame value with the keys 1, 2 and 3. It exists only to test the memory path in the VM. It ships with an address table that matches it.

- [ ] **Step 1: Write the failing tests:** `attacher_drops_handle_on_process_gone` and `attacher_reattaches_on_next_poll` (fake memory that returns `ProcessGone` once). These pin Review Focus 1.
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test memory_attach`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** the tests, `cargo xwin build -p fazbotage-agent --target x86_64-pc-windows-msvc`, and `cargo xwin build -p fazbotage-fakegame --target i686-pc-windows-msvc`. On the VM, run `fakegame.exe`, then `fazbotage-agent state --process fakegame.exe`. Expected: the printed state matches the fake game, and it changes when you press 1, 2 or 3.
- [ ] **Step 5: Commit** `feat: add Windows process memory and the fake game`

### Task 3: Game-state reader

**Files:**
- Create: `crates/agent/src/state.rs`
- Modify: `crates/protocol/src/message.rs` (add `AgentMsg::State(GameStateMsg)`)
- Test: `crates/agent/tests/state.rs`, `crates/protocol/tests/message.rs`

**Interfaces:**
- Produces:
  - `pub enum Mode { Battle, Overworld, Transition, Unknown }`
  - `pub struct PartyMember { pub id: i32, pub hp: i32, pub max_hp: i32 }`
  - `pub struct GameState { pub attached: bool, pub build: Option<String>, pub mode: Mode, pub stable: bool, pub turn: Option<i32>, pub hard_mode: Option<bool>, pub party: Vec<PartyMember>, pub enemies: Vec<(i32, i32)>, pub chips: Vec<i32>, pub battles_won: Option<i32>, pub wipes: Option<i32> }`. It derives `Serialize`, and `GameStateMsg` is the same struct in `protocol`.
  - `pub struct StateReader` with `fn read(&mut self, mem: &dyn Memory, table: &BuildTable, now_ms: u64) -> GameState`. A field outside its `range` counts as missing. A `frame` that is in neither list gives `Transition`. `stable` is true when the frame value did not change for 1000 ms.
  - `pub fn diff_events(prev: &GameState, next: &GameState) -> Vec<EventKind>`. A rise in `battles_won` gives `BattleWon`. A rise in `wipes` gives `Wipe`.

- [ ] **Step 1: Write the failing tests:**
  - `battle_frame_gives_battle_mode`
  - `unknown_frame_gives_transition`
  - `stable_after_1000_ms_only`
  - `out_of_range_hp_is_dropped`: this pins Review Focus 3.
  - `no_table_gives_unknown_mode`
  - `battles_won_rise_gives_event`
  - `wipes_rise_gives_event`
  - `state_msg_round_trips`
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test state`. Expected: FAIL.
- [ ] **Step 3: Implement `state.rs`.** The agent main loop reads the state each 250 ms, sends `State` each 1000 ms, and sends the events from `diff_events` at once.
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: read the game state from memory`

### Task 4: State effects

**Files:**
- Modify: `crates/protocol/src/effect.rs` (add the seven IDs and their bounds)
- Create: `crates/agent/src/effects/state/{heal_enemy,one_hp,swap_party,unequip_chip,randomize_party,force_encounter,hard_mode}.rs`, `crates/agent/src/effects/state/guard.rs`
- Test: `crates/agent/tests/state_effects.rs`, `crates/protocol/tests/effect.rs`

**Interfaces:**
- Consumes: `Memory`, `resolve`, `read_value`, `write_value` (Task 1) and `GameState` (Task 3). Phase 1 `Ctx` gains `mem: Option<&mut dyn Memory>`, `table: Option<&BuildTable>` and `state: GameState`.
- Produces these allowlist entries. All are instant, with duration 0.

| EffectId | Params | Bounds | Mode |
|---|---|---|---|
| `heal_enemy` | `slot` | 0..=3 | Battle |
| `one_hp` | `slot` | 0..=3 | Battle |
| `swap_party` | `a`, `b` | 0..=7, a != b | Overworld |
| `unequip_chip` | `slot` | 0..=3 | Overworld |
| `randomize_party` | none | | Overworld |
| `force_encounter` | none | | Overworld |
| `hard_mode` | none | | Overworld |

  - `pub fn guarded_write(ctx: &mut Ctx, field: &str, index: u32, value: f64) -> Result<(), Reject>`. It checks that `state.stable` is true, reads `frame` again, writes, reads back, and compares. On any failure it returns `Reject::InvalidState(reason)`.
  - `heal_enemy` writes `enemy_max_hp` to `enemy_hp`.
  - `one_hp` writes 1 to `party_hp` only if that member has more than 1 HP.
  - `swap_party` swaps `party_id`, `party_hp` and `party_max_hp` of the two slots.
  - `unequip_chip` writes `chip_none`.
  - `randomize_party` writes 8 distinct IDs from `party_id_range` and sets each HP to its max.
  - `force_encounter` writes 0 to `encounter_counter`.
  - `hard_mode` writes 1 to `hard_mode`.
  - `heal_enemy` does not heal a dead enemy (hp 0). It returns `invalid_state` for it.

- [ ] **Step 1: Write the failing tests** (FakeMemory plus a sample table, built in the test):
  - `heal_enemy_sets_hp_to_max`
  - `heal_dead_enemy_is_invalid`
  - `one_hp_sets_one`
  - `state_effect_in_wrong_mode_is_invalid`
  - `unstable_state_is_invalid`
  - `frame_change_before_write_aborts`: this pins Review Focus 4.
  - `swap_party_swaps_three_fields`
  - `swap_same_slot_is_rejected`
  - `randomize_party_ids_are_distinct_and_in_range`: run 200 times. This pins Review Focus 5.
  - `readback_mismatch_is_invalid`: FakeMemory drops writes.
  - `missing_field_disables_only_its_effect`
  - `unknown_build_is_invalid_with_reason`
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test state_effects`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** `cargo test --workspace`. On the VM, run each effect with `fazbotage-agent test --effect <id> --process fakegame.exe`. Expected: the fake game shows the new values.
- [ ] **Step 5: Commit** in two parts, each with its tests:
  - `feat: add the guarded memory write`
  - `feat: add the seven game-state effects`

### Task 5: Live state embed in Discord

**Files:**
- Create: `crates/bot/src/state_embed.rs`
- Modify: `crates/bot/src/main.rs`, `config/bot.example.toml` (add `state_channel_id` and `state_embed_interval_s = 5`)
- Test: `crates/bot/tests/state_embed.rs`

**Interfaces:**
- Consumes: `AgentMsg::State` from `AgentLink::events()`.
- Produces: `pub fn render_state(state: &GameStateMsg) -> EmbedSpec` (title, color and fields). `EmbedSpec` is a plain struct, so the test needs no Discord. The bot posts one message and edits it at most each `state_embed_interval_s`. The title is "In battle", "Overworld", "Loading" or "Game not attached". Each party member shows an HP bar of 10 characters.

- [ ] **Step 1: Write the failing tests:**
  - `battle_state_shows_party_and_enemies`
  - `hp_bar_rounds_down`: 15 of 100 gives 1 full block of 10.
  - `not_attached_shows_hint`
  - `zero_max_hp_does_not_divide_by_zero`
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot --test state_embed`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: post a live game-state embed to Discord`
