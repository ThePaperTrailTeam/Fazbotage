use fazbotage_agent::clock::FakeClock;
use fazbotage_agent::effect::Ctx;
use fazbotage_agent::engine::Engine;
use fazbotage_agent::factory::RealFactory;
use fazbotage_agent::game::GameWatcher;
use fazbotage_agent::memory::Memory;
use fazbotage_agent::memory::addresses::load_addresses;
use fazbotage_agent::memory::fake::FakeMemory;
use fazbotage_agent::runner::Runner;
use fazbotage_protocol::message::{AgentMsg, EventKind};
use fazbotage_protocol::state::Mode;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

const ADDR: &str = r#"
[builds.feed]
label = "test"
module = "game.exe"
frame_battle = [5]
frame_overworld = [3]
[builds.feed.fields.frame]
chain = [0x100]
type = "i32"
range = [0, 200]
[builds.feed.fields.battles_won]
chain = [0x104]
type = "i32"
range = [0, 1000]
"#;

fn shared_memory() -> Arc<Mutex<FakeMemory>> {
    let mut m = FakeMemory::new("feed");
    m.add_module("game.exe", 0x40_0000);
    m.map(0x40_0100, &5i32.to_le_bytes());
    m.map(0x40_0104, &0i32.to_le_bytes());
    Arc::new(Mutex::new(m))
}

/// A memory view that shares one FakeMemory, so the test can change it.
struct Shared(Arc<Mutex<FakeMemory>>);

impl Memory for Shared {
    fn module_base(&self, n: &str) -> Result<u32, fazbotage_agent::memory::MemError> {
        self.0.lock().unwrap().module_base(n)
    }
    fn read(&self, a: u32, b: &mut [u8]) -> Result<(), fazbotage_agent::memory::MemError> {
        self.0.lock().unwrap().read(a, b)
    }
    fn write(&mut self, a: u32, d: &[u8]) -> Result<(), fazbotage_agent::memory::MemError> {
        self.0.lock().unwrap().write(a, d)
    }
    fn exe_hash(&self) -> Result<String, fazbotage_agent::memory::MemError> {
        self.0.lock().unwrap().exe_hash()
    }
}

fn engine(
    mem: Arc<Mutex<FakeMemory>>,
) -> (
    Engine,
    mpsc::UnboundedReceiver<AgentMsg>,
    mpsc::Sender<fazbotage_agent::engine::EngineCmd>,
) {
    let tables = load_addresses(ADDR).unwrap();
    let watcher = GameWatcher::new(
        Box::new(move || Some(Box::new(Shared(mem.clone())) as Box<dyn Memory>)),
        tables,
    );
    let ctx = Ctx {
        game: Some(watcher),
        ..Ctx::default()
    };
    let runner = Runner::new(
        Box::new(RealFactory::new(None, "a".into(), "b".into())),
        Box::new(FakeClock::new(0)),
    );
    let (cmd_tx, cmd_rx) = mpsc::channel(4);
    let (out_tx, out_rx) = mpsc::unbounded_channel();
    (
        Engine::new(runner, ctx, cmd_rx, out_tx, None),
        out_rx,
        cmd_tx,
    )
}

fn drain(rx: &mut mpsc::UnboundedReceiver<AgentMsg>) -> Vec<AgentMsg> {
    let mut v = Vec::new();
    while let Ok(m) = rx.try_recv() {
        v.push(m);
    }
    v
}

#[test]
fn engine_sends_state_each_second() {
    let (mut e, mut rx, _tx) = engine(shared_memory());
    e.step_at(0);
    let first = drain(&mut rx);
    let Some(AgentMsg::State { state }) = first.last() else {
        panic!("no state: {first:?}")
    };
    assert_eq!(state.mode, Mode::Battle);
    e.step_at(500);
    assert!(
        drain(&mut rx)
            .iter()
            .all(|m| !matches!(m, AgentMsg::State { .. }))
    );
    e.step_at(1000);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|m| matches!(m, AgentMsg::State { .. }))
    );
}

#[test]
fn engine_sends_battle_won_event_at_once() {
    let mem = shared_memory();
    let (mut e, mut rx, _tx) = engine(mem.clone());
    e.step_at(0);
    drain(&mut rx);
    mem.lock().unwrap().map(0x40_0104, &1i32.to_le_bytes());
    e.step_at(250);
    assert!(drain(&mut rx).contains(&AgentMsg::Event {
        kind: EventKind::BattleWon
    }));
}

#[test]
fn engine_reports_detached_when_game_closes() {
    let mem = shared_memory();
    let (mut e, mut rx, _tx) = engine(mem.clone());
    e.step_at(0);
    drain(&mut rx);
    mem.lock().unwrap().fail_with = Some(fazbotage_agent::memory::MemError::ProcessGone);
    e.step_at(1000);
    let msgs = drain(&mut rx);
    let Some(AgentMsg::State { state }) = msgs.last() else {
        panic!("no state")
    };
    assert!(!state.attached);
}

#[test]
fn battle_won_earns_shield_and_reports_it() {
    let mem = shared_memory();
    let (mut e, mut rx, _tx) = engine(mem.clone());
    e.step_at(0);
    drain(&mut rx);
    mem.lock().unwrap().map(0x40_0104, &1i32.to_le_bytes());
    e.step_at(250);
    let msgs = drain(&mut rx);
    assert!(
        msgs.contains(&AgentMsg::Event {
            kind: EventKind::ShieldEarned
        }),
        "{msgs:?}"
    );
    e.step_at(1000);
    let msgs = drain(&mut rx);
    let Some(AgentMsg::State { state }) = msgs
        .iter()
        .rev()
        .find(|m| matches!(m, AgentMsg::State { .. }))
    else {
        panic!("no state")
    };
    assert_eq!(state.shields, 1);
}
