//! The bot side of the WebSocket link to the agent.
//!
//! The bot listens on a loopback address only. Each new connection gets a
//! random challenge. Only an agent with the shared secret passes. The bot
//! keeps one agent at a time: a new agent that passes replaces the old one.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fazbotage_protocol::PROTOCOL_VERSION;
use fazbotage_protocol::auth::{Secret, new_nonce, verify};
use fazbotage_protocol::effect::EffectRequest;
use fazbotage_protocol::message::{AgentMsg, BotMsg, ResultStatus};
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

/// How long the bot waits for the agent to answer a request.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a new connection has to send `Auth`.
pub const AUTH_TIMEOUT: Duration = Duration::from_secs(5);

/// A link failure.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("the link address must be on this PC (a loopback address), got {0}")]
    NotLoopback(SocketAddr),
    #[error("cannot listen: {0}")]
    Io(#[from] std::io::Error),
    #[error("the agent is not connected")]
    NotConnected,
    #[error("the agent did not answer in time")]
    Timeout,
}

type Reply = (ResultStatus, Option<String>);

struct Conn {
    id: u64,
    tx: mpsc::UnboundedSender<BotMsg>,
}

struct Inner {
    secret: Secret,
    current: Mutex<Option<Conn>>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Reply>>>,
    events: broadcast::Sender<AgentMsg>,
    next_conn: AtomicU64,
}

/// The link to the agent. Clones share one link.
#[derive(Clone)]
pub struct AgentLink {
    inner: Arc<Inner>,
    local_addr: SocketAddr,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl AgentLink {
    /// Listens on `addr`. It refuses an address that is not loopback.
    pub async fn bind(addr: SocketAddr, secret: Secret) -> Result<AgentLink, LinkError> {
        if !addr.ip().is_loopback() {
            return Err(LinkError::NotLoopback(addr));
        }
        let listener = TcpListener::bind(addr).await?;
        let local_addr = listener.local_addr()?;
        let (events, _) = broadcast::channel(256);
        let inner = Arc::new(Inner {
            secret,
            current: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            events,
            next_conn: AtomicU64::new(1),
        });
        let accept_inner = inner.clone();
        tokio::spawn(async move {
            while let Ok((stream, peer)) = listener.accept().await {
                if !peer.ip().is_loopback() {
                    continue;
                }
                tokio::spawn(handle_conn(accept_inner.clone(), stream));
            }
        });
        Ok(AgentLink { inner, local_addr })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// True while an agent that passed the challenge is connected.
    pub fn connected(&self) -> bool {
        self.inner
            .current
            .lock()
            .map(|c| c.is_some())
            .unwrap_or(false)
    }

    /// Gives the messages from the agent other than effect results.
    pub fn events(&self) -> broadcast::Receiver<AgentMsg> {
        self.inner.events.subscribe()
    }

    /// Sends one effect request and waits for the result.
    pub async fn send(
        &self,
        req_id: u64,
        request: EffectRequest,
        by_user: String,
        ttl: Duration,
    ) -> Result<Reply, LinkError> {
        let tx = {
            let cur = self
                .inner
                .current
                .lock()
                .map_err(|_| LinkError::NotConnected)?;
            cur.as_ref()
                .map(|c| c.tx.clone())
                .ok_or(LinkError::NotConnected)?
        };
        let (reply_tx, reply_rx) = oneshot::channel();
        if let Ok(mut p) = self.inner.pending.lock() {
            p.insert(req_id, reply_tx);
        }
        let msg = BotMsg::EffectRequest {
            req_id,
            request,
            by_user,
            expires_at: now_ms() + ttl.as_millis() as u64,
        };
        if tx.send(msg).is_err() {
            self.forget(req_id);
            return Err(LinkError::NotConnected);
        }
        match tokio::time::timeout(REPLY_TIMEOUT, reply_rx).await {
            Ok(Ok(reply)) => Ok(reply),
            Ok(Err(_)) => Err(LinkError::NotConnected),
            Err(_) => {
                self.forget(req_id);
                Err(LinkError::Timeout)
            }
        }
    }

    fn forget(&self, req_id: u64) {
        if let Ok(mut p) = self.inner.pending.lock() {
            p.remove(&req_id);
        }
    }
}

async fn handle_conn(inner: Arc<Inner>, stream: TcpStream) {
    let Ok(ws) = tokio_tungstenite::accept_async(stream).await else {
        return;
    };
    let (mut ws_tx, mut ws_rx) = ws.split();

    let nonce = new_nonce();
    let challenge = serde_json::to_string(&BotMsg::Challenge {
        nonce: nonce.clone(),
    })
    .expect("serializes");
    if ws_tx.send(Message::Text(challenge.into())).await.is_err() {
        return;
    }
    let authed = match tokio::time::timeout(AUTH_TIMEOUT, next_agent_msg(&mut ws_rx)).await {
        Ok(Some(AgentMsg::Auth {
            hmac,
            protocol_version,
        })) => protocol_version == PROTOCOL_VERSION && verify(&inner.secret, &nonce, &hmac),
        _ => false,
    };
    if !authed {
        tracing::warn!("link: an agent failed the challenge");
        let _ = ws_tx.close().await;
        return;
    }

    let id = inner.next_conn.fetch_add(1, Ordering::Relaxed);
    let (tx, mut rx) = mpsc::unbounded_channel::<BotMsg>();
    if let Ok(mut cur) = inner.current.lock() {
        // Dropping the old sender ends the old writer, which closes it.
        *cur = Some(Conn { id, tx: tx.clone() });
    }
    tracing::info!("link: agent connected");

    let writer = tokio::spawn(async move {
        let mut ping = tokio::time::interval(Duration::from_secs(15));
        loop {
            tokio::select! {
                msg = rx.recv() => match msg {
                    Some(m) => {
                        let text = serde_json::to_string(&m).expect("serializes");
                        if ws_tx.send(Message::Text(text.into())).await.is_err() { break; }
                    }
                    None => break,
                },
                _ = ping.tick() => {
                    let text = serde_json::to_string(&BotMsg::Ping).expect("serializes");
                    if ws_tx.send(Message::Text(text.into())).await.is_err() { break; }
                }
            }
        }
        let _ = ws_tx.close().await;
    });

    while let Some(msg) = next_agent_msg(&mut ws_rx).await {
        match msg {
            AgentMsg::EffectResult {
                req_id,
                status,
                reason,
            } => {
                let waiter = inner
                    .pending
                    .lock()
                    .ok()
                    .and_then(|mut p| p.remove(&req_id));
                if let Some(w) = waiter {
                    let _ = w.send((status, reason));
                }
            }
            AgentMsg::Auth { .. } => break,
            AgentMsg::Pong => {}
            other => {
                let _ = inner.events.send(other);
            }
        }
    }

    if let Ok(mut cur) = inner.current.lock()
        && cur.as_ref().map(|c| c.id) == Some(id)
    {
        *cur = None;
    }
    drop(tx);
    writer.abort();
    tracing::info!("link: agent disconnected");
}

/// Reads the next agent message. Returns `None` on close or on any message
/// that does not parse.
async fn next_agent_msg(
    rx: &mut futures_util::stream::SplitStream<tokio_tungstenite::WebSocketStream<TcpStream>>,
) -> Option<AgentMsg> {
    loop {
        match rx.next().await? {
            Ok(Message::Text(text)) => return serde_json::from_str(&text).ok(),
            Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {}
            Ok(Message::Binary(_) | Message::Close(_)) | Err(_) => return None,
        }
    }
}
