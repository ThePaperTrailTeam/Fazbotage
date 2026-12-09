//! The engine owns the runner and the effect context on one thread.
//!
//! The network link sends `EngineCmd` values to the engine. The engine
//! answers each one, ticks the runner, reads the hotkeys, and sends
//! `AgentMsg` values (ended effects and events) back to the link.

use std::sync::mpsc::Receiver;
use std::time::Duration;

use fazbotage_protocol::effect::EffectRequest;
use fazbotage_protocol::message::{AgentMsg, EventKind, ResultStatus};
use tokio::sync::{mpsc, oneshot};

use crate::clock::{Clock, SystemClock};
use crate::effect::Ctx;
use crate::obs::{ObsEvent, ObsHub, incoming};
use crate::platform::{HOTKEY_KILLSWITCH, HOTKEY_SHIELD};
use crate::runner::Runner;

/// A command from the link to the engine.
pub enum EngineCmd {
    Submit {
        req_id: u64,
        request: EffectRequest,
        expires_at: u64,
        by_user: String,
        reply: oneshot::Sender<(ResultStatus, Option<String>)>,
    },
}

/// The engine state. Call `step` in a loop, or `run` on its own thread.
pub struct Engine {
    pub runner: Runner,
    pub ctx: Ctx,
    cmds: mpsc::Receiver<EngineCmd>,
    out: mpsc::UnboundedSender<AgentMsg>,
    hotkeys: Option<Receiver<usize>>,
    next_poll: u64,
    next_state: u64,
    obs: Option<ObsHub>,
}

/// The time between two game-state reads.
pub const POLL_MS: u64 = 250;
/// The time between two state messages to the bot.
pub const STATE_MS: u64 = 1000;

impl Engine {
    pub fn new(
        runner: Runner,
        ctx: Ctx,
        cmds: mpsc::Receiver<EngineCmd>,
        out: mpsc::UnboundedSender<AgentMsg>,
        hotkeys: Option<Receiver<usize>>,
    ) -> Engine {
        Engine {
            runner,
            ctx,
            cmds,
            out,
            hotkeys,
            next_poll: 0,
            next_state: 0,
            obs: None,
        }
    }

    /// Sends changes to the OBS page.
    pub fn with_obs(mut self, hub: ObsHub) -> Engine {
        self.obs = Some(hub);
        self
    }

    fn publish(&self, ev: ObsEvent) {
        if let Some(h) = &self.obs {
            h.publish(ev);
        }
    }

    fn publish_shields(&self) {
        let s = self.runner.shields();
        self.publish(ObsEvent::Shields {
            count: s.count(),
            armed: s.armed(),
        });
    }

    /// Does one round of work. Returns false when the link is gone.
    pub fn step(&mut self) -> bool {
        self.step_at(SystemClock.now_ms())
    }

    /// Does one round of work at a given time. Tests call it directly.
    pub fn step_at(&mut self, now_ms: u64) -> bool {
        self.read_hotkeys();
        self.watch_game(now_ms);
        loop {
            match self.cmds.try_recv() {
                Ok(EngineCmd::Submit {
                    req_id,
                    request,
                    expires_at,
                    by_user,
                    reply,
                }) => {
                    let id = request.id();
                    let result = self
                        .runner
                        .submit(req_id, request, expires_at, &mut self.ctx);
                    tracing::info!(req_id, effect = %id, by_user, status = result.0.as_str(), "request");
                    self.publish(incoming(&by_user, id, result.0));
                    let _ = reply.send(result);
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return false,
            }
        }
        for req_id in self.runner.tick(&mut self.ctx) {
            let _ = self.out.send(AgentMsg::EffectEnded { req_id });
        }
        let events = self.runner.take_events();
        if !events.is_empty() {
            self.publish_shields();
        }
        for kind in events {
            let _ = self.out.send(AgentMsg::Event { kind });
        }
        true
    }

    fn watch_game(&mut self, now_ms: u64) {
        let Some(game) = self.ctx.game.as_mut() else {
            return;
        };
        if now_ms >= self.next_poll {
            self.next_poll = now_ms + POLL_MS;
            for kind in game.poll(now_ms) {
                let _ = self.out.send(AgentMsg::Event { kind });
                self.runner.on_game_event(kind);
            }
        }
        if now_ms >= self.next_state {
            self.next_state = now_ms + STATE_MS;
            let mut state = game.state.clone();
            state.shields = self.runner.shields().count();
            state.shield_armed = self.runner.shields().armed();
            let _ = self.out.send(AgentMsg::State { state });
        }
    }

    fn read_hotkeys(&mut self) {
        let Some(rx) = self.hotkeys.as_ref() else {
            return;
        };
        let presses: Vec<usize> = rx.try_iter().collect();
        for index in presses {
            if index == HOTKEY_KILLSWITCH {
                self.toggle_killswitch();
            } else if index == HOTKEY_SHIELD {
                self.arm_shield();
            }
        }
    }

    /// Arms a shield for the next sabotage.
    pub fn arm_shield(&mut self) {
        let s = self.runner.shields_mut();
        if s.armed() {
            println!("A shield is already armed.");
        } else if s.arm() {
            println!(
                "Shield armed. It blocks the next sabotage. {} left in all.",
                s.count()
            );
        } else {
            println!("No shields. Win a battle to earn one.");
        }
    }

    /// Turns the kill switch on or off, and reports it to the bot.
    pub fn toggle_killswitch(&mut self) {
        let on = !self.runner.killswitch();
        for req_id in self.runner.set_killswitch(on, &mut self.ctx) {
            let _ = self.out.send(AgentMsg::EffectEnded { req_id });
        }
        let kind = if on {
            EventKind::KillswitchOn
        } else {
            EventKind::KillswitchOff
        };
        let _ = self.out.send(AgentMsg::Event { kind });
        self.publish(ObsEvent::Killswitch { on });
        tracing::warn!(on, "kill switch");
        println!(
            "Kill switch {}.",
            if on { "ON: all effects are off" } else { "OFF" }
        );
    }

    /// Runs `step` each 16 ms until the link is gone.
    pub fn run(mut self) {
        while self.step() {
            std::thread::sleep(Duration::from_millis(16));
        }
        self.runner.revert_all(&mut self.ctx);
    }
}
