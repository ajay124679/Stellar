//! The host: everything Stellar runs while `stellar run` is up.
//!
//! ```text
//!   files ─watch─▶ rescan ─▶ compile themes ─▶ set_layer("themes") ─┐
//!                        └─▶ compile plugins ─▶ set_layer("plugins") ┼─▶ Supervisor ─▶ Steam
//!   PageEvent::Binding ─▶ bridge (permission check, storage, log) ◀──┘      │
//!   PageEvent::Navigated / status changes ─▶ lifecycle dispatch ─────────────┘
//! ```

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;
use stellar_core::cdp::TargetId;
use stellar_core::{
    PageEvent, PageKind, Realm, Status, Supervisor, SupervisorConfig, SupervisorHandle, World,
};
use stellar_loader::{
    Changed, Config, Delivery, Library, LoadError, Paths, QuickArea, QuickCss, compile_themes_with,
};
use stellar_manifest::{Kind, Permission, Risk};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::bridge;
use crate::compile::{BindingTokens, PluginStatus, RouteTable, compile_plugins, plugin_world};
use crate::menu::{self, MenuOp};
use crate::net::HttpOverride;
use crate::purchases;
use crate::scan::Finding;
use crate::storage::PluginStorage;

const MAX_LOGS: usize = 300;

/// Brings up Stellar's window at one of [`crate::VIEWS`], for the button in
/// Steam. The error is shown to the user.
#[derive(Clone)]
pub struct OpenWindow(pub Arc<OpenFn>);

type OpenFn = dyn Fn(&str) -> Result<(), String> + Send + Sync;

impl std::fmt::Debug for OpenWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OpenWindow")
    }
}

#[derive(Debug, Clone)]
pub struct HostConfig {
    pub paths: Paths,
    pub supervisor: SupervisorConfig,
    pub routes: RouteTable,
    /// Watch the home directory for changes (hot reload).
    pub watch: bool,
    pub debounce: Duration,
    /// Steam's install folder, for plugins with the `library` permission.
    /// `None` finds it the way `stellar launch` does.
    pub steam_root: Option<PathBuf>,
    /// Replaces real network requests made for `stellar.net.get` (tests,
    /// embedders). `None` uses the system's curl.
    pub http: Option<HttpOverride>,
    /// What the button in Steam opens for everything it doesn't do itself.
    pub open_window: Option<OpenWindow>,
}

impl HostConfig {
    pub fn new(paths: Paths) -> Self {
        Self {
            paths,
            supervisor: SupervisorConfig::default(),
            routes: RouteTable::default(),
            watch: true,
            debounce: Duration::from_millis(150),
            steam_root: None,
            http: None,
            open_window: None,
        }
    }
}

fn quick_view(quick: &QuickCss, on: bool) -> QuickView {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (&quick.steam, &quick.web).hash(&mut h);
    for a in QuickArea::ALL {
        quick.problem(a).hash(&mut h);
    }
    QuickView {
        on,
        steam: quick.steam.len(),
        web: quick.web.len(),
        rev: format!("{:016x}", h.finish()),
    }
}

fn has_theme_scripts(p: &stellar_loader::Package) -> bool {
    p.manifest.kind == Kind::Theme
        && p.millennium
            .as_ref()
            .is_some_and(stellar_loader::MillenniumTheme::has_scripts)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PermissionView {
    pub name: Permission,
    pub risk: Risk,
    pub granted: bool,
    pub description: &'static str,
}

/// Everything the CLI and panel show about one installed package.
#[derive(Debug, Clone, Serialize)]
pub struct PackageView {
    pub id: String,
    pub short_id: String,
    pub kind: Kind,
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    pub enabled: bool,
    /// `active`, `disabled`, or `blocked`.
    pub state: &'static str,
    /// Sensitive permissions still awaiting a grant.
    pub needs: Vec<Permission>,
    pub permissions: Vec<PermissionView>,
    pub targets: Vec<String>,
    pub warnings: Vec<String>,
    pub findings: Vec<Finding>,
    pub dir: String,
    /// A full theme: one at a time, best applied with a Steam restart.
    pub exclusive: bool,
    /// A Millennium theme's options, with what's chosen now.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<stellar_loader::millennium::ThemeOption>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LogLine {
    pub at_ms: u64,
    pub source: String,
    pub level: String,
    pub message: String,
}

/// The user's Quick CSS, without its text (see [`Host::quick_css`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct QuickView {
    pub on: bool,
    /// Size of each file, in bytes.
    pub steam: usize,
    pub web: usize,
    /// Changes whenever either file's content does.
    pub rev: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct HostState {
    pub packages: Vec<PackageView>,
    pub errors: Vec<LoadError>,
    pub config_error: Option<String>,
    pub logs: Vec<LogLine>,
    /// Increments on every reload.
    pub generation: u64,
    pub quick: QuickView,
    /// Whether Stellar's button shows in Steam's title bar.
    pub steam_button: bool,
}

impl HostState {
    pub fn package(&self, id: &str) -> Option<&PackageView> {
        self.packages
            .iter()
            .find(|p| p.id == id || p.short_id == id)
    }
}

enum Cmd {
    Reload,
    SetEnabled {
        id: String,
        on: bool,
        reply: oneshot::Sender<Result<String, String>>,
    },
    Grant {
        id: String,
        permission: Permission,
        on: bool,
        reply: oneshot::Sender<Result<String, String>>,
    },
    SetOption {
        id: String,
        name: String,
        /// `None` puts the option back to the theme's default.
        value: Option<String>,
        reply: oneshot::Sender<Result<String, String>>,
    },
    /// Save (`Some`) or just read (`None`) the Quick CSS of an area.
    Quick {
        area: QuickArea,
        css: Option<String>,
        reply: oneshot::Sender<Result<String, String>>,
    },
    Setting {
        setting: Setting,
        on: bool,
        reply: oneshot::Sender<Result<String, String>>,
    },
    Remove {
        id: String,
        reply: oneshot::Sender<Result<(String, std::path::PathBuf), String>>,
    },
    Shutdown(oneshot::Sender<()>),
}

/// Stellar's own switches that the host acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    QuickCss,
    SteamButton,
}

/// Handle to a running host. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Host {
    supervisor: SupervisorHandle,
    cmd: mpsc::UnboundedSender<Cmd>,
    state: watch::Receiver<HostState>,
}

impl Host {
    /// Start the supervisor and the host loop on the current runtime.
    pub fn start(cfg: HostConfig) -> Result<Host, String> {
        cfg.paths
            .ensure()
            .map_err(|e| format!("cannot create {}: {e}", cfg.paths.home.display()))?;
        let watcher = if cfg.watch {
            Some(
                stellar_loader::watch(&cfg.paths, cfg.debounce)
                    .map_err(|e| format!("cannot watch files: {e}"))?,
            )
        } else {
            None
        };
        // Millennium themes' files, answered at the address Millennium uses.
        let theme_files = Arc::new(crate::theme_files::ThemeFiles::default());
        let mut sup_cfg = cfg.supervisor.clone();
        if sup_cfg.assets.is_none() {
            sup_cfg.assets = Some(stellar_core::Assets(theme_files.clone()));
        }
        let supervisor = Supervisor::spawn(sup_cfg);
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (state_tx, state_rx) = watch::channel(HostState::default());
        let lp = Loop {
            storage: PluginStorage::new(cfg.paths.state().join("storage")),
            net_slots: Arc::new(tokio::sync::Semaphore::new(6)),
            profile: cfg.supervisor.profile.name.clone(),
            theme_files,
            delivery: Delivery::Linked,
            steamui: None,
            classes: None,
            cfg,
            sup: supervisor.clone(),
            state_tx,
            tokens: BindingTokens::default(),
            bindings: HashMap::new(),
            plugin_perms: HashMap::new(),
            logs: VecDeque::new(),
            last_config: Config::default(),
            generation: 0,
            seen: HashMap::new(),
            last_phase: String::new(),
            known_errors: HashSet::new(),
            quick: QuickCss::default(),
            menu_binding: String::new(),
        };
        tokio::spawn(lp.run(watcher, cmd_rx));
        Ok(Host {
            supervisor,
            cmd: cmd_tx,
            state: state_rx,
        })
    }

    pub fn supervisor(&self) -> &SupervisorHandle {
        &self.supervisor
    }

    pub fn state(&self) -> HostState {
        self.state.borrow().clone()
    }

    pub fn watch_state(&self) -> watch::Receiver<HostState> {
        self.state.clone()
    }

    /// Re-scan packages and config now.
    pub fn reload(&self) {
        let _ = self.cmd.send(Cmd::Reload);
    }

    /// Enable/disable by id (`theme:x`, `plugin:x` or unambiguous `x`).
    /// Persists to config.toml. Returns the qualified id.
    pub async fn set_enabled(&self, id: &str, on: bool) -> Result<String, String> {
        let (reply, rx) = oneshot::channel();
        self.cmd
            .send(Cmd::SetEnabled {
                id: id.into(),
                on,
                reply,
            })
            .map_err(|_| "host stopped".to_owned())?;
        rx.await.map_err(|_| "host stopped".to_owned())?
    }

    /// Grant (or revoke) a permission the plugin declares.
    pub async fn grant(
        &self,
        id: &str,
        permission: Permission,
        on: bool,
    ) -> Result<String, String> {
        let (reply, rx) = oneshot::channel();
        self.cmd
            .send(Cmd::Grant {
                id: id.into(),
                permission,
                on,
                reply,
            })
            .map_err(|_| "host stopped".to_owned())?;
        rx.await.map_err(|_| "host stopped".to_owned())?
    }

    /// Set one of a Millennium theme's options (`None`: back to its default;
    /// an empty `name` with `None` resets them all). Only values the theme
    /// itself offers are accepted.
    pub async fn set_option(
        &self,
        id: &str,
        name: &str,
        value: Option<&str>,
    ) -> Result<String, String> {
        let (reply, rx) = oneshot::channel();
        self.cmd
            .send(Cmd::SetOption {
                id: id.into(),
                name: name.into(),
                value: value.map(str::to_owned),
                reply,
            })
            .map_err(|_| "host stopped".to_owned())?;
        rx.await.map_err(|_| "host stopped".to_owned())?
    }

    async fn ask(
        &self,
        cmd: impl FnOnce(oneshot::Sender<Result<String, String>>) -> Cmd,
    ) -> Result<String, String> {
        let (reply, rx) = oneshot::channel();
        self.cmd
            .send(cmd(reply))
            .map_err(|_| "host stopped".to_owned())?;
        rx.await.map_err(|_| "host stopped".to_owned())?
    }

    /// The user's Quick CSS for an area, as it is now.
    pub async fn quick_css(&self, area: QuickArea) -> Result<String, String> {
        self.ask(|reply| Cmd::Quick {
            area,
            css: None,
            reply,
        })
        .await
    }

    /// Save the Quick CSS for an area and put it into Steam at once.
    pub async fn set_quick_css(&self, area: QuickArea, css: String) -> Result<String, String> {
        self.ask(|reply| Cmd::Quick {
            area,
            css: Some(css),
            reply,
        })
        .await
    }

    /// Turn one of Stellar's own switches on or off (kept in config.toml).
    pub async fn set_setting(&self, setting: Setting, on: bool) -> Result<String, String> {
        self.ask(|reply| Cmd::Setting { setting, on, reply }).await
    }

    /// Take a package off Steam and out of the library: its folder moves to
    /// `backups/` (nothing is deleted) and `config.toml` forgets it. Returns
    /// its qualified id and where it was kept.
    pub async fn remove(&self, id: &str) -> Result<(String, std::path::PathBuf), String> {
        let (reply, rx) = oneshot::channel();
        self.cmd
            .send(Cmd::Remove {
                id: id.into(),
                reply,
            })
            .map_err(|_| "host stopped".to_owned())?;
        rx.await.map_err(|_| "host stopped".to_owned())?
    }

    /// Unload everything from Steam and stop.
    pub async fn shutdown(&self) {
        let (tx, rx) = oneshot::channel();
        if self.cmd.send(Cmd::Shutdown(tx)).is_ok() {
            let _ = rx.await;
        }
    }
}

struct Loop {
    cfg: HostConfig,
    sup: SupervisorHandle,
    /// Millennium themes' files, served to Steam's windows.
    theme_files: Arc<crate::theme_files::ThemeFiles>,
    /// Inline once Steam's windows are found not to load served files.
    delivery: Delivery,
    /// Steam's `steamui` folder, once found, and the class tables read from
    /// it last (readable names for Millennium themes).
    steamui: Option<std::path::PathBuf>,
    classes: Option<Arc<stellar_loader::classes::ClassMap>>,
    state_tx: watch::Sender<HostState>,
    storage: PluginStorage,
    /// Network requests in flight for plugins, across all of them.
    net_slots: Arc<tokio::sync::Semaphore>,
    profile: String,
    tokens: BindingTokens,
    /// binding name → (short id, qualified id)
    bindings: HashMap<String, (String, String)>,
    plugin_perms: HashMap<String, Vec<Permission>>,
    logs: VecDeque<LogLine>,
    last_config: Config,
    generation: u64,
    /// Plugins already told about each page.
    seen: HashMap<TargetId, HashSet<String>>,
    /// For the activity log: last connection phase and load errors reported.
    last_phase: String,
    known_errors: HashSet<String>,
    quick: QuickCss,
    /// The host function of Stellar's own panel in Steam, never a plugin's.
    menu_binding: String,
}

impl Loop {
    async fn run(
        mut self,
        mut watcher: Option<stellar_loader::Watcher>,
        mut cmd_rx: mpsc::UnboundedReceiver<Cmd>,
    ) {
        let mut events = self.sup.subscribe();
        let mut status = self.sup.watch_status();
        self.apply();

        loop {
            tokio::select! {
                changed = async {
                    match watcher.as_mut() {
                        Some(w) => w.changed().await,
                        None => std::future::pending().await,
                    }
                } => {
                    match changed {
                        Some(Changed::Library) => self.apply(),
                        Some(Changed::QuickCss) => self.reload_quick(),
                        None => {
                            self.log("host", "warn", "file watcher stopped; hot reload disabled".into());
                            watcher = None;
                        }
                    }
                }
                ev = events.recv() => match ev {
                    Ok(e) => self.on_page_event(e),
                    Err(broadcast::error::RecvError::Lagged(n)) => self.log("host", "warn", format!("dropped {n} page events")),
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                Ok(()) = status.changed() => {
                    let s = status.borrow_and_update().clone();
                    self.on_status(&s);
                }
                cmd = cmd_rx.recv() => match cmd {
                    None => break,
                    Some(Cmd::Reload) => self.apply(),
                    Some(Cmd::SetEnabled { id, on, reply }) => { let r = self.set_enabled(&id, on); let _ = reply.send(r); }
                    Some(Cmd::Grant { id, permission, on, reply }) => { let r = self.grant(&id, permission, on); let _ = reply.send(r); }
                    Some(Cmd::SetOption { id, name, value, reply }) => { let r = self.set_option(&id, &name, value.as_deref()); let _ = reply.send(r); }
                    Some(Cmd::Quick { area, css, reply }) => { let r = self.quick(area, css); let _ = reply.send(r); }
                    Some(Cmd::Setting { setting, on, reply }) => { let r = self.set_setting(setting, on); let _ = reply.send(r); }
                    Some(Cmd::Remove { id, reply }) => { let r = self.remove(&id); let _ = reply.send(r); }
                    Some(Cmd::Shutdown(tx)) => {
                        self.sup.shutdown().await;
                        let _ = tx.send(());
                        break;
                    }
                },
            }
        }
    }

    fn log(&mut self, source: &str, level: &str, message: String) {
        match level {
            "error" => tracing::error!(%source, "{message}"),
            "warn" => tracing::warn!(%source, "{message}"),
            _ => tracing::info!(%source, "{message}"),
        }
        let at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        self.logs.push_back(LogLine {
            at_ms,
            source: source.into(),
            level: level.into(),
            message,
        });
        while self.logs.len() > MAX_LOGS {
            self.logs.pop_front();
        }
        self.state_tx
            .send_modify(|s| s.logs = self.logs.iter().cloned().collect());
    }

    /// Rescan, recompile, push to the supervisor, publish state.
    fn apply(&mut self) {
        let (cfg, config_error) = match Config::load(&self.cfg.paths.config_file()) {
            Ok(c) => {
                self.last_config = c.clone();
                (c, None)
            }
            // A half-edited config must not unload everything: keep the last good one.
            Err(e) => (self.last_config.clone(), Some(e.to_string())),
        };
        // Millennium themes read with the options chosen for them.
        let lib = Library::scan_with(&self.cfg.paths, &self.profile, &cfg.theme_options);

        let (quick, quick_problem) = QuickCss::load(&self.cfg.paths);
        self.quick = quick;

        // Serve the enabled themes' files before any window links them.
        self.theme_files.update(&lib, &cfg);
        // Only needed while a theme is on, so Steam's bundles aren't read
        // otherwise.
        if cfg
            .enabled
            .iter()
            .filter_map(|id| lib.get(id))
            .any(|p| p.manifest.kind == Kind::Theme)
            || (cfg.quick_css && self.quick.wants_classes())
        {
            self.refresh_classes();
        }
        self.sup.set_layer(
            "themes",
            compile_themes_with(&lib, &cfg, self.delivery, self.classes.as_deref()),
        );
        let plan = compile_plugins(&lib, &cfg, &self.cfg.routes, &mut self.tokens);
        self.sup.set_layer("plugins", plan.sets);
        self.put_quick(cfg.quick_css);
        self.menu_binding = self.tokens.get(menu::MENU_SET_ID);
        self.sup.set_layer(
            "menu",
            if cfg.steam_button {
                vec![menu::compile_menu(&self.menu_binding)]
            } else {
                Vec::new()
            },
        );

        self.bindings = plan
            .bindings
            .iter()
            .map(|(name, qid)| {
                (
                    name.clone(),
                    (qid.trim_start_matches("plugin:").to_owned(), qid.clone()),
                )
            })
            .collect();
        self.plugin_perms = lib
            .packages
            .iter()
            .filter(|p| p.manifest.kind == Kind::Plugin)
            .map(|p| (p.qualified_id(), p.manifest.permissions.clone()))
            .collect();

        let packages = lib
            .packages
            .iter()
            .map(|p| {
                let qid = p.qualified_id();
                let enabled = cfg.is_enabled(&qid);
                let granted = cfg.granted(&qid);
                let (state, needs) = match plan.status.get(&qid) {
                    Some(PluginStatus::Active) => ("active", vec![]),
                    Some(PluginStatus::Blocked { needs }) => ("blocked", needs.clone()),
                    Some(PluginStatus::Disabled) => ("disabled", vec![]),
                    None if enabled => ("active", vec![]),
                    None => ("disabled", vec![]),
                };
                // A Millennium theme's scripts wait for a main-world grant;
                // its CSS runs meanwhile, so it stays active.
                let needs =
                    if has_theme_scripts(p) && enabled && !granted.contains(&Permission::MainWorld)
                    {
                        vec![Permission::MainWorld]
                    } else {
                        needs
                    };
                let m = &p.manifest;
                PackageView {
                    id: qid.clone(),
                    short_id: m.id.clone(),
                    kind: m.kind,
                    name: m.name.clone(),
                    version: m.version.to_string(),
                    description: m.description.clone(),
                    authors: m.authors.clone(),
                    enabled,
                    state,
                    needs,
                    permissions: m
                        .permissions
                        .iter()
                        .map(|perm| PermissionView {
                            name: *perm,
                            risk: perm.risk(),
                            granted: perm.risk() != Risk::Sensitive || granted.contains(perm),
                            description: perm.describe(),
                        })
                        .collect(),
                    targets: m
                        .inject
                        .iter()
                        .flat_map(|b| b.targets.iter().map(ToString::to_string))
                        .collect(),
                    warnings: p.warnings.iter().map(|w| w.0.clone()).collect(),
                    findings: plan.findings.get(&qid).cloned().unwrap_or_default(),
                    dir: p.dir.display().to_string(),
                    exclusive: p.manifest.exclusive,
                    options: p
                        .millennium
                        .as_ref()
                        .map(|m| m.options.clone())
                        .unwrap_or_default(),
                }
            })
            .collect();

        self.generation += 1;
        let errors = lib.errors.clone();
        let current: HashSet<String> = lib
            .errors
            .iter()
            .map(|e| {
                format!(
                    "{}: {}",
                    e.dir.display(),
                    e.message.lines().next().unwrap_or_default()
                )
            })
            .chain(quick_problem)
            .collect();
        for line in current
            .difference(&self.known_errors)
            .cloned()
            .collect::<Vec<_>>()
        {
            self.log("loader", "warn", line);
        }
        self.known_errors = current;
        self.state_tx.send_modify(|s| {
            s.packages = packages;
            s.errors = errors;
            s.config_error = config_error;
            s.generation = self.generation;
            s.quick = quick_view(&self.quick, cfg.quick_css);
            s.steam_button = cfg.steam_button;
        });
        self.refresh_menus();
    }

    /// Put the Quick CSS into Steam (or take it out).
    fn put_quick(&self, on: bool) {
        let sets = if on {
            self.quick.compile(self.classes.as_deref())
        } else {
            Vec::new()
        };
        self.sup.set_layer("quick", sets);
    }

    /// Read or save Quick CSS. Saving is on the path of every pause in
    /// typing, so only the Quick CSS is compiled again.
    fn quick(&mut self, area: QuickArea, css: Option<String>) -> Result<String, String> {
        // Perhaps it was only locked for a moment, or has been put right.
        if self.quick.problem(area).is_some() {
            self.reload_quick();
        }
        if let Some(why) = self.quick.problem(area) {
            return Err(why.to_owned());
        }
        let Some(css) = css else {
            return Ok(self.quick.get(area).to_owned());
        };
        if css != self.quick.get(area) {
            self.quick.save(&self.cfg.paths, area, &css)?;
            return Ok(self.quick_changed());
        }
        Ok(quick_view(&self.quick, self.last_config.quick_css).rev)
    }

    /// A Quick CSS file was written: by the panel just now (then there's
    /// nothing left to do) or in the user's own editor.
    fn reload_quick(&mut self) {
        let (quick, problem) = QuickCss::load(&self.cfg.paths);
        if quick != self.quick {
            if let Some(p) = problem {
                self.log("loader", "error", p);
            }
            self.quick = quick;
            self.quick_changed();
        }
    }

    fn quick_changed(&mut self) -> String {
        let on = self.last_config.quick_css;
        if on && self.quick.wants_classes() && self.classes.is_none() {
            self.refresh_classes();
        }
        self.put_quick(on);
        let view = quick_view(&self.quick, on);
        let rev = view.rev.clone();
        self.state_tx.send_if_modified(|s| {
            let changed = s.quick != view;
            s.quick = view;
            changed
        });
        rev
    }

    fn set_setting(&mut self, setting: Setting, on: bool) -> Result<String, String> {
        let path = self.cfg.paths.config_file();
        let mut cfg = Config::load(&path).map_err(|e| e.to_string())?;
        let (slot, name) = match setting {
            Setting::QuickCss => (&mut cfg.quick_css, "Quick CSS"),
            Setting::SteamButton => (&mut cfg.steam_button, "the button in Steam"),
        };
        if *slot != on {
            *slot = on;
            cfg.save(&path).map_err(|e| e.to_string())?;
            self.log(
                "stellar",
                "info",
                format!("{name} is {}", if on { "on" } else { "off" }),
            );
        }
        self.apply();
        Ok(name.to_owned())
    }

    /// Tell Stellar's panel in Steam to show the current state. Closed ones
    /// ignore it.
    fn refresh_menus(&self) {
        for page in self.sup.status().pages {
            if page.applied.iter().any(|a| a == menu::MENU_SET_ID) {
                let sup = self.sup.clone();
                tokio::spawn(async move {
                    let _ = sup
                        .evaluate(
                            &page.target_id,
                            World::Isolated(menu::MENU_WORLD.into()),
                            "globalThis.__stellarMenu && globalThis.__stellarMenu.changed()",
                        )
                        .await;
                });
            }
        }
    }

    /// Answer Stellar's own panel in Steam.
    fn on_menu(&mut self, target_id: TargetId, context_id: i64, payload: &str) {
        let Some((id, op)) = menu::parse(payload) else {
            return;
        };
        let done = |r: Result<String, String>| r.map(|_| Value::Null);
        let result = match op {
            Err(e) => Err(e),
            Ok(MenuOp::State) => Ok(menu::view(&self.state_tx.borrow())),
            Ok(MenuOp::SetEnabled { id, on }) => done(self.set_enabled(&id, on)),
            Ok(MenuOp::SetOption { id, name, value }) => {
                done(self.set_option(&id, &name, value.as_deref()))
            }
            Ok(MenuOp::QuickCss(on)) => done(self.set_setting(Setting::QuickCss, on)),
            Ok(MenuOp::Open(view)) => match self.cfg.open_window.clone() {
                None => Err("Open Stellar from the Start menu to do that.".into()),
                Some(open) => {
                    // May start a program: not on the host's loop.
                    let sup = self.sup.clone();
                    tokio::spawn(async move {
                        let r = tokio::task::spawn_blocking(move || (open.0)(&view))
                            .await
                            .unwrap_or_else(|_| Err("Stellar's window didn't open.".into()))
                            .map(|()| Value::Null);
                        let _ = sup
                            .evaluate(
                                &target_id,
                                Realm::Context(context_id),
                                bridge::reply_js(id, &r),
                            )
                            .await;
                    });
                    return;
                }
            },
        };
        self.reply(target_id, context_id, id, result);
    }

    fn set_enabled(&mut self, id: &str, on: bool) -> Result<String, String> {
        let lib = Library::scan(&self.cfg.paths, &self.profile);
        let qid = lib.resolve(id)?.qualified_id();
        let path = self.cfg.paths.config_file();
        let mut cfg = Config::load(&path).map_err(|e| e.to_string())?;
        let changed = lib.set_enabled(&mut cfg, &qid, on);
        if !changed.is_empty() {
            cfg.save(&path).map_err(|e| e.to_string())?;
            for (i, id) in changed.iter().enumerate() {
                let now_on = on && i == 0;
                let why = if i == 0 {
                    ""
                } else {
                    " (one full theme at a time)"
                };
                self.log(
                    "stellar",
                    "info",
                    format!("{id} {}{why}", if now_on { "enabled" } else { "disabled" }),
                );
            }
        }
        self.apply();
        Ok(qid)
    }

    fn grant(&mut self, id: &str, permission: Permission, on: bool) -> Result<String, String> {
        let lib = Library::scan(&self.cfg.paths, &self.profile);
        let pkg = lib.resolve(id)?;
        let qid = pkg.qualified_id();
        if on && !pkg.manifest.permissions.contains(&permission) {
            return Err(format!(
                "{qid} does not declare \"{permission}\"; nothing to grant"
            ));
        }
        let path = self.cfg.paths.config_file();
        let mut cfg = Config::load(&path).map_err(|e| e.to_string())?;
        if on {
            cfg.grant(&qid, permission)
        } else {
            cfg.revoke(&qid, permission)
        }
        cfg.save(&path).map_err(|e| e.to_string())?;
        self.apply();
        Ok(qid)
    }

    fn set_option(&mut self, id: &str, name: &str, value: Option<&str>) -> Result<String, String> {
        let path = self.cfg.paths.config_file();
        let mut cfg = Config::load(&path).map_err(|e| e.to_string())?;
        let lib = Library::scan_with(&self.cfg.paths, &self.profile, &cfg.theme_options);
        let pkg = lib.resolve(id)?;
        let qid = pkg.qualified_id();
        let m = pkg
            .millennium
            .as_ref()
            .ok_or_else(|| format!("{qid} has no options"))?;
        stellar_loader::millennium::choose(&mut cfg, &qid, &m.options, name, value)?;
        cfg.save(&path).map_err(|e| e.to_string())?;
        self.apply();
        Ok(qid)
    }

    fn remove(&mut self, id: &str) -> Result<(String, std::path::PathBuf), String> {
        let path = self.cfg.paths.config_file();
        let mut cfg = Config::load(&path).map_err(|e| e.to_string())?;
        let lib = Library::scan_with(&self.cfg.paths, &self.profile, &cfg.theme_options);
        let pkg = lib.resolve(id)?;
        let r = stellar_loader::remove::remove(&self.cfg.paths, &mut cfg, pkg)?;
        cfg.save(&path).map_err(|e| e.to_string())?;
        self.log(
            "stellar",
            "info",
            format!("removed {}; kept in {}", r.name, r.kept.display()),
        );
        self.apply();
        Ok((r.id, r.kept))
    }

    /// Answer a plugin's host call in the context it came from.
    fn reply(&self, target_id: TargetId, context_id: i64, id: u64, result: Result<Value, String>) {
        let sup = self.sup.clone();
        tokio::spawn(async move {
            let _ = sup
                .evaluate(
                    &target_id,
                    Realm::Context(context_id),
                    bridge::reply_js(id, &result),
                )
                .await;
        });
    }

    fn on_page_event(&mut self, ev: PageEvent) {
        match ev {
            PageEvent::Binding {
                target_id,
                name,
                payload,
                context_id,
            } => {
                if name == self.menu_binding {
                    self.on_menu(target_id, context_id, &payload);
                    return;
                }
                let Some((short, qid)) = self.bindings.get(&name).cloned() else {
                    return;
                };
                let perms = self.plugin_perms.get(&qid).cloned().unwrap_or_default();
                let out = bridge::handle(
                    &short,
                    &perms,
                    &payload,
                    &mut self.storage,
                    self.cfg.steam_root.as_deref(),
                );
                if let Some(l) = out.log {
                    self.log(&qid, &l.level, l.message);
                }
                if let Some((id, job)) = out.job {
                    let slot = match &job {
                        bridge::Job::Http(_) => match self.net_slots.clone().try_acquire_owned() {
                            Ok(slot) => Some(slot),
                            Err(_) => {
                                let result =
                                    Err("too many network requests at once; try again".into());
                                self.reply(target_id, context_id, id, result);
                                return;
                            }
                        },
                        bridge::Job::Games(_)
                        | bridge::Job::Achievements(..)
                        | bridge::Job::Purchases(_) => None,
                    };
                    let in_steam = self
                        .sup
                        .status()
                        .page(&target_id)
                        .is_some_and(|p| p.kind != PageKind::Web);
                    let sup = self.sup.clone();
                    let over = self.cfg.http.clone();
                    tokio::spawn(async move {
                        let result = if let bridge::Job::Purchases(app_id) = job {
                            // Steam's own windows only, never a web page.
                            let asked = if in_steam {
                                sup.evaluate(&target_id, World::Main, purchases::expression(app_id))
                                    .await
                            } else {
                                Ok(Value::Null)
                            };
                            // Steam changed, or is still starting: not known.
                            Ok(purchases::read(asked.unwrap_or(Value::Null), app_id))
                        } else {
                            tokio::task::spawn_blocking(move || job.run(over.as_ref()))
                                .await
                                .unwrap_or_else(|_| Err("the request failed".into()))
                        };
                        drop(slot);
                        let _ = sup
                            .evaluate(
                                &target_id,
                                Realm::Context(context_id),
                                bridge::reply_js(id, &result),
                            )
                            .await;
                    });
                    return;
                }
                if let Some((id, result)) = out.reply {
                    if let Err(e) = &result {
                        self.log(&qid, "warn", format!("host call refused: {e}"));
                    }
                    self.reply(target_id, context_id, id, result);
                }
            }
            PageEvent::Navigated {
                target_id,
                kind,
                url,
                ..
            }
            | PageEvent::InfoChanged {
                target_id,
                kind,
                url,
                ..
            } => {
                let title = self
                    .sup
                    .status()
                    .page(&target_id)
                    .map(|p| p.title.clone())
                    .unwrap_or_default();
                let data = serde_json::json!({ "kind": kind, "title": title, "url": url });
                self.dispatch(&target_id, None, "navigate", &data);
            }
            PageEvent::Detached { target_id } => {
                self.seen.remove(&target_id);
            }
            PageEvent::ConnectionLost => self.seen.clear(),
            _ => {}
        }
    }

    /// Read Steam's class tables if they changed (Steam updated). True when
    /// they did.
    fn refresh_classes(&mut self) -> bool {
        if self.steamui.is_none() {
            self.steamui = crate::library::steamui_dir(self.cfg.steam_root.as_deref());
        }
        // Without Steam's folder, the map Stellar ships for current builds.
        let map = match &self.steamui {
            Some(dir) => stellar_loader::classes::steam_classes(dir),
            None => stellar_loader::classes::shipped_classes(),
        };
        let changed = !self.classes.as_ref().is_some_and(|c| Arc::ptr_eq(c, &map));
        self.classes = Some(map);
        changed
    }

    /// Tell plugins newly applied on a page what page they are on.
    fn on_status(&mut self, status: &Status) {
        let (phase, line, level) = match &status.phase {
            stellar_core::Phase::Connected => {
                let browser = status
                    .endpoint
                    .as_ref()
                    .map(|e| e.browser.clone())
                    .unwrap_or_default();
                (
                    "connected".to_owned(),
                    format!("linked to Steam ({browser})"),
                    "info",
                )
            }
            stellar_core::Phase::Waiting { code, reason, .. } => (
                format!("waiting:{code}"),
                format!("waiting for Steam: {reason}"),
                "warn",
            ),
            stellar_core::Phase::Stopped => (
                "stopped".to_owned(),
                "stopped; injected content removed".to_owned(),
                "info",
            ),
            _ => (String::new(), String::new(), "info"),
        };
        if !phase.is_empty() && phase != self.last_phase {
            let connected = phase == "connected";
            self.last_phase = phase;
            self.log("stellar", level, line);
            // Steam may have updated while it was closed: new class tables.
            if connected && self.classes.is_some() && self.refresh_classes() {
                self.apply();
            }
        }
        // Millennium themes are linked unless windows were seen not to load
        // served files; then they fall back to inline CSS (and back again if
        // a later window shows that linking works after all).
        let delivery = match status.theme_files {
            Some(false) => Delivery::Inline,
            _ => Delivery::Linked,
        };
        if delivery != self.delivery {
            self.delivery = delivery;
            if delivery == Delivery::Inline {
                self.log(
                    "stellar",
                    "warn",
                    "Steam's windows can't load theme files by address here; \
                     Millennium themes are put in inline instead (heavier, and \
                     their scripts can't run)"
                        .into(),
                );
            } else {
                self.log(
                    "stellar",
                    "info",
                    "Millennium themes load by address again".into(),
                );
            }
            self.apply();
        }
        for page in &status.pages {
            let plugins: HashSet<String> = page
                .applied
                .iter()
                .filter(|a| a.starts_with("plugin:"))
                .cloned()
                .collect();
            let seen = self.seen.entry(page.target_id.clone()).or_default();
            let fresh: Vec<String> = plugins.difference(seen).cloned().collect();
            seen.retain(|p| plugins.contains(p));
            if fresh.is_empty() {
                continue;
            }
            seen.extend(fresh.iter().cloned());
            let data =
                serde_json::json!({ "kind": page.kind, "title": page.title, "url": page.url });
            for qid in fresh {
                self.dispatch(&page.target_id, Some(&qid), "page", &data);
            }
        }
    }

    /// Evaluate `__stellarDispatch(event, data)` in plugin worlds on a page
    /// (all applied plugins, or just `only`). Runs off the host loop.
    fn dispatch(
        &self,
        target: &TargetId,
        only: Option<&str>,
        event: &str,
        data: &serde_json::Value,
    ) {
        let Some(page) = self.sup.status().page(target).cloned() else {
            return;
        };
        let expr = format!(
            "globalThis.__stellarDispatch && globalThis.__stellarDispatch({}, {data})",
            serde_json::Value::String(event.into())
        );
        for qid in page
            .applied
            .iter()
            .filter(|a| a.starts_with("plugin:"))
            .filter(|a| only.is_none_or(|o| o == a.as_str()))
        {
            let main_world = self
                .plugin_perms
                .get(qid)
                .is_some_and(|p| p.contains(&Permission::MainWorld));
            let realm = if main_world {
                World::Main
            } else {
                World::Isolated(plugin_world(qid.trim_start_matches("plugin:")))
            };
            let (sup, target, expr) = (self.sup.clone(), target.clone(), expr.clone());
            tokio::spawn(async move {
                let _ = sup.evaluate(&target, realm, expr).await;
            });
        }
    }
}
