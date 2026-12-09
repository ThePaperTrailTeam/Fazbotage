<div align="center">

<img src="docs/banner.png" alt="Fazbotage: the title in orange pixel letters beside a security camera view full of TV static, with a red low-battery icon and the text PWR 4%" width="760">

### Your Discord sabotages the run.

_A Discord bot and a Windows agent for FNaF World streams_

**Fazbotage lets your Discord server sabotage your FNaF World run in real
time.** Viewers earn Faz-Tokens while they watch your stream. They spend them
in a Discord shop. A moment later, your arrow keys reverse, TV static covers
the screen, or the enemy gets full HP back.

| 14 | 7 | 4 | 267 |
|:---:|:---:|:---:|:---:|
| effects | effects that change game memory | price tiers | tests |

![FNaF World](https://img.shields.io/badge/fnaf_world-clickteam-7a1f1f?style=for-the-badge)
![Windows](https://img.shields.io/badge/windows-10_%7C_11-1f5fc4?style=for-the-badge&logo=windows&logoColor=ffffff)
![Discord](https://img.shields.io/badge/discord-bot-5865f2?style=for-the-badge&logo=discord&logoColor=ffffff)
![Rust](https://img.shields.io/badge/rust-1.100-b7410e?style=for-the-badge&logo=rust&logoColor=ffffff)
![SQLite](https://img.shields.io/badge/sqlite-storage-3a6e8f?style=for-the-badge&logo=sqlite&logoColor=ffffff)
[![GPL-3.0 licence](https://img.shields.io/badge/gpl--3.0_licence-3a3f47?style=for-the-badge)](LICENSE)
[![Release](https://img.shields.io/github/v/release/ThePaperTrailTeam/Fazbotage?style=for-the-badge&label=release&color=16181c)](https://github.com/ThePaperTrailTeam/Fazbotage/releases/latest)
[![Ko-fi](https://img.shields.io/badge/ko--fi-support_this_project-f26a1b?style=for-the-badge&logo=ko-fi&logoColor=ffffff)](https://ko-fi.com/stivengjekaj)

<p align="center">
  <a href="#overview"><b>Overview</b></a> |
  <a href="#effects"><b>Effects</b></a> |
  <a href="#faz-tokens"><b>Faz-Tokens</b></a> |
  <a href="#set-up"><b>Set up</b></a> |
  <a href="#run"><b>Run</b></a> |
  <a href="#commands"><b>Commands</b></a> |
  <a href="docs/cheat-engine.md"><b>Cheat Engine</b></a> |
  <a href="docs/adding-an-effect.md"><b>New effects</b></a>
</p>

</div>

---

> [!NOTE]
> **Version 1.0.0 is out.** Download it from the
> [release page](https://github.com/ThePaperTrailTeam/Fazbotage/releases/latest).
> The agent builds for Windows and its tests pass there, but it has not run
> with FNaF World yet. Expect faults in the keyboard hook, the overlay and
> the memory effects until the first test on a real game PC.
> [CHANGELOG.md](CHANGELOG.md) lists the changes of each release.

> [!IMPORTANT]
> This is a fan project. It is not from the makers of FNaF World. The
> repository holds no file, art or sound of the game. You need your own
> copy of the game, and your own jumpscare image and sound.

---

## Overview

Fazbotage has two programs. Both run on the game PC.

- **The bot** (`fazbotage-bot`) runs the shop in Discord. It keeps the
  Faz-Token balances, the cooldowns and the logs in SQLite.
- **The agent** (`fazbotage-agent`) runs the effects. It changes your keys,
  shows the overlay, and reads and writes game memory.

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
your game build. [docs/cheat-engine.md](docs/cheat-engine.md) shows how to
make it.

## Faz-Tokens

- Each minute, each user in your voice channel earns Faz-Tokens while you
  share your screen. Users in other channels earn nothing.
- When you lose a fight (a wipe), each watcher gets a bonus.
- Effects cost Faz-Tokens by tier: cheap, medium, expensive, and ULTIMATE.
  An ULTIMATE effect needs a pool: several users chip in together.
- If an effect does not run, the user gets the Faz-Tokens back.

### Counterplay

- **Kill switch** (Ctrl+Alt+F12): stops all active effects at once and
  refuses new ones. Press it again to open the shop.
- **Shields**: you earn one shield for each battle that you win. Press
  Ctrl+Alt+F11 to arm a shield. It blocks the next sabotage.
- **Mercy rule**: after a wipe, HP effects wait 30 seconds.
- **Cooldowns**: one for the whole shop, one for each user, and one for each
  effect.

### Safety

- The bot listens only on `127.0.0.1`. The agent connects only to this PC.
- The agent and the bot prove a shared secret with a challenge and an HMAC.
  A wrong secret closes the connection.
- The agent writes memory only when the game state is stable, and it reads
  each value back after the write. If the exe hash matches no address
  table, all memory effects stay off.

---

## Set up

You need Windows 10 or 11 for the agent, Rust 1.100 or later, and a Discord
application with a bot user.

1. Build: `cargo build --release`.
2. Copy `config/agent.example.toml` to `config/agent.toml`.
3. Copy `config/bot.example.toml` to `config/bot.toml`.
4. Put the same secret of 32 or more characters in both files.
5. In `config/bot.toml`, set the bot token, the server ID, the feed channel
   ID, the state channel ID and your own user ID (`streamer_id`).
6. Put your own jumpscare files at `assets/jumpscare.png` and
   `assets/jumpscare.wav`.
7. For the memory effects, make `config/addresses.toml` with
   [docs/cheat-engine.md](docs/cheat-engine.md).
8. Change the costs and the cooldowns in `config/economy.toml` if you want.

### The Discord application

1. Make an application at the Discord Developer Portal, and add a bot user.
2. The bot needs no privileged intents. It reads voice states, which
   Discord sends to every bot.
3. Invite the bot with the `bot` and `applications.commands` scopes, and the
   permissions to send messages and embeds in the feed and state channels.

### Build on a Mac

Cross-build the agent with `cargo-xwin`. The first build downloads the
Microsoft CRT and the Windows SDK (about 1.1 GB):

```bash
cargo xwin build --release -p fazbotage-agent --target x86_64-pc-windows-msvc
```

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

### Test mode

Test mode runs each effect on your PC, one at a time, without Discord:

```bash
fazbotage-agent test
```

---

## Commands

### Discord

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

### Agent

| Command | What it does |
|---|---|
| `fazbotage-agent run` | Connects to the bot and runs the effects. |
| `fazbotage-agent test` | Runs each effect on this PC, one at a time, without Discord. |
| `fazbotage-agent test --effect tv_static` | Runs one effect. |
| `fazbotage-agent hash --exe <path>` | Prints the hash of a game exe, for the address file. |
| `fazbotage-agent state` | Prints the game state each second, to check the address file. |

---

## Add an effect

[docs/adding-an-effect.md](docs/adding-an-effect.md) shows the four places
to change: the protocol allowlist, the agent, the bot, and the economy file.

---

## Licence

Fazbotage is under GPL-3.0-or-later. Each copy and fork must keep this licence and publish its source. See [LICENSE](LICENSE).

FNaF World belongs to Scott Cawthon. Fazbotage is not made by him, and it holds no file of the game.
