# Phase 4: Polish Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Admins control the shop live, OBS shows incoming sabotages and shields, all values live in configuration files, and the README explains setup, Cheat Engine and new effects.

**Architecture:** The admin commands change a `ShopState` that the bot shares behind a lock, and they persist each change in SQLite. The agent serves a local page for an OBS browser source with Server-Sent Events. The economy and bounds checks keep their Phase 3 form.

**Tech Stack:** Phase 1 stack, plus `axum` for the OBS page.

**Spec:** `docs/superpowers/specs/2026-12-09-fazbotage-design.md`

## Global Constraints

- All earlier constraints apply.
- The OBS page listens on `127.0.0.1:7879` only.
- An admin is a member with the Manage Server permission or the role `admin_role_id` from `bot.toml`.
- A cost override must be from 1 to 100000. An override cannot make a non-ultimate effect need a pool.
- `economy.toml` can narrow a parameter bound but cannot widen it past the `protocol` bound. The loader rejects a wider bound.

## Review Focus

1. An admin pauses the shop while a pool is open. Expected: the pool stops taking tokens. When the pool times out, the bot refunds it. Test in Task 1.
2. An admin bans a user who has a share in an open pool. Expected: the share stays, and the user cannot chip in again. Test in Task 1.
3. The OBS page opens before the agent knows any state. Expected: the page shows "0 shields" and an empty list, not an error. Test in Task 2.
4. A user name in the feed holds HTML. Expected: the OBS page shows it as text. Test in Task 2.
5. A cost override persists over a bot restart. Expected: the bot loads it again. Test in Task 1.

---

### Task 1: Admin commands

**Files:**
- Create: `crates/bot/src/admin.rs`, `crates/bot/migrations/0005_admin.sql`
- Modify: `crates/bot/src/commands.rs`, `crates/bot/src/economy/decide.rs`
- Test: `crates/bot/tests/admin.rs`

**Interfaces:**
- Produces:
  - Table `cost_overrides(effect TEXT PRIMARY KEY, cost INTEGER)` and table `settings(key TEXT PRIMARY KEY, value TEXT)` for `paused`.
  - `pub struct ShopState { pub paused: bool, pub overrides: HashMap<EffectId, i64> }` with `async fn load(db) -> Result<ShopState>`
  - `pub async fn set_paused(db, state: &mut ShopState, on: bool)`
  - `pub async fn set_cost(db, state, effect, cost: i64) -> Result<(), AdminError>`
  - `pub async fn set_banned(db, user_id, on: bool)`
  - `pub async fn give(db, user_id, delta: i64, reason)`. It writes a ledger row and does not let the balance go below 0.
  - Commands: `/admin pause`, `/admin resume`, `/admin cost effect:<id> amount:<n>`, `/admin ban user:<@>`, `/admin unban user:<@>`, `/admin give user:<@> amount:<n>`. Each one posts a line to the feed.
  - `decide` reads `ShopState`. `chip_in` checks `paused` and `banned`.

- [ ] **Step 1: Write the failing tests:**
  - `paused_shop_denies_purchase`
  - `paused_shop_denies_chip_in`: this pins Review Focus 1.
  - `banned_user_cannot_chip_in_but_share_stays`: this pins Review Focus 2.
  - `cost_override_applies_now`
  - `cost_override_out_of_range_fails`
  - `overrides_reload_after_restart`: this pins Review Focus 5.
  - `give_negative_stops_at_zero`
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot --test admin`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: add admin commands for pause, costs, bans and grants`

### Task 2: OBS browser-source page

**Files:**
- Create: `crates/agent/src/obs/mod.rs`, `crates/agent/src/obs/page.html`
- Modify: `crates/agent/src/main.rs`, `crates/agent/src/runner.rs` (send `ObsEvent` on each request and status)
- Test: `crates/agent/tests/obs.rs`

**Interfaces:**
- Produces:
  - `pub enum ObsEvent { Incoming { by_user: String, effect: EffectId, status: ResultStatus }, Shields { count: u32, armed: bool }, Killswitch(bool) }`, serialized as JSON.
  - `pub async fn serve(addr: SocketAddr, rx: broadcast::Receiver<ObsEvent>, snapshot: Arc<RwLock<ObsSnapshot>>)`. `GET /` returns `page.html`. `GET /events` is an SSE stream that sends the snapshot first.
  - The page has a transparent background. It shows the last 5 sabotages for 8 s each and the shield count. It adds user text with `textContent` only.
  - The `run` command starts the page. The `--no-obs` flag turns it off.

- [ ] **Step 1: Write the failing tests:**
  - `serve_refuses_public_address`
  - `events_stream_starts_with_snapshot`: a fresh snapshot gives 0 shields. This pins Review Focus 3.
  - `incoming_event_reaches_stream`
  - `page_uses_text_content_only`: the `page.html` text has no `innerHTML`. This pins Review Focus 4.
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test obs`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** `cargo test --workspace`. On the VM, open `http://127.0.0.1:7879/` in a browser, then run `fazbotage-agent test`. Expected: each effect shows on the page.
- [ ] **Step 5: Commit** `feat: add the OBS browser-source page`

### Task 3: One configuration for all values

**Files:**
- Modify: `config/economy.toml` (add an optional `bounds` table for each effect and an optional `default` value for each parameter), `crates/bot/src/economy/config.rs`, `crates/bot/src/shop.rs` (the buttons use the defaults)
- Test: `crates/bot/tests/economy_config.rs`

**Interfaces:**
- Produces: `pub fn effective_bounds(cfg: &EconomyConfig, effect: EffectId, field: &str) -> (u32, u32)`. It is the intersection of the protocol bound and the configuration bound. The bot clamps `/sabotage` parameters to it. The agent still checks the protocol bound.

- [ ] **Step 1: Write the failing tests:**
  - `narrower_bound_is_used`
  - `wider_bound_is_rejected`
  - `default_outside_bound_is_rejected`
  - `shipped_economy_toml_loads`: this test only asks if the shipped file parses. It reads no values from it.
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot --test economy_config`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: read costs, bounds and defaults from economy.toml`

### Task 4: README and guides

**Files:**
- Create: `README.md` (full), `docs/cheat-engine.md`, `docs/adding-an-effect.md`

- [ ] **Step 1: Write `README.md`:** the banner, what Fazbotage does, the parts and how they connect, the requirements, the build, the Discord app setup (intents: Guilds, Guild Voice States, Guild Members), the configuration files, the run order, the full-screen share, test mode, the kill switch, shields, and the commands table.
- [ ] **Step 2: Write `docs/cheat-engine.md`:** attach to the game, find HP with "Exact value" and "Changed value" scans, find the pointer with "Pointer scan for this address", confirm it over two game restarts, copy the chain into `addresses.toml`, get the exe hash with `fazbotage-agent hash`, and check the result with `fazbotage-agent state`.
- [ ] **Step 3: Write `docs/adding-an-effect.md`:** the three places to change (the `protocol` variant and bounds, the agent effect file and factory line, and the `economy.toml` entry), with the `tv_static` effect as the example.
- [ ] **Step 4: Commit** each file in its own `docs:` commit.
