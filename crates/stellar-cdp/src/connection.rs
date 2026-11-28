//! The WebSocket connection actor.
//!
//! ```text
//!   callers ──call()──▶ [pending map] ──▶ writer task ──▶ WebSocket ──▶ CEF
//!                           ▲                                  │
//!                           └──── resolve by id ◀── reader task ┘
//!                                                       │
//!   subscribers ◀── broadcast<Arc<RawEvent>> ◀──────────┘ (messages without id)
//! ```
//!
//! * Each command gets a fresh id; the response is routed back through a
//!   oneshot channel. Commands time out individually.
//! * When the socket dies, every in-flight command fails with
//!   [`CdpError::ConnectionClosed`] immediately (no waiting for timeouts), new
//!   commands fail fast, and event streams end with `None`.
//! * Dropping the last [`Connection`] handle aborts both tasks and closes the
//!   socket. Nothing leaks across reconnects.

use std::collections::HashMap;
use std::fmt;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::AbortHandle;
use tokio_tungstenite::tungstenite::Message;

use crate::commands::Command;
use crate::error::CdpError;
use crate::events::RawEvent;
use crate::http;
use crate::types::{SessionId, TargetId};

/// Tunables for a connection.
#[derive(Debug, Clone)]
pub struct ConnectionOptions {
    /// Per-command deadline.
    pub call_timeout: Duration,
    /// Deadline for the HTTP probe plus WebSocket handshake.
    pub connect_timeout: Duration,
    /// Events buffered per subscriber before it is told it lagged.
    pub event_capacity: usize,
}

impl Default for ConnectionOptions {
    fn default() -> Self {
        Self {
            call_timeout: Duration::from_secs(10),
            connect_timeout: Duration::from_secs(5),
            event_capacity: 1024,
        }
    }
}

type Reply = oneshot::Sender<Result<Value, CdpError>>;

#[derive(Default)]
struct Pending {
    closed: bool,
    map: HashMap<u64, (String, Reply)>,
}

/// State shared with the reader task. Deliberately does not own the tasks,
/// so there is no reference cycle keeping a dead connection alive.
struct Shared {
    pending: Mutex<Pending>,
    events: Mutex<Option<broadcast::Sender<Arc<RawEvent>>>>,
    closed: watch::Sender<bool>,
}

impl Shared {
    fn lock_pending(&self) -> MutexGuard<'_, Pending> {
        // A poisoned lock only means another thread panicked mid-insert; the
        // map itself is still consistent enough to drain.
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn shut_down(&self) {
        let drained: Vec<Reply> = {
            let mut p = self.lock_pending();
            p.closed = true;
            p.map.drain().map(|(_, (_, tx))| tx).collect()
        };
        for tx in drained {
            let _ = tx.send(Err(CdpError::ConnectionClosed));
        }
        self.events.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.closed.send_replace(true);
    }
}

struct Inner {
    shared: Arc<Shared>,
    out: mpsc::UnboundedSender<Message>,
    next_id: AtomicU64,
    opts: ConnectionOptions,
    url: String,
    tasks: [AbortHandle; 2],
}

impl Drop for Inner {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
        self.shared.shut_down();
    }
}

/// A cheap, cloneable handle to one CDP WebSocket.
#[derive(Clone)]
pub struct Connection {
    inner: Arc<Inner>,
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("url", &self.inner.url)
            .field("closed", &self.is_closed())
            .finish()
    }
}

impl Connection {
    /// Probe `/json/version` at `addr` and connect to the browser endpoint.
    pub async fn connect_browser(
        addr: SocketAddr,
        opts: ConnectionOptions,
    ) -> Result<Self, CdpError> {
        let version = http::version(addr, opts.connect_timeout).await?;
        let url = version
            .web_socket_debugger_url
            .unwrap_or_else(|| format!("ws://{addr}/devtools/browser"));
        Self::connect(&url, opts).await
    }

    /// Connect to a DevTools WebSocket URL (browser or page endpoint).
    pub async fn connect(url: &str, opts: ConnectionOptions) -> Result<Self, CdpError> {
        let handshake = tokio_tungstenite::connect_async(url);
        let (ws, _resp) = tokio::time::timeout(opts.connect_timeout, handshake)
            .await
            .map_err(|_| CdpError::Timeout {
                method: "WebSocket handshake".into(),
                after: opts.connect_timeout,
            })?
            .map_err(|e| CdpError::WebSocket(Box::new(e)))?;
        let (mut sink, mut stream) = ws.split();

        let (events_tx, _) = broadcast::channel(opts.event_capacity.max(16));
        let shared = Arc::new(Shared {
            pending: Mutex::new(Pending::default()),
            events: Mutex::new(Some(events_tx)),
            closed: watch::Sender::new(false),
        });

        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Message>();

        let writer_shared = Arc::clone(&shared);
        let writer = tokio::spawn(async move {
            while let Some(msg) = out_rx.recv().await {
                if let Err(err) = sink.send(msg).await {
                    tracing::debug!(%err, "cdp write failed");
                    break;
                }
            }
            let _ = sink.close().await;
            writer_shared.shut_down();
        });

        let reader_shared = Arc::clone(&shared);
        let reader = tokio::spawn(async move {
            while let Some(frame) = stream.next().await {
                let text = match frame {
                    Ok(Message::Text(t)) => t,
                    Ok(Message::Binary(b)) => match String::from_utf8(b.to_vec()) {
                        Ok(s) => s.into(),
                        Err(_) => continue,
                    },
                    Ok(Message::Close(frame)) => {
                        tracing::debug!(?frame, "cdp socket closed by peer");
                        break;
                    }
                    Ok(_) => continue,
                    Err(err) => {
                        tracing::debug!(%err, "cdp read failed");
                        break;
                    }
                };
                dispatch(&reader_shared, text.as_str());
            }
            reader_shared.shut_down();
        });

        Ok(Self {
            inner: Arc::new(Inner {
                shared,
                out: out_tx,
                next_id: AtomicU64::new(1),
                opts,
                url: url.to_owned(),
                tasks: [writer.abort_handle(), reader.abort_handle()],
            }),
        })
    }

    /// The WebSocket URL this connection was opened with.
    pub fn url(&self) -> &str {
        &self.inner.url
    }

    pub fn is_closed(&self) -> bool {
        *self.inner.shared.closed.borrow()
    }

    /// Resolves once the socket is gone.
    pub async fn closed(&self) {
        let mut rx = self.inner.shared.closed.subscribe();
        let _ = rx.wait_for(|c| *c).await;
    }

    /// Close the socket. In-flight commands fail with `ConnectionClosed`.
    pub fn close(&self) {
        let _ = self.inner.out.send(Message::Close(None));
    }

    /// Subscribe to every event on this socket (browser and all sessions).
    pub fn subscribe(&self) -> EventStream {
        let guard = self
            .inner
            .shared
            .events
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(tx) => EventStream { rx: tx.subscribe() },
            None => {
                let (tx, rx) = broadcast::channel(1);
                drop(tx);
                EventStream { rx }
            }
        }
    }

    /// Send a typed command to the browser (no session).
    pub async fn call<C: Command>(&self, cmd: &C) -> Result<C::Response, CdpError> {
        self.call_in(None, cmd).await
    }

    /// Send a typed command, optionally within a flattened session.
    pub async fn call_in<C: Command>(
        &self,
        session: Option<&SessionId>,
        cmd: &C,
    ) -> Result<C::Response, CdpError> {
        let params = serde_json::to_value(cmd).map_err(|source| CdpError::Decode {
            method: C::METHOD.into(),
            source,
        })?;
        let value = self.call_raw(C::METHOD, params, session).await?;
        serde_json::from_value(value).map_err(|source| CdpError::Decode {
            method: C::METHOD.into(),
            source,
        })
    }

    /// Send any method with untyped params. The escape hatch.
    pub async fn call_raw(
        &self,
        method: &str,
        params: Value,
        session: Option<&SessionId>,
    ) -> Result<Value, CdpError> {
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        {
            let mut p = self.inner.shared.lock_pending();
            if p.closed {
                return Err(CdpError::ConnectionClosed);
            }
            p.map.insert(id, (method.to_owned(), tx));
        }

        let mut msg = json!({ "id": id, "method": method, "params": params });
        if let Some(s) = session {
            msg["sessionId"] = Value::String(s.0.clone());
        }
        if self.inner.out.send(Message::text(msg.to_string())).is_err() {
            self.inner.shared.lock_pending().map.remove(&id);
            return Err(CdpError::ConnectionClosed);
        }

        let after = self.inner.opts.call_timeout;
        match tokio::time::timeout(after, rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(CdpError::ConnectionClosed),
            Err(_) => {
                self.inner.shared.lock_pending().map.remove(&id);
                Err(CdpError::Timeout {
                    method: method.to_owned(),
                    after,
                })
            }
        }
    }

    /// Attach to a target with a flattened session.
    pub async fn attach(&self, target_id: &TargetId) -> Result<Session, CdpError> {
        let resp = self
            .call(&crate::commands::target::AttachToTarget::flat(
                target_id.clone(),
            ))
            .await?;
        Ok(self.session(resp.session_id))
    }

    /// Wrap an existing session id.
    pub fn session(&self, id: SessionId) -> Session {
        Session {
            conn: self.clone(),
            id,
        }
    }
}

fn dispatch(shared: &Shared, text: &str) {
    let mut v: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(err) => {
            tracing::debug!(%err, "ignoring non-JSON cdp frame");
            return;
        }
    };

    if let Some(id) = v.get("id").and_then(Value::as_u64) {
        let Some((method, tx)) = shared.lock_pending().map.remove(&id) else {
            return; // timed out earlier; drop the late reply
        };
        let result = match v.get_mut("error") {
            Some(err) => Err(CdpError::Protocol {
                method,
                code: err.get("code").and_then(Value::as_i64).unwrap_or_default(),
                message: err
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                data: err.get("data").map(|d| {
                    d.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| d.to_string())
                }),
            }),
            None => Ok(v.get_mut("result").map(Value::take).unwrap_or(Value::Null)),
        };
        let _ = tx.send(result);
        return;
    }

    let Some(method) = v.get("method").and_then(Value::as_str).map(str::to_owned) else {
        return;
    };
    let session_id = v
        .get("sessionId")
        .and_then(Value::as_str)
        .map(SessionId::from);
    let params = v.get_mut("params").map(Value::take).unwrap_or(Value::Null);
    let event = Arc::new(RawEvent {
        method,
        session_id,
        params,
    });
    if let Some(tx) = shared
        .events
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        let _ = tx.send(event); // no subscribers is fine
    }
}

/// What an [`EventStream`] yields.
#[derive(Debug, Clone)]
pub enum Recv {
    Event(Arc<RawEvent>),
    /// The subscriber fell behind and `n` events were dropped. Consumers that
    /// track state should resynchronise (e.g. `Target.getTargets`).
    Lagged(u64),
}

/// A subscription to a connection's events.
#[derive(Debug)]
pub struct EventStream {
    rx: broadcast::Receiver<Arc<RawEvent>>,
}

impl EventStream {
    /// Next event; `None` once the connection is closed.
    pub async fn recv(&mut self) -> Option<Recv> {
        match self.rx.recv().await {
            Ok(e) => Some(Recv::Event(e)),
            Err(broadcast::error::RecvError::Lagged(n)) => Some(Recv::Lagged(n)),
            Err(broadcast::error::RecvError::Closed) => None,
        }
    }
}

/// A flattened session bound to one target.
#[derive(Debug, Clone)]
pub struct Session {
    conn: Connection,
    id: SessionId,
}

impl Session {
    pub fn id(&self) -> &SessionId {
        &self.id
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub async fn call<C: Command>(&self, cmd: &C) -> Result<C::Response, CdpError> {
        self.conn.call_in(Some(&self.id), cmd).await
    }

    pub async fn call_raw(&self, method: &str, params: Value) -> Result<Value, CdpError> {
        self.conn.call_raw(method, params, Some(&self.id)).await
    }

    /// Detach this session. Errors are ignored if the target is already gone.
    pub async fn detach(&self) -> Result<(), CdpError> {
        let cmd = crate::commands::target::DetachFromTarget {
            session_id: self.id.clone(),
        };
        match self.conn.call(&cmd).await {
            Ok(_) => Ok(()),
            Err(e) if e.is_target_gone() => Ok(()),
            Err(e) => Err(e),
        }
    }
}
