use std::sync::{Arc, Mutex};

use fazbotage_agent::clock::FakeClock;
use fazbotage_agent::effect::{Ctx, Effect, EffectFactory, Reject};
use fazbotage_agent::effects::shake::ScreenShakeEffect;
use fazbotage_agent::runner::Runner;
use fazbotage_agent::window_mover::{Rect, WindowMover, shake_offset};
use fazbotage_protocol::effect::{EffectRequest, ScreenShake};
use fazbotage_protocol::message::ResultStatus;

#[derive(Default)]
struct MoverState {
    window: Option<Rect>,
    minimized: bool,
    moves: Vec<(i32, i32)>,
}

#[derive(Clone, Default)]
struct FakeMover(Arc<Mutex<MoverState>>);

impl WindowMover for FakeMover {
    fn find(&mut self) -> Result<Rect, Reject> {
        let s = self.0.lock().unwrap();
        match s.window {
            None => Err(Reject::InvalidState("game window not found".into())),
            Some(_) if s.minimized => Err(Reject::InvalidState("game window is minimized".into())),
            Some(r) => Ok(r),
        }
    }
    fn move_to(&mut self, x: i32, y: i32) {
        self.0.lock().unwrap().moves.push((x, y));
    }
}

fn mover_at(x: i32, y: i32) -> FakeMover {
    let m = FakeMover::default();
    m.0.lock().unwrap().window = Some(Rect {
        x,
        y,
        w: 800,
        h: 600,
    });
    m
}

fn ctx_with(m: &FakeMover) -> Ctx {
    Ctx {
        mover: Some(Box::new(m.clone())),
        ..Ctx::default()
    }
}

struct ShakeFactory;

impl EffectFactory for ShakeFactory {
    fn build(&self, req: &EffectRequest) -> Box<dyn Effect> {
        match req {
            EffectRequest::ScreenShake(p) => Box::new(ScreenShakeEffect::new(p.strength as u8, 42)),
            _ => unreachable!(),
        }
    }
}

fn shake(strength: u32) -> EffectRequest {
    EffectRequest::ScreenShake(ScreenShake {
        strength,
        duration_s: 2,
    })
}

#[test]
fn offset_stays_in_amplitude() {
    for strength in 1..=3u8 {
        let amp = i32::from(strength) * 8;
        for t in (0..5000).step_by(7) {
            let (dx, dy) = shake_offset(strength, t, 5);
            assert!(
                dx.abs() <= amp && dy.abs() <= amp,
                "strength {strength} t {t}: {dx},{dy}"
            );
        }
    }
}

#[test]
fn offset_moves_over_time() {
    let a = shake_offset(2, 0, 1);
    let b = shake_offset(2, 40, 1);
    let c = shake_offset(2, 80, 1);
    assert!(a != b || b != c);
}

#[test]
fn shake_moves_window_on_tick_and_restores_on_revert() {
    let m = mover_at(100, 50);
    let clock = FakeClock::new(0);
    let mut r = Runner::new(Box::new(ShakeFactory), Box::new(clock.clone()));
    let mut ctx = ctx_with(&m);
    assert_eq!(
        r.submit(1, shake(3), u64::MAX, &mut ctx).0,
        ResultStatus::Applied
    );

    for _ in 0..10 {
        clock.advance(20);
        r.tick(&mut ctx);
    }
    let moves = m.0.lock().unwrap().moves.clone();
    assert!(moves.len() >= 10);
    assert!(
        moves
            .iter()
            .all(|&(x, y)| (x - 100).abs() <= 24 && (y - 50).abs() <= 24)
    );

    clock.advance(2000);
    assert_eq!(r.tick(&mut ctx), vec![1]);
    assert_eq!(*m.0.lock().unwrap().moves.last().unwrap(), (100, 50));
}

#[test]
fn killswitch_restores_position() {
    let m = mover_at(10, 20);
    let mut r = Runner::new(Box::new(ShakeFactory), Box::new(FakeClock::new(0)));
    let mut ctx = ctx_with(&m);
    r.submit(1, shake(2), u64::MAX, &mut ctx);
    r.set_killswitch(true, &mut ctx);
    assert_eq!(*m.0.lock().unwrap().moves.last().unwrap(), (10, 20));
}

#[test]
fn missing_window_is_invalid_state() {
    let m = FakeMover::default();
    let mut r = Runner::new(Box::new(ShakeFactory), Box::new(FakeClock::new(0)));
    let mut ctx = ctx_with(&m);
    assert_eq!(
        r.submit(1, shake(2), u64::MAX, &mut ctx).0,
        ResultStatus::InvalidState
    );
    assert!(m.0.lock().unwrap().moves.is_empty());
}

#[test]
fn minimized_window_is_invalid_state() {
    let m = mover_at(0, 0);
    m.0.lock().unwrap().minimized = true;
    let mut r = Runner::new(Box::new(ShakeFactory), Box::new(FakeClock::new(0)));
    let mut ctx = ctx_with(&m);
    assert_eq!(
        r.submit(1, shake(2), u64::MAX, &mut ctx).0,
        ResultStatus::InvalidState
    );
    assert!(m.0.lock().unwrap().moves.is_empty());
}

#[test]
fn no_mover_is_invalid_state() {
    let e = ScreenShakeEffect::new(1, 0);
    assert!(e.check(&Ctx::default()).is_err());
}
