use std::net::SocketAddr;
use std::time::Duration;

use fazbotage_agent::obs::{ObsEvent, ObsHub, PAGE, bind, incoming};
use fazbotage_protocol::effect::EffectId;
use fazbotage_protocol::message::ResultStatus;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn start(hub: ObsHub) -> SocketAddr {
    let (addr, fut) = bind("127.0.0.1:0".parse().unwrap(), hub).await.unwrap();
    tokio::spawn(fut);
    addr
}

/// Opens /events and returns the first `n` data lines.
async fn read_events(addr: SocketAddr, n: usize, after_open: impl FnOnce()) -> Vec<String> {
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(b"GET /events HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\n\r\n")
        .await
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut called = Some(after_open);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let text = String::from_utf8_lossy(&buf).to_string();
        let lines: Vec<String> = text
            .lines()
            .filter_map(|l| l.strip_prefix("data: "))
            .map(String::from)
            .collect();
        if lines.len() >= n {
            return lines;
        }
        if lines.len() == 1
            && let Some(f) = called.take()
        {
            f();
        }
        let read = tokio::time::timeout_at(deadline, s.read(&mut chunk))
            .await
            .expect("timed out")
            .unwrap();
        assert!(read > 0, "the server closed the stream");
        buf.extend_from_slice(&chunk[..read]);
    }
}

#[tokio::test]
async fn serve_refuses_public_address() {
    assert!(
        bind("0.0.0.0:0".parse().unwrap(), ObsHub::new())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn events_stream_starts_with_snapshot() {
    let addr = start(ObsHub::new()).await;
    let lines = read_events(addr, 1, || {}).await;
    assert!(lines[0].contains(r#""type":"snapshot""#), "{}", lines[0]);
    assert!(lines[0].contains(r#""shields":0"#));
}

#[tokio::test]
async fn incoming_event_reaches_stream() {
    let hub = ObsHub::new();
    let addr = start(hub.clone()).await;
    let h = hub.clone();
    let lines = read_events(addr, 2, move || {
        h.publish(incoming(
            "Ann <b>",
            EffectId::TvStatic,
            ResultStatus::Applied,
        ))
    })
    .await;
    assert!(lines[1].contains(r#""type":"incoming""#));
    assert!(lines[1].contains("Ann <b>"));
    assert!(lines[1].contains("TV static"));
}

#[test]
fn snapshot_keeps_last_five_and_shields() {
    let hub = ObsHub::new();
    for _ in 0..7 {
        hub.publish(incoming("u", EffectId::Jumpscare, ResultStatus::Applied));
    }
    hub.publish(ObsEvent::Shields {
        count: 2,
        armed: true,
    });
    let s = hub.snapshot();
    assert_eq!(s.recent.len(), 5);
    assert_eq!((s.shields, s.armed), (2, true));
}

#[test]
fn page_uses_text_content_only() {
    assert!(!PAGE.contains("innerHTML"));
    assert!(!PAGE.contains("outerHTML"));
    assert!(!PAGE.contains("insertAdjacentHTML"));
    assert!(PAGE.contains("textContent"));
}

#[tokio::test]
async fn page_route_serves_html() {
    let addr = start(ObsHub::new()).await;
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    assert!(out.starts_with("HTTP/1.1 200"));
    assert!(out.contains("EventSource"));
}
