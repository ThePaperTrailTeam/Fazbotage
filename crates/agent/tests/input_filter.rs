use fazbotage_agent::input::filter::{INJECT_TAG, InputFilter, KeyEvent, Verdict, vk};
use fazbotage_protocol::effect::Key;

fn down(code: u16, at_ms: u64) -> KeyEvent {
    KeyEvent {
        vk: code,
        down: true,
        extra: 0,
        at_ms,
    }
}

fn up(code: u16, at_ms: u64) -> KeyEvent {
    KeyEvent {
        vk: code,
        down: false,
        extra: 0,
        at_ms,
    }
}

fn injected(code: u16, is_down: bool) -> KeyEvent {
    KeyEvent {
        vk: code,
        down: is_down,
        extra: INJECT_TAG,
        at_ms: 0,
    }
}

fn vks(evs: &[KeyEvent]) -> Vec<(u16, bool)> {
    evs.iter().map(|e| (e.vk, e.down)).collect()
}

fn replaced(v: Verdict) -> Vec<(u16, bool)> {
    match v {
        Verdict::Replace(evs) => vks(&evs),
        other => panic!("expected Replace, got {other:?}"),
    }
}

#[test]
fn no_mode_passes_everything() {
    let mut f = InputFilter::new();
    assert_eq!(f.on_event(down(vk::LEFT, 0)), Verdict::Pass);
    assert_eq!(f.on_event(up(vk::LEFT, 1)), Verdict::Pass);
}

#[test]
fn reverse_swaps_left_and_right() {
    let mut f = InputFilter::new();
    f.set_reverse(true);
    assert_eq!(
        replaced(f.on_event(down(vk::LEFT, 0))),
        vec![(vk::RIGHT, true)]
    );
    assert_eq!(
        replaced(f.on_event(down(vk::UP, 0))),
        vec![(vk::DOWN, true)]
    );
}

#[test]
fn reverse_swaps_w_and_s_and_a_and_d() {
    let mut f = InputFilter::new();
    f.set_reverse(true);
    assert_eq!(replaced(f.on_event(down(vk::W, 0))), vec![(vk::S, true)]);
    assert_eq!(replaced(f.on_event(down(vk::A, 0))), vec![(vk::D, true)]);
}

#[test]
fn locked_key_down_is_swallowed() {
    let mut f = InputFilter::new();
    f.set_locked(Key::Right, true);
    assert_eq!(f.on_event(down(vk::RIGHT, 0)), Verdict::Swallow);
    assert_eq!(f.on_event(down(vk::LEFT, 0)), Verdict::Pass);
}

#[test]
fn locked_key_up_still_passes() {
    // A key-up never sticks a key, so the filter lets it through.
    let mut f = InputFilter::new();
    f.set_locked(Key::Right, true);
    assert_eq!(f.on_event(up(vk::RIGHT, 0)), Verdict::Pass);
}

#[test]
fn unlock_allows_key_again() {
    let mut f = InputFilter::new();
    f.set_locked(Key::Enter, true);
    f.set_locked(Key::Enter, false);
    assert_eq!(f.on_event(down(vk::ENTER, 0)), Verdict::Pass);
}

#[test]
fn delay_holds_then_releases() {
    let mut f = InputFilter::new();
    f.set_delay(Some(300));
    assert_eq!(f.on_event(down(vk::LEFT, 0)), Verdict::Swallow);
    assert!(f.due(299).is_empty());
    assert_eq!(vks(&f.due(300)), vec![(vk::LEFT, true)]);
    assert!(f.due(1000).is_empty());
}

#[test]
fn delay_keeps_event_order() {
    let mut f = InputFilter::new();
    f.set_delay(Some(200));
    f.on_event(down(vk::LEFT, 0));
    f.on_event(up(vk::LEFT, 50));
    f.on_event(down(vk::RIGHT, 60));
    assert_eq!(
        vks(&f.due(10_000)),
        vec![(vk::LEFT, true), (vk::LEFT, false), (vk::RIGHT, true)]
    );
}

#[test]
fn delay_and_reverse_combine() {
    let mut f = InputFilter::new();
    f.set_reverse(true);
    f.set_delay(Some(100));
    assert_eq!(f.on_event(down(vk::LEFT, 0)), Verdict::Swallow);
    assert_eq!(vks(&f.due(100)), vec![(vk::RIGHT, true)]);
}

#[test]
fn delay_off_still_drains_the_queue() {
    let mut f = InputFilter::new();
    f.set_delay(Some(300));
    f.on_event(down(vk::LEFT, 0));
    f.set_delay(None);
    assert_eq!(f.on_event(down(vk::RIGHT, 10)), Verdict::Pass);
    assert_eq!(vks(&f.due(300)), vec![(vk::LEFT, true)]);
}

#[test]
fn injected_events_pass_through() {
    let mut f = InputFilter::new();
    f.set_reverse(true);
    f.set_delay(Some(300));
    f.set_locked(Key::Left, true);
    assert_eq!(f.on_event(injected(vk::LEFT, true)), Verdict::Pass);
}

#[test]
fn non_game_keys_always_pass() {
    // The kill switch hotkey must reach Windows under every mode.
    let mut f = InputFilter::new();
    f.set_reverse(true);
    f.set_delay(Some(800));
    assert_eq!(f.on_event(down(vk::F12, 0)), Verdict::Pass);
    assert_eq!(f.on_event(down(vk::CONTROL, 0)), Verdict::Pass);
}

#[test]
fn release_all_ups_held_keys() {
    let mut f = InputFilter::new();
    f.set_reverse(true);
    f.on_event(down(vk::LEFT, 0));
    assert_eq!(vks(&f.release_all()), vec![(vk::RIGHT, false)]);
    assert!(f.release_all().is_empty());
}

#[test]
fn release_all_ups_delayed_downs_that_went_out() {
    let mut f = InputFilter::new();
    f.set_delay(Some(100));
    f.on_event(down(vk::W, 0));
    f.due(100);
    f.on_event(down(vk::A, 150));
    // The A down is still in the queue. Release sends W up and drops A.
    assert_eq!(vks(&f.release_all()), vec![(vk::W, false)]);
    assert!(f.due(10_000).is_empty());
}

#[test]
fn reverse_off_mid_press_keeps_pairs() {
    let mut f = InputFilter::new();
    f.set_reverse(true);
    f.on_event(down(vk::LEFT, 0));
    f.set_reverse(false);
    assert_eq!(
        replaced(f.on_event(up(vk::LEFT, 10))),
        vec![(vk::RIGHT, false)]
    );
    assert!(f.release_all().is_empty());
}

#[test]
fn reverse_on_mid_press_keeps_pairs() {
    let mut f = InputFilter::new();
    f.on_event(down(vk::LEFT, 0));
    f.set_reverse(true);
    assert_eq!(f.on_event(up(vk::LEFT, 10)), Verdict::Pass);
}

#[test]
fn key_repeat_under_reverse_stays_mapped() {
    let mut f = InputFilter::new();
    f.set_reverse(true);
    f.on_event(down(vk::LEFT, 0));
    assert_eq!(
        replaced(f.on_event(down(vk::LEFT, 30))),
        vec![(vk::RIGHT, true)]
    );
    assert_eq!(vks(&f.release_all()), vec![(vk::RIGHT, false)]);
}
