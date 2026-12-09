![Fazbotage](docs/banner.png)

# Fazbotage

Fazbotage lets the members of your Discord server sabotage your FNaF World
run in real time. They spend Faz-Tokens in a Discord shop. A moment later,
your arrow keys reverse, TV static covers the screen, or the enemy gets
full HP back.

## How it works

Fazbotage has two programs. Both run on the game PC.

- **The bot** (`fazbotage-bot`) runs the shop in Discord. It keeps the
  Faz-Token balances, the cooldowns and the logs in SQLite.
- **The agent** (`fazbotage-agent`) runs the effects on the game PC. It
  reads and writes game memory, shows the overlay, and changes your keys.

```
Discord  <-->  fazbotage-bot  <-- WebSocket on 127.0.0.1 -->  fazbotage-agent  -->  FNaF World
                    |                                                |
                 SQLite                                       overlay, OBS page
```

The agent accepts only the effects on a fixed list, and only values inside
fixed limits. It never runs a command from the network.

## Effects

| Effect | What it does | Where |
|---|---|---|
| `reverse_arrows` | Swaps Left with Right and Up with Down. W, A, S and D swap too. | Anywhere |
| `lock_key` | Blocks one key. | Anywhere |
| `input_delay` | Holds each game key before the game gets it. | Anywhere |
| `tv_static` | Covers the screen with TV static. | Anywhere |
| `screen_shake` | Moves the game window in small random steps. | Anywhere |
| `low_battery` | Makes the screen flicker dark, with a red battery icon. | Anywhere |
| `jumpscare` | Shows your image over the full screen and plays your sound. | Anywhere |
| `heal_enemy` | Gives one enemy full HP. | Battle |
| `one_hp` | Sets one party member to 1 HP. | Battle |
| `swap_party` | Swaps two party members. | Overworld |
| `unequip_chip` | Removes one chip. | Overworld |
| `randomize_party` | Puts random characters in the party. ULTIMATE. | Overworld |
| `force_encounter` | Starts a battle on the next steps. | Overworld |
| `hard_mode` | Turns on Hard mode. ULTIMATE. | Overworld |

The last seven effects write game memory. They need an address file for
your game build. See [docs/cheat-engine.md](docs/cheat-engine.md).

## Faz-Tokens

- Each minute, each user in your voice channel earns Faz-Tokens while you
  share your screen. Users in other channels earn nothing.
- When you lose a fight (a wipe), each watcher gets a bonus.
- Effects cost Faz-Tokens by tier: cheap, medium, expensive, and ULTIMATE.
  An ULTIMATE effect needs a pool: several users chip in together.
- If an effect does not run, the user gets the Faz-Tokens back.

## Counterplay

- **Kill switch** (Ctrl+Alt+F12): stops all active effects at once and
  refuses new ones. Press it again to open the shop.
- **Shields**: you earn one shield for each battle that you win. Press
  Ctrl+Alt+F11 to arm a shield. It blocks the next sabotage.
- **Mercy rule**: after a wipe, HP effects wait 30 seconds.
- **Cooldowns**: one for the whole shop, one for each user, and one for each
  effect.

## Safety

- The bot listens only on `127.0.0.1`. The agent connects only to this PC.
- The agent and the bot prove a shared secret with a challenge and an HMAC.
  A wrong secret closes the connection.
- The agent writes memory only when the game state is stable, and it reads
  each value back after the write. If the exe hash matches no address
  table, all memory effects stay off.
- Fazbotage ships no art or sound from the game.

## Requirements

- Windows 10 or 11 for the agent.
- Rust 1.100 or later to build.
- A Discord application with a bot user.

## Build

On Windows:

```bash
cargo build --release
```

On a Mac, cross-build the agent with `cargo-xwin`. The first build
downloads the Microsoft CRT and the Windows SDK (about 1.1 GB):

```bash
cargo xwin build --release -p fazbotage-agent --target x86_64-pc-windows-msvc
```

## Set up

1. Copy `config/agent.example.toml` to `config/agent.toml`.
2. Copy `config/bot.example.toml` to `config/bot.toml`.
3. Put the same secret of 32 or more characters in both files.
4. In `config/bot.toml`, set the bot token, the server ID, the feed channel
   ID, the state channel ID and your own user ID (`streamer_id`).
5. Put your own jumpscare files at `assets/jumpscare.png` and
   `assets/jumpscare.wav`.
6. For the memory effects, make `config/addresses.toml`. See
   [docs/cheat-engine.md](docs/cheat-engine.md).
7. Change the costs and the cooldowns in `config/economy.toml` if you want.

### The Discord application

1. Make an application at the Discord Developer Portal, and add a bot user.
2. The bot needs no privileged intents. It reads voice states, which
   Discord sends to every bot.
3. Invite the bot with the `bot` and `applications.commands` scopes, and the
   permissions to send messages and embeds in the feed and state channels.

## Run

1. Start the bot: `fazbotage-bot config/bot.toml config/economy.toml`.
2. Start the agent: `fazbotage-agent run`.
3. Start FNaF World in **windowed mode**. Screen shake moves the window, so
   it cannot shake a full-screen game.
4. In Discord, share your **full screen**, not the game window. A window
   share does not show the overlay effects.
5. Type `/run start`, then `/shop` to post the buttons.
6. At the end, type `/run end` for the recap.

### OBS

The agent serves a page at `http://127.0.0.1:7879/`. Add it to OBS as a
browser source over the game. It shows the incoming sabotages and your
shield count. Start the agent with `--no-obs` to turn it off.

## Discord commands

| Command | Who | What it does |
|---|---|---|
| `/shop` | Everyone | Posts one button for each effect, with its cost. |
| `/sabotage effect:<name>` | Everyone | Buys one effect with your own values. |
| `/balance` | Everyone | Shows your Faz-Tokens. |
| `/leaderboard` | Everyone | Shows the top saboteurs and the richest users. |
| `/pool start effect:<name>` | Everyone | Opens a pool for an ULTIMATE effect. |
| `/run start`, `/run end` | Streamer, admins | Starts and ends a run. The end posts a recap. |
| `/admin pause`, `/admin resume` | Streamer, admins | Closes and opens the shop. |
| `/admin cost effect:<name> amount:<n>` | Streamer, admins | Changes a cost now. |
| `/admin ban user:<user>`, `/admin unban` | Streamer, admins | Blocks a user from the shop. |
| `/admin give user:<user> amount:<n>` | Streamer, admins | Gives or takes Faz-Tokens. |

## Agent commands

| Command | What it does |
|---|---|
| `fazbotage-agent run` | Connects to the bot and runs the effects. |
| `fazbotage-agent test` | Runs each effect on this PC, one at a time, without Discord. |
| `fazbotage-agent test --effect tv_static` | Runs one effect. |
| `fazbotage-agent hash --exe <path>` | Prints the hash of a game exe, for the address file. |
| `fazbotage-agent state` | Prints the game state each second, to check the address file. |

## Add an effect

See [docs/adding-an-effect.md](docs/adding-an-effect.md).

## Licence

Fazbotage is under GPL-3.0-or-later. Each copy and fork must keep this licence and publish its source. See [LICENSE](LICENSE).

FNaF World belongs to Scott Cawthon. Fazbotage is not made by him, and it holds no file of the game.
