# Find the memory addresses with Cheat Engine

The memory effects need to know where FNaF World keeps its values. The game
does not keep a value at the same address each time it starts. So you find
a **pointer chain**: a fixed start in the game exe, then a list of offsets.
You put each chain in `config/addresses.toml`.

Do this one time for each build of the game. Write down each chain that you
find.

## What you need

- Cheat Engine 7.5 or later.
- FNaF World in windowed mode.
- A save where you can enter a battle.

## 1. Get the hash of your exe

The agent uses the SHA-256 of the game exe as the key of the table. Run:

```bash
fazbotage-agent hash --exe "C:\path\to\FNaF World.exe"
```

Copy the hash. Copy `config/addresses.example.toml` to
`config/addresses.toml`, and put the hash in each table name.

## 2. Find one value

The example finds the HP of party slot 0.

1. Start the game and enter a battle.
2. In Cheat Engine, click the computer icon and attach to `FNaF World.exe`.
3. Look at the HP of your first party member. Type it in **Value**.
4. Set **Value Type** to `4 Bytes`, and click **First Scan**.
5. Take damage. Type the new HP and click **Next Scan**.
6. Repeat step 5 until one to three addresses stay.
7. Double-click an address to add it to the list at the bottom.
8. Change its value. If the game shows the new HP, this is the address.

If no address stays, the game can keep the value as a decimal number. Do
the scans again with **Value Type** `Double`. Then use `type = "f64"` in
the address file.

Some Clickteam games show a value that is different from the stored value,
for example HP times 10. If the game shows 50 and you find 500, the stored
value is 500. Use the stored values in the `range` of the field.

## 3. Find the pointer chain

1. Right-click the address in the list and click **Pointer scan for this
   address**.
2. Keep the default settings. Set **Max level** to 5. Click **OK** and save
   the scan file.
3. Close the game. Start it again, and get to the same screen.
4. Attach Cheat Engine to the new game process.
5. Find the same value again with steps 3 to 8 of section 2.
6. In the pointer scan window, click **Pointer scanner**, then **Rescan
   memory**. Give the new address. The list gets shorter.
7. Do steps 3 to 6 one more time. A good chain survives two restarts.
8. Pick a chain that starts with `"FNaF World.exe"`. A shorter chain is
   better.

## 4. Write the chain in the address file

Cheat Engine shows a chain like this:

| Base address | Offset 0 | Offset 1 |
|---|---|---|
| `"FNaF World.exe"+0005A0C4` | `1C` | `8` |

In `config/addresses.toml`, it is:

```toml
[builds.<hash>.fields.party_hp]
chain = [0x0005A0C4, 0x1C, 0x8]
type = "i32"
range = [0, 9999]
```

The first entry is the offset from the start of the exe. Each later entry
is an offset from the pointer that the step before reads.

### Arrays

The party has 8 slots. The HP of slot 1 is usually 4 bytes after slot 0
for `i32`, or 8 bytes after for `f64`. Find the HP of slot 1 too. If the
two addresses always have the same difference, write one field for all
slots:

```toml
count = 8
stride = 4
```

## 5. The fields

| Field | What it is | Effects that need it |
|---|---|---|
| `frame` | A number that tells the screen: battle, overworld, or a fade. | All memory effects |
| `party_id` | The character in each party slot. | `swap_party`, `randomize_party` |
| `party_hp` | The HP of each party slot. | `one_hp`, `swap_party`, state embed |
| `party_max_hp` | The max HP of each party slot. | `swap_party`, `randomize_party` |
| `enemy_hp` | The HP of each enemy. | `heal_enemy` |
| `enemy_max_hp` | The max HP of each enemy. | `heal_enemy` |
| `enemy_count` | The number of enemies in the battle. | State embed |
| `chip` | The chip in each chip slot. | `unequip_chip` |
| `encounter_counter` | The steps until the next random battle. | `force_encounter` |
| `hard_mode` | 1 in Hard mode, 0 in Normal mode. | `hard_mode` |
| `battles_won` | A counter that goes up when you win. | Shields |
| `wipes` | A counter that goes up when the party loses. | Loss bonus, mercy rule |
| `turn` | The current turn in a battle. | State embed |
| `in_battle` | 1 in a battle, 0 if not. | State embed |

A field that is not in the file turns off only the effects that need it.

### The frame field

Clickteam games run in frames. Each screen is a frame with a number.

1. Search for an unknown value: set **Scan Type** to **Unknown initial
   value**.
2. Enter a battle, and scan for **Changed value**.
3. Stay in the battle, and scan for **Unchanged value**.
4. Leave the battle, and scan for **Changed value**.
5. Repeat until a few addresses stay. The frame value is usually a small
   number.

Write the values that you see in `frame_battle` and `frame_overworld`. Any
other value counts as a transition, and the memory effects wait.

### Other values in the table

```toml
party_id_range = [0, 47]   # the lowest and the highest character ID
chip_none = -1             # the value of an empty chip slot
```

## 6. Check the file

Start the game, then run:

```bash
fazbotage-agent state
```

The agent prints the state each second. Check these:

- `"build"` shows your label. If it is `null`, the hash does not match.
- `"mode"` changes when you enter and leave a battle.
- `"stable"` is `true` after one second on the same screen.
- The party HP and the enemy HP match the game.

Then run each memory effect with the test mode, for example:

```bash
fazbotage-agent test --effect heal_enemy
```

## When the game updates

A new exe has a new hash. The agent finds no table for it, so it turns all
memory effects off. The input and overlay effects still work. Do this
guide again for the new build, and add a second table to the file.
