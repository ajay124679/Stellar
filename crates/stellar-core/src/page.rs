//! One task per attached page.
//!
//! The worker owns the page's CDP session and its record of what is applied.
//! It serialises all operations on that page, so reconciles, evaluations and
//! unloads never interleave, while different pages proceed in parallel and a
//! slow or hung window cannot stall the supervisor.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use stellar_cdp::commands::{page, runtime};
use stellar_cdp::{CdpError, Connection, Session, SessionId, TargetInfo};
use tokio::sync::{mpsc, oneshot, watch};

use crate::classify::PageKind;
use crate::error::CoreError;
use crate::inject::{self, Injection, InjectionSet, Realm, World};

/// World used for Stellar's own style management, so nothing of ours is
/// visible in Steam's JS globals.
pub(crate) const STYLE_WORLD: &str = "stellar";

pub(crate) type Desired = Arc<Vec<InjectionSet>>;

/// How long windows wait for each other to be ready to load served files.
const READY_WAIT: Duration = Duration::from_millis(500);

/// What a window needs to load the files Stellar serves.
pub(crate) struct Serving {
    /// The addresses to answer (see [`AssetSource`](crate::AssetSource)).
    pub patterns: Vec<String>,
    /// Closed while no window is getting ready.
    pub all_ready: Arc<watch::Sender<()>>,
    /// Held until this window is ready.
    pub ticket: Option<watch::Receiver<()>>,
}

/// Have `session`'s requests for these addresses paused, for us to answer.
async fn serve_files(session: &Session, patterns: &[String]) -> Result<(), CdpError> {
    use stellar_cdp::commands::fetch::{Enable, RequestPattern};
    let patterns = patterns
        .iter()
        .cloned()
        .map(RequestPattern::before_sending)
        .collect();
    session.call(&Enable { patterns }).await.map(|_| ())
}

pub(crate) enum PageCmd {
    Reconcile(Desired),
    Info {
        info: TargetInfo,
        kind: PageKind,
    },
    Evaluate {
        realm: Realm,
        expression: String,
        reply: oneshot::Sender<Result<Value, CoreError>>,
    },
    /// The page finished parsing a new document: put back anything that
    /// missed it.
    Loaded,
    /// Ask again for this window's requests for served files.
    ServeAgain,
    /// Remove everything we injected, then exit.
    Unload(oneshot::Sender<()>),
}

pub(crate) enum Report {
    Attached {
        target: TargetInfo,
        session: SessionId,
    },
    Applied {
        target: TargetInfo,
        applied: Vec<String>,
        error: Option<String>,
    },
    /// Fresh target info fetched after a load/navigation.
    Info(TargetInfo),
    /// A full target list from a periodic or lag-triggered resync.
    Targets(Vec<TargetInfo>),
    /// A window couldn't load the probe stylesheet at first.
    Unserved,
    /// Whether the window loaded the asset probe stylesheet (`None`: it
    /// couldn't tell, e.g. it has no document yet).
    Probe(Option<bool>),
    /// The worker ended (target gone, attach failed, unloaded).
    Exited {
        target: TargetInfo,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ItemKind {
    Style,
    Script,
    Binding { name: String },
}

struct AppliedItem {
    /// DOM key (`set/item`).
    key: String,
    revision: u64,
    world: World,
    kind: ItemKind,
    /// `addScriptToEvaluateOnNewDocument` identifier (empty for bindings).
    script_id: String,
}

struct AppliedSet {
    revision: u64,
    items: Vec<AppliedItem>,
    teardown: Option<(World, String)>,
}

/// The items of `set` that apply to a page — and the revision of exactly
/// that subset, so a page whose kind changes gets the right items even when
/// the set as a whole still matches.
fn effective<'a>(
    set: &'a InjectionSet,
    kind: PageKind,
    title: &str,
    url: &str,
) -> (Vec<&'a Injection>, u64) {
    let items: Vec<&Injection> = set
        .items
        .iter()
        .filter(|i| i.applies_to(kind, title, url))
        .collect();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    items.hash(&mut h);
    set.teardown.hash(&mut h);
    (items, h.finish())
}

pub(crate) struct PageWorker {
    info: TargetInfo,
    kind: PageKind,
    session: Session,
    applied: HashMap<String, AppliedSet>,
    report: mpsc::UnboundedSender<Report>,
    runtime_enabled: bool,
}

impl PageWorker {
    pub(crate) fn spawn(
        conn: Connection,
        info: TargetInfo,
        kind: PageKind,
        desired: Desired,
        report: mpsc::UnboundedSender<Report>,
        serving: Serving,
        probe: Option<String>,
    ) -> mpsc::UnboundedSender<PageCmd> {
        let (tx, mut rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let session = match conn.attach(&info.target_id).await {
                Ok(s) => s,
                Err(e) => {
                    let _ = report.send(Report::Exited {
                        target: info,
                        error: Some(format!("attach failed: {e}")),
                    });
                    return;
                }
            };
            let _ = report.send(Report::Attached {
                target: info.clone(),
                session: session.id().clone(),
            });
            let mut w = PageWorker {
                info,
                kind,
                session,
                applied: HashMap::new(),
                report,
                runtime_enabled: false,
            };

            let exit_error = match w.run(desired, &mut rx, serving, probe).await {
                Ok(()) => None,
                Err(e) if e.is_target_gone() || e.is_disconnect() => None,
                Err(e) => Some(e.to_string()),
            };
            let _ = w.report.send(Report::Exited {
                target: w.info.clone(),
                error: exit_error,
            });
        });
        tx
    }

    async fn run(
        &mut self,
        desired: Desired,
        rx: &mut mpsc::UnboundedReceiver<PageCmd>,
        serving: Serving,
        probe: Option<String>,
    ) -> Result<(), CdpError> {
        let Serving {
            patterns,
            all_ready,
            mut ticket,
        } = serving;
        self.session.call(&page::Enable {}).await?;
        // Before anything is injected, so the first request for a served
        // file is already ours to answer.
        if !patterns.is_empty() {
            let session = self.session.clone();
            let asked = serve_files(&session, &patterns);
            tokio::pin!(asked);
            let answer = match tokio::time::timeout(READY_WAIT, &mut asked).await {
                Ok(answer) => answer,
                Err(_) => {
                    // A window this slow doesn't hold up the others.
                    ticket = None;
                    asked.await
                }
            };
            if let Err(e) = answer {
                if e.is_target_gone() || e.is_disconnect() {
                    return Err(e);
                }
                tracing::warn!(%e, "this Steam build won't let Stellar serve theme files");
            }
            // Steam's menus and dialogs load files through the window that
            // opened them. One that asks for a file before that window is
            // ready keeps going to the network, so all get ready first.
            drop(ticket);
            let _ = tokio::time::timeout(READY_WAIT, all_ready.closed()).await;
        }
        // The page may have finished loading before we subscribed, in which
        // case no load event will ever tell us its real title.
        let fresh = self
            .session
            .connection()
            .call(&stellar_cdp::commands::target::GetTargetInfo {
                target_id: self.info.target_id.clone(),
            })
            .await?;
        let _ = self.report.send(Report::Info(fresh.target_info));
        self.reconcile(&desired).await?;
        if let Some(url) = probe {
            // Off the worker's path: it can take a few seconds.
            let session = self.session.clone();
            let report = self.report.clone();
            tokio::spawn(async move {
                let loads = async |tries| {
                    let js = crate::assets::probe_js(&url, tries);
                    let mut eval = stellar_cdp::commands::runtime::Evaluate::value(js);
                    eval.await_promise = Some(true);
                    match session.call(&eval).await {
                        Ok(r) => r.into_value().ok().and_then(|v| v.as_bool()),
                        Err(_) => None,
                    }
                };
                let mut ok = loads(1).await;
                if ok == Some(false) {
                    // The window that opened this one has to be asked again,
                    // and which that is isn't always known: all of them are.
                    // The theme's links try again by themselves.
                    let _ = report.send(Report::Unserved);
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    ok = loads(3).await;
                }
                let _ = report.send(Report::Probe(ok));
            });
        }
        let mut desired = desired;

        while let Some(cmd) = rx.recv().await {
            match cmd {
                PageCmd::Reconcile(d) => {
                    desired = d;
                    self.reconcile(&desired).await?;
                }
                PageCmd::Info { info, kind } => {
                    // Title/URL matter too: sets may target `title:` or `url:`.
                    let changed = kind != self.kind
                        || info.title != self.info.title
                        || info.url != self.info.url;
                    self.info = info;
                    self.kind = kind;
                    if changed {
                        self.reconcile(&desired).await?;
                    }
                }
                PageCmd::Loaded => {
                    self.refresh_document(&desired).await?;
                }
                PageCmd::ServeAgain => {
                    if let Err(e) = serve_files(&self.session, &patterns).await
                        && (e.is_target_gone() || e.is_disconnect())
                    {
                        return Err(e);
                    }
                }
                PageCmd::Evaluate {
                    realm,
                    expression,
                    reply,
                } => {
                    let r = match realm {
                        Realm::World(w) => self.eval_raw(&w, &expression).await,
                        Realm::Context(id) => self.eval_in(id, &expression).await,
                    };
                    // A reply to a document that has since gone is dropped;
                    // only a closed window or a lost connection ends us.
                    let gone = matches!(&r, Err(CoreError::Cdp(e)) if (e.is_target_gone() && !e.is_context_gone()) || e.is_disconnect());
                    let _ = reply.send(r);
                    if gone {
                        return Ok(());
                    }
                }
                PageCmd::Unload(done) => {
                    let ids: Vec<String> = self.applied.keys().cloned().collect();
                    for id in ids {
                        if let Err(e) = self.remove_set(&id).await {
                            tracing::debug!(target = %self.info.target_id, %e, "unload step failed");
                            if e.is_target_gone() || e.is_disconnect() {
                                break;
                            }
                        }
                    }
                    let _ = self.session.detach().await;
                    let _ = done.send(());
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// Make this page match `desired`. Idempotent; returns early only when
    /// the target or connection is gone.
    async fn reconcile(&mut self, desired: &[InjectionSet]) -> Result<(), CdpError> {
        let (kind, title, url) = (self.kind, self.info.title.clone(), self.info.url.clone());
        let wanted: Vec<(&InjectionSet, Vec<&Injection>, u64)> = desired
            .iter()
            .filter(|s| s.matcher.matches(kind, &title, &url))
            .map(|s| {
                let (items, rev) = effective(s, kind, &title, &url);
                (s, items, rev)
            })
            .filter(|(_, items, _)| !items.is_empty())
            .collect();
        let mut last_error = None;

        // 1. Remove sets that are no longer wanted at all (runs teardown).
        let gone: Vec<String> = self
            .applied
            .keys()
            .filter(|id| !wanted.iter().any(|(s, _, _)| &s.id == *id))
            .cloned()
            .collect();
        for id in gone {
            if let Err(e) = self.remove_set(&id).await {
                if e.is_target_gone() || e.is_disconnect() {
                    return Err(e);
                }
                last_error = Some(format!("removing {id}: {e}"));
            }
        }

        // 2. Apply new sets; diff changed ones item by item. An update never
        //    removes a stylesheet before its replacement is in place, so hot
        //    reloads cannot flash unstyled content, and teardown hooks only
        //    run on real removal.
        for (set, items, rev) in wanted {
            if self.applied.get(&set.id).is_some_and(|a| a.revision == rev) {
                continue;
            }
            if let Err(e) = self.sync_set(set, &items, rev).await {
                if e.is_target_gone() || e.is_disconnect() {
                    return Err(e);
                }
                tracing::warn!(set = %set.id, target = %self.info.title, %e, "apply failed");
                last_error = Some(format!("applying {}: {e}", set.id));
            }
        }

        let mut applied: Vec<String> = self.applied.keys().cloned().collect();
        applied.sort();
        let _ = self.report.send(Report::Applied {
            target: self.info.clone(),
            applied,
            error: last_error,
        });
        Ok(())
    }

    /// After a new document loaded: put back what missed it. An apply can
    /// race a navigation (it lands on the page being left, and the new page
    /// started before the add-script registration), so ask the page which
    /// of our items it lacks, and send only those again. Re-applying is
    /// harmless: scripts run once per document, styles reuse their element.
    async fn refresh_document(&mut self, desired: &[InjectionSet]) -> Result<(), CdpError> {
        let (kind, title, url) = (self.kind, self.info.title.clone(), self.info.url.clone());
        let mut by_world: Vec<(World, Vec<(String, &Injection)>)> = Vec::new();
        for set in desired
            .iter()
            .filter(|s| self.applied.contains_key(&s.id) && s.matcher.matches(kind, &title, &url))
        {
            let (items, _) = effective(set, kind, &title, &url);
            for item in items {
                let world = match item {
                    Injection::Style { .. } => World::Isolated(STYLE_WORLD.into()),
                    Injection::Script { world, .. } => world.clone(),
                    Injection::Binding { .. } => continue,
                };
                let key = inject::dom_key(&set.id, item.key());
                match by_world.iter_mut().find(|(w, _)| *w == world) {
                    Some((_, v)) => v.push((key, item)),
                    None => by_world.push((world, vec![(key, item)])),
                }
            }
        }
        for (world, items) in by_world {
            let want: Vec<(&str, &str)> = items
                .iter()
                .map(|(k, i)| {
                    (
                        k.as_str(),
                        if matches!(i, Injection::Style { .. }) {
                            "style"
                        } else {
                            "script"
                        },
                    )
                })
                .collect();
            let check = format!(
                "(() => {{ const done = globalThis.__stellarScripts; return {}.filter(([k, t]) => t === 'style' ? !document.querySelector('style[data-stellar=\"' + CSS.escape(k) + '\"]') : !(done && done.has(k))).map(([k]) => k); }})()",
                serde_json::to_string(&want).unwrap_or_else(|_| "[]".into())
            );
            // Only a closed page or a lost connection ends the worker: the
            // document may already be giving way to the next one, which
            // gets its own refresh.
            let missing: Vec<String> = match self.eval_raw(&world, &check).await {
                Ok(v) => serde_json::from_value(v).unwrap_or_default(),
                Err(CoreError::Cdp(e))
                    if e.is_disconnect() || (e.is_target_gone() && !e.is_context_gone()) =>
                {
                    return Err(e);
                }
                Err(_) => continue,
            };
            for (key, item) in items.iter().filter(|(k, _)| missing.contains(k)) {
                let source = match item {
                    Injection::Style { css, .. } => inject::style_apply_js(key, css),
                    Injection::Script { source, .. } => inject::script_wrap_js(key, source),
                    Injection::Binding { .. } => continue,
                };
                tracing::debug!(%key, target = %self.info.title, "re-applied after a navigation");
                match self.eval_raw(&world, &source).await {
                    Err(CoreError::Cdp(e))
                        if e.is_disconnect() || (e.is_target_gone() && !e.is_context_gone()) =>
                    {
                        return Err(e);
                    }
                    Err(e) => tracing::debug!(%key, %e, "re-apply didn't land"),
                    Ok(_) => {}
                }
            }
        }
        Ok(())
    }

    /// Bring one set to `items`, reusing unchanged items from the previous
    /// application of the same set.
    async fn sync_set(
        &mut self,
        set: &InjectionSet,
        items: &[&Injection],
        revision: u64,
    ) -> Result<(), CdpError> {
        let mut previous: Vec<AppliedItem> = self
            .applied
            .remove(&set.id)
            .map(|a| a.items)
            .unwrap_or_default();
        let mut record = AppliedSet {
            revision,
            items: Vec::new(),
            teardown: set.teardown.clone(),
        };

        let result = async {
            for item in items {
                let key = inject::dom_key(&set.id, item.key());
                let item_rev = item.revision();
                let old = previous
                    .iter()
                    .position(|o| o.key == key)
                    .map(|i| previous.swap_remove(i));
                let applied = match old {
                    Some(o) if o.revision == item_rev => o,
                    old => self.apply_item(&key, item, item_rev, old).await?,
                };
                record.items.push(applied);
            }
            // Items that disappeared from the set.
            for o in std::mem::take(&mut previous) {
                self.undo_item(&o).await?;
            }
            Ok(())
        }
        .await;
        // Record progress even on failure, so a later removal cleans it up;
        // anything left in `previous` is still live in the page.
        record.items.extend(previous);
        self.applied.insert(set.id.clone(), record);
        result
    }

    /// Install one item (replacing `old` in place when given).
    async fn apply_item(
        &mut self,
        key: &str,
        item: &Injection,
        revision: u64,
        old: Option<AppliedItem>,
    ) -> Result<AppliedItem, CdpError> {
        if let Some(o) = &old {
            self.retire_item(o).await?;
        }
        let (world, source, kind) = match item {
            Injection::Style { css, .. } => (
                World::Isolated(STYLE_WORLD.into()),
                inject::style_apply_js(key, css),
                ItemKind::Style,
            ),
            Injection::Script { source, world, .. } => (
                world.clone(),
                inject::script_wrap_js(key, source),
                ItemKind::Script,
            ),
            Injection::Binding { name, world, .. } => {
                if !self.runtime_enabled {
                    // Bindings are only installed while the Runtime domain is
                    // enabled (verified against Chromium 158).
                    self.session.call(&runtime::Enable {}).await?;
                    self.runtime_enabled = true;
                }
                self.session
                    .call(&runtime::AddBinding {
                        name: name.clone(),
                        execution_context_name: Some(world.clone()),
                    })
                    .await?;
                return Ok(AppliedItem {
                    key: key.to_owned(),
                    revision,
                    world: World::Isolated(world.clone()),
                    kind: ItemKind::Binding { name: name.clone() },
                    script_id: String::new(),
                });
            }
        };
        let world_name = match &world {
            World::Main => None,
            World::Isolated(n) => Some(n.clone()),
        };
        let added = self
            .session
            .call(&page::AddScriptToEvaluateOnNewDocument {
                source: source.clone(),
                world_name,
                run_immediately: None,
            })
            .await?;
        // And now for the document that is already loaded.
        match self.eval_raw(&world, &source).await {
            // The document is giving way to the next, which the registration
            // above already covers.
            Err(CoreError::Cdp(c)) if c.is_context_gone() => {
                tracing::debug!(%key, "document changed while applying");
            }
            Err(CoreError::Cdp(c)) => return Err(c),
            Err(other) => tracing::warn!(%key, %other, "current-document apply threw"),
            Ok(_) => {}
        }
        Ok(AppliedItem {
            key: key.to_owned(),
            revision,
            world,
            kind,
            script_id: added.identifier,
        })
    }

    /// Stop an item from reaching future documents, and make a script
    /// re-runnable, *without* removing a style from the current document —
    /// used before replacing an item in place.
    async fn retire_item(&self, item: &AppliedItem) -> Result<(), CdpError> {
        match &item.kind {
            ItemKind::Binding { name } => {
                self.session
                    .call(&runtime::RemoveBinding { name: name.clone() })
                    .await?;
            }
            kind => {
                self.session
                    .call(&page::RemoveScriptToEvaluateOnNewDocument {
                        identifier: item.script_id.clone(),
                    })
                    .await?;
                if *kind == ItemKind::Script
                    && let Err(CoreError::Cdp(e)) = self
                        .eval_raw(&item.world, &inject::script_forget_js(&item.key))
                        .await
                {
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// Fully remove an item from the page.
    async fn undo_item(&self, item: &AppliedItem) -> Result<(), CdpError> {
        self.retire_item(item).await?;
        if item.kind == ItemKind::Style
            && let Err(CoreError::Cdp(e)) = self
                .eval_raw(&item.world, &inject::style_remove_js(&item.key))
                .await
            && !e.is_context_gone()
        {
            return Err(e);
        }
        Ok(())
    }

    async fn remove_set(&mut self, id: &str) -> Result<(), CdpError> {
        let Some(set) = self.applied.remove(id) else {
            return Ok(());
        };
        // Teardown first, while the set's scripts and host bindings are still
        // in place, so unload hooks can still talk to the host.
        if let Some((world, source)) = &set.teardown {
            // Own scope, so teardown code may declare `const`s freely and
            // never collides with earlier evaluations in the same world.
            let wrapped = format!("(() => {{\n{source}\n}})()");
            match self.eval_raw(world, &wrapped).await {
                Err(CoreError::Cdp(e)) if e.is_context_gone() => {}
                Err(CoreError::Cdp(e)) => return Err(e),
                Err(e) => tracing::warn!(set = %id, %e, "teardown threw"),
                Ok(_) => {}
            }
        }
        for item in &set.items {
            self.undo_item(item).await?;
        }
        Ok(())
    }

    async fn eval_in(&self, context_id: i64, expression: &str) -> Result<Value, CoreError> {
        let cmd = runtime::Evaluate::value(expression)
            .awaiting()
            .in_context(context_id);
        self.session
            .call(&cmd)
            .await?
            .into_value()
            .map_err(CoreError::Script)
    }

    /// Evaluate in the current document, in `world`.
    async fn eval_raw(&self, world: &World, expression: &str) -> Result<Value, CoreError> {
        let mut cmd = runtime::Evaluate::value(expression).awaiting();
        if let World::Isolated(name) = world {
            cmd = cmd.in_context(self.world_context(name).await?);
        }
        self.session
            .call(&cmd)
            .await?
            .into_value()
            .map_err(CoreError::Script)
    }

    /// Execution context of a named isolated world in the main frame.
    /// Chromium keys worlds by name per frame, so this returns the same world
    /// the add-script registration uses.
    async fn world_context(&self, name: &str) -> Result<i64, CdpError> {
        let tree = self.session.call(&page::GetFrameTree {}).await?;
        let world = self
            .session
            .call(&page::CreateIsolatedWorld {
                frame_id: tree.frame_tree.frame.id,
                world_name: name.to_owned(),
                grant_univeral_access: false,
            })
            .await?;
        Ok(world.execution_context_id)
    }
}
