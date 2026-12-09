# Fazbotage

Fazbotage lets the members of your Discord server sabotage your FNaF World
run in real time. They press a button in Discord. A moment later, your arrow
keys reverse, TV static covers the screen, or the game window shakes.

Fazbotage has two programs:

- **The bot** (`fazbotage-bot`) runs the shop in Discord. It keeps a log in
  SQLite.
- **The agent** (`fazbotage-agent`) runs on the game PC. It connects to the
  bot over a local WebSocket. It accepts only the effects on a fixed list. It
  never runs a command from the network.

Both programs run on the game PC.

## Effects

| Effect | What it does | Values |
|---|---|---|
| `reverse_arrows` | Swaps Left with Right and Up with Down. W, A, S and D swap too. | 5 to 60 s |
| `lock_key` | Blocks one key. | Up, Down, Left, Right, W, A, S, D, Enter or Space. 5 to 30 s |
| `input_delay` | Holds each game key before the game gets it. | 100 to 800 ms. 5 to 30 s |
| `tv_static` | Covers the screen with TV static. | Strength 1 to 3. 3 to 20 s |
| `screen_shake` | Moves the game window in small random steps. | Strength 1 to 3. 2 to 10 s |
| `low_battery` | Makes the screen flicker dark, with a red battery icon. | 5 to 30 s |
| `jumpscare` | Shows your image over the full screen and plays your sound. | 1.2 s |

## Safety

- The kill switch is **Ctrl+Alt+F12**. It stops all active effects at once
  and refuses new ones. Press it again to open the shop again.
- The agent connects only to the bot on this PC. The bot listens only on
  `127.0.0.1`.
- The agent and the bot prove the shared secret with a challenge and an
  HMAC. A wrong secret closes the connection.
- The agent refuses any effect that is not on the list, and any value
  outside its limits.

## Requirements

- Windows 10 or 11 for the agent.
- Rust 1.100 or later to build.
- A Discord application with a bot user. The bot needs no privileged
  intents in this phase.

## Build

On Windows:

```bash
cargo build --release
```

On a Mac, cross-build the agent for Windows with `cargo-xwin`. The first
build downloads the Microsoft CRT and the Windows SDK (about 1.1 GB):

```bash
cargo xwin build --release -p fazbotage-agent --target x86_64-pc-windows-msvc
```

## Set up

1. Copy `config/agent.example.toml` to `config/agent.toml`.
2. Copy `config/bot.example.toml` to `config/bot.toml`.
3. Put the same secret of 32 or more characters in both files.
4. In `config/bot.toml`, set the bot token, the server ID and the feed
   channel ID.
5. Put your own jumpscare files at `assets/jumpscare.png` and
   `assets/jumpscare.wav`. Fazbotage ships no art or sound from the game.
6. Invite the bot to your server with the `applications.commands` and
   `bot` scopes.

## Run

1. Start the bot: `fazbotage-bot config/bot.toml`.
2. Start the agent: `fazbotage-agent run`.
3. Start FNaF World in **windowed mode**. Screen shake moves the window, so
   it cannot shake a full-screen game.
4. In Discord, share your **full screen**, not the game window. A window
   share does not show the overlay effects.
5. Type `/shop` in a channel to post the sabotage buttons.

## Test mode

Test mode runs each effect on your PC, one at a time, without Discord:

```bash
fazbotage-agent test
```

To run one effect:

```bash
fazbotage-agent test --effect tv_static
```

## Commands

| Command | What it does |
|---|---|
| `/shop` | Posts one button for each effect. |
| `/sabotage effect:<name>` | Runs one effect with your own values. |
