//! One task per attached page.
//!
//! The worker owns the page's CDP session and its record of what is applied.
//! It serialises all operations on that page, so reconciles, evaluations and
//! unloads never interleave, while different pages proceed in parallel and a
//! slow or hung window cannot stall the supervisor.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use serde_json::Value;
use stellar_cdp::commands::{page, runtime};
use stellar_cdp::{CdpError, Connection, Session, SessionId, TargetInfo};
use tokio::sync::{mpsc, oneshot};

use crate::classify::PageKind;
use crate::error::CoreError;
use crate::inject::{self, Injection, InjectionSet, World};

/// World used for Stellar's own style management, so nothing of ours is
/// visible in Steam's JS globals.
pub(crate) const STYLE_WORLD: &str = "stellar";

pub(crate) type Desired = Arc<Vec<InjectionSet>>;

pub(crate) enum PageCmd {
    Reconcile(Desired),
    Info {
        info: TargetInfo,
        kind: PageKind,
    },
    Evaluate {
        world: World,
        expression: String,
        reply: oneshot::Sender<Result<Value, CoreError>>,
    },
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
    /// The worker ended (target gone, attach failed, unloaded).
    Exited {
        target: TargetInfo,
        error: Option<String>,
    },
}

struct AppliedItem {
    key: String,
    world: World,
    is_style: bool,
    script_id: String,
}

struct AppliedSet {
    revision: u64,
    items: Vec<AppliedItem>,
    teardown: Option<(World, String)>,
}

fn set_revision(set: &InjectionSet) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    set.items.hash(&mut h);
    set.teardown.hash(&mut h);
    h.finish()
}

pub(crate) struct PageWorker {
    info: TargetInfo,
    kind: PageKind,
    session: Session,
    applied: HashMap<String, AppliedSet>,
    report: mpsc::UnboundedSender<Report>,
}

impl PageWorker {
    pub(crate) fn spawn(
        conn: Connection,
        info: TargetInfo,
        kind: PageKind,
        desired: Desired,
        report: mpsc::UnboundedSender<Report>,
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
            };

            let exit_error = match w.run(desired, &mut rx).await {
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
    ) -> Result<(), CdpError> {
        self.session.call(&page::Enable {}).await?;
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
        let mut desired = desired;

        while let Some(cmd) = rx.recv().await {
            match cmd {
                PageCmd::Reconcile(d) => {
                    desired = d;
                    self.reconcile(&desired).await?;
                }
                PageCmd::Info { info, kind } => {
                    self.info = info;
                    if kind != self.kind {
                        self.kind = kind;
                        self.reconcile(&desired).await?;
                    }
                }
                PageCmd::Evaluate {
                    world,
                    expression,
                    reply,
                } => {
                    let r = self.evaluate(&world, &expression).await;
                    let gone = matches!(&r, Err(CoreError::Cdp(e)) if e.is_target_gone() || e.is_disconnect());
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
        let wanted: Vec<&InjectionSet> = desired
            .iter()
            .filter(|s| {
                s.matcher
                    .matches(self.kind, &self.info.title, &self.info.url)
            })
            .collect();
        let mut last_error = None;

        // Remove sets that are no longer wanted or whose content changed.
        let stale: Vec<String> = self
            .applied
            .iter()
            .filter(|(id, a)| {
                !wanted
                    .iter()
                    .any(|s| &s.id == *id && set_revision(s) == a.revision)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            if let Err(e) = self.remove_set(&id).await {
                if e.is_target_gone() || e.is_disconnect() {
                    return Err(e);
                }
                last_error = Some(format!("removing {id}: {e}"));
            }
        }

        for set in wanted {
            if self.applied.contains_key(&set.id) {
                continue;
            }
            if let Err(e) = self.apply_set(set).await {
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

    async fn apply_set(&mut self, set: &InjectionSet) -> Result<(), CdpError> {
        let mut record = AppliedSet {
            revision: set_revision(set),
            items: Vec::new(),
            teardown: set.teardown.clone(),
        };
        let result = async {
            for item in &set.items {
                let key = inject::dom_key(&set.id, item.key());
                let (world, source, is_style) = match item {
                    Injection::Style { css, .. } => (
                        World::Isolated(STYLE_WORLD.into()),
                        inject::style_apply_js(&key, css),
                        true,
                    ),
                    Injection::Script { source, world, .. } => {
                        (world.clone(), inject::script_wrap_js(&key, source), false)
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
                record.items.push(AppliedItem {
                    key: key.clone(),
                    world: world.clone(),
                    is_style,
                    script_id: added.identifier,
                });
                // And now, for the document that is already loaded.
                if let Err(e) = self.eval_raw(&world, &source).await {
                    match e {
                        CoreError::Cdp(c) => return Err(c),
                        other => tracing::warn!(%key, %other, "current-document apply threw"),
                    }
                }
            }
            Ok(())
        }
        .await;
        // Record partial progress too, so a later removal cleans it up.
        self.applied.insert(set.id.clone(), record);
        result
    }

    async fn remove_set(&mut self, id: &str) -> Result<(), CdpError> {
        let Some(set) = self.applied.remove(id) else {
            return Ok(());
        };
        for item in &set.items {
            self.session
                .call(&page::RemoveScriptToEvaluateOnNewDocument {
                    identifier: item.script_id.clone(),
                })
                .await?;
            let undo = if item.is_style {
                inject::style_remove_js(&item.key)
            } else {
                inject::script_forget_js(&item.key)
            };
            if let Err(CoreError::Cdp(e)) = self.eval_raw(&item.world, &undo).await {
                return Err(e);
            }
        }
        if let Some((world, source)) = &set.teardown
            && let Err(CoreError::Cdp(e)) = self.eval_raw(world, source).await
        {
            return Err(e);
        }
        Ok(())
    }

    async fn evaluate(&self, world: &World, expression: &str) -> Result<Value, CoreError> {
        self.eval_raw(world, expression).await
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
