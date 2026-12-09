# Fazbotage design

## Intent

The streamer plays FNaF World on stream.
The streamer shares the screen in a Discord voice channel.
The members of the Discord server spend points to sabotage the run in real
time.
The sabotage must be fun for the viewers and safe for the streamer PC.

## Goals

- A Discord shop with buttons and slash commands.
- Points that users earn by watch time.
- Effects on input, on the screen, and on the game state.
- Counterplay for the streamer: shields, mercy rules, and a kill switch.
- A recap at the end of each run.

## Non-goals

- Support for a game other than FNaF World.
- A web dashboard.
- Support for more than one streamer at a time.

## Anti-goals

These make the project a failure, even if the features operate:

- The agent runs a command or an effect that is not on the allowlist.
- An effect stays active after the kill switch.
- A memory write damages the save file or crashes the game on an unknown
  build.
- The project ships art or sound from the game.

## Constraints

- The game is FNaF World, a Clickteam Fusion 2.5 game. It is a 32-bit x86
  Windows program.
- The bot, the agent and the game run on the same PC.
- The streamer shares the full screen in Discord. A window share does not
  show the overlay.
- The project supports the Steam build and the Game Jolt build.
- The streamer finds the memory addresses with Cheat Engine.
- The streamer supplies the jumpscare image and sound.

## Approaches

| Approach | Trade-off | Result |
|---|---|---|
| Rust for the bot and the agent | One `protocol` crate holds the allowlist and the parameter checks for both sides. The Discord library is slower to change than discord.js. | Chosen by the streamer. |
| TypeScript bot, Rust agent | Faster bot work. The allowlist and the checks exist two times and can drift. | Not chosen. |
| TypeScript for both | Windows hooks and memory access are weak in Node. | Not chosen. |

## Stack

- Agent: Rust, the `windows` crate, `tokio-tungstenite`.
- Bot: Rust, `poise` on `serenity`, `sqlx` with SQLite.
- Configuration: TOML.

## Structure

```
Fazbotage/
  AGENTS.md
  config/
    economy.toml             costs, tiers, durations, cooldowns, mercy rules
    addresses.example.toml   pointer chains, one table for each exe hash
  crates/
    protocol/   message types, EffectId, parameter schemas and checks
    agent/      WebSocket client, auth, kill switch, effect runner, test mode
      effects/  one file for each effect
      input/    keyboard hook
      memory/   process attach, pointer chains, game state
      overlay/  transparent click-through topmost window
      obs/      local HTTP page for an OBS browser source (phase 4)
    bot/        commands, shop, points, cooldowns, sessions, SQLite
  assets/       files from the streamer, not in git
```

## The effect interface

Each effect in the agent implements one trait:

```rust
trait Effect {
    fn id(&self) -> EffectId;
    fn duration(&self) -> Option<Duration>;
    fn check(&self, state: &GameState) -> Result<(), Reject>;
    fn apply(&mut self, ctx: &mut Ctx, params: &Params) -> Result<(), EffectError>;
    fn revert(&mut self, ctx: &mut Ctx);
}
```

- The bot owns the cost, the tier and the cooldowns. It reads them from
  `economy.toml`.
- The agent does not trust a price. It checks the effect ID against the
  allowlist and checks the parameters.
- To add an effect: add an `EffectId` and its parameter schema in `protocol`,
  add one file in `agent/effects`, and add one entry in `economy.toml`.

## Protocol

The messages are JSON text frames on a WebSocket.
The bot listens on `127.0.0.1` only.
The agent connects to the bot.

1. The bot sends `challenge{nonce}`.
2. The agent sends `auth{hmac, protocol_version}`. The `hmac` is
   HMAC-SHA256 of the nonce with the shared secret. A wrong value closes the
   connection.
3. The bot sends `effect.request{req_id, effect, params, by_user, expires_at}`.
4. The agent sends `effect.result{req_id, status, reason}`. The status is one
   of `applied`, `rejected`, `invalid_state`, `shielded`, `killswitch`, or
   `expired`.
5. The agent sends `effect.ended{req_id}` when a timed effect stops.
6. The agent sends `state{party, in_battle, turn, enemies}` about one time
   each second.
7. The agent sends `event{kind}`. The kind is one of `battle_won`, `wipe`,
   `shield_used`, `killswitch_on`, or `killswitch_off`.
8. Both sides send `ping` and `pong`.

Each side rejects an unknown message type or an unknown field.

## Safety

- The kill switch is a global hotkey. The default is Ctrl+Alt+F12. It reverts
  all active effects and rejects all new effects until the streamer presses it
  again.
- The agent hashes the game exe. It loads the address table for that hash. If
  no table matches, it disables all memory effects.
- A memory effect reads its values and checks them against sane ranges before
  it writes. If a check fails, the effect returns `invalid_state` and writes
  nothing.
- Memory effects operate only in a valid game state, not during a transition.

## Points

- The bot calls the points Faz-Tokens.
- Each minute, the bot gives points to each user in the voice channel of the
  streamer while the streamer shares the screen.
- Users in other channels get no points. Bots get no points.
- The Discord API does not tell who views the stream. Watch time means time
  in the voice channel during the stream.
- The bot gives a bonus to all users who earn points when the streamer loses
  a battle.

## Phases

1. Input and overlay effects: reverse arrow keys, lock a key, input delay,
   TV static, screen shake, low-battery flicker, jumpscare, and a local test
   mode.
2. Game-state effects: process attach, address tables, state reads, the
   memory effects, and a live state embed in Discord.
3. Economy and counterplay: tiers, pooled ULTIMATE effects, cooldowns, mercy
   rules, shields, and run sessions with a recap.
4. Polish: admin commands, the OBS page, one configuration file for all
   values, and the README.

Each phase operates before the next phase starts.

## Risks

- Screen shake moves the game window. The game must run in windowed mode.
- A Clickteam game can read keys in a way that a low-level keyboard hook does
  not change. Phase 1 tests this first.
- Tests run in the `Burnout Dev Win11 ARM` VM. The game runs there through x86
  emulation. The streamer finds the real addresses on the game PC.

## Calls for the builder

- The kill switch and shield hotkeys. The defaults are Ctrl+Alt+F12 and
  Ctrl+Alt+F11, and they are in the configuration.
- The rate of the state messages.
- The SQLite schema.
