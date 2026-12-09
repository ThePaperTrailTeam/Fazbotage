# Phase 3: Economy and Counterplay Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Users earn Faz-Tokens by watch time and spend them on tiered effects. Cooldowns, mercy rules and shields balance the run, and each run ends with a recap.

**Architecture:** A pure `Economy` module in the bot decides each purchase from the balance, the tiers, the cooldowns and the mercy windows. It returns a decision and does not touch Discord or SQLite. SQLite stores the balances, the ledger, the pools and the sessions. The agent owns the shields, because the hotkey and the battle result live on the game PC.

**Tech Stack:** Phase 1 stack.

**Spec:** `docs/superpowers/specs/2026-12-09-fazbotage-design.md`

## Global Constraints

- All Phase 1 and Phase 2 constraints apply.
- Each minute, the bot gives `income_per_minute` to each non-bot user in the voice channel of the streamer, but only while the streamer has `self_stream` on. The streamer earns nothing.
- On a `Wipe` event, the bot gives `loss_bonus` to each user that earns at that moment.
- Every change to a balance writes one ledger row in the same SQLite transaction.
- The economy never sends an effect when the balance is too low, and a balance never goes below 0.
- If the agent returns any status other than `applied` or `shielded`, the bot refunds the full cost.

## economy.toml (the values from the design)

```toml
income_per_minute = 10
loss_bonus = 50
global_cooldown_s = 10
user_cooldown_s = 30
mercy_after_wipe_s = 30
mercy_categories = ["hp"]
pool_timeout_s = 120
shield_max = 3

[tiers]
cheap = 25
medium = 75
expensive = 200
ultimate = 1000

[effects.reverse_arrows]
tier = "cheap"
category = "input"
cooldown_s = 60
# Optional: cost = 30 overrides the tier price.
```

Each effect has `tier`, `category` (`input`, `overlay`, `hp`, `party`, `world`) and `cooldown_s`. `ultimate` effects need a pool. `randomize_party` and `hard_mode` are `ultimate` by default.

## Review Focus

1. Two users press the last-token button at the same moment. Expected: one purchase succeeds, the other gets "not enough Faz-Tokens", and the balance does not go below 0. Test in Task 2.
2. A pool times out. Expected: every contributor gets the full contribution back. Test in Task 4.
3. The agent is offline when a purchase arrives. Expected: the bot refunds, and no cooldown starts. Test in Task 3.
4. The streamer leaves the voice channel or stops the share. Expected: income stops on the next tick. Test in Task 1.
5. The bot restarts during a run. Expected: the open session continues from SQLite, and balances stay the same. Test in Task 6.

---

### Task 1: Watch-time income

**Files:**
- Create: `crates/bot/src/economy/config.rs`, `crates/bot/src/economy/income.rs`, `crates/bot/migrations/0002_economy.sql`, `config/economy.toml`
- Test: `crates/bot/tests/income.rs`, `crates/bot/tests/economy_config.rs`

**Interfaces:**
- Produces:
  - `pub struct EconomyConfig` with the fields of `economy.toml`, and `pub fn load_economy(text: &str) -> Result<EconomyConfig, ConfigError>`. The loader rejects an effect name that is not in `EffectId`, and an `ultimate` effect with no pool support.
  - Tables: `users(user_id TEXT PRIMARY KEY, balance INTEGER NOT NULL CHECK(balance >= 0), earned INTEGER, spent INTEGER, banned INTEGER DEFAULT 0)` and `ledger(id, user_id, delta, reason, created_at)`.
  - `pub struct VoiceMember { pub user_id: String, pub is_bot: bool }`
  - `pub fn earners(streamer_id: &str, streamer_streaming: bool, streamer_channel: Option<&str>, members: &[(String, VoiceMember)]) -> Vec<String>`. `members` pairs a channel ID with a member.
  - `pub async fn credit(db: &SqlitePool, user_ids: &[String], amount: i64, reason: &str) -> Result<()>`

- [ ] **Step 1: Write the failing tests:**
  - `same_channel_users_earn`
  - `other_channel_users_do_not_earn`
  - `bots_and_streamer_do_not_earn`
  - `no_stream_no_income`: this pins Review Focus 4.
  - `credit_writes_ledger_rows`
  - `economy_rejects_unknown_effect`
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot --test income --test economy_config`. Expected: FAIL.
- [ ] **Step 3: Implement the files.** The bot ticks each 60 s from the serenity cache of voice states. It reads `streamer_id` from `bot.toml`.
- [ ] **Step 4: Run** `cargo test -p fazbotage-bot`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: pay Faz-Tokens for watch time in the voice channel`

### Task 2: Purchase decision and atomic spend

**Files:**
- Create: `crates/bot/src/economy/decide.rs`, `crates/bot/src/economy/wallet.rs`
- Test: `crates/bot/tests/decide.rs`, `crates/bot/tests/wallet.rs`

**Interfaces:**
- Produces:
  - `pub struct Cooldowns { global_until: u64, user_until: HashMap<String, u64>, effect_until: HashMap<EffectId, u64>, mercy_until: u64 }`
  - `pub enum Deny { Paused, Banned, GlobalCooldown(u64), UserCooldown(u64), EffectCooldown(u64), Mercy(u64), NeedsPool, NotEnough { have: i64, need: i64 } }`
  - `pub fn decide(cfg: &EconomyConfig, cd: &Cooldowns, user: &UserRow, effect: EffectId, now_ms: u64, paused: bool) -> Result<i64, Deny>`. It returns the cost. The check order is `Paused`, `Banned`, `NeedsPool`, `Mercy`, `GlobalCooldown`, `EffectCooldown`, `UserCooldown`, `NotEnough`.
  - `pub fn start_cooldowns(cd: &mut Cooldowns, cfg, user_id, effect, now_ms)`
  - `pub async fn try_spend(db, user_id, amount, reason) -> Result<bool>`. One SQL statement: `UPDATE users SET balance = balance - ?, spent = spent + ? WHERE user_id = ? AND balance >= ?`. Then the ledger row, in one transaction.
  - `pub async fn refund(db, user_id, amount, reason) -> Result<()>`

- [ ] **Step 1: Write the failing tests:**
  - `cost_comes_from_tier`
  - `cost_override_wins`
  - Each `Deny` variant in its order (`mercy_blocks_hp_only`, `effect_cooldown_blocks`, and the rest).
  - `ultimate_needs_pool`
  - `concurrent_spend_never_negative`: 20 tasks spend from a balance of 100 at a cost of 25. Exactly 4 succeed. This pins Review Focus 1.
  - `refund_writes_ledger`
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot --test decide --test wallet`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** in two parts, each with its tests:
  - `feat: add the purchase decision with cooldowns and mercy`
  - `feat: add the atomic wallet spend and refund`

### Task 3: Connect the shop to the economy

**Files:**
- Modify: `crates/bot/src/commands.rs`, `crates/bot/src/main.rs`
- Create: `crates/bot/src/shop.rs`, plus `/balance` and `/leaderboard` in `commands.rs`
- Test: `crates/bot/tests/shop.rs`

**Interfaces:**
- Consumes: `decide`, `try_spend`, `refund` (Task 2) and `AgentLink::send` (Phase 1).
- Produces:
  - `pub async fn purchase(env: &ShopEnv, user_id: &str, req: EffectRequest) -> PurchaseOutcome`. `ShopEnv` holds the db, the config, the cooldowns, a `trait Sender` (the real one is `AgentLink`) and a clock.
  - `pub enum PurchaseOutcome { Applied { cost: i64 }, Shielded { cost: i64 }, Denied(Deny), Refunded(ResultStatus, Option<String>), AgentOffline }`. Cooldowns start only on `Applied` or `Shielded`.
  - `/shop` shows the cost and the tier on each button. `/balance` replies only to the user. `/leaderboard` lists the top 10 by `spent` and the top 10 by `balance`.
  - The feed posts `@user used <effect> (-<cost>)` on `Applied`, and `@user tried <effect>, but the streamer had a shield` on `Shielded`.

- [ ] **Step 1: Write the failing tests** with a fake `Sender`:
  - `applied_spends_and_starts_cooldown`
  - `rejected_refunds`
  - `offline_refunds_without_cooldown`: this pins Review Focus 3.
  - `shielded_keeps_cost`
  - `denied_spends_nothing`
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot --test shop`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: charge Faz-Tokens for shop purchases`

### Task 4: Pools for ULTIMATE effects

**Files:**
- Create: `crates/bot/src/economy/pool.rs`, `crates/bot/migrations/0003_pools.sql`
- Modify: `crates/bot/src/commands.rs` (`/pool start effect:<id>` and a "Chip in" button with amounts 25, 100 and 250)
- Test: `crates/bot/tests/pool.rs`

**Interfaces:**
- Produces:
  - Tables: `pools(id, effect, params, target, raised, status, created_at)` and `pool_shares(pool_id, user_id, amount)`.
  - `pub async fn open_pool(db, effect, params, target, now) -> Result<i64>`. The bot keeps at most one open pool for each effect.
  - `pub async fn chip_in(db, pool_id, user_id, amount) -> Result<PoolState>`. It spends through `try_spend` and caps the amount at the remaining target.
  - `pub enum PoolState { Open { raised, target }, Full }`
  - `pub async fn expire_pools(db, now, timeout_s) -> Result<Vec<i64>>`. It refunds each share and marks the pool `expired`.
  - When a pool is `Full`, the bot sends the effect. If the agent rejects it, the bot refunds each share.

- [ ] **Step 1: Write the failing tests:**
  - `chip_in_caps_at_target`
  - `full_pool_reports_full`
  - `expired_pool_refunds_every_share`: this pins Review Focus 2.
  - `second_pool_for_same_effect_is_refused`
  - `chip_in_without_tokens_fails`
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot --test pool`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: add pooled purchases for ULTIMATE effects`

### Task 5: Shields and the mercy trigger

**Files:**
- Modify: `crates/protocol/src/message.rs` (add `EventKind::ShieldEarned`, and `shields: u32` and `shield_armed: bool` in `GameStateMsg`), `crates/agent/src/runner.rs`, `crates/agent/src/input/hook_windows.rs` (register the shield hotkey), `crates/agent/src/config.rs` (`shield_hotkey`, default Ctrl+Alt+F11, and `shield_max`)
- Create: `crates/agent/src/shield.rs`
- Test: `crates/agent/tests/shield.rs`

**Interfaces:**
- Produces:
  - `pub struct Shields { count: u32, max: u32, armed: bool }` with `fn earn(&mut self) -> bool`, `fn arm(&mut self) -> bool` (false if `count` is 0), and `fn consume(&mut self) -> bool` (true if armed; it disarms and takes one from `count`).
  - `Runner::submit` calls `consume` after the kill switch check and before `validate`. On true, it returns `Shielded` and sends `ShieldUsed`.
  - A `BattleWon` event calls `earn` and sends `ShieldEarned`.
  - The bot sets `mercy_until = now + mercy_after_wipe_s` on each `Wipe` event, and credits `loss_bonus` to the current earners.

- [ ] **Step 1: Write the failing tests:**
  - `earn_caps_at_max`
  - `arm_needs_a_shield`
  - `armed_shield_blocks_next_request_only`
  - `killswitch_wins_over_shield`: the count stays the same.
  - `battle_won_earns_shield`
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test shield`. Expected: FAIL.
- [ ] **Step 3: Implement the files**, and add the bot wipe handler with a test `wipe_starts_mercy_and_pays_bonus` in `crates/bot/tests/shop.rs`.
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Commit** in two parts, each with its tests:
  - `feat: add streamer shields to the agent`
  - `feat: start mercy and pay the loss bonus on a wipe`

### Task 6: Run sessions and the recap

**Files:**
- Create: `crates/bot/src/session.rs`, `crates/bot/migrations/0004_sessions.sql`
- Modify: `crates/bot/src/commands.rs` (`/run start` and `/run end`, streamer or admin only)
- Test: `crates/bot/tests/session.rs`

**Interfaces:**
- Produces:
  - Tables: `runs(id, started_at, ended_at)`. `sabotages` gains `run_id` and `cost`. A new table `run_events(run_id, kind, created_at)`.
  - `pub async fn start_run(db, now) -> Result<i64>`. It refuses if a run is open.
  - `pub async fn current_run(db) -> Result<Option<i64>>`. It reads from SQLite, so a restart keeps the run.
  - `pub async fn end_run(db, now) -> Result<Recap>`
  - `pub struct Recap { duration_s, top_saboteurs: Vec<(String, i64)>, effects: Vec<(String, i64)>, deaths: i64, battles_won: i64, shields_used: i64, total_spent: i64 }`
  - `pub fn render_recap(r: &Recap) -> EmbedSpec`

- [ ] **Step 1: Write the failing tests:**
  - `start_twice_is_refused`
  - `recap_counts_only_this_run`
  - `recap_top_saboteurs_sorted_by_spent`
  - `open_run_survives_reconnect`: close and reopen the SQLite pool on the same file. This pins Review Focus 5.
  - `end_without_run_fails`
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot --test session`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: add run sessions with an end-of-run recap`
