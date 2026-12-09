//! A local page for an OBS browser source. It shows the incoming sabotages
//! and the shield count. It listens on a loopback address only.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};

use axum::Router;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use fazbotage_protocol::effect::EffectId;
use fazbotage_protocol::message::ResultStatus;
use futures_util::Stream;
use serde::Serialize;
use tokio::sync::broadcast;

/// The page HTML.
pub const PAGE: &str = include_str!("page.html");

/// One change for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ObsEvent {
    Incoming {
        by_user: String,
        effect: EffectId,
        label: String,
        status: ResultStatus,
    },
    Shields {
        count: u32,
        armed: bool,
    },
    Killswitch {
        on: bool,
    },
}

/// The state that a new page gets first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ObsSnapshot {
    pub shields: u32,
    pub armed: bool,
    pub killswitch: bool,
    pub recent: VecDeque<ObsEvent>,
}

#[derive(Serialize)]
#[serde(tag = "type", rename = "snapshot")]
struct SnapshotMsg<'a> {
    shields: u32,
    armed: bool,
    killswitch: bool,
    recent: &'a VecDeque<ObsEvent>,
}

/// Sends changes to all open pages and keeps the snapshot current.
#[derive(Clone)]
pub struct ObsHub {
    tx: broadcast::Sender<ObsEvent>,
    snapshot: Arc<RwLock<ObsSnapshot>>,
}

impl Default for ObsHub {
    fn default() -> Self {
        ObsHub::new()
    }
}

impl ObsHub {
    pub fn new() -> ObsHub {
        let (tx, _) = broadcast::channel(64);
        ObsHub {
            tx,
            snapshot: Arc::new(RwLock::new(ObsSnapshot::default())),
        }
    }

    /// Records a change and sends it to the pages. A shield change that is
    /// the same as the snapshot sends nothing.
    pub fn publish(&self, ev: ObsEvent) {
        if let Ok(mut s) = self.snapshot.write() {
            match &ev {
                ObsEvent::Incoming { .. } => {
                    s.recent.push_back(ev.clone());
                    while s.recent.len() > 5 {
                        s.recent.pop_front();
                    }
                }
                ObsEvent::Shields { count, armed } => {
                    if s.shields == *count && s.armed == *armed {
                        return;
                    }
                    s.shields = *count;
                    s.armed = *armed;
                }
                ObsEvent::Killswitch { on } => s.killswitch = *on,
            }
        }
        let _ = self.tx.send(ev);
    }

    pub fn snapshot(&self) -> ObsSnapshot {
        self.snapshot.read().map(|s| s.clone()).unwrap_or_default()
    }
}

/// The error for an address that is not on this PC.
#[derive(Debug, thiserror::Error)]
pub enum ObsError {
    #[error("the OBS page address must be a loopback address, got {0}")]
    NotLoopback(SocketAddr),
    #[error("cannot listen: {0}")]
    Io(#[from] std::io::Error),
}

/// Binds the page server. Returns the bound address and the server future.
pub async fn bind(
    addr: SocketAddr,
    hub: ObsHub,
) -> Result<(SocketAddr, impl std::future::Future<Output = ()>), ObsError> {
    if !addr.ip().is_loopback() {
        return Err(ObsError::NotLoopback(addr));
    }
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let local = listener.local_addr()?;
    let app = Router::new()
        .route("/", get(page))
        .route("/events", get(events))
        .with_state(hub);
    let fut = async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("the OBS page stopped: {e}");
        }
    };
    Ok((local, fut))
}

async fn page() -> impl IntoResponse {
    Html(PAGE)
}

async fn events(State(hub): State<ObsHub>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let snap = hub.snapshot();
    let first = serde_json::to_string(&SnapshotMsg {
        shields: snap.shields,
        armed: snap.armed,
        killswitch: snap.killswitch,
        recent: &snap.recent,
    })
    .unwrap_or_default();
    let rx = hub.tx.subscribe();
    let stream = futures_util::stream::unfold((Some(first), rx), |(first, mut rx)| async move {
        if let Some(text) = first {
            return Some((Ok(Event::default().data(text)), (None, rx)));
        }
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let text = serde_json::to_string(&ev).unwrap_or_default();
                    return Some((Ok(Event::default().data(text)), (None, rx)));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// Makes the `Incoming` event for one request.
pub fn incoming(by_user: &str, effect: EffectId, status: ResultStatus) -> ObsEvent {
    ObsEvent::Incoming {
        by_user: by_user.to_string(),
        effect,
        label: effect.label().to_string(),
        status,
    }
}
