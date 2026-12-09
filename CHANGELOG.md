# Changelog

Each section lists the changes of one release.

## 1.0.0

The first release. It has all the features of the design. The agent builds
for Windows and its tests pass there, but it has not run with FNaF World
yet.

### Effects

- Input effects: reverse arrows, lock a key, input delay.
- Overlay effects: TV static, screen shake, low battery, jumpscare.
- Memory effects: heal the enemy, a party member to 1 HP, swap two party
  members, unequip a chip, randomize the party, force an encounter, Hard
  mode.
- A test mode that runs each effect on the game PC without Discord.

### Safety

- An allowlist of effects with fixed limits for each value.
- A challenge with an HMAC between the bot and the agent, on `127.0.0.1`
  only.
- A kill switch hotkey that stops all effects at once.
- Memory writes only in a stable game state, with a read-back after each
  write, and an address table for each exe hash.

### Economy

- Faz-Tokens for watch time in the voice channel of the streamer.
- A bonus for the watchers when the streamer loses a fight.
- Price tiers, ULTIMATE effects with pools, and refunds when an effect does
  not run.
- A global cooldown, a cooldown for each user and each effect, and a mercy
  rule after a wipe.
- Shields that the streamer earns by winning battles.
- Runs with a recap at the end.

### Discord and stream

- `/shop`, `/sabotage`, `/balance`, `/leaderboard`, `/pool start`,
  `/run start`, `/run end` and the `/admin` commands.
- A public feed and a live game-state embed.
- A local page for an OBS browser source.
