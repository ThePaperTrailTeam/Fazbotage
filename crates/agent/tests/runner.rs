use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use fazbotage_agent::clock::FakeClock;
use fazbotage_agent::effect::{Ctx, Effect, EffectError, EffectFactory, Reject};
use fazbotage_agent::runner::Runner;
use fazbotage_protocol::effect::{EffectId, EffectRequest, ReverseArrows, TvStatic};
use fazbotage_protocol::message::ResultStatus;

#[derive(Default)]
struct Counts {
    apply: AtomicUsize,
    revert: AtomicUsize,
}

struct FakeEffect {
    id: EffectId,
    counts: Arc<Counts>,
    fail_check: bool,
}

impl Effect for FakeEffect {
    fn id(&self) -> EffectId {
        self.id
    }
    fn check(&self, _ctx: &Ctx) -> Result<(), Reject> {
        if self.fail_check {
            Err(Reject::InvalidState("not now".into()))
        } else {
            Ok(())
        }
    }
    fn apply(&mut self, _ctx: &mut Ctx) -> Result<(), EffectError> {
        self.counts.apply.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn revert(&mut self, _ctx: &mut Ctx) {
        self.counts.revert.fetch_add(1, Ordering::SeqCst);
    }
}

struct FakeFactory {
    counts: Arc<Counts>,
    fail_check: bool,
}

impl EffectFactory for FakeFactory {
    fn build(&self, req: &EffectRequest) -> Box<dyn Effect> {
        Box::new(FakeEffect {
            id: req.id(),
            counts: self.counts.clone(),
            fail_check: self.fail_check,
        })
    }
}

fn setup(fail_check: bool) -> (Runner, Arc<Counts>, FakeClock, Ctx) {
    let counts = Arc::new(Counts::default());
    let clock = FakeClock::new(1_000_000);
    let runner = Runner::new(
        Box::new(FakeFactory {
            counts: counts.clone(),
            fail_check,
        }),
        Box::new(clock.clone()),
    );
    (runner, counts, clock, Ctx::default())
}

fn reverse(duration_s: u32) -> EffectRequest {
    EffectRequest::ReverseArrows(ReverseArrows { duration_s })
}

fn tv_static() -> EffectRequest {
    EffectRequest::TvStatic(TvStatic {
        intensity: 1,
        duration_s: 5,
    })
}

const FAR: u64 = u64::MAX;

#[test]
fn applies_and_reverts_after_duration() {
    let (mut r, counts, clock, mut ctx) = setup(false);
    assert_eq!(
        r.submit(1, reverse(10), FAR, &mut ctx),
        (ResultStatus::Applied, None)
    );
    assert_eq!(counts.apply.load(Ordering::SeqCst), 1);

    clock.advance(9_999);
    assert!(r.tick(&mut ctx).is_empty());
    clock.advance(1);
    assert_eq!(r.tick(&mut ctx), vec![1]);
    assert_eq!(counts.revert.load(Ordering::SeqCst), 1);
    assert_eq!(r.active_count(), 0);
}

#[test]
fn killswitch_reverts_all_and_rejects_new() {
    let (mut r, counts, _clock, mut ctx) = setup(false);
    r.submit(1, reverse(10), FAR, &mut ctx);
    r.submit(2, tv_static(), FAR, &mut ctx);

    let ended = r.set_killswitch(true, &mut ctx);
    assert_eq!(ended.len(), 2);
    assert_eq!(counts.revert.load(Ordering::SeqCst), 2);
    assert!(r.killswitch());

    let (status, _) = r.submit(3, reverse(10), FAR, &mut ctx);
    assert_eq!(status, ResultStatus::Killswitch);
    assert_eq!(counts.apply.load(Ordering::SeqCst), 2);
}

#[test]
fn killswitch_off_allows_again() {
    let (mut r, _counts, _clock, mut ctx) = setup(false);
    r.set_killswitch(true, &mut ctx);
    r.set_killswitch(false, &mut ctx);
    assert_eq!(
        r.submit(1, reverse(10), FAR, &mut ctx).0,
        ResultStatus::Applied
    );
}

#[test]
fn expired_request_is_not_applied() {
    let (mut r, counts, _clock, mut ctx) = setup(false);
    let (status, _) = r.submit(1, reverse(10), 999_999, &mut ctx);
    assert_eq!(status, ResultStatus::Expired);
    assert_eq!(counts.apply.load(Ordering::SeqCst), 0);
}

#[test]
fn second_of_same_id_is_rejected() {
    let (mut r, counts, _clock, mut ctx) = setup(false);
    r.submit(1, reverse(10), FAR, &mut ctx);
    assert_eq!(
        r.submit(2, reverse(20), FAR, &mut ctx),
        (ResultStatus::Rejected, Some("already_active".to_string()))
    );
    assert_eq!(counts.apply.load(Ordering::SeqCst), 1);
}

#[test]
fn same_id_is_allowed_after_it_ends() {
    let (mut r, _counts, clock, mut ctx) = setup(false);
    r.submit(1, reverse(5), FAR, &mut ctx);
    clock.advance(5_000);
    r.tick(&mut ctx);
    assert_eq!(
        r.submit(2, reverse(5), FAR, &mut ctx).0,
        ResultStatus::Applied
    );
}

#[test]
fn invalid_params_are_rejected() {
    let (mut r, counts, _clock, mut ctx) = setup(false);
    let (status, reason) = r.submit(1, reverse(0), FAR, &mut ctx);
    assert_eq!(status, ResultStatus::Rejected);
    assert!(reason.unwrap().contains("duration_s"));
    assert_eq!(counts.apply.load(Ordering::SeqCst), 0);
}

#[test]
fn failed_check_returns_invalid_state() {
    let (mut r, counts, _clock, mut ctx) = setup(true);
    assert_eq!(
        r.submit(1, reverse(10), FAR, &mut ctx),
        (ResultStatus::InvalidState, Some("not now".to_string()))
    );
    assert_eq!(counts.apply.load(Ordering::SeqCst), 0);
}

#[test]
fn effects_end_without_a_bot() {
    // The runner has no link to the network. Time alone ends an effect.
    let (mut r, counts, clock, mut ctx) = setup(false);
    r.submit(1, tv_static(), FAR, &mut ctx);
    clock.advance(60_000);
    assert_eq!(r.tick(&mut ctx), vec![1]);
    assert_eq!(counts.revert.load(Ordering::SeqCst), 1);
}

#[test]
fn killswitch_check_comes_before_validation() {
    let (mut r, _counts, _clock, mut ctx) = setup(false);
    r.set_killswitch(true, &mut ctx);
    assert_eq!(
        r.submit(1, reverse(0), FAR, &mut ctx).0,
        ResultStatus::Killswitch
    );
}
