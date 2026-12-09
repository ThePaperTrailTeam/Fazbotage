use std::time::Duration;

use fazbotage_protocol::effect::*;

#[test]
fn reverse_arrows_rejects_duration_above_60() {
    let r = EffectRequest::ReverseArrows(ReverseArrows { duration_s: 61 });
    assert_eq!(
        r.validate(),
        Err(ParamError::OutOfRange {
            field: "duration_s",
            min: 5,
            max: 60,
            got: 61
        })
    );
}

#[test]
fn reverse_arrows_rejects_duration_below_5() {
    let r = EffectRequest::ReverseArrows(ReverseArrows { duration_s: 4 });
    assert!(r.validate().is_err());
}

#[test]
fn input_delay_accepts_bounds() {
    for (delay_ms, duration_s) in [(100, 5), (800, 30), (100, 30), (800, 5)] {
        let r = EffectRequest::InputDelay(InputDelay {
            delay_ms,
            duration_s,
        });
        assert_eq!(
            r.validate(),
            Ok(()),
            "delay {delay_ms} duration {duration_s}"
        );
    }
}

#[test]
fn input_delay_rejects_delay_outside_bounds() {
    for delay_ms in [99, 801] {
        let r = EffectRequest::InputDelay(InputDelay {
            delay_ms,
            duration_s: 10,
        });
        assert!(matches!(
            r.validate(),
            Err(ParamError::OutOfRange {
                field: "delay_ms",
                ..
            })
        ));
    }
}

#[test]
fn jumpscare_duration_is_1200_ms() {
    assert_eq!(
        EffectRequest::Jumpscare.duration(),
        Duration::from_millis(1200)
    );
}

#[test]
fn timed_effect_duration_comes_from_params() {
    let r = EffectRequest::TvStatic(TvStatic {
        intensity: 2,
        duration_s: 7,
    });
    assert_eq!(r.duration(), Duration::from_secs(7));
}

#[test]
fn every_effect_id_has_a_request_variant() {
    for id in EffectId::all() {
        let sample = EffectRequest::sample(*id);
        assert_eq!(sample.id(), *id);
        assert_eq!(sample.validate(), Ok(()), "sample for {id:?}");
    }
}

#[test]
fn effect_id_wire_names_are_snake_case() {
    assert_eq!(
        serde_json::to_string(&EffectId::ReverseArrows).unwrap(),
        "\"reverse_arrows\""
    );
    assert_eq!(EffectId::ScreenShake.as_str(), "screen_shake");
}

#[test]
fn effect_id_parses_from_str() {
    assert_eq!("low_battery".parse::<EffectId>(), Ok(EffectId::LowBattery));
    assert!("rm_rf".parse::<EffectId>().is_err());
}

#[test]
fn unknown_field_fails_to_parse() {
    let text = r#"{"effect":"reverse_arrows","params":{"duration_s":10,"cmd":"calc.exe"}}"#;
    assert!(serde_json::from_str::<EffectRequest>(text).is_err());
}

#[test]
fn lock_key_rejects_key_outside_allowlist() {
    let text = r#"{"effect":"lock_key","params":{"key":"F4","duration_s":10}}"#;
    assert!(serde_json::from_str::<EffectRequest>(text).is_err());
}

#[test]
fn lock_key_parses_allowlisted_key() {
    let text = r#"{"effect":"lock_key","params":{"key":"left","duration_s":10}}"#;
    let r: EffectRequest = serde_json::from_str(text).unwrap();
    assert_eq!(
        r,
        EffectRequest::LockKey(LockKey {
            key: Key::Left,
            duration_s: 10
        })
    );
}

#[test]
fn jumpscare_parses_without_params() {
    let r: EffectRequest = serde_json::from_str(r#"{"effect":"jumpscare"}"#).unwrap();
    assert_eq!(r, EffectRequest::Jumpscare);
}

#[test]
fn swap_party_rejects_same_slot() {
    let r = EffectRequest::SwapParty(SwapParty { a: 2, b: 2 });
    assert_eq!(r.validate(), Err(ParamError::SameSlot));
}

#[test]
fn heal_enemy_rejects_slot_4() {
    let r = EffectRequest::HealEnemy(Slot { slot: 4 });
    assert!(matches!(
        r.validate(),
        Err(ParamError::OutOfRange { field: "slot", .. })
    ));
}

#[test]
fn state_effects_are_instant() {
    for id in EffectId::all().iter().filter(|id| id.is_state_effect()) {
        assert_eq!(
            EffectRequest::sample(*id).duration(),
            Duration::ZERO,
            "{id}"
        );
    }
}

#[test]
fn state_effect_wire_names() {
    let r: EffectRequest =
        serde_json::from_str(r#"{"effect":"swap_party","params":{"a":0,"b":5}}"#).unwrap();
    assert_eq!(r, EffectRequest::SwapParty(SwapParty { a: 0, b: 5 }));
    let r: EffectRequest = serde_json::from_str(r#"{"effect":"hard_mode"}"#).unwrap();
    assert_eq!(r, EffectRequest::HardMode);
}

#[test]
fn set_param_changes_only_known_fields() {
    let mut r = EffectRequest::sample(EffectId::InputDelay);
    assert!(r.set_param("delay_ms", 250));
    assert!(!r.set_param("strength", 2));
    assert_eq!(
        r.numeric_params(),
        vec![("delay_ms", 250), ("duration_s", 8)]
    );
}

#[test]
fn every_bound_has_a_settable_field() {
    for b in BOUNDS {
        let mut r = EffectRequest::sample(b.effect);
        assert!(r.set_param(b.field, b.min), "{:?} {}", b.effect, b.field);
    }
}
