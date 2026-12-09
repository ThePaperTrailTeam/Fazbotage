//! A test program for the memory path of the agent.
//!
//! It keeps a game state behind two pointers, like a Clickteam game. At
//! start, it writes `fakegame.addresses.toml` next to its exe, with its own
//! exe hash and pointer chains. Then it cycles through the overworld, a
//! transition and a battle, and prints the values that the agent can change.
//!
//! Build it for `i686-pc-windows-msvc`, because FNaF World is 32-bit.

use std::mem::offset_of;
use std::ptr::{addr_of, read_volatile, write_volatile};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

const FRAME_OVERWORLD: i32 = 3;
const FRAME_BATTLE: i32 = 5;
const FRAME_TRANSITION: i32 = 9;

#[repr(C)]
struct Game {
    frame: i32,
    in_battle: i32,
    turn: i32,
    hard_mode: i32,
    party_id: [i32; 8],
    party_hp: [i32; 8],
    party_max_hp: [i32; 8],
    enemy_hp: [i32; 4],
    enemy_max_hp: [i32; 4],
    enemy_count: i32,
    chip: [i32; 4],
    encounter_counter: i32,
    battles_won: i32,
    wipes: i32,
}

#[repr(C)]
struct Holder {
    pad: [u8; 0x1C],
    game: *mut Game,
}

/// The root pointer. Its offset from the module base is the first entry of
/// each chain.
static ROOT: AtomicUsize = AtomicUsize::new(0);

fn module_base() -> usize {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn GetModuleHandleW(name: *const u16) -> *mut core::ffi::c_void;
        }
        // SAFETY: a null name returns the handle of the exe, which is its base.
        unsafe { GetModuleHandleW(std::ptr::null()) as usize }
    }
    #[cfg(not(windows))]
    {
        0
    }
}

fn field(name: &str, root_off: usize, off: usize, count: u32, range: (i32, i32)) -> String {
    let mut s = format!(
        "[builds.HASH.fields.{name}]\nchain = [0x{root_off:X}, 0x1C, 0x{off:X}]\ntype = \"i32\"\nrange = [{}, {}]\n",
        range.0, range.1
    );
    if count > 1 {
        s.push_str(&format!("count = {count}\nstride = 4\n"));
    }
    s
}

fn write_addresses(root_off: usize) -> std::io::Result<std::path::PathBuf> {
    let exe = std::env::current_exe()?;
    let hash = hex::encode(Sha256::digest(std::fs::read(&exe)?));
    let module = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut t = format!(
        "[builds.HASH]\nlabel = \"fakegame\"\nmodule = \"{module}\"\nframe_battle = [{FRAME_BATTLE}]\nframe_overworld = [{FRAME_OVERWORLD}]\nparty_id_range = [0, 47]\nchip_none = -1\n\n"
    );
    let fields: [(&str, usize, u32, (i32, i32)); 14] = [
        ("frame", offset_of!(Game, frame), 1, (0, 200)),
        ("in_battle", offset_of!(Game, in_battle), 1, (0, 1)),
        ("turn", offset_of!(Game, turn), 1, (0, 1000)),
        ("hard_mode", offset_of!(Game, hard_mode), 1, (0, 1)),
        ("party_id", offset_of!(Game, party_id), 8, (0, 47)),
        ("party_hp", offset_of!(Game, party_hp), 8, (0, 9999)),
        ("party_max_hp", offset_of!(Game, party_max_hp), 8, (1, 9999)),
        ("enemy_hp", offset_of!(Game, enemy_hp), 4, (0, 99999)),
        (
            "enemy_max_hp",
            offset_of!(Game, enemy_max_hp),
            4,
            (1, 99999),
        ),
        ("enemy_count", offset_of!(Game, enemy_count), 1, (0, 4)),
        ("chip", offset_of!(Game, chip), 4, (-1, 100)),
        (
            "encounter_counter",
            offset_of!(Game, encounter_counter),
            1,
            (0, 10000),
        ),
        ("battles_won", offset_of!(Game, battles_won), 1, (0, 100000)),
        ("wipes", offset_of!(Game, wipes), 1, (0, 100000)),
    ];
    for (name, off, count, range) in fields {
        t.push_str(&field(name, root_off, off, count, range));
        t.push('\n');
    }
    let t = t.replace("HASH", &hash);
    let path = exe.with_file_name("fakegame.addresses.toml");
    std::fs::write(&path, t)?;
    Ok(path)
}

fn main() {
    if std::mem::size_of::<usize>() != 4 {
        eprintln!(
            "Build fakegame for a 32-bit target (i686-pc-windows-msvc). FNaF World is 32-bit."
        );
        std::process::exit(2);
    }
    let game = Box::leak(Box::new(Game {
        frame: FRAME_OVERWORLD,
        in_battle: 0,
        turn: 0,
        hard_mode: 0,
        party_id: [0, 1, 2, 3, 4, 5, 6, 7],
        party_hp: [100, 90, 80, 70, 60, 50, 40, 30],
        party_max_hp: [100; 8],
        enemy_hp: [0; 4],
        enemy_max_hp: [0; 4],
        enemy_count: 0,
        chip: [1, 2, -1, -1],
        encounter_counter: 500,
        battles_won: 0,
        wipes: 0,
    })) as *mut Game;
    let holder = Box::leak(Box::new(Holder {
        pad: [0; 0x1C],
        game,
    })) as *mut Holder;
    ROOT.store(holder as usize, Ordering::SeqCst);

    let root_off = addr_of!(ROOT) as usize - module_base();
    match write_addresses(root_off) {
        Ok(p) => println!("Wrote {}", p.display()),
        Err(e) => eprintln!("Cannot write the address file: {e}"),
    }

    let start = Instant::now();
    let mut last_print = Instant::now();
    let mut battles = 0;
    loop {
        // Each cycle is 8 s: overworld 3 s, transition 0.5 s, battle 4 s,
        // transition 0.5 s.
        let t = start.elapsed().as_millis() % 8000;
        let frame = match t {
            0..3000 => FRAME_OVERWORLD,
            3000..3500 | 7500..8000 => FRAME_TRANSITION,
            _ => FRAME_BATTLE,
        };
        // SAFETY: `game` is a leaked box that lives for the whole program.
        // Volatile access lets the program see writes from the agent.
        unsafe {
            let prev = read_volatile(addr_of!((*game).frame));
            if prev != frame {
                if frame == FRAME_BATTLE {
                    write_volatile(&raw mut (*game).enemy_count, 2);
                    write_volatile(&raw mut (*game).enemy_max_hp, [500, 300, 0, 0]);
                    write_volatile(&raw mut (*game).enemy_hp, [250, 300, 0, 0]);
                    write_volatile(&raw mut (*game).in_battle, 1);
                } else if prev == FRAME_BATTLE {
                    battles += 1;
                    write_volatile(&raw mut (*game).in_battle, 0);
                    write_volatile(&raw mut (*game).battles_won, battles);
                }
                write_volatile(&raw mut (*game).frame, frame);
                println!("frame {frame}");
            }
            if last_print.elapsed() >= Duration::from_secs(1) {
                last_print = Instant::now();
                let g = read_volatile(game);
                println!(
                    "party_id {:?} party_hp {:?} enemy_hp {:?} chip {:?} hard_mode {} encounter {}",
                    g.party_id, g.party_hp, g.enemy_hp, g.chip, g.hard_mode, g.encounter_counter
                );
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
