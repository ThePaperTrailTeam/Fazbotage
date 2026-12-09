use fazbotage_agent::clock::FakeClock;
use fazbotage_agent::effect::Ctx;
use fazbotage_agent::factory::RealFactory;
use fazbotage_agent::runner::Runner;
use fazbotage_agent::shield::Shields;
use fazbotage_protocol::effect::{EffectId, EffectRequest};
use fazbotage_protocol::message::{EventKind, ResultStatus};

#[test]
fn earn_caps_at_max() {
    let mut s = Shields::new(2);
    assert!(s.earn());
    assert!(s.earn());
    assert!(!s.earn());
    assert_eq!(s.count(), 2);
}

#[test]
fn arm_needs_a_shield() {
    let mut s = Shields::new(3);
    assert!(!s.arm());
    s.earn();
    assert!(s.arm());
    assert!(s.armed());
}

#[test]
fn consume_only_when_armed() {
    let mut s = Shields::new(3);
    s.earn();
    assert!(!s.consume());
    s.arm();
    assert!(s.consume());
    assert_eq!((s.count(), s.armed()), (0, false));
}

fn runner() -> Runner {
    Runner::new(
        Box::new(RealFactory::new(None, "a".into(), "b".into())),
        Box::new(FakeClock::new(0)),
    )
}

#[test]
fn armed_shield_blocks_next_request_only() {
    let mut r = runner();
    let mut ctx = Ctx::default();
    r.shields_mut().earn();
    r.shields_mut().arm();
    let req = EffectRequest::sample(EffectId::TvStatic);
    assert_eq!(
        r.submit(1, req.clone(), u64::MAX, &mut ctx).0,
        ResultStatus::Shielded
    );
    assert_eq!(r.take_events(), vec![EventKind::ShieldUsed]);
    // The next request reaches the effect. On this test PC no overlay runs.
    assert_eq!(
        r.submit(2, req, u64::MAX, &mut ctx).0,
        ResultStatus::InvalidState
    );
}

#[test]
fn killswitch_wins_over_shield() {
    let mut r = runner();
    let mut ctx = Ctx::default();
    r.shields_mut().earn();
    r.shields_mut().arm();
    r.set_killswitch(true, &mut ctx);
    let req = EffectRequest::sample(EffectId::TvStatic);
    assert_eq!(
        r.submit(1, req, u64::MAX, &mut ctx).0,
        ResultStatus::Killswitch
    );
    assert_eq!(r.shields().count(), 1);
    assert!(r.shields().armed());
}

#[test]
fn invalid_params_do_not_use_the_shield() {
    let mut r = runner();
    let mut ctx = Ctx::default();
    r.shields_mut().earn();
    r.shields_mut().arm();
    let bad = EffectRequest::TvStatic(fazbotage_protocol::effect::TvStatic {
        intensity: 9,
        duration_s: 5,
    });
    assert_eq!(
        r.submit(1, bad, u64::MAX, &mut ctx).0,
        ResultStatus::Rejected
    );
    assert_eq!(r.shields().count(), 1);
}

#[test]
fn battle_won_earns_shield() {
    let mut r = runner();
    r.on_game_event(EventKind::BattleWon);
    assert_eq!(r.shields().count(), 1);
    assert_eq!(r.take_events(), vec![EventKind::ShieldEarned]);
}
