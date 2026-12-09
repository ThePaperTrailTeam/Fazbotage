use fazbotage_protocol::effect::*;
use fazbotage_protocol::message::*;

fn round_trip_bot(m: BotMsg) {
    let text = serde_json::to_string(&m).unwrap();
    assert_eq!(serde_json::from_str::<BotMsg>(&text).unwrap(), m, "{text}");
}

fn round_trip_agent(m: AgentMsg) {
    let text = serde_json::to_string(&m).unwrap();
    assert_eq!(
        serde_json::from_str::<AgentMsg>(&text).unwrap(),
        m,
        "{text}"
    );
}

#[test]
fn unknown_effect_name_fails_to_parse() {
    let text = r#"{"type":"effect_request","req_id":1,"request":{"effect":"rm_rf","params":{}},"by_user":"u","expires_at":0}"#;
    assert!(serde_json::from_str::<BotMsg>(text).is_err());
}

#[test]
fn unknown_message_type_fails_to_parse() {
    assert!(serde_json::from_str::<BotMsg>(r#"{"type":"exec","cmd":"calc"}"#).is_err());
    assert!(serde_json::from_str::<AgentMsg>(r#"{"type":"exec","cmd":"calc"}"#).is_err());
}

#[test]
fn unknown_field_on_message_fails_to_parse() {
    let text = r#"{"type":"challenge","nonce":"ab","extra":1}"#;
    assert!(serde_json::from_str::<BotMsg>(text).is_err());
}

#[test]
fn bot_msg_round_trips() {
    round_trip_bot(BotMsg::Challenge {
        nonce: "abc".into(),
    });
    round_trip_bot(BotMsg::Ping);
    round_trip_bot(BotMsg::EffectRequest {
        req_id: 7,
        request: EffectRequest::ScreenShake(ScreenShake {
            strength: 2,
            duration_s: 4,
        }),
        by_user: "someone".into(),
        expires_at: 1_700_000_000_000,
    });
}

#[test]
fn agent_msg_round_trips() {
    round_trip_agent(AgentMsg::Auth {
        hmac: "00ff".into(),
        protocol_version: PROTOCOL_VERSION,
    });
    round_trip_agent(AgentMsg::EffectResult {
        req_id: 7,
        status: ResultStatus::Applied,
        reason: None,
    });
    round_trip_agent(AgentMsg::EffectResult {
        req_id: 8,
        status: ResultStatus::Rejected,
        reason: Some("already_active".into()),
    });
    round_trip_agent(AgentMsg::EffectEnded { req_id: 7 });
    round_trip_agent(AgentMsg::Event {
        kind: EventKind::KillswitchOn,
    });
    round_trip_agent(AgentMsg::Pong);
}

#[test]
fn protocol_version_is_1() {
    assert_eq!(PROTOCOL_VERSION, 1);
}

#[test]
fn state_msg_round_trips() {
    use fazbotage_protocol::state::*;
    let state = GameState {
        attached: true,
        build: Some("Steam".into()),
        mode: Mode::Battle,
        stable: true,
        turn: Some(3),
        hard_mode: Some(false),
        party: vec![PartyMember {
            id: 1,
            hp: 40,
            max_hp: 100,
        }],
        enemies: vec![Enemy { hp: 10, max_hp: 50 }],
        chips: vec![1, -1],
        battles_won: Some(2),
        wipes: Some(0),
        shields: 1,
        shield_armed: false,
    };
    round_trip_agent(AgentMsg::State { state });
}
