use fazbotage_bot::shop::{Outcome, Overrides, build_request, outcome_text};
use fazbotage_protocol::effect::{EffectId, EffectRequest, Key, LockKey, TvStatic};
use fazbotage_protocol::message::ResultStatus;

#[test]
fn build_uses_sample_when_no_overrides() {
    let r = build_request(EffectId::TvStatic, &Overrides::default());
    assert_eq!(r, EffectRequest::sample(EffectId::TvStatic));
}

#[test]
fn build_applies_overrides() {
    let o = Overrides {
        duration_s: Some(12),
        intensity: Some(3),
        ..Overrides::default()
    };
    assert_eq!(
        build_request(EffectId::TvStatic, &o),
        EffectRequest::TvStatic(TvStatic {
            intensity: 3,
            duration_s: 12
        })
    );
    let o = Overrides {
        key: Some(Key::Space),
        ..Overrides::default()
    };
    assert!(matches!(
        build_request(EffectId::LockKey, &o),
        EffectRequest::LockKey(LockKey {
            key: Key::Space,
            ..
        })
    ));
}

#[test]
fn build_ignores_overrides_that_do_not_apply() {
    let o = Overrides {
        strength: Some(3),
        ..Overrides::default()
    };
    assert_eq!(
        build_request(EffectId::Jumpscare, &o),
        EffectRequest::Jumpscare
    );
}

#[test]
fn outcome_text_names_cooldown_seconds() {
    assert!(outcome_text(&Outcome::Cooldown(4_200)).contains("5 s"));
}

#[test]
fn outcome_text_names_reason() {
    let t = outcome_text(&Outcome::Agent(
        ResultStatus::InvalidState,
        Some("game window is minimized".into()),
    ));
    assert!(t.contains("game window is minimized"));
}
