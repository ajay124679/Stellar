//! The connection supervisor.
//!
//! ```text
//!            ┌──────────── backoff ◀───────────┐
//!            ▼                                 │
//!  Starting → Searching → Connecting → Connected ── socket lost / Steam quit
//!                 │  locate() fails        │
//!                 └──▶ Waiting(reason) ────┘
//! ```
//!
//! While connected, the supervisor follows `Target.*` events, runs one
//! [`PageWorker`](crate::page) per page, and pushes the current desired state
//! to each. Callers only ever talk to a [`SupervisorHandle`].

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;
use stellar_cdp::commands::target;
use stellar_cdp::{Connection, ConnectionOptions, Event, Recv, SessionId, TargetId, TargetInfo};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::backoff::Backoff;
use crate::classify::{PageKind, SteamProfile};
use crate::error::CoreError;
use crate::inject::{InjectionSet, Realm};
use crate::locate::{self, Endpoint, LocatorConfig};
use crate::page::{Desired, PageCmd, PageWorker, Report};
use crate::status::{PageEvent, PageStatus, Phase, Status};

#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    pub locator: LocatorConfig,
    pub profile: SteamProfile,
    pub connection: ConnectionOptions,
    pub backoff_initial: Duration,
    pub backoff_max: Duration,
    /// How long shutdown waits for pages to remove their injections.
    pub unload_timeout: Duration,
    /// Safety-net resync of all targets. Catches title changes that some
    /// CEF builds never announce, and anything lost to event lag.
    pub resync_interval: Duration,
    /// Files Stellar answers requests for itself, in every attached page
    /// (Millennium themes' `https://millennium.host/…` addresses).
    pub assets: Option<crate::assets::Assets>,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            locator: LocatorConfig::default(),
            profile: SteamProfile::default(),
            connection: ConnectionOptions::default(),
            backoff_initial: Duration::from_millis(250),
            backoff_max: Duration::from_secs(10),
            unload_timeout: Duration::from_secs(3),
            resync_interval: Duration::from_secs(5),
            assets: None,
        }
    }
}

enum Cmd {
    SetLayer {
        owner: String,
        sets: Vec<InjectionSet>,
    },
    Evaluate {
        target: TargetId,
        realm: Realm,
        expression: String,
        reply: oneshot::Sender<Result<Value, CoreError>>,
    },
    Shutdown(oneshot::Sender<()>),
}

/// Cheap, cloneable control surface for a running supervisor.
#[derive(Clone, Debug)]
pub struct SupervisorHandle {
    cmd: mpsc::UnboundedSender<Cmd>,
    status: watch::Receiver<Status>,
    events: broadcast::Sender<PageEvent>,
}

impl SupervisorHandle {
    /// Replace everything owned by `owner` (e.g. `"themes"`, `"plugins"`).
    /// The effective desired state is the union of all owners' sets.
    pub fn set_layer(&self, owner: impl Into<String>, sets: Vec<InjectionSet>) {
        let _ = self.cmd.send(Cmd::SetLayer {
            owner: owner.into(),
            sets,
        });
    }

    /// Current status snapshot.
    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }

    /// Watch status changes.
    pub fn watch_status(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }

    /// Wait until `pred` holds, or `timeout` passes.
    pub async fn wait_for(
        &self,
        timeout: Duration,
        pred: impl FnMut(&Status) -> bool,
    ) -> Option<Status> {
        let mut rx = self.status.clone();
        tokio::time::timeout(timeout, rx.wait_for(pred))
            .await
            .ok()?
            .ok()
            .map(|s| s.clone())
    }

    /// Page lifecycle events (attach, navigate, bindings…).
    pub fn subscribe(&self) -> broadcast::Receiver<PageEvent> {
        self.events.subscribe()
    }

    /// Evaluate an expression in an attached page, in a world
    /// (`World::Main`, `World::Isolated(..)`) or a specific context id.
    pub async fn evaluate(
        &self,
        target: &TargetId,
        realm: impl Into<Realm>,
        expression: impl Into<String>,
    ) -> Result<Value, CoreError> {
        let (reply, rx) = oneshot::channel();
        self.cmd
            .send(Cmd::Evaluate {
                target: target.clone(),
                realm: realm.into(),
                expression: expression.into(),
                reply,
            })
            .map_err(|_| CoreError::Stopped)?;
        rx.await.map_err(|_| CoreError::Stopped)?
    }

    /// Remove all injections from every page, disconnect, and stop.
    pub async fn shutdown(&self) {
        let (tx, rx) = oneshot::channel();
        if self.cmd.send(Cmd::Shutdown(tx)).is_ok() {
            let _ = rx.await;
        }
    }
}

struct PageEntry {
    info: TargetInfo,
    kind: PageKind,
    worker: Option<mpsc::UnboundedSender<PageCmd>>,
    session: Option<SessionId>,
    applied: Vec<String>,
    last_error: Option<String>,
}

enum End {
    Lost(String),
    Shutdown(oneshot::Sender<()>),
}

/// What the supervisor is waiting for, and since when.
struct Waiting {
    code: String,
    since: Instant,
}

/// The longest pause between looks, so windows are themed as Steam opens
/// them rather than seconds later. While Steam isn't running a look is only
/// a list of process names, so once a second costs next to nothing. Once
/// something runs, its debug port opens within moments: it's tried twice a
/// second for a minute and a half, and after that (debugging is off, most
/// likely) the back-off takes over.
fn longest_wait(code: &str, waited: Duration) -> Option<Duration> {
    if code == "steam-not-running" {
        return Some(Duration::from_secs(1));
    }
    (waited < Duration::from_secs(90)).then_some(Duration::from_millis(500))
}

/// The supervisor task. Create with [`Supervisor::spawn`].
pub struct Supervisor {
    cfg: SupervisorConfig,
    cmd_rx: mpsc::UnboundedReceiver<Cmd>,
    status_tx: watch::Sender<Status>,
    events_tx: broadcast::Sender<PageEvent>,
    layers: BTreeMap<String, Vec<InjectionSet>>,
    desired: Desired,
    status: Status,
}

impl std::fmt::Debug for Supervisor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Supervisor")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Supervisor {
    /// Start supervising on the current tokio runtime.
    pub fn spawn(cfg: SupervisorConfig) -> SupervisorHandle {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (status_tx, status_rx) = watch::channel(Status::default());
        let (events_tx, _) = broadcast::channel(512);
        let sup = Supervisor {
            cfg,
            cmd_rx,
            status_tx,
            events_tx: events_tx.clone(),
            layers: BTreeMap::new(),
            desired: Arc::new(Vec::new()),
            status: Status::default(),
        };
        tokio::spawn(sup.run());
        SupervisorHandle {
            cmd: cmd_tx,
            status: status_rx,
            events: events_tx,
        }
    }

    async fn run(mut self) {
        let mut backoff = Backoff::new(self.cfg.backoff_initial, self.cfg.backoff_max);
        let mut waiting = Waiting {
            code: String::new(),
            since: Instant::now(),
        };
        let done = loop {
            // Looking again while waiting is not news: status watchers only
            // hear about it when something changes.
            if !matches!(self.status.phase, Phase::Waiting { .. }) {
                self.set_phase(Phase::Searching, None);
            }
            let locator = self.cfg.locator.clone();
            let located = match self
                .idle(async move { locate::locate(&locator).await })
                .await
            {
                Ok(r) => r,
                Err(tx) => break Some(tx),
            };
            let endpoint = match located {
                Ok(ep) => ep,
                Err(e) => {
                    if let Err(tx) = self
                        .wait(&mut backoff, &mut waiting, e.code(), e.to_string())
                        .await
                    {
                        break Some(tx);
                    }
                    continue;
                }
            };

            self.set_phase(Phase::Connecting, Some(endpoint.clone()));
            let opts = self.cfg.connection.clone();
            let connected = match self.idle(Connection::connect(&endpoint.ws_url, opts)).await {
                Ok(r) => r,
                Err(tx) => break Some(tx),
            };
            let conn = match connected {
                Ok(c) => c,
                Err(e) => {
                    if let Err(tx) = self
                        .wait(&mut backoff, &mut waiting, "connect-failed", e.to_string())
                        .await
                    {
                        break Some(tx);
                    }
                    continue;
                }
            };

            match self.connected(conn, endpoint, &mut backoff).await {
                End::Shutdown(tx) => break Some(tx),
                End::Lost(reason) => {
                    let _ = self.events_tx.send(PageEvent::ConnectionLost);
                    self.status.pages.clear();
                    if let Err(tx) = self
                        .wait(&mut backoff, &mut waiting, "connection-lost", reason)
                        .await
                    {
                        break Some(tx);
                    }
                }
            }
        };
        self.status.pages.clear();
        self.set_phase(Phase::Stopped, None);
        if let Some(tx) = done {
            let _ = tx.send(());
        }
    }

    /// Drive `fut` while still serving commands. `Err` means shut down.
    async fn idle<F: std::future::Future>(
        &mut self,
        fut: F,
    ) -> Result<F::Output, oneshot::Sender<()>> {
        tokio::pin!(fut);
        loop {
            tokio::select! {
                out = &mut fut => return Ok(out),
                cmd = self.cmd_rx.recv() => match cmd {
                    None => {
                        let (tx, _rx) = oneshot::channel();
                        return Err(tx);
                    }
                    Some(Cmd::Shutdown(tx)) => return Err(tx),
                    Some(Cmd::SetLayer { owner, sets }) => self.update_layer(owner, sets),
                    Some(Cmd::Evaluate { reply, .. }) => { let _ = reply.send(Err(CoreError::NotConnected)); }
                },
            }
        }
    }

    async fn wait(
        &mut self,
        backoff: &mut Backoff,
        waiting: &mut Waiting,
        code: &str,
        reason: String,
    ) -> Result<(), oneshot::Sender<()>> {
        if waiting.code != code {
            // Something changed (Steam started, say): try again soon.
            backoff.reset();
            *waiting = Waiting {
                code: code.to_owned(),
                since: Instant::now(),
            };
        }
        let mut delay = backoff.next_delay();
        if let Some(most) = longest_wait(code, waiting.since.elapsed()) {
            delay = delay.min(most);
        }
        tracing::debug!(code, %reason, ?delay, "waiting before next attempt");
        let same = matches!(&self.status.phase, Phase::Waiting { code: c, reason: r, .. } if c == code && *r == reason);
        if !same {
            self.set_phase(
                Phase::Waiting {
                    retry_in_ms: delay.as_millis() as u64,
                    code: code.to_owned(),
                    reason,
                },
                None,
            );
        }
        self.idle(tokio::time::sleep(delay)).await
    }

    fn update_layer(&mut self, owner: String, sets: Vec<InjectionSet>) {
        if sets.is_empty() {
            self.layers.remove(&owner);
        } else {
            self.layers.insert(owner, sets);
        }
        // Later owners win on id collisions; ids are namespaced so this is rare.
        let mut by_id: BTreeMap<String, InjectionSet> = BTreeMap::new();
        for set in self.layers.values().flatten() {
            by_id.insert(set.id.clone(), set.clone());
        }
        self.desired = Arc::new(by_id.into_values().collect());
    }

    fn set_phase(&mut self, phase: Phase, endpoint: Option<Endpoint>) {
        self.status.phase = phase;
        if endpoint.is_some()
            || matches!(
                self.status.phase,
                Phase::Searching | Phase::Waiting { .. } | Phase::Stopped
            )
        {
            self.status.endpoint = endpoint;
        }
        self.publish();
    }

    fn publish(&self) {
        self.status_tx.send_replace(self.status.clone());
    }

    async fn connected(
        &mut self,
        conn: Connection,
        endpoint: Endpoint,
        backoff: &mut Backoff,
    ) -> End {
        let mut events = conn.subscribe();
        let (report_tx, mut report_rx) = mpsc::unbounded_channel::<Report>();
        let mut pages: HashMap<TargetId, PageEntry> = HashMap::new();
        let mut sessions: HashMap<SessionId, TargetId> = HashMap::new();
        let ua = endpoint.user_agent.clone();

        // Serve files browser-wide, as Millennium does: that reaches windows
        // opened from now on, however Steam opens them. Windows that already
        // exist aren't covered by it (Chromium keeps their loaders), so each
        // attached page enables `Fetch` as well; where both could answer, the
        // page's own interception gets the request, so it's answered once.
        let patterns = self
            .cfg
            .assets
            .as_ref()
            .map(|a| a.0.patterns())
            .unwrap_or_default();
        let browser_fetch = async {
            if patterns.is_empty() {
                return;
            }
            use stellar_cdp::commands::fetch::{Enable, RequestPattern};
            let patterns = patterns
                .iter()
                .cloned()
                .map(RequestPattern::before_sending)
                .collect();
            match conn.call(&Enable { patterns }).await {
                Ok(_) => tracing::debug!("serving theme files browser-wide"),
                Err(e) => tracing::info!(%e, "serving theme files window by window only"),
            }
        };
        let initial = async {
            conn.call(&target::SetDiscoverTargets { discover: true })
                .await?;
            browser_fetch.await;
            conn.call(&target::GetTargets {}).await
        };
        let targets = match self.idle(initial).await {
            Err(tx) => return End::Shutdown(tx),
            Ok(Err(e)) => return End::Lost(format!("initial sync failed: {e}")),
            Ok(Ok(t)) => t.target_infos,
        };

        self.status.connections += 1;
        // A new Steam session: its windows are checked afresh.
        self.status.theme_files = None;
        self.set_phase(Phase::Connected, Some(endpoint));
        backoff.reset();
        for t in targets {
            self.upsert_target(&conn, &mut pages, &report_tx, t, &ua);
        }
        self.publish_pages(&pages);

        let mut resync = tokio::time::interval(self.cfg.resync_interval);
        resync.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        resync.tick().await; // the first tick fires immediately; we just synced

        loop {
            tokio::select! {
                _ = resync.tick() => resync_targets(&conn, &report_tx),
                ev = events.recv() => match ev {
                    None => return End::Lost("socket closed".into()),
                    Some(Recv::Lagged(n)) => {
                        tracing::warn!(n, "event stream lagged; resynchronising targets");
                        resync_targets(&conn, &report_tx);
                    }
                    Some(Recv::Event(raw)) => {
                        let Some(event) = raw.decode() else { continue };
                        // The browser-wide `Fetch` pauses requests with no session.
                        if raw.session_id.is_none()
                            && let Event::RequestPaused { request_id, url, method, headers } = event
                        {
                            if let Some(source) = self.cfg.assets.clone() {
                                tracing::debug!(%url, "theme file requested");
                                tokio::spawn(crate::assets::answer(
                                    conn.clone(), None, source, request_id, url, method, headers,
                                ));
                            }
                            continue;
                        }
                        let from = raw.session_id.as_ref().and_then(|s| sessions.get(s)).cloned();
                        self.on_event(&conn, &mut pages, &mut sessions, &report_tx, event, from, &ua);
                    }
                },
                Some(report) = report_rx.recv() => self.on_report(&conn, &mut pages, &mut sessions, &report_tx, report, &ua),
                cmd = self.cmd_rx.recv() => match cmd {
                    None => return End::Shutdown(oneshot::channel().0),
                    Some(Cmd::Shutdown(tx)) => {
                        self.unload_all(&mut pages).await;
                        conn.close();
                        return End::Shutdown(tx);
                    }
                    Some(Cmd::SetLayer { owner, sets }) => {
                        self.update_layer(owner, sets);
                        for id in pages.keys().cloned().collect::<Vec<_>>() {
                            self.ensure_worker(&conn, &mut pages, &report_tx, &id);
                        }
                        for p in pages.values() {
                            if let Some(w) = &p.worker { let _ = w.send(PageCmd::Reconcile(Arc::clone(&self.desired))); }
                        }
                    }
                    Some(Cmd::Evaluate { target, realm, expression, reply }) => {
                        match pages.get(&target).and_then(|p| p.worker.as_ref()) {
                            Some(w) => {
                                if let Err(mpsc::error::SendError(PageCmd::Evaluate { reply, .. })) =
                                    w.send(PageCmd::Evaluate { realm, expression, reply })
                                {
                                    let _ = reply.send(Err(CoreError::NoSuchPage(target.to_string())));
                                }
                            }
                            None => { let _ = reply.send(Err(CoreError::NoSuchPage(target.to_string()))); }
                        }
                    }
                },
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn on_event(
        &mut self,
        conn: &Connection,
        pages: &mut HashMap<TargetId, PageEntry>,
        sessions: &mut HashMap<SessionId, TargetId>,
        report_tx: &mpsc::UnboundedSender<Report>,
        event: Event,
        from: Option<TargetId>,
        ua: &str,
    ) {
        match event {
            Event::TargetCreated(info) | Event::TargetInfoChanged(info) => {
                self.upsert_target(conn, pages, report_tx, info, ua);
                self.publish_pages(pages);
            }
            Event::TargetDestroyed(id) | Event::TargetCrashed(id) => {
                if let Some(p) = pages.remove(&id) {
                    if let Some(s) = p.session {
                        sessions.remove(&s);
                    }
                    let _ = self.events_tx.send(PageEvent::Detached { target_id: id });
                    self.publish_pages(pages);
                }
            }
            Event::AttachedToTarget { session_id, target } => {
                sessions.insert(session_id.clone(), target.target_id.clone());
                if let Some(p) = pages.get_mut(&target.target_id) {
                    p.session = Some(session_id);
                }
            }
            Event::DetachedFromTarget { session_id, .. } => {
                if let Some(id) = sessions.remove(&session_id)
                    && let Some(p) = pages.get_mut(&id)
                {
                    p.session = None;
                }
            }
            Event::FrameNavigated {
                parent_id: None,
                url,
                ..
            } => {
                if let Some(id) = from {
                    refresh_info(conn, report_tx, &id);
                    if let Some(p) = pages.get(&id) {
                        let _ = self.events_tx.send(PageEvent::Navigated {
                            target_id: id,
                            kind: p.kind,
                            url,
                            same_document: false,
                        });
                    }
                }
            }
            Event::NavigatedWithinDocument { frame_id, url } => {
                // Only the main frame's id equals the target id in Chromium.
                if let Some(id) = from.filter(|id| id.as_str() == frame_id) {
                    refresh_info(conn, report_tx, &id);
                    if let Some(p) = pages.get(&id) {
                        let _ = self.events_tx.send(PageEvent::Navigated {
                            target_id: id,
                            kind: p.kind,
                            url,
                            same_document: true,
                        });
                    }
                }
            }
            Event::LoadEventFired | Event::DomContentEventFired => {
                // A new document is parsed: anything that raced the
                // navigation goes back in (only what's missing).
                if matches!(event, Event::DomContentEventFired)
                    && let Some(w) = from
                        .as_ref()
                        .and_then(|id| pages.get(id))
                        .and_then(|p| p.worker.as_ref())
                {
                    let _ = w.send(PageCmd::Loaded);
                }
                if let Some(id) = from {
                    refresh_info(conn, report_tx, &id);
                    if matches!(event, Event::LoadEventFired) {
                        let _ = self.events_tx.send(PageEvent::Loaded { target_id: id });
                    }
                }
            }
            Event::RequestPaused {
                request_id,
                url,
                method,
                headers,
            } => {
                // Only pages we enabled `Fetch` on pause requests, and only
                // for the asset source's own addresses.
                let session = from
                    .as_ref()
                    .and_then(|id| pages.get(id))
                    .and_then(|p| p.session.clone());
                tracing::debug!(%url, ?from, has_session = session.is_some(), "theme file requested");
                if let (Some(sid), Some(source)) = (session, self.cfg.assets.clone()) {
                    tokio::spawn(crate::assets::answer(
                        conn.clone(),
                        Some(sid),
                        source,
                        request_id,
                        url,
                        method,
                        headers,
                    ));
                }
            }
            Event::BindingCalled {
                name,
                payload,
                execution_context_id,
            } => {
                if let Some(id) = from {
                    let _ = self.events_tx.send(PageEvent::Binding {
                        target_id: id,
                        name,
                        payload,
                        context_id: execution_context_id,
                    });
                }
            }
            _ => {}
        }
    }

    fn on_report(
        &mut self,
        conn: &Connection,
        pages: &mut HashMap<TargetId, PageEntry>,
        sessions: &mut HashMap<SessionId, TargetId>,
        report_tx: &mpsc::UnboundedSender<Report>,
        report: Report,
        ua: &str,
    ) {
        match report {
            Report::Probe(ok) => {
                // One window that can't load them is enough to put every
                // window on inline CSS: the theme then looks the same in all.
                let now = match (self.status.theme_files, ok) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (_, Some(true)) => Some(true),
                    (was, None) => was,
                };
                if now != self.status.theme_files {
                    if now == Some(false) {
                        tracing::warn!("a Steam window can't load served theme files");
                    } else {
                        tracing::info!("theme files reach Steam's windows");
                    }
                    self.status.theme_files = now;
                    self.publish();
                }
            }
            Report::Info(info) => {
                if pages.contains_key(&info.target_id) {
                    self.upsert_target(conn, pages, report_tx, info, ua);
                }
            }
            Report::Targets(list) => {
                let live: Vec<&TargetId> = list.iter().map(|t| &t.target_id).collect();
                let gone: Vec<TargetId> = pages
                    .keys()
                    .filter(|id| !live.contains(id))
                    .cloned()
                    .collect();
                for id in gone {
                    if let Some(p) = pages.remove(&id) {
                        if let Some(s) = p.session {
                            sessions.remove(&s);
                        }
                        let _ = self.events_tx.send(PageEvent::Detached { target_id: id });
                    }
                }
                for info in list {
                    self.upsert_target(conn, pages, report_tx, info, ua);
                }
            }
            Report::Attached { target, session } => {
                sessions.insert(session.clone(), target.target_id.clone());
                if let Some(p) = pages.get_mut(&target.target_id) {
                    p.session = Some(session);
                    let _ = self.events_tx.send(PageEvent::Attached {
                        target_id: target.target_id.clone(),
                        kind: p.kind,
                        title: p.info.title.clone(),
                        url: p.info.url.clone(),
                    });
                }
            }
            Report::Applied {
                target,
                applied,
                error,
            } => {
                if let Some(p) = pages.get_mut(&target.target_id) {
                    p.applied = applied;
                    if error.is_some() {
                        p.last_error = error;
                    }
                }
            }
            Report::Exited { target, error } => {
                if let Some(p) = pages.get_mut(&target.target_id) {
                    p.worker = None;
                    p.applied.clear();
                    if let Some(s) = p.session.take() {
                        sessions.remove(&s);
                    }
                    if error.is_some() {
                        p.last_error = error;
                    } else if pages.contains_key(&target.target_id) {
                        // Detached while the target lives on (e.g. a DevTools
                        // window took over). Re-attach so injections survive.
                        let id = target.target_id.clone();
                        self.ensure_worker(conn, pages, report_tx, &id);
                    }
                }
            }
        }
        self.publish_pages(pages);
    }

    fn upsert_target(
        &mut self,
        conn: &Connection,
        pages: &mut HashMap<TargetId, PageEntry>,
        report_tx: &mpsc::UnboundedSender<Report>,
        info: TargetInfo,
        ua: &str,
    ) {
        let kind = self.cfg.profile.classify(&info, ua);
        if !crate::classify::injectable(&info, kind) {
            return;
        }
        let id = info.target_id.clone();
        match pages.get_mut(&id) {
            Some(p) => {
                let changed =
                    p.info.title != info.title || p.info.url != info.url || p.kind != kind;
                p.info = info.clone();
                p.kind = kind;
                if changed {
                    if let Some(w) = &p.worker {
                        let _ = w.send(PageCmd::Info {
                            info: info.clone(),
                            kind,
                        });
                    }
                    let _ = self.events_tx.send(PageEvent::InfoChanged {
                        target_id: id.clone(),
                        kind,
                        title: info.title,
                        url: info.url,
                    });
                }
            }
            None => {
                pages.insert(
                    id.clone(),
                    PageEntry {
                        info,
                        kind,
                        worker: None,
                        session: None,
                        applied: Vec::new(),
                        last_error: None,
                    },
                );
            }
        }
        self.ensure_worker(conn, pages, report_tx, &id);
    }

    /// Attach to a page if policy allows and nobody is attached yet.
    fn ensure_worker(
        &self,
        conn: &Connection,
        pages: &mut HashMap<TargetId, PageEntry>,
        report_tx: &mpsc::UnboundedSender<Report>,
        id: &TargetId,
    ) {
        let Some(p) = pages.get_mut(id) else { return };
        if p.worker.is_some() || p.kind.is_forbidden() {
            return;
        }
        // Remote web pages are only attached when something targets them.
        if p.kind == PageKind::Web
            && !self
                .desired
                .iter()
                .any(|s| s.matcher.matches(p.kind, &p.info.title, &p.info.url))
        {
            return;
        }
        p.worker = Some(PageWorker::spawn(
            conn.clone(),
            p.info.clone(),
            p.kind,
            Arc::clone(&self.desired),
            report_tx.clone(),
            self.cfg
                .assets
                .as_ref()
                .map(|a| a.0.patterns())
                .unwrap_or_default(),
            // Check that served files load in each Steam window as it comes,
            // until one can't. Not in the hidden SharedJSContext, which is
            // never themed, nor web pages, which have their own rules.
            self.cfg
                .assets
                .as_ref()
                .filter(|_| self.status.theme_files != Some(false))
                .filter(|_| {
                    !matches!(
                        p.kind,
                        PageKind::Web | PageKind::Overlay | PageKind::SharedContext
                    )
                })
                .and_then(|a| a.0.probe_url()),
        ));
    }

    fn publish_pages(&mut self, pages: &HashMap<TargetId, PageEntry>) {
        let mut list: Vec<PageStatus> = pages
            .values()
            .map(|p| PageStatus {
                target_id: p.info.target_id.clone(),
                title: p.info.title.clone(),
                url: p.info.url.clone(),
                kind: p.kind,
                attached: p.session.is_some(),
                applied: p.applied.clone(),
                last_error: p.last_error.clone(),
            })
            .collect();
        list.sort_by(|a, b| {
            (a.kind, &a.title, &a.target_id).cmp(&(b.kind, &b.title, &b.target_id))
        });
        if list != self.status.pages {
            self.status.pages = list;
            self.publish();
        }
    }

    async fn unload_all(&mut self, pages: &mut HashMap<TargetId, PageEntry>) {
        let mut waits = Vec::new();
        for p in pages.values_mut() {
            if let Some(w) = p.worker.take() {
                let (tx, rx) = oneshot::channel();
                if w.send(PageCmd::Unload(tx)).is_ok() {
                    waits.push(rx);
                }
            }
        }
        let all = futures_join(waits);
        if tokio::time::timeout(self.cfg.unload_timeout, all)
            .await
            .is_err()
        {
            tracing::warn!("some pages did not finish unloading in time");
        }
    }
}

/// Re-list all targets off the main loop.
fn resync_targets(conn: &Connection, report_tx: &mpsc::UnboundedSender<Report>) {
    let conn = conn.clone();
    let tx = report_tx.clone();
    tokio::spawn(async move {
        match conn.call(&target::GetTargets {}).await {
            Ok(r) => {
                let _ = tx.send(Report::Targets(r.target_infos));
            }
            Err(e) => tracing::debug!(%e, "target resync failed"),
        }
    });
}

/// Re-read a target's title/URL off the main loop and feed it back as a report.
fn refresh_info(conn: &Connection, report_tx: &mpsc::UnboundedSender<Report>, id: &TargetId) {
    let conn = conn.clone();
    let tx = report_tx.clone();
    let target_id = id.clone();
    tokio::spawn(async move {
        if let Ok(r) = conn.call(&target::GetTargetInfo { target_id }).await {
            let _ = tx.send(Report::Info(r.target_info));
        }
    });
}

async fn futures_join(waits: Vec<oneshot::Receiver<()>>) {
    for w in waits {
        let _ = w.await;
    }
}
