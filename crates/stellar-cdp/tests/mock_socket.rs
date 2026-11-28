//! Connection-actor behaviour against an in-process mock DevTools socket.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use stellar_cdp::{CdpError, Connection, ConnectionOptions, Recv};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

/// Mock behaviour per incoming method.
async fn mock_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
                while let Some(Ok(msg)) = ws.next().await {
                    let Message::Text(t) = msg else { continue };
                    let req: Value = serde_json::from_str(t.as_str()).unwrap();
                    let id = req["id"].clone();
                    let reply = match req["method"].as_str().unwrap() {
                        "Echo.params" => {
                            json!({"id": id, "result": {"params": req["params"], "session": req.get("sessionId")}})
                        }
                        "Fail.always" => {
                            json!({"id": id, "error": {"code": -32000, "message": "Session with given id not found"}})
                        }
                        "Emit.event" => {
                            let ev = json!({"method": "Page.loadEventFired", "sessionId": "S1", "params": {"timestamp": 1.0}});
                            ws.send(Message::text(ev.to_string())).await.unwrap();
                            json!({"id": id, "result": {}})
                        }
                        "Never.reply" => continue,
                        "Close.now" => {
                            let _ = ws.close(None).await;
                            return;
                        }
                        other => {
                            json!({"id": id, "error": {"code": -32601, "message": format!("'{other}' wasn't found")}})
                        }
                    };
                    ws.send(Message::text(reply.to_string())).await.unwrap();
                }
            });
        }
    });
    format!("ws://{addr}/devtools/browser/mock")
}

fn opts() -> ConnectionOptions {
    ConnectionOptions {
        call_timeout: Duration::from_millis(500),
        ..Default::default()
    }
}

#[tokio::test]
async fn round_trip_and_session_routing() {
    let conn = Connection::connect(&mock_server().await, opts())
        .await
        .unwrap();
    let r = conn
        .call_raw("Echo.params", json!({"a": 1}), None)
        .await
        .unwrap();
    assert_eq!(r["params"]["a"], 1);
    assert!(r["session"].is_null());

    let s = conn.session("S9".into());
    let r = s.call_raw("Echo.params", json!({})).await.unwrap();
    assert_eq!(r["session"], "S9");
}

#[tokio::test]
async fn concurrent_calls_are_correlated() {
    let conn = Connection::connect(&mock_server().await, opts())
        .await
        .unwrap();
    let futs = (0..50).map(|i| {
        let c = conn.clone();
        async move {
            c.call_raw("Echo.params", json!({"i": i}), None)
                .await
                .unwrap()["params"]["i"]
                .as_i64()
                .unwrap()
        }
    });
    let got = futures_util::future::join_all(futs).await;
    assert_eq!(got, (0..50).collect::<Vec<_>>());
}

#[tokio::test]
async fn protocol_errors_are_typed() {
    let conn = Connection::connect(&mock_server().await, opts())
        .await
        .unwrap();
    let err = conn
        .call_raw("Fail.always", json!({}), None)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, CdpError::Protocol { code: -32000, method, .. } if method == "Fail.always")
    );
    assert!(err.is_target_gone());
    assert!(!err.is_disconnect());
}

#[tokio::test]
async fn events_are_broadcast_with_session() {
    let conn = Connection::connect(&mock_server().await, opts())
        .await
        .unwrap();
    let mut a = conn.subscribe();
    let mut b = conn.subscribe();
    conn.call_raw("Emit.event", json!({}), None).await.unwrap();
    for stream in [&mut a, &mut b] {
        match stream.recv().await.unwrap() {
            Recv::Event(e) => {
                assert_eq!(e.method, "Page.loadEventFired");
                assert_eq!(e.session_id.as_ref().unwrap().as_str(), "S1");
            }
            Recv::Lagged(_) => panic!("unexpected lag"),
        }
    }
}

#[tokio::test]
async fn timeout_then_connection_still_usable() {
    let conn = Connection::connect(&mock_server().await, opts())
        .await
        .unwrap();
    let err = conn
        .call_raw("Never.reply", json!({}), None)
        .await
        .unwrap_err();
    assert!(matches!(err, CdpError::Timeout { .. }));
    assert!(conn.call_raw("Echo.params", json!({}), None).await.is_ok());
}

#[tokio::test]
async fn peer_close_fails_inflight_fast_and_ends_streams() {
    let conn = Connection::connect(
        &mock_server().await,
        ConnectionOptions {
            call_timeout: Duration::from_secs(30),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut events = conn.subscribe();
    let inflight = {
        let c = conn.clone();
        tokio::spawn(async move { c.call_raw("Never.reply", json!({}), None).await })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    let _ = conn.call_raw("Close.now", json!({}), None).await;

    let started = std::time::Instant::now();
    let res = inflight.await.unwrap();
    assert!(matches!(res, Err(CdpError::ConnectionClosed)), "{res:?}");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "in-flight call must not wait for its timeout"
    );

    tokio::time::timeout(Duration::from_secs(2), conn.closed())
        .await
        .unwrap();
    assert!(conn.is_closed());
    assert!(events.recv().await.is_none(), "event stream ends on close");
    assert!(
        conn.subscribe().recv().await.is_none(),
        "late subscribers end immediately"
    );
    assert!(matches!(
        conn.call_raw("Echo.params", json!({}), None).await,
        Err(CdpError::ConnectionClosed)
    ));
}

#[tokio::test]
async fn connect_refused_is_error_not_hang() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}/x", l.local_addr().unwrap());
    drop(l);
    let r = Connection::connect(&url, opts()).await;
    assert!(r.is_err());
    assert!(r.unwrap_err().is_disconnect());
}
