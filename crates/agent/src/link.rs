//! The agent side of the WebSocket link to the bot.
//!
//! The agent connects to the bot, answers the challenge, and then handles
//! effect requests. It reconnects with a backoff from 1 s to 30 s. Any
//! message that does not parse closes the connection.

use std::time::Duration;

use fazbotage_protocol::PROTOCOL_VERSION;
use fazbotage_protocol::auth::{Secret, sign};
use fazbotage_protocol::message::{AgentMsg, BotMsg};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

use crate::engine::EngineCmd;

/// The reason that one connection ended.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("cannot connect: {0}")]
    Connect(String),
    #[error("the bot closed the connection")]
    Closed,
    #[error("the bot sent a message that does not parse: {0}")]
    BadMessage(String),
    #[error("the bot did not send a challenge first")]
    NoChallenge,
    #[error("the engine stopped")]
    EngineGone,
}

/// Connects again and again. It returns only when the engine stops.
pub async fn run_link(
    url: String,
    secret: Secret,
    cmds: mpsc::Sender<EngineCmd>,
    mut out: mpsc::UnboundedReceiver<AgentMsg>,
) {
    let mut backoff = Duration::from_secs(1);
    loop {
        match connect_once(&url, &secret, &cmds, &mut out).await {
            Err(LinkError::EngineGone) => return,
            Err(e) => tracing::warn!("link: {e}"),
            Ok(()) => {}
        }
        // Drop old messages, so a long outage does not fill memory.
        while out.try_recv().is_ok() {}
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}

async fn connect_once(
    url: &str,
    secret: &Secret,
    cmds: &mpsc::Sender<EngineCmd>,
    out: &mut mpsc::UnboundedReceiver<AgentMsg>,
) -> Result<(), LinkError> {
    let (ws, _) = tokio_tungstenite::connect_async(url)
        .await
        .map_err(|e| LinkError::Connect(e.to_string()))?;
    let (mut tx, mut rx) = ws.split();

    let nonce = match next_msg(&mut rx).await? {
        BotMsg::Challenge { nonce } => nonce,
        _ => return Err(LinkError::NoChallenge),
    };
    let auth = AgentMsg::Auth {
        hmac: sign(secret, &nonce),
        protocol_version: PROTOCOL_VERSION,
    };
    send(&mut tx, &auth).await?;
    tracing::info!("link: connected to {url}");
    println!("Connected to the bot at {url}.");

    loop {
        tokio::select! {
            msg = next_msg(&mut rx) => match msg? {
                BotMsg::EffectRequest { req_id, request, by_user, expires_at } => {
                    let (reply_tx, reply_rx) = oneshot::channel();
                    cmds.send(EngineCmd::Submit { req_id, request, expires_at, by_user, reply: reply_tx })
                        .await
                        .map_err(|_| LinkError::EngineGone)?;
                    let (status, reason) = reply_rx.await.map_err(|_| LinkError::EngineGone)?;
                    send(&mut tx, &AgentMsg::EffectResult { req_id, status, reason }).await?;
                }
                BotMsg::Ping => send(&mut tx, &AgentMsg::Pong).await?,
                BotMsg::Challenge { .. } => return Err(LinkError::BadMessage("a second challenge".into())),
            },
            item = out.recv() => match item {
                Some(m) => send(&mut tx, &m).await?,
                None => return Err(LinkError::EngineGone),
            },
        }
    }
}

type WsRx = futures_util::stream::SplitStream<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
>;
type WsTx = futures_util::stream::SplitSink<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    Message,
>;

async fn next_msg(rx: &mut WsRx) -> Result<BotMsg, LinkError> {
    loop {
        match rx.next().await {
            Some(Ok(Message::Text(text))) => {
                return serde_json::from_str(&text)
                    .map_err(|e| LinkError::BadMessage(e.to_string()));
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
            Some(Ok(Message::Binary(_))) => {
                return Err(LinkError::BadMessage("a binary frame".into()));
            }
            Some(Ok(Message::Close(_))) | None => return Err(LinkError::Closed),
            Some(Err(e)) => return Err(LinkError::Connect(e.to_string())),
        }
    }
}

async fn send(tx: &mut WsTx, msg: &AgentMsg) -> Result<(), LinkError> {
    let text = serde_json::to_string(msg).expect("an AgentMsg always serializes");
    tx.send(Message::Text(text.into()))
        .await
        .map_err(|_| LinkError::Closed)
}
