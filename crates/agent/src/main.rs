//! The Fazbotage agent program.

use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use fazbotage_agent::cli::{Command, parse_args};
use fazbotage_agent::clock::SystemClock;
use fazbotage_agent::config::{self, AgentConfig};
use fazbotage_agent::effects::overlay::load_image;
use fazbotage_agent::engine::Engine;
use fazbotage_agent::factory::RealFactory;
use fazbotage_agent::link::run_link;
use fazbotage_agent::platform::{self, HOTKEY_KILLSWITCH, Platform};
use fazbotage_agent::runner::Runner;
use fazbotage_protocol::effect::{EffectId, EffectRequest};

/// The configuration for the test mode when no file exists. The test mode
/// does not connect to the bot, so it does not use the secret.
const TEST_DEFAULTS: &str =
    "bot_url = \"ws://127.0.0.1:7878\"\nsecret = \"test-mode-does-not-use-this-secret-value\"\n";

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let cmd = match parse_args(std::env::args_os()) {
        Ok(c) => c,
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(2);
        }
    };
    let result = match cmd {
        Command::Test { effect, config } => run_test(effect, &config),
        Command::Run { config, no_obs } => run_agent(&config, no_obs),
        Command::Hash { exe, process } => run_hash(exe.as_deref(), &process),
        Command::State {
            config,
            addresses,
            process,
        } => run_state(&config, addresses, process),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn load_config(path: &Path, allow_default: bool) -> Result<AgentConfig, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => config::load(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(_) if allow_default => {
            println!(
                "No file at {}. The agent uses the default values.",
                path.display()
            );
            config::load(TEST_DEFAULTS).map_err(|e| e.to_string())
        }
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

fn make_runner(cfg: &AgentConfig) -> Runner {
    let image = load_image(&cfg.jumpscare_image);
    if image.is_none() {
        println!(
            "No jumpscare image at {}. The jumpscare stays off until you add your own PNG.",
            cfg.jumpscare_image.display()
        );
    }
    let factory = RealFactory::new(
        image,
        cfg.jumpscare_image.clone(),
        cfg.jumpscare_sound.clone(),
    );
    Runner::new(Box::new(factory), Box::new(SystemClock))
}

/// Reads the hotkey presses. Returns false if the kill switch is on.
fn handle_hotkeys(p: &mut Platform, runner: &mut Runner) -> bool {
    while let Ok(index) = p.hotkeys.try_recv() {
        if index == HOTKEY_KILLSWITCH {
            let on = !runner.killswitch();
            runner.set_killswitch(on, &mut p.ctx);
            println!(
                "Kill switch {}.",
                if on { "ON: all effects are off" } else { "OFF" }
            );
        }
    }
    !runner.killswitch()
}

fn run_test(only: Option<EffectId>, config_path: &Path) -> Result<(), String> {
    let cfg = load_config(config_path, true)?;
    let mut p = platform::start(&cfg)?;
    let mut runner = make_runner(&cfg);
    println!(
        "Test mode. Press {} to turn all effects off.",
        cfg.killswitch_hotkey
    );

    let ids: Vec<EffectId> = match only {
        Some(id) => vec![id],
        None => EffectId::all().to_vec(),
    };
    for (n, id) in ids.iter().enumerate() {
        let req = EffectRequest::sample(*id);
        let expires = runner.now_ms() + 5_000;
        let (status, reason) = runner.submit(n as u64 + 1, req, expires, &mut p.ctx);
        match reason {
            Some(r) => println!("{id}: {} ({r})", status.as_str()),
            None => println!("{id}: {}", status.as_str()),
        }
        while runner.is_active(*id) {
            if !handle_hotkeys(&mut p, &mut runner) {
                break;
            }
            runner.tick(&mut p.ctx);
            thread::sleep(Duration::from_millis(16));
        }
        handle_hotkeys(&mut p, &mut runner);
        thread::sleep(Duration::from_millis(800));
    }
    println!("Test mode done.");
    Ok(())
}

fn run_agent(config_path: &Path, no_obs: bool) -> Result<(), String> {
    let cfg = load_config(config_path, false)?;
    let p = platform::start(&cfg)?;
    let runner = make_runner(&cfg);
    println!(
        "Agent running. Press {} to turn all effects off. Press {} to arm a shield.",
        cfg.killswitch_hotkey, cfg.shield_hotkey
    );

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel(64);
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
    let Platform {
        ctx,
        hotkeys,
        guard,
    } = p;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let mut engine = Engine::new(runner, ctx, cmd_rx, out_tx, Some(hotkeys));
    if !no_obs {
        let hub = fazbotage_agent::obs::ObsHub::new();
        let (addr, server) = rt
            .block_on(fazbotage_agent::obs::bind(cfg.obs_addr, hub.clone()))
            .map_err(|e| e.to_string())?;
        rt.spawn(server);
        println!("OBS page: http://{addr}/ (add it as a browser source).");
        engine = engine.with_obs(hub);
    }
    let engine_thread = thread::Builder::new()
        .name("fazbotage-engine".into())
        .spawn(move || engine.run())
        .map_err(|e| e.to_string())?;

    rt.block_on(run_link(
        cfg.bot_url.clone(),
        cfg.secret.clone(),
        cmd_tx,
        out_rx,
    ));
    let _ = engine_thread.join();
    drop(guard);
    Ok(())
}

fn run_hash(exe: Option<&Path>, process: &str) -> Result<(), String> {
    let hash = match exe {
        Some(path) => fazbotage_agent::memory::hash_file(path)
            .map_err(|e| format!("{}: {e}", path.display()))?,
        None => hash_running(process)?,
    };
    println!("{hash}");
    Ok(())
}

#[cfg(windows)]
fn hash_running(process: &str) -> Result<String, String> {
    use fazbotage_agent::memory::Memory;
    use fazbotage_agent::memory::windows::ProcessMemory;
    let mem = ProcessMemory::open_by_name(process)
        .ok_or_else(|| format!("no running process named {process:?}"))?;
    mem.exe_hash().map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn hash_running(_process: &str) -> Result<String, String> {
    Err("on this system, give the exe file with --exe".into())
}

fn run_state(
    config_path: &Path,
    addresses: Option<std::path::PathBuf>,
    process: Option<String>,
) -> Result<(), String> {
    let mut cfg = load_config(config_path, true)?;
    if let Some(a) = addresses {
        cfg.addresses = a;
    }
    if let Some(p) = process {
        cfg.game_process = p;
    }
    let mut watcher = platform::game_watcher(&cfg);
    println!(
        "Reading {} with {}. Press Ctrl+C to stop.",
        cfg.game_process,
        cfg.addresses.display()
    );
    let clock = SystemClock;
    loop {
        for _ in 0..4 {
            for event in watcher.poll(fazbotage_agent::clock::Clock::now_ms(&clock)) {
                println!("event: {event:?}");
            }
            thread::sleep(Duration::from_millis(250));
        }
        println!(
            "{}",
            serde_json::to_string(&watcher.state).unwrap_or_default()
        );
    }
}
