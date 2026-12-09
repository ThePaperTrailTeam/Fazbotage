# Add an effect

This guide adds an effect in four places: the protocol, the agent, the bot,
and the economy file. The compiler finds each `match` that needs a new arm,
so you cannot miss one.

The example is `tv_static`. It has two parameters: `intensity` and
`duration_s`.

## 1. The protocol (`crates/protocol/src/effect.rs`)

The protocol is the allowlist. The agent accepts only effects that are here.

1. Add a variant to `EffectId`, and add it to `EffectId::all()`.
2. Add its wire name in `as_str()` and its label in `label()`. The wire name
   uses snake case, for example `tv_static`.
3. If the effect writes game memory, add it to `is_state_effect()`.
4. Add a parameter struct. Use `#[serde(deny_unknown_fields)]`:

   ```rust
   #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(deny_unknown_fields)]
   pub struct TvStatic {
       pub intensity: u32,
       pub duration_s: u32,
   }
   ```

5. Add a variant to `EffectRequest`. An effect with no parameters is a unit
   variant, such as `Jumpscare`.
6. Add an arm in `id()`, `numeric_params()`, `set_param()` and `sample()`.
7. Add one line to `BOUNDS` for each numeric parameter:

   ```rust
   b(EffectId::TvStatic, "intensity", 1, 3),
   b(EffectId::TvStatic, "duration_s", 3, 20),
   ```

   `validate()` reads this table. The agent and the bot both use it.

Run `cargo test -p fazbotage-protocol`. The test
`every_effect_id_has_a_request_variant` checks that `sample()` gives a
valid request for each ID.

## 2. The agent

1. Add a file in `crates/agent/src/effects/`, or add to the file of the
   same group.
2. Implement the `Effect` trait:

   ```rust
   pub trait Effect: Send {
       fn id(&self) -> EffectId;
       fn check(&self, ctx: &Ctx) -> Result<(), Reject>;
       fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError>;
       fn revert(&mut self, ctx: &mut Ctx);
       fn tick(&mut self, _ctx: &mut Ctx, _t_ms: u64) {}
   }
   ```

   - `check` returns `Reject::InvalidState` if the effect cannot start now,
     for example with no overlay or in the wrong game mode. It changes
     nothing.
   - `apply` starts the effect.
   - `revert` stops the effect and puts everything back. The runner calls
     it when the duration ends and when the kill switch fires. It must
     always work.
   - `tick` runs about each 16 ms while the effect is active. Screen shake
     uses it. Most effects do not need it.

   `Ctx` holds the parts of the PC: `input` (the keyboard filter), `keys`,
   `overlay`, `sound`, `mover` (the game window) and `game` (memory). Each
   part can be missing, for example in tests.

3. Add an arm in `RealFactory::build` in `crates/agent/src/factory.rs`.
   The factory gives the effect its parameters. They passed `validate()`.

4. A memory effect writes only through `guarded_write` in
   `crates/agent/src/effects/state/guard.rs`. It checks that the state is
   stable, writes, and reads the value back.

5. Write tests with the fakes: `FakeMemory`, `SharedFake`, a channel for
   the overlay, and `FakeClock`. See `crates/agent/tests/overlay_effects.rs`
   and `crates/agent/tests/state_effects.rs`.

## 3. The bot

1. Add a variant to `EffectChoice` in `crates/bot/src/commands.rs`, and an
   arm in `From<EffectChoice> for EffectId`.
2. Add an arm in `build_request` in `crates/bot/src/shop.rs`. If the effect
   has a new kind of parameter, add a field to `Overrides` and an option to
   the `/sabotage` command.

## 4. The economy (`config/economy.toml`)

Add the effect. Without an entry, the shop does not sell it:

```toml
[effects.tv_static]
tier = "cheap"
category = "overlay"
cooldown_s = 30
defaults = { duration_s = 8, intensity = 2 }
```

- `tier` is `cheap`, `medium`, `expensive` or `ultimate`. An `ultimate`
  effect needs a pool.
- `category` is `input`, `overlay`, `hp`, `party` or `world`. The mercy rule
  blocks the categories in `mercy_categories` after a wipe.
- `bounds` can make the limits of step 1 narrower, but not wider.

## 5. Check

```bash
cargo test --workspace
cargo clippy --workspace --all-targets
fazbotage-agent test --effect tv_static
```

The test mode sends the effect through the same checks as a Discord
request.
