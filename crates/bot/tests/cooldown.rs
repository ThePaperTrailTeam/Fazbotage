use fazbotage_bot::cooldown::GlobalCooldown;

#[test]
fn cooldown_blocks_then_allows() {
    let mut c = GlobalCooldown::new(10_000);
    assert_eq!(c.try_take(1_000), Ok(()));
    assert!(c.try_take(5_000).is_err());
    assert_eq!(c.try_take(11_000), Ok(()));
}

#[test]
fn cooldown_reports_remaining_ms() {
    let mut c = GlobalCooldown::new(10_000);
    c.try_take(1_000).unwrap();
    assert_eq!(c.try_take(4_000), Err(7_000));
}

#[test]
fn zero_cooldown_never_blocks() {
    let mut c = GlobalCooldown::new(0);
    assert_eq!(c.try_take(1), Ok(()));
    assert_eq!(c.try_take(1), Ok(()));
}
