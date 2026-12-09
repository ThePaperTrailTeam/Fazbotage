use std::net::SocketAddr;
use std::time::Duration;

use fazbotage_agent::clock::SystemClock;
use fazbotage_agent::effect::{Ctx, Effect, EffectError, EffectFactory, Reject};
use fazbotage_agent::engine::Engine;
use fazbotage_agent::link::run_link;
use fazbotage_agent::runner::Runner;
use fazbotage_bot::link::{AgentLink, LinkError};
use fazbotage_protocol::auth::{Secret, sign};
use fazbotage_protocol::effect::{EffectId, EffectRequest, ReverseArrows};
use fazbotage_protocol::message::{AgentMsg, BotMsg, ResultStatus};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

struct NopEffect(EffectId);

impl Effect for NopEffect {
    fn id(&self) -> EffectId {
        self.0
    }
    fn check(&self, _: &Ctx) -> Result<(), Reject> {
        Ok(())
    }
    fn apply(&mut self, _: &mut Ctx) -> Result<(), EffectError> {
        Ok(())
    }
    fn revert(&mut self, _: &mut Ctx) {}
}

struct NopFactory;

impl EffectFactory for NopFactory {
    fn build(&self, req: &EffectRequest) -> Box<dyn Effect> {
        Box::new(NopEffect(req.id()))
    }
}

fn secret(byte: u8) -> Secret {
    Secret::new(vec![byte; 32]).unwrap()
}

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

/// Starts a real agent link and engine against the bot.
fn start_agent(addr: SocketAddr, s: Secret) {
    let (cmd_tx, cmd_rx) = mpsc::channel(16);
    let (out_tx, out_rx) = mpsc::unbounded_channel();
    let runner = Runner::new(Box::new(NopFactory), Box::new(SystemClock));
    let engine = Engine::new(runner, Ctx::default(), cmd_rx, out_tx, None);
    std::thread::spawn(move || engine.run());
    tokio::spawn(run_link(format!("ws://{addr}"), s, cmd_tx, out_rx));
}

async fn wait_connected(link: &AgentLink, want: bool) -> bool {
    for _ in 0..100 {
        if link.connected() == want {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

fn reverse() -> EffectRequest {
    EffectRequest::ReverseArrows(ReverseArrows { duration_s: 5 })
}

#[tokio::test]
async fn bind_refuses_public_address() {
    let addr: SocketAddr = "0.0.0.0:0".parse().unwrap();
    assert!(matches!(
        AgentLink::bind(addr, secret(1)).await,
        Err(LinkError::NotLoopback(_))
    ));
}

#[tokio::test]
async fn good_secret_connects() {
    let link = AgentLink::bind(loopback(), secret(1)).await.unwrap();
    start_agent(link.local_addr(), secret(1));
    assert!(wait_connected(&link, true).await);
}

#[tokio::test]
async fn bad_secret_is_closed() {
    let link = AgentLink::bind(loopback(), secret(1)).await.unwrap();
    start_agent(link.local_addr(), secret(2));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!link.connected());
}

#[tokio::test]
async fn request_round_trip() {
    let link = AgentLink::bind(loopback(), secret(3)).await.unwrap();
    start_agent(link.local_addr(), secret(3));
    assert!(wait_connected(&link, true).await);
    let reply = link
        .send(1, reverse(), "tester".into(), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(reply, (ResultStatus::Applied, None));
    let again = link
        .send(2, reverse(), "tester".into(), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(
        again,
        (ResultStatus::Rejected, Some("already_active".into()))
    );
}

#[tokio::test]
async fn effect_ended_reaches_events() {
    let link = AgentLink::bind(loopback(), secret(4)).await.unwrap();
    let mut events = link.events();
    start_agent(link.local_addr(), secret(4));
    assert!(wait_connected(&link, true).await);
    let req = EffectRequest::ReverseArrows(ReverseArrows { duration_s: 5 });
    link.send(9, req, "u".into(), Duration::from_secs(5))
        .await
        .unwrap();
    // The fake clock is the real one here, so wait for the 5 s effect.
    let got = tokio::time::timeout(Duration::from_secs(8), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got, AgentMsg::EffectEnded { req_id: 9 });
}

#[tokio::test]
async fn unknown_message_closes_link() {
    let link = AgentLink::bind(loopback(), secret(5)).await.unwrap();
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{}", link.local_addr()))
        .await
        .unwrap();
    let (mut tx, mut rx) = ws.split();
    let Some(Ok(Message::Text(text))) = rx.next().await else {
        panic!("no challenge")
    };
    let BotMsg::Challenge { nonce } = serde_json::from_str(&text).unwrap() else {
        panic!("not a challenge")
    };
    let auth = AgentMsg::Auth {
        hmac: sign(&secret(5), &nonce),
        protocol_version: 1,
    };
    tx.send(Message::Text(serde_json::to_string(&auth).unwrap().into()))
        .await
        .unwrap();
    assert!(wait_connected(&link, true).await);

    tx.send(Message::Text(r#"{"type":"exec","cmd":"calc.exe"}"#.into()))
        .await
        .unwrap();
    assert!(wait_connected(&link, false).await);
}

#[tokio::test]
async fn no_agent_returns_not_connected() {
    let link = AgentLink::bind(loopback(), secret(6)).await.unwrap();
    let err = link
        .send(1, reverse(), "u".into(), Duration::from_secs(1))
        .await
        .unwrap_err();
    assert!(matches!(err, LinkError::NotConnected));
}

#[tokio::test]
async fn wrong_protocol_version_is_closed() {
    let link = AgentLink::bind(loopback(), secret(7)).await.unwrap();
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{}", link.local_addr()))
        .await
        .unwrap();
    let (mut tx, mut rx) = ws.split();
    let Some(Ok(Message::Text(text))) = rx.next().await else {
        panic!("no challenge")
    };
    let BotMsg::Challenge { nonce } = serde_json::from_str(&text).unwrap() else {
        panic!()
    };
    let auth = AgentMsg::Auth {
        hmac: sign(&secret(7), &nonce),
        protocol_version: 99,
    };
    tx.send(Message::Text(serde_json::to_string(&auth).unwrap().into()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!link.connected());
}
