# Phase 1: Input and Overlay Effects Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Discord users trigger input and overlay effects on the game PC through an authenticated local link. The streamer can also run every effect locally in a test mode.

**Architecture:** A Rust workspace has three crates. `protocol` holds the allowlist, the parameter checks and the messages. `agent` runs on Windows. It has a platform-free core (runner, filters, renderers) and thin Win32 glue under `cfg(windows)`. `bot` runs the Discord commands and a WebSocket server on `127.0.0.1`.

**Tech Stack:** Rust 1.100, serde, serde_json, toml, thiserror, hmac, sha2, rand, tokio, tokio-tungstenite, futures-util, clap, tracing, windows, poise, sqlx (sqlite). Check each crate API with Context7 before you use it.

**Spec:** `docs/superpowers/specs/2026-12-09-fazbotage-design.md`

## Global Constraints

- Write all text in ASD-STE100 Simplified Technical English. Do not use an em-dash or an emoji.
- One commit does one step. Code and its tests go in the same commit. Documentation goes in a different commit.
- The bot listens on `127.0.0.1` only.
- `PROTOCOL_VERSION` is `1`.
- The shared secret has a minimum length of 32 bytes. The agent and the bot refuse to start with a shorter secret.
- Each message type and each parameter struct uses `#[serde(deny_unknown_fields)]`.
- The kill switch default is Ctrl+Alt+F12.
- The agent target is `x86_64-pc-windows-msvc`. Build it on the Mac with `cargo xwin build -p fazbotage-agent --target x86_64-pc-windows-msvc`.
- Win32 code lives only in files under `cfg(windows)`. All other code builds and tests on macOS.
- The repository holds no art or sound from the game. `assets/` is in `.gitignore`.

## Decisions in this plan

- Phase 1 ships a minimal bot: `/shop` buttons, `/sabotage`, a feed channel, and a SQLite log. Effects cost nothing in Phase 1. Points, cooldowns other than one global cooldown, and tiers come in Phase 3.
- A second request for an effect that is already active returns `rejected` with the reason `already_active`.
- Input effects change the keyboard only. Mouse effects are out of Phase 1.
- Arrow effects also apply to W, A, S and D.

## Effect allowlist and parameter bounds

| EffectId (wire name) | Parameters | Bounds |
|---|---|---|
| `reverse_arrows` | `duration_s` | 5..=60 |
| `lock_key` | `key`, `duration_s` | key in {Up, Down, Left, Right, W, A, S, D, Enter, Space}; 5..=30 |
| `input_delay` | `delay_ms`, `duration_s` | 100..=800; 5..=30 |
| `tv_static` | `intensity`, `duration_s` | 1..=3; 3..=20 |
| `screen_shake` | `strength`, `duration_s` | 1..=3; 2..=10 |
| `low_battery` | `duration_s` | 5..=30 |
| `jumpscare` | none | fixed 1200 ms |

## Review Focus

1. The kill switch fires while a synthesized key is down. Expected: the agent sends a key-up for each key it holds, so no key stays stuck. Test in Task 5.
2. The bot disconnects while an effect is active. Expected: the effect runs to its end and reverts, and the kill switch still operates. Test in Task 3.
3. A request arrives after `expires_at`. Expected: `expired`, and nothing applies. Test in Task 3.
4. The game window is missing or minimized at `screen_shake`. Expected: `invalid_state`, and no window moves. Test in Task 7.
5. The hook sees its own injected events. Expected: the hook passes events with the tag `INJECT_TAG` through unchanged, so no loop starts. Test in Task 5.

---

### Task 1: Workspace and protocol types

**Files:**
- Create: `Cargo.toml` (workspace), `.gitignore`, `crates/protocol/Cargo.toml`, `crates/protocol/src/lib.rs`, `crates/protocol/src/effect.rs`, `crates/protocol/src/message.rs`
- Test: `crates/protocol/tests/effect.rs`, `crates/protocol/tests/message.rs`

**Interfaces:**
- Produces:
  - `pub const PROTOCOL_VERSION: u32 = 1;`
  - `pub enum EffectId { ReverseArrows, LockKey, InputDelay, TvStatic, ScreenShake, LowBattery, Jumpscare }` with `serde(rename_all = "snake_case")` and `fn all() -> &'static [EffectId]`.
  - `pub enum Key { Up, Down, Left, Right, W, A, S, D, Enter, Space }`
  - `pub enum EffectRequest` with `serde(tag = "effect", content = "params")`, one variant per row of the allowlist table, each with a params struct.
  - `impl EffectRequest { pub fn id(&self) -> EffectId; pub fn validate(&self) -> Result<(), ParamError>; pub fn duration(&self) -> Duration }`
  - `pub enum ParamError { OutOfRange { field: &'static str, min: u32, max: u32, got: u32 } }`
  - `pub enum ResultStatus { Applied, Rejected, InvalidState, Shielded, Killswitch, Expired }`
  - `pub enum EventKind { BattleWon, Wipe, ShieldUsed, KillswitchOn, KillswitchOff }`
  - `pub enum BotMsg { Challenge { nonce: String }, EffectRequest { req_id: u64, request: EffectRequest, by_user: String, expires_at: u64 }, Ping }` with `serde(tag = "type", rename_all = "snake_case")`. `expires_at` is Unix milliseconds.
  - `pub enum AgentMsg { Auth { hmac: String, protocol_version: u32 }, EffectResult { req_id: u64, status: ResultStatus, reason: Option<String> }, EffectEnded { req_id: u64 }, Event { kind: EventKind }, Pong }`

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn reverse_arrows_rejects_duration_above_60() {
    let r = EffectRequest::ReverseArrows(ReverseArrows { duration_s: 61 });
    assert_eq!(r.validate(), Err(ParamError::OutOfRange { field: "duration_s", min: 5, max: 60, got: 61 }));
}
#[test] fn input_delay_accepts_bounds() { /* delay_ms 100 and 800, duration_s 5 and 30 all Ok */ }
#[test] fn jumpscare_duration_is_1200_ms() { assert_eq!(EffectRequest::Jumpscare.duration(), Duration::from_millis(1200)); }
#[test] fn every_effect_id_has_a_request_variant() { /* for id in EffectId::all(): a sample request has .id() == id */ }
#[test] fn unknown_effect_name_fails_to_parse() {
    assert!(serde_json::from_str::<BotMsg>(r#"{"type":"effect_request","req_id":1,"request":{"effect":"rm_rf","params":{}},"by_user":"u","expires_at":0}"#).is_err());
}
#[test] fn unknown_field_fails_to_parse() { /* reverse_arrows params with an extra "cmd" field: is_err() */ }
#[test] fn lock_key_rejects_key_outside_allowlist() { /* "key":"F4" fails to parse */ }
#[test] fn bot_msg_round_trips() { /* serialize then parse each BotMsg variant: equal */ }
```

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test -p fazbotage-protocol`
Expected: compile errors for the missing types.

- [ ] **Step 3: Implement the types in `effect.rs` and `message.rs`**

Put the bounds in one `const` table in `effect.rs`. `validate` reads that table, so the bounds exist in one place.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p fazbotage-protocol`
Expected: all pass.

- [ ] **Step 5: Commit**

`git commit -m "feat: add the protocol crate with the effect allowlist"`

### Task 2: Challenge-response auth

**Files:**
- Create: `crates/protocol/src/auth.rs`
- Test: `crates/protocol/tests/auth.rs`

**Interfaces:**
- Produces:
  - `pub struct Secret(Vec<u8>)` with `pub fn new(bytes: Vec<u8>) -> Result<Secret, AuthError>`, which rejects fewer than 32 bytes.
  - `pub fn new_nonce() -> String` gives 32 random bytes as hex.
  - `pub fn sign(secret: &Secret, nonce: &str) -> String` gives HMAC-SHA256 as hex.
  - `pub fn verify(secret: &Secret, nonce: &str, hmac_hex: &str) -> bool` uses the constant-time compare of the `hmac` crate.

- [ ] **Step 1: Write the failing tests**: `short_secret_is_rejected` (31 bytes is Err, 32 is Ok), `sign_then_verify_is_true`, `wrong_secret_fails`, `other_nonce_fails`, `bad_hex_fails` (`verify(.., "zz")` is false and does not panic), and `nonces_differ`.
- [ ] **Step 2: Run** `cargo test -p fazbotage-protocol auth`. Expected: FAIL.
- [ ] **Step 3: Implement `auth.rs`.**
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `feat: add challenge-response auth to the protocol`

### Task 3: Effect trait and runner

**Files:**
- Create: `crates/agent/Cargo.toml`, `crates/agent/src/main.rs` (stub), `crates/agent/src/lib.rs`, `crates/agent/src/effect.rs`, `crates/agent/src/runner.rs`, `crates/agent/src/clock.rs`
- Test: `crates/agent/tests/runner.rs`

**Interfaces:**
- Consumes: `EffectRequest`, `EffectId`, `ResultStatus` from Task 1.
- Produces:
  - `pub trait Effect: Send { fn id(&self) -> EffectId; fn check(&self, ctx: &Ctx) -> Result<(), Reject>; fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError>; fn revert(&mut self, ctx: &mut Ctx); }`. The factory gives each effect its parameters, so `apply` takes no `Params`. The duration comes from `EffectRequest::duration()`.
  - `pub struct Ctx` holds handles to the input filter (Task 5), the overlay sender (Task 6) and the window mover (Task 7). For tests, each field is a trait object that a fake can fill.
  - `pub trait EffectFactory { fn build(&self, req: &EffectRequest) -> Box<dyn Effect>; }`
  - `pub trait Clock { fn now_ms(&self) -> u64; }` with `SystemClock` and `FakeClock`.
  - `pub struct Runner` with `fn new(factory, clock) -> Runner`, `fn submit(&mut self, req_id: u64, req: EffectRequest, expires_at: u64, ctx: &mut Ctx) -> (ResultStatus, Option<String>)`, `fn tick(&mut self, ctx: &mut Ctx) -> Vec<u64>` (returns the IDs of ended requests), `fn set_killswitch(&mut self, on: bool, ctx: &mut Ctx)`, and `fn killswitch(&self) -> bool`.

The order of checks in `submit` is: kill switch, then `validate`, then expiry, then `already_active`, then `check`, then `apply`.

- [ ] **Step 1: Write the failing tests with a fake effect that counts its `apply` and `revert` calls:**
  - `applies_and_reverts_after_duration`: submit, advance the FakeClock past the duration, `tick` returns the req_id, and revert count is 1.
  - `killswitch_reverts_all_and_rejects_new`: two active effects, `set_killswitch(true)`, both reverted, next submit returns `Killswitch`.
  - `expired_request_is_not_applied`: `expires_at` before now returns `Expired`, and apply count is 0.
  - `second_of_same_id_is_rejected`: returns `(Rejected, Some("already_active"))`.
  - `invalid_params_are_rejected`: `duration_s: 0` returns `Rejected`, and apply count is 0.
  - `failed_check_returns_invalid_state`.
  - `effects_end_without_a_bot`: the runner has no link to the network. Advance the clock and `tick`: the effect reverts. This pins Review Focus 2.
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test runner`. Expected: FAIL.
- [ ] **Step 3: Implement `effect.rs`, `clock.rs` and `runner.rs`.**
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `feat: add the effect runner with the kill switch`

### Task 4: Agent configuration

**Files:**
- Create: `crates/agent/src/config.rs`, `config/agent.example.toml`
- Test: `crates/agent/tests/config.rs`

**Interfaces:**
- Produces: `pub struct AgentConfig { pub bot_url: String, pub secret: Secret, pub killswitch_hotkey: Hotkey, pub game_window_title: String, pub jumpscare_image: PathBuf, pub jumpscare_sound: PathBuf }` and `pub fn load(text: &str) -> Result<AgentConfig, ConfigError>`.
- `Hotkey` parses strings such as `"Ctrl+Alt+F12"`. Its default is Ctrl+Alt+F12.

- [ ] **Step 1: Write the failing tests.** Each test builds its TOML text inside the test, not from the example file.
  - `loads_minimal_config`
  - `rejects_short_secret`
  - `rejects_non_loopback_bot_url`: `ws://192.168.1.5:7878` is Err, and `ws://127.0.0.1:7878` is Ok.
  - `parses_hotkey_with_spaces`: `"Ctrl + Alt + F12"` is Ok.
  - `rejects_unknown_key`
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test config`. Expected: FAIL.
- [ ] **Step 3: Implement `config.rs`.** Write `agent.example.toml` with a placeholder secret and a comment that says how to make a real one.
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `feat: add the agent configuration loader`

### Task 5: Keyboard filter and hook, with the input effects

**Files:**
- Create: `crates/agent/src/input/filter.rs` (no Win32), `crates/agent/src/input/hook_windows.rs`, `crates/agent/src/effects/{reverse_arrows,lock_key,input_delay}.rs`
- Test: `crates/agent/tests/input_filter.rs`

**Interfaces:**
- Produces:
  - `pub const INJECT_TAG: usize = 0x4641_5A42;`
  - `pub struct KeyEvent { pub vk: u16, pub down: bool, pub extra: usize, pub at_ms: u64 }`
  - `pub enum Verdict { Pass, Swallow, Replace(Vec<KeyEvent>) }`
  - `pub struct InputFilter` with `fn on_event(&mut self, ev: KeyEvent) -> Verdict`, `fn due(&mut self, now_ms: u64) -> Vec<KeyEvent>` (delayed events now due), `fn set_reverse(&mut self, on: bool)`, `fn set_locked(&mut self, key: Key, on: bool)`, `fn set_delay(&mut self, ms: Option<u32>)`, and `fn release_all(&mut self) -> Vec<KeyEvent>` (key-ups for every synthesized key that is down).
  - `hook_windows.rs` installs `WH_KEYBOARD_LL` on its own thread with a message loop. It maps `Verdict` to the hook return value, sends replacement events with `SendInput` and `dwExtraInfo = INJECT_TAG`, and registers the kill switch with `RegisterHotKey`.

- [ ] **Step 1: Write the failing tests for `InputFilter`:**
  - `reverse_swaps_left_and_right`: Left down becomes Replace([Right down]).
  - `reverse_swaps_w_and_s`
  - `locked_key_is_swallowed`
  - `delay_holds_then_releases`: the filter swallows the event at t=0 with delay 300, `due(299)` is empty, and `due(300)` has the event.
  - `injected_events_pass_through`: an event with `extra == INJECT_TAG` is `Pass` while reverse is on. This pins Review Focus 5.
  - `release_all_ups_held_keys`: reverse on, Left down replaced with Right down, then `release_all()` returns [Right up]. This pins Review Focus 1.
  - `reverse_off_mid_press_keeps_pairs`: Left down under reverse, reverse off, Left up gives Replace([Right up]).
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test input_filter`. Expected: FAIL.
- [ ] **Step 3: Implement `filter.rs`, then the three effects, then `hook_windows.rs`.** The runner calls `release_all` on each revert and on the kill switch.
- [ ] **Step 4: Run** the tests and the Windows build:
  - `cargo test -p fazbotage-agent --test input_filter` must pass.
  - `cargo xwin build -p fazbotage-agent --target x86_64-pc-windows-msvc` must build with no warnings.
- [ ] **Step 5: Spike on the VM before you continue.** Do the "VM setup" steps in Task 10. Then run the game in the VM, run `fazbotage-agent test --effect reverse_arrows`, and press Left. Expected: the character moves right. If the game ignores injected keys, stop and report to the human, because every input effect depends on this.
- [ ] **Step 6: Commit** `feat: add the keyboard filter and the input effects`

### Task 6: Overlay window and the overlay effects

**Files:**
- Create: `crates/agent/src/overlay/render.rs` (no Win32), `crates/agent/src/overlay/window_windows.rs`, `crates/agent/src/effects/{tv_static,low_battery,jumpscare}.rs`
- Test: `crates/agent/tests/overlay_render.rs`

**Interfaces:**
- Produces:
  - `pub struct Frame { pub w: u32, pub h: u32, pub bgra: Vec<u8> }` (premultiplied alpha)
  - `pub enum Layer { Static { intensity: u8, seed: u64 }, LowBattery { t_ms: u64 }, Jumpscare { image: Arc<Frame>, t_ms: u64 } }`
  - `pub fn render(w: u32, h: u32, layers: &[Layer]) -> Frame`
  - `pub enum OverlayCmd { Add(u64, Layer), Remove(u64), Clear }`. Effects send these to the overlay thread over a channel.
  - `window_windows.rs` creates one window with `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` over the primary monitor. It draws at 30 frames per second with `UpdateLayeredWindow`, and only while a layer is active.
  - `jumpscare` plays the sound with `PlaySoundW` and `SND_ASYNC | SND_FILENAME`. It loads the image with the `image` crate. If a file is missing, `check` returns `invalid_state` with the file path as the reason.

- [ ] **Step 1: Write the failing tests:**
  - `empty_layers_are_fully_transparent`
  - `static_alpha_grows_with_intensity`: the mean alpha at intensity 3 is greater than at intensity 1.
  - `static_differs_by_seed`
  - `low_battery_flickers`: frames at two `t_ms` values have different mean alpha.
  - `jumpscare_fills_screen_then_fades`: alpha at t=0 is greater than alpha at t=1100.
  - `render_size_matches_request`
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test overlay_render`. Expected: FAIL.
- [ ] **Step 3: Implement `render.rs`, the three effects, then `window_windows.rs`.**
- [ ] **Step 4: Run** the tests and `cargo xwin build`. Expected: PASS, and no warnings.
- [ ] **Step 5: Commit** `feat: add the overlay window and the overlay effects`

### Task 7: Screen shake

**Files:**
- Create: `crates/agent/src/window_mover.rs` (trait and offset math), `crates/agent/src/window_mover_windows.rs`, `crates/agent/src/effects/screen_shake.rs`
- Test: `crates/agent/tests/screen_shake.rs`

**Interfaces:**
- Produces:
  - `pub trait WindowMover: Send { fn find(&mut self) -> Result<Rect, Reject>; fn move_to(&mut self, x: i32, y: i32); }`. `find` returns `Reject::InvalidState` if no window matches `game_window_title` or if the window has the minimized state.
  - `pub fn shake_offset(strength: u8, t_ms: u64, seed: u64) -> (i32, i32)`. The maximum amplitude is `strength * 8` pixels.
  - `ScreenShake` stores the original `Rect` in `apply` and moves the window back to it in `revert`.

- [ ] **Step 1: Write the failing tests with a fake `WindowMover`:**
  - `offset_stays_in_amplitude`
  - `revert_restores_original_position`
  - `missing_window_is_invalid_state`: the runner returns `InvalidState` and no `move_to` call happens. This pins Review Focus 4.
  - `minimized_window_is_invalid_state`
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test screen_shake`. Expected: FAIL.
- [ ] **Step 3: Implement the files.** The Windows mover uses `FindWindowW`, `IsIconic`, `GetWindowRect` and `SetWindowPos` with `SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE`.
- [ ] **Step 4: Run** the tests and `cargo xwin build`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: add the screen shake effect`

### Task 8: Test mode

**Files:**
- Modify: `crates/agent/src/main.rs`
- Create: `crates/agent/src/cli.rs`, `crates/agent/src/factory.rs` (the real `EffectFactory`)
- Test: `crates/agent/tests/cli.rs`

**Interfaces:**
- Produces: `fazbotage-agent test [--effect <id>] [--config <path>]` and `fazbotage-agent run [--config <path>]`.
- `pub fn sample_request(id: EffectId) -> EffectRequest` gives a valid request for each effect, with short durations. Test mode sends each request through `Runner::submit`, so it uses the same checks as Discord requests. It runs one effect at a time, prints `<id>: <status>`, and waits for the end of each effect.

- [ ] **Step 1: Write the failing tests:**
  - `sample_requests_are_valid`: `validate()` is Ok for every `EffectId::all()`.
  - `cli_parses_effect_name`
  - `cli_rejects_unknown_effect`: `--effect rm_rf` gives a clap error.
- [ ] **Step 2: Run** `cargo test -p fazbotage-agent --test cli`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** the tests. Then, on the VM, run `fazbotage-agent test` with the game open. Expected: each of the seven effects prints `applied` and is visible or felt, and Ctrl+Alt+F12 during a run reverts the active effect.
- [ ] **Step 5: Commit** `feat: add the local test mode`

### Task 9: WebSocket link (agent client and bot server)

**Files:**
- Create: `crates/agent/src/link.rs`, `crates/bot/Cargo.toml`, `crates/bot/src/lib.rs`, `crates/bot/src/link.rs`
- Test: `crates/bot/tests/link.rs` (it runs the real agent client against the real bot server in one tokio test)

**Interfaces:**
- Consumes: `sign`, `verify`, `new_nonce` (Task 2), `BotMsg`, `AgentMsg` (Task 1), and `Runner` (Task 3).
- Produces:
  - Bot: `pub struct AgentLink` with `async fn bind(addr: SocketAddr, secret: Secret) -> Result<AgentLink>` (refuses a non-loopback addr), `async fn send(&self, req_id: u64, request: EffectRequest, by_user: String, ttl: Duration) -> Result<ResultStatus, LinkError>`, `fn connected(&self) -> bool`, and `fn events(&self) -> broadcast::Receiver<AgentMsg>`.
  - The bot accepts one agent at a time. A new authenticated agent replaces the old one.
  - Agent: `pub async fn run_link(cfg: &AgentConfig, runner: Arc<Mutex<Runner>>) -> !`. It reconnects with backoff from 1 s to 30 s.
  - If `send` gets no `EffectResult` within 5 s, it returns `LinkError::Timeout`.

- [ ] **Step 1: Write the failing tests:**
  - `bind_refuses_public_address`: `0.0.0.0:0` is Err.
  - `good_secret_connects`: `connected()` becomes true.
  - `bad_secret_is_closed`: `connected()` stays false.
  - `request_round_trip`: `send` returns `Applied` from a runner with a fake factory.
  - `unknown_message_closes_link`: the bot disconnects a raw client that sends `{"type":"exec"}` after auth.
  - `no_agent_returns_not_connected`
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot --test link`. Expected: FAIL.
- [ ] **Step 3: Implement both `link.rs` files.**
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** in two parts, each with its tests:
  - `feat: add the bot side of the agent link`
  - `feat: connect the agent to the bot link`

### Task 10: Minimal Discord bot, SQLite log, and end-to-end check

**Files:**
- Create: `crates/bot/src/main.rs`, `crates/bot/src/config.rs`, `crates/bot/src/db.rs`, `crates/bot/migrations/0001_init.sql`, `crates/bot/src/commands.rs`, `config/bot.example.toml`
- Test: `crates/bot/tests/db.rs`, `crates/bot/tests/cooldown.rs`

**Interfaces:**
- Consumes: `AgentLink` (Task 9).
- Produces:
  - `bot.toml`: `discord_token`, `guild_id`, `feed_channel_id`, `link_addr` (default `127.0.0.1:7878`), `secret`, and `global_cooldown_s` (default 10).
  - SQLite `sabotages(id INTEGER PRIMARY KEY, user_id TEXT, effect TEXT, params TEXT, status TEXT, created_at INTEGER)`.
  - `pub struct GlobalCooldown` with `fn try_take(&mut self, now_ms: u64) -> Result<(), u64>` (Err holds the remaining ms).
  - `/shop` posts one button for each effect, with sample parameters. `/sabotage effect:<choice> [duration_s] [key] [intensity] [strength] [delay_ms]`.
  - The bot posts to the feed channel `@user used <effect>` on `applied`, and replies only to the user on any other status.

- [ ] **Step 1: Write the failing tests:**
  - `db_records_sabotage` (in-memory SQLite)
  - `cooldown_blocks_then_allows`
  - `cooldown_reports_remaining_ms`
- [ ] **Step 2: Run** `cargo test -p fazbotage-bot`. Expected: FAIL.
- [ ] **Step 3: Implement the files.**
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: VM setup**
  - Start the VM: `/Applications/UTM.app/Contents/MacOS/utmctl start "Burnout Dev Win11 ARM"`.
  - Get its address: `utmctl ip-address "Burnout Dev Win11 ARM"`.
  - Reach it over SSH. If OpenSSH Server is not on in the VM, ask the human to turn it on.
  - Copy the binaries with `scp`.
  - The game must be in the VM. Ask the human to copy it in, or to approve a download of the Game Jolt build. Do not download it without that approval.
- [ ] **Step 6: End-to-end run on the VM:** start the bot with a test guild token from the human, start `fazbotage-agent run`, press a `/shop` button, and check the effect on screen, the feed message, and the SQLite row. Then press Ctrl+Alt+F12 and press a button again. Expected: the bot replies `killswitch`.
- [ ] **Step 7: Commit** `feat: add the minimal Discord shop and sabotage log`

### Task 11: Phase 1 README

**Files:**
- Create: `README.md`

- [ ] **Step 1: Write the setup steps:** build, configuration, secret creation, a full-screen share in Discord (not a window share), windowed mode for screen shake, the kill switch, and test mode.
- [ ] **Step 2: Commit** `docs: add the Phase 1 setup steps to the README`
