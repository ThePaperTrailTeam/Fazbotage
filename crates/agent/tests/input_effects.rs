use std::sync::{Arc, Mutex};

use fazbotage_agent::effect::{Ctx, Effect};
use fazbotage_agent::effects::input::{InputDelayEffect, LockKeyEffect, ReverseArrowsEffect};
use fazbotage_agent::input::KeySink;
use fazbotage_agent::input::filter::{InputFilter, KeyEvent, Verdict, vk};
use fazbotage_protocol::effect::Key;

#[derive(Clone, Default)]
struct RecordSink(Arc<Mutex<Vec<KeyEvent>>>);

impl KeySink for RecordSink {
    fn send(&mut self, events: &[KeyEvent]) {
        self.0.lock().unwrap().extend_from_slice(events);
    }
}

fn ctx() -> (Ctx, Arc<Mutex<InputFilter>>, RecordSink) {
    let filter = Arc::new(Mutex::new(InputFilter::new()));
    let sink = RecordSink::default();
    let ctx = Ctx {
        input: Some(filter.clone()),
        keys: Some(Box::new(sink.clone())),
        ..Ctx::default()
    };
    (ctx, filter, sink)
}

fn down(code: u16) -> KeyEvent {
    KeyEvent {
        vk: code,
        down: true,
        extra: 0,
        at_ms: 0,
    }
}

#[test]
fn input_effect_without_hook_is_invalid_state() {
    let e = ReverseArrowsEffect::new();
    assert!(e.check(&Ctx::default()).is_err());
}

#[test]
fn reverse_effect_turns_reverse_on_and_off() {
    let (mut ctx, filter, sink) = ctx();
    let mut e = ReverseArrowsEffect::new();
    e.check(&ctx).unwrap();
    e.apply(&mut ctx).unwrap();
    assert!(matches!(
        filter.lock().unwrap().on_event(down(vk::LEFT)),
        Verdict::Replace(_)
    ));

    e.revert(&mut ctx);
    // The revert releases the Right key that the agent held down.
    let sent = sink.0.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].vk, sent[0].down), (vk::RIGHT, false));
    assert_eq!(filter.lock().unwrap().on_event(down(vk::UP)), Verdict::Pass);
}

#[test]
fn lock_effect_locks_only_its_key() {
    let (mut ctx, filter, _sink) = ctx();
    let mut e = LockKeyEffect::new(Key::Space);
    e.apply(&mut ctx).unwrap();
    assert_eq!(
        filter.lock().unwrap().on_event(down(vk::SPACE)),
        Verdict::Swallow
    );
    e.revert(&mut ctx);
    assert_eq!(
        filter.lock().unwrap().on_event(down(vk::SPACE)),
        Verdict::Pass
    );
}

#[test]
fn delay_effect_sets_and_clears_delay() {
    let (mut ctx, filter, _sink) = ctx();
    let mut e = InputDelayEffect::new(250);
    e.apply(&mut ctx).unwrap();
    assert_eq!(
        filter.lock().unwrap().on_event(down(vk::W)),
        Verdict::Swallow
    );
    e.revert(&mut ctx);
    let mut f = filter.lock().unwrap();
    assert!(f.due(u64::MAX).is_empty(), "the revert drops the queue");
    assert_eq!(f.on_event(down(vk::W)), Verdict::Pass);
}
