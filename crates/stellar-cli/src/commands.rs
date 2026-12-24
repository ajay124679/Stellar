//! Command implementations.

use std::io::{BufRead, IsTerminal, Write};
use std::time::Duration;

use stellar_core::discovery::{self, DiscoveryConfig};
use stellar_core::{
    IdentityPolicy, InjectionSet, LocatorConfig, PageKind, Phase, Source, SteamProfile, Supervisor,
    SupervisorConfig, TargetMatcher,
};
use stellar_loader::{Config, Library, Paths};
use stellar_manifest::{Kind, Permission, Risk};
use stellar_runtime::{BindingTokens, PluginStatus, RouteTable, compile_plugins};

use crate::ui::{self, AURORA, EMBER, HAZE, ICE, MIST, ROSE, SNOW};
use crate::{Cli, Command, daemon};

type Result<T = ()> = std::result::Result<T, String>;

pub async fn dispatch(cli: Cli) -> Result {
    let paths = cli
        .home
        .clone()
        .map(Paths::new)
        .unwrap_or_else(Paths::from_env);
    match &cli.command {
        Command::Status { json } => status(&cli, &paths, *json).await,
        Command::List { json } => list(&paths, *json),
        Command::Enable { ids } => set_many(&paths, ids, true).await,
        Command::Disable { ids } => set_many(&paths, ids, false).await,
        Command::Inspect { id, json } => inspect(&paths, id, *json),
        Command::Grant {
            id,
            permission,
            yes,
        } => grant(&paths, id, *permission, *yes).await,
        Command::Revoke { id, permission } => revoke(&paths, id, *permission).await,
        Command::Run {
            panel,
            panel_port,
            open,
            no_watch,
            exit_on_stdin_close,
        } => {
            run(
                &cli,
                &paths,
                RunOptions {
                    panel: *panel,
                    panel_port: *panel_port,
                    open: *open,
                    watch: !*no_watch,
                    exit_on_stdin_close: *exit_on_stdin_close,
                },
            )
            .await
        }
        Command::InjectCss { css, target } => inject_css(&cli, &paths, css, target).await,
        Command::Targets { json, all } => targets(&cli, &paths, *json, *all).await,
        Command::Launch { dry_run, restart } => launch(*dry_run, *restart).await,
        Command::Doctor => doctor(&cli, &paths).await,
        Command::New { kind, id } => new_package(&paths, *kind, id),
        Command::Add { path, force } => add_package(&paths, path, *force),
        Command::Stop => stop(&paths).await,
        Command::SteamReady { switch } => steam_ready(*switch).await,
        Command::Startup { switch } => startup(*switch),
        Command::Get { name } => get(&paths, name.as_deref()),
        Command::Workshop {
            query,
            install,
            refresh,
        } => workshop(&paths, query, install.as_deref(), *refresh),
        Command::Plugins {
            query,
            install,
            look,
            yes,
            refresh,
        } => plugins(
            &paths,
            query,
            install.as_deref(),
            look.as_deref(),
            *yes,
            *refresh,
        ),
        Command::Remove { ids } => remove(&paths, ids),
        Command::Options {
            id,
            name,
            value,
            reset,
        } => options(&paths, id, name.as_deref(), value.as_deref(), *reset),
    }
}

// ── remove, options ────────────────────────────────────────────────────

fn remove(paths: &Paths, ids: &[String]) -> Result {
    let mut failed = 0;
    for id in ids {
        let r = (|| {
            let mut cfg = load_config(paths)?;
            let lib = Library::scan_with(paths, &profile_name(), &cfg.theme_options);
            let pkg = lib.resolve(id)?;
            let r = stellar_loader::remove::remove(paths, &mut cfg, pkg)?;
            cfg.save(&paths.config_file()).map_err(|e| e.to_string())?;
            crate::plugins::forget(paths, &r.id);
            Ok::<_, String>(r)
        })();
        match r {
            Ok(r) => println!(
                "{} removed {} {}",
                ui::paint(AURORA, "✓"),
                ui::paint(SNOW, &r.id),
                ui::paint(MIST, format!("(kept in {})", r.kept.display()))
            ),
            Err(e) => {
                ui::error(&e);
                failed += 1;
            }
        }
    }
    if failed > 0 {
        return Err(format!("{failed} of {} could not be removed", ids.len()));
    }
    ui::hint("a running Stellar takes them off Steam on its own");
    Ok(())
}

fn options(
    paths: &Paths,
    id: &str,
    name: Option<&str>,
    value: Option<&str>,
    reset: bool,
) -> Result {
    let mut cfg = load_config(paths)?;
    let lib = Library::scan_with(paths, &profile_name(), &cfg.theme_options);
    let pkg = lib.resolve(id)?;
    let qid = pkg.qualified_id();
    let opts = pkg
        .millennium
        .as_ref()
        .map(|m| m.options.clone())
        .unwrap_or_default();
    if opts.is_empty() {
        println!("{} has no settings", ui::paint(SNOW, &qid));
        return Ok(());
    }
    match (name, value, reset) {
        (None, None, false) => {
            use stellar_loader::millennium::OptionKind;
            println!(
                "{} {}",
                ui::paint(SNOW, &qid),
                ui::paint(MIST, format!("· {} settings", opts.len()))
            );
            let mut group = None;
            for o in &opts {
                let g = (o.tab.clone(), o.section.clone());
                if group.as_ref() != Some(&g) {
                    let label: Vec<String> =
                        [g.0.clone(), g.1.clone()].into_iter().flatten().collect();
                    if !label.is_empty() {
                        println!("\n  {}", ui::paint(ICE, label.join(" › ")));
                    }
                    group = Some(g);
                }
                let changed = o.current != o.default;
                let what = match &o.kind {
                    OptionKind::Choice { choices } => choices.join(" | "),
                    OptionKind::Slider { min, max, unit, .. } => {
                        format!("{min}–{max}{}", unit)
                    }
                };
                println!(
                    "  {} {} = {}  {}",
                    if changed {
                        ui::paint(ICE, "●")
                    } else {
                        ui::paint(HAZE, "·")
                    },
                    ui::paint(SNOW, &o.name),
                    ui::paint(if changed { AURORA } else { MIST }, &o.current),
                    ui::paint(HAZE, format!("({what})"))
                );
            }
            ui::hint(format!(
                "change one: stellar options {} \"<name>\" <value>",
                pkg.manifest.id
            ));
            return Ok(());
        }
        (Some(n), None, false) => {
            let o = opts
                .iter()
                .find(|o| o.name == n)
                .ok_or_else(|| format!("{qid} has no setting called \"{n}\""))?;
            println!(
                "{} = {}",
                ui::paint(SNOW, &o.name),
                ui::paint(AURORA, &o.current)
            );
            if !o.description.is_empty() {
                println!("{}", ui::paint(MIST, &o.description));
            }
            return Ok(());
        }
        (n, None, true) => {
            stellar_loader::millennium::choose(&mut cfg, &qid, &opts, n.unwrap_or(""), None)?;
        }
        (Some(n), Some(v), false) => {
            stellar_loader::millennium::choose(&mut cfg, &qid, &opts, n, Some(v))?;
        }
        _ => return Err("give a setting and a value, or --reset".into()),
    }
    cfg.save(&paths.config_file()).map_err(|e| e.to_string())?;
    match (name, value) {
        (Some(n), Some(v)) => println!("{} {n} = {v}", ui::paint(AURORA, "✓")),
        (Some(n), None) => println!("{} {n} is back to its default", ui::paint(AURORA, "✓")),
        _ => println!(
            "{} every setting is back to its default",
            ui::paint(AURORA, "✓")
        ),
    }
    Ok(())
}

// ── background ─────────────────────────────────────────────────────────

/// `on` / `off` for the switch commands; leave it out to see the setting.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum Switch {
    On,
    Off,
}

/// Ask a running Stellar to clean up and exit, and wait until it has.
async fn stop(paths: &Paths) -> Result {
    let Some(d) = daemon::find(paths).await else {
        println!("{} Stellar isn't running", ui::paint(HAZE, "○"));
        return Ok(());
    };
    daemon::post(&d, "/api/quit").await?;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while daemon::find(paths).await.is_some() {
        if std::time::Instant::now() > deadline {
            return Err(format!(
                "Stellar (pid {}) didn't stop within 20 seconds",
                d.pid
            ));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    println!(
        "{} Stellar stopped; Steam is back to its original state",
        ui::paint(AURORA, "✓")
    );
    Ok(())
}

async fn steam_ready(switch: Option<Switch>) -> Result {
    match switch {
        None => match crate::steam::ready().await? {
            Some(true) => println!(
                "{} Steam starts ready for Stellar (debugging on, however Steam is opened)",
                ui::paint(AURORA, "●")
            ),
            Some(false) => println!(
                "{} off: Steam needs `stellar launch` (or Stellar's restart) to have debugging on",
                ui::paint(HAZE, "○")
            ),
            None => println!(
                "{} Steam's folder wasn't found; open Steam once and try again",
                ui::paint(EMBER, "◐")
            ),
        },
        Some(s) => {
            let c = crate::steam::set_ready(matches!(s, Switch::On)).await?;
            if c.ready {
                println!(
                    "{} Steam now starts ready for Stellar ({} added)",
                    ui::paint(AURORA, "✓"),
                    c.file
                );
                if c.restart_needed {
                    ui::hint(
                        "Steam is open: restart it once (`stellar launch --restart`) for this to take effect",
                    );
                }
            } else {
                println!(
                    "{} off: Steam starts as usual again ({} removed)",
                    ui::paint(AURORA, "✓"),
                    c.file
                );
            }
        }
    }
    Ok(())
}

fn startup(switch: Option<Switch>) -> Result {
    match switch {
        None => match crate::startup::enabled() {
            Some(true) => println!("{} Stellar starts when you sign in", ui::paint(AURORA, "●")),
            Some(false) => println!(
                "{} Stellar doesn't start when you sign in",
                ui::paint(HAZE, "○")
            ),
            None => println!(
                "{} only available with the Windows app installed",
                ui::paint(HAZE, "○")
            ),
        },
        Some(s) => {
            let on = crate::startup::set(matches!(s, Switch::On))?;
            println!(
                "{} {}",
                ui::paint(AURORA, "✓"),
                if on {
                    "Stellar starts in the background when you sign in"
                } else {
                    "Stellar no longer starts when you sign in"
                }
            );
        }
    }
    Ok(())
}

fn workshop(paths: &Paths, query: &[String], install: Option<&str>, refresh: bool) -> Result {
    use crate::workshop;
    paths.ensure().map_err(|e| e.to_string())?;
    if let Some(which) = install {
        let (owner, repo) = which
            .split_once('/')
            .ok_or("give the theme as owner/repo, as `stellar workshop` lists it")?;
        println!("Downloading {owner}/{repo} from GitHub ...");
        let got = workshop::install(paths, owner, repo)?;
        println!(
            "{} installed in {}{}",
            ui::paint(AURORA, "✓"),
            got.dir.display(),
            if got.version.is_empty() {
                String::new()
            } else {
                format!(" (v{})", got.version)
            }
        );
        if let Some(b) = got.backup {
            println!("  the copy it replaced is kept in {}", b.display());
        }
        println!("  switch it on in the Library, or with `stellar enable`");
        return Ok(());
    }
    let cat = workshop::catalogue(paths, refresh)?;
    let here = workshop::installed(paths);
    let words: Vec<String> = query.iter().map(|w| w.to_lowercase()).collect();
    let hits: Vec<_> = cat
        .themes
        .iter()
        .filter(|e| {
            let hay = format!(
                "{} {} {} {} {}",
                e.name,
                e.author,
                e.repo,
                e.description,
                e.tags.join(" ")
            )
            .to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect();
    println!(
        "{} of {} Millennium themes (from {}):",
        hits.len(),
        cat.themes.len(),
        cat.source
    );
    for e in hits {
        let state = match here.get(&e.key().to_lowercase()) {
            Some(i) if workshop::has_update(e, i) => ui::paint(EMBER, "update available"),
            Some(_) => ui::paint(AURORA, "installed"),
            None => String::new(),
        };
        println!(
            "  {}  {} {} {}",
            ui::paint(ICE, &e.name),
            ui::paint(HAZE, format!("by {}", e.author)),
            ui::paint(MIST, e.key()),
            state
        );
        if !e.description.is_empty() {
            let d: String = e.description.chars().take(110).collect();
            println!("      {d}");
        }
    }
    println!("Install one: stellar workshop --install owner/repo");
    Ok(())
}

/// Text from a package or a list, safe to print: no control characters, so
/// it can't move the cursor or recolour the terminal.
fn printable(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// Print what `plugins::look` found, for someone deciding whether to install.
fn show_look(v: &serde_json::Value) {
    let s = |k: &str| printable(v[k].as_str().unwrap_or(""));
    ui::heading(&format!(
        "{} {}",
        s("name"),
        ui::paint(MIST, format!("v{}", s("version")))
    ));
    ui::row("id", ui::paint(ICE, s("id")));
    ui::row("from", s("source"));
    if !s("description").is_empty() {
        ui::row("about", s("description"));
    }
    ui::row(
        "reviewed",
        if v["reviewed"] == true {
            ui::paint(AURORA, "yes, this is the version in the Workshop")
        } else if v["listed"].is_string() {
            ui::paint(
                EMBER,
                "not this version; `stellar plugins --install <id>` gets the one in the Workshop",
            )
        } else {
            ui::paint(EMBER, "no: nobody from Stellar has read this code")
        },
    );
    let perms = v["permissions"].as_array().cloned().unwrap_or_default();
    if perms.is_empty() {
        ui::row("asks for", "nothing");
    }
    for p in &perms {
        let tone = match p["risk"].as_str() {
            Some("sensitive") => ROSE,
            Some("elevated") => EMBER,
            _ => HAZE,
        };
        ui::row(
            "asks to",
            format!(
                "{} {}",
                p["describe"].as_str().unwrap_or(""),
                ui::paint(tone, format!("({})", p["name"].as_str().unwrap_or("")))
            ),
        );
    }
    for f in v["findings"].as_array().into_iter().flatten() {
        ui::row(
            "code",
            format!(
                "{}:{} {}",
                printable(f["file"].as_str().unwrap_or("")),
                f["line"],
                printable(f["note"].as_str().unwrap_or(""))
            ),
        );
    }
    if let Some(c) = v["clash"].as_str() {
        ui::warn(printable(c));
    }
}

fn plugins(
    paths: &Paths,
    query: &[String],
    install: Option<&str>,
    look: Option<&str>,
    yes: bool,
    refresh: bool,
) -> Result {
    use crate::plugins;
    paths.ensure().map_err(|e| e.to_string())?;
    if let Some(from) = look {
        show_look(&plugins::look(paths, from)?);
        println!();
        println!("Install it: stellar plugins --install {}", printable(from));
        return Ok(());
    }
    if let Some(which) = install {
        let got = if which.contains('/') {
            let v = plugins::look(paths, which)?;
            show_look(&v);
            if let Some(c) = v["clash"].as_str() {
                return Err(c.to_owned());
            }
            if v["reviewed"] != true && !yes {
                use std::io::{BufRead, IsTerminal, Write};
                if !std::io::stdin().is_terminal() {
                    return Err("this plugin isn't reviewed; add --yes to install it anyway".into());
                }
                print!("Install it anyway? [y/N] ");
                let _ = std::io::stdout().flush();
                let mut a = String::new();
                let _ = std::io::stdin().lock().read_line(&mut a);
                if !matches!(a.trim().to_lowercase().as_str(), "y" | "yes") {
                    println!("Nothing was installed.");
                    return Ok(());
                }
            }
            plugins::add(paths, which, v["commit"].as_str().unwrap_or(""))?
        } else {
            plugins::install(paths, which)?
        };
        println!(
            "{} {} v{} is {}",
            ui::paint(AURORA, "✓"),
            ui::paint(SNOW, printable(&got.name)),
            got.version,
            if got.updated { "updated" } else { "installed" }
        );
        if let Some(b) = &got.backup {
            println!("  the copy it replaced is kept in {}", b.display());
        }
        if !got.added.is_empty() {
            let names: Vec<_> = got.added.iter().map(ToString::to_string).collect();
            ui::warn(format!(
                "it now asks for {} as well, so it's switched off until you switch it on again",
                names.join(", ")
            ));
        }
        if !got.updated || !got.added.is_empty() {
            println!("  switch it on with `stellar enable {}`", got.id);
        }
        return Ok(());
    }
    let v = plugins::view(paths, refresh);
    if let Some(p) = v["problem"].as_str() {
        ui::hint(format!(
            "couldn't refresh the list ({p}); showing the last one"
        ));
    }
    let all = v["plugins"].as_array().cloned().unwrap_or_default();
    let words: Vec<String> = query.iter().map(|w| w.to_lowercase()).collect();
    let text = |p: &serde_json::Value, k: &str| printable(p[k].as_str().unwrap_or(""));
    let hits: Vec<_> = all
        .iter()
        .filter(|p| {
            let hay = format!(
                "{} {} {} {} {}",
                text(p, "id"),
                text(p, "name"),
                text(p, "author"),
                text(p, "description"),
                p["tags"]
            )
            .to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect();
    println!("{} of {} plugins in the Workshop:", hits.len(), all.len());
    for p in hits {
        let state = if p["update"] == true {
            ui::paint(EMBER, "update available")
        } else if !p["installed"].is_null() {
            ui::paint(AURORA, "installed")
        } else {
            String::new()
        };
        println!(
            "  {}  {} {} {}",
            ui::paint(ICE, text(p, "name")),
            ui::paint(HAZE, format!("by {}", text(p, "author"))),
            ui::paint(MIST, text(p, "id")),
            state
        );
        println!("      {}", text(p, "description"));
    }
    for p in v["added"].as_array().into_iter().flatten() {
        println!(
            "  {}  {} {}",
            ui::paint(ICE, text(p, "name")),
            ui::paint(HAZE, format!("from github.com/{}", text(p, "repo"))),
            ui::paint(EMBER, "not reviewed")
        );
    }
    println!("Install one: stellar plugins --install <id>, or any GitHub repository: owner/repo");
    Ok(())
}

fn get(paths: &Paths, name: Option<&str>) -> Result {
    use crate::featured::{self, FEATURED};
    let Some(name) = name else {
        println!("Themes Stellar can get for you, from their authors' GitHub:");
        for f in FEATURED {
            let state = featured::installed(paths, &f)
                .map(|v| format!("installed, v{v}"))
                .unwrap_or_else(|| "not installed".into());
            println!(
                "  {}  {} by {} ({state})\n      {}\n      github.com/{}",
                ui::paint(ICE, f.name),
                f.title,
                f.author,
                f.blurb,
                f.repo
            );
        }
        println!(
            "More: https://steambrew.app/themes (any Millennium theme works; see docs/MILLENNIUM-THEMES.md)"
        );
        return Ok(());
    };
    let f = featured::find(name).ok_or_else(|| {
        let names: Vec<&str> = FEATURED.iter().map(|f| f.name).collect();
        format!(
            "Stellar doesn't know a theme called `{name}` (it can get: {}). Any Millennium theme works: \
             download it and drop its folder into {}",
            names.join(", "),
            paths.themes().display()
        )
    })?;
    paths.ensure().map_err(|e| e.to_string())?;
    println!("Downloading {} from github.com/{} ...", f.title, f.repo);
    let got = featured::get(paths, &f)?;
    println!(
        "{} {} v{} is in {}",
        ui::paint(AURORA, "✓"),
        f.title,
        got.version,
        got.dir.display()
    );
    if let Some(b) = got.backup {
        println!("  the copy it replaced is kept in {}", b.display());
    }
    println!("  switch it on in the Library, or: stellar enable {}", f.id);
    Ok(())
}

// ── shared helpers ─────────────────────────────────────────────────────

pub fn locator(cli: &Cli) -> LocatorConfig {
    let identity = if cli.any_browser {
        IdentityPolicy::Any
    } else {
        IdentityPolicy::Steam
    };
    match cli.endpoint {
        Some(addr) => LocatorConfig::direct(addr, identity),
        None => LocatorConfig {
            source: Source::Discover(DiscoveryConfig {
                explicit_ports: cli.port.into_iter().collect(),
                ..Default::default()
            }),
            identity,
            ..LocatorConfig::default()
        },
    }
}

fn profile_name() -> String {
    SteamProfile::default().name
}

/// The Steam page-classification profile: `--profile FILE`, else
/// `<home>/steam-profile.toml` if present, else the built-in default.
/// Lets users fix classification after a Steam UI update without a new
/// Stellar release.
pub fn profile(cli: &Cli, paths: &Paths) -> Result<SteamProfile> {
    let path = match &cli.profile {
        Some(p) => p.clone(),
        None => {
            let p = paths.home.join("steam-profile.toml");
            if !p.exists() {
                return Ok(SteamProfile::default());
            }
            p
        }
    };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    toml::from_str(&text)
        .map_err(|e| format!("{} is not a valid Steam profile: {e}", path.display()))
}

fn load_config(paths: &Paths) -> Result<Config> {
    Config::load(&paths.config_file()).map_err(|e| e.to_string())
}

fn state_tone(state: &str) -> (ui::Tone, &'static str) {
    match state {
        "active" => (AURORA, "●"),
        "blocked" => (EMBER, "◐"),
        _ => (HAZE, "○"),
    }
}

fn risk_tone(r: Risk) -> ui::Tone {
    match r {
        Risk::Normal => MIST,
        Risk::Elevated => EMBER,
        Risk::Sensitive => ROSE,
    }
}

/// Offline view of packages: same data the daemon would show.
fn offline_state(
    paths: &Paths,
) -> Result<(
    Library,
    Config,
    std::collections::HashMap<String, PluginStatus>,
)> {
    let lib = Library::scan(paths, &profile_name());
    let cfg = load_config(paths)?;
    let plan = compile_plugins(
        &lib,
        &cfg,
        &RouteTable::default(),
        &mut BindingTokens::default(),
    );
    Ok((lib, cfg, plan.status))
}

fn package_state(
    kind: Kind,
    enabled: bool,
    status: Option<&PluginStatus>,
) -> (&'static str, Vec<Permission>) {
    match (kind, status) {
        (Kind::Plugin, Some(PluginStatus::Blocked { needs })) => ("blocked", needs.clone()),
        (Kind::Plugin, Some(PluginStatus::Active)) => ("active", vec![]),
        (_, _) if enabled => ("active", vec![]),
        _ => ("disabled", vec![]),
    }
}

// ── status / targets ───────────────────────────────────────────────────

async fn status(cli: &Cli, paths: &Paths, json: bool) -> Result {
    let running = daemon::find(paths).await;
    let live = match &running {
        Some(d) => daemon::get(d, "/api/state").await,
        None => None,
    };

    if json {
        let mut out = serde_json::json!({ "daemon": running });
        if let Some(l) = live {
            out["state"] = l;
        } else {
            let loc = locator(cli);
            out["locate"] = match stellar_core::locate(&loc).await {
                Ok(ep) => serde_json::json!({ "ok": ep }),
                Err(e) => serde_json::json!({ "error": e }),
            };
        }
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
        return Ok(());
    }

    println!("{}", ui::mark());
    ui::heading(&format!("Stellar {}", env!("CARGO_PKG_VERSION")));
    println!("{}", ui::label("connection"));

    if let (Some(d), Some(state)) = (&running, &live) {
        let phase = &state["status"]["phase"];
        let st = phase["state"].as_str().unwrap_or("unknown");
        let tone = if st == "connected" { AURORA } else { EMBER };
        ui::row(
            "daemon",
            format!("{} running · pid {}", ui::dot(AURORA), d.pid),
        );
        if d.panel {
            ui::row("panel", ui::paint(ICE, d.panel_url()));
        }
        let detail = phase["reason"]
            .as_str()
            .map(|r| format!(" — {r}"))
            .unwrap_or_default();
        ui::row("steam", format!("{} {st}{detail}", ui::dot(tone)));
        if let Some(ep) = state["status"]["endpoint"].as_object() {
            ui::row(
                "endpoint",
                format!(
                    "{} · {}",
                    ep["addr"].as_str().unwrap_or("?"),
                    ui::paint(MIST, ep["browser"].as_str().unwrap_or(""))
                ),
            );
        }
        let pages = state["status"]["pages"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        print_pages(pages.iter().map(|p| {
            (
                p["kind"].as_str().unwrap_or("other").to_owned(),
                p["title"].as_str().unwrap_or("").to_owned(),
                p["applied"].as_array().map(|a| a.len()).unwrap_or(0),
            )
        }));
    } else {
        ui::row(
            "daemon",
            format!(
                "{} not running {}",
                ui::paint(HAZE, "○"),
                ui::paint(HAZE, "— start with `stellar run`")
            ),
        );
        let loc = locator(cli);
        if let Some(snap) = stellar_core::locate::snapshot(&loc).await {
            let steam = match &snap.client {
                Some(c) => format!("{} running · pid {}", ui::dot(AURORA), c.pid),
                None if snap.is_running() => format!("{} helpers running", ui::dot(EMBER)),
                None => format!("{} not running", ui::paint(HAZE, "○")),
            };
            ui::row("steam", steam);
        }
        match stellar_core::locate(&loc).await {
            Ok(ep) => {
                ui::row(
                    "endpoint",
                    format!(
                        "{} · {} · via {}",
                        ep.addr,
                        ui::paint(MIST, &ep.browser),
                        ui::paint(HAZE, &ep.source)
                    ),
                );
                if let Ok(pages) = list_pages(&ep, &profile(cli, paths)?).await {
                    print_pages(pages.into_iter().map(|(k, t, _)| (k.to_string(), t, 0)));
                }
            }
            Err(e) => {
                ui::row("endpoint", format!("{} {}", ui::dot(EMBER), e));
                hint_for(&e);
            }
        }
    }

    let (lib, cfg, plugin_status) = offline_state(paths)?;
    println!("\n{}", ui::label("library"));
    let count = |k: Kind| lib.packages.iter().filter(|p| p.manifest.kind == k).count();
    let enabled = |k: Kind| {
        lib.packages
            .iter()
            .filter(|p| p.manifest.kind == k && cfg.is_enabled(&p.qualified_id()))
            .count()
    };
    let blocked = plugin_status
        .values()
        .filter(|s| matches!(s, PluginStatus::Blocked { .. }))
        .count();
    ui::row(
        "themes",
        format!(
            "{} installed · {} enabled",
            count(Kind::Theme),
            enabled(Kind::Theme)
        ),
    );
    let mut plugins = format!(
        "{} installed · {} enabled",
        count(Kind::Plugin),
        enabled(Kind::Plugin)
    );
    if blocked > 0 {
        plugins.push_str(&ui::paint(EMBER, format!(" · {blocked} blocked")));
    }
    ui::row("plugins", plugins);
    if !lib.errors.is_empty() {
        ui::row(
            "problems",
            ui::paint(
                ROSE,
                format!(
                    "{} package(s) failed to load — see `stellar list`",
                    lib.errors.len()
                ),
            ),
        );
    }
    ui::row("home", ui::paint(MIST, paths.home.display()));
    Ok(())
}

fn hint_for(e: &stellar_core::LocateError) {
    use stellar_core::LocateError::*;
    match e {
        SteamNotRunning => ui::hint("start Steam with debugging: `stellar launch`"),
        DebuggingNotEnabled => {
            ui::hint("quit Steam, then `stellar launch` (adds -cef-enable-debugging)")
        }
        NotSteam { .. } => ui::hint("another program uses that port; pass --port or --endpoint"),
        RemoteRedirect { .. } => {
            ui::hint("refused for safety; Stellar only connects to this machine")
        }
        Unreachable { .. } => {
            ui::hint("is Steam still starting? `stellar doctor` shows every check")
        }
    }
}

fn print_pages(pages: impl Iterator<Item = (String, String, usize)>) {
    let pages: Vec<_> = pages.collect();
    println!("\n{}", ui::label(&format!("steam pages ({})", pages.len())));
    if pages.is_empty() {
        ui::hint("no pages yet");
    }
    for (kind, title, applied) in pages {
        let tone = if kind == "other" || kind == "web" {
            HAZE
        } else {
            ICE
        };
        let applied = if applied > 0 {
            ui::paint(AURORA, format!("  {applied} applied"))
        } else {
            String::new()
        };
        println!(
            "  {} {:<16} {}{applied}",
            ui::paint(tone, "▸"),
            ui::paint(tone, &kind),
            ui::paint(SNOW, title)
        );
    }
}

async fn list_pages(
    ep: &stellar_core::Endpoint,
    profile: &SteamProfile,
) -> Result<Vec<(PageKind, String, String)>> {
    let pages = stellar_core::list_pages(ep, profile, Default::default())
        .await
        .map_err(|e| e.to_string())?;
    Ok(pages
        .into_iter()
        .map(|p| (p.kind, p.title, p.url))
        .collect())
}

async fn targets(cli: &Cli, paths: &Paths, json: bool, all: bool) -> Result {
    let ep = stellar_core::locate(&locator(cli)).await.map_err(|e| {
        hint_for(&e);
        e.to_string()
    })?;
    if all {
        let rows = stellar_core::list_targets(&ep, &profile(cli, paths)?, Default::default())
            .await
            .map_err(|e| e.to_string())?;
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&rows).unwrap_or_default()
            );
            return Ok(());
        }
        let reachable = rows.iter().filter(|r| r.reachable).count();
        ui::heading(&format!(
            "{} targets at {} ({reachable} Stellar works with)",
            rows.len(),
            ep.addr
        ));
        for r in rows {
            let note = if r.reachable {
                String::new()
            } else {
                ui::paint(HAZE, "  skipped")
            };
            println!(
                "  {} {:<8} {:<16} {}{note}",
                ui::paint(if r.reachable { ICE } else { HAZE }, "▸"),
                ui::paint(MIST, &r.cdp_type),
                ui::paint(ICE, r.kind),
                ui::paint(
                    SNOW,
                    if r.title.is_empty() {
                        "(untitled)"
                    } else {
                        &r.title
                    }
                )
            );
            println!("    {}", ui::paint(HAZE, &r.url));
        }
        return Ok(());
    }
    let pages = list_pages(&ep, &profile(cli, paths)?).await?;
    if json {
        let v: Vec<_> = pages
            .iter()
            .map(|(k, t, u)| serde_json::json!({"kind": k, "title": t, "url": u}))
            .collect();
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        return Ok(());
    }
    ui::heading(&format!("{} pages at {}", pages.len(), ep.addr));
    for (kind, title, url) in pages {
        let blocked = if kind.is_forbidden() {
            ui::paint(ROSE, "  never injected")
        } else {
            String::new()
        };
        println!(
            "  {} {:<16} {}{blocked}",
            ui::paint(ICE, "▸"),
            ui::paint(ICE, kind),
            ui::paint(SNOW, title)
        );
        println!("    {}", ui::paint(HAZE, url));
    }
    Ok(())
}

// ── packages ───────────────────────────────────────────────────────────

fn list(paths: &Paths, json: bool) -> Result {
    let (lib, cfg, status) = offline_state(paths)?;
    if json {
        let v: Vec<_> = lib
            .packages
            .iter()
            .map(|p| {
                let qid = p.qualified_id();
                let (state, needs) = package_state(p.manifest.kind, cfg.is_enabled(&qid), status.get(&qid));
                serde_json::json!({ "id": qid, "name": p.manifest.name, "version": p.manifest.version.to_string(), "state": state, "needs": needs, "permissions": p.manifest.permissions })
            })
            .collect();
        let errors: Vec<_> = lib
            .errors
            .iter()
            .map(|e| serde_json::json!({"dir": e.dir, "message": e.message}))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({"packages": v, "errors": errors}))
                .unwrap_or_default()
        );
        return Ok(());
    }

    for kind in [Kind::Theme, Kind::Plugin] {
        let pkgs: Vec<_> = lib
            .packages
            .iter()
            .filter(|p| p.manifest.kind == kind)
            .collect();
        println!("\n{}", ui::label(&format!("{}s ({})", kind, pkgs.len())));
        if pkgs.is_empty() {
            ui::hint(format!(
                "none yet — `stellar new {kind} <id>` creates one in {}",
                paths.home.display()
            ));
        }
        for p in pkgs {
            let qid = p.qualified_id();
            let (state, needs) = package_state(kind, cfg.is_enabled(&qid), status.get(&qid));
            let (tone, glyph) = state_tone(state);
            let perms: Vec<String> = p
                .manifest
                .permissions
                .iter()
                .map(|x| ui::paint(risk_tone(x.risk()), x))
                .collect();
            println!(
                "  {} {:<20} {:<8} {:<9} {}",
                ui::paint(tone, glyph),
                ui::paint(SNOW, &p.manifest.id),
                ui::paint(MIST, p.manifest.version.to_string()),
                ui::paint(tone, state),
                perms.join(" ")
            );
            if !needs.is_empty() {
                let list: Vec<&str> = needs.iter().map(|n| n.as_str()).collect();
                ui::hint(format!(
                    "needs {} → stellar grant {} {}",
                    list.join(", "),
                    p.manifest.id,
                    list[0]
                ));
            }
            for w in &p.warnings {
                println!("    {}", ui::paint(EMBER, format!("! {}", w.0)));
            }
        }
    }
    if !lib.errors.is_empty() {
        println!("\n{}", ui::label("failed to load"));
        for e in &lib.errors {
            println!(
                "  {} {}",
                ui::paint(ROSE, "✕"),
                ui::paint(SNOW, e.dir.display())
            );
            for line in e.message.lines() {
                println!("    {}", ui::paint(MIST, line));
            }
        }
    }
    Ok(())
}

/// Enable/disable several packages; reports each, fails if any failed.
async fn set_many(paths: &Paths, ids: &[String], on: bool) -> Result {
    let mut failed = 0;
    for id in ids {
        if let Err(e) = set_enabled(paths, id, on).await {
            ui::error(&e);
            failed += 1;
        }
    }
    if failed > 0 {
        Err(format!(
            "{failed} of {} could not be {}",
            ids.len(),
            if on { "enabled" } else { "disabled" }
        ))
    } else {
        Ok(())
    }
}

async fn set_enabled(paths: &Paths, id: &str, on: bool) -> Result {
    let lib = Library::scan(paths, &profile_name());
    let pkg = lib.resolve(id)?;
    let qid = pkg.qualified_id();
    let path = paths.config_file();
    let mut cfg = load_config(paths)?;
    let all = lib.set_enabled(&mut cfg, &qid, on);
    let changed = all.first() == Some(&qid);
    cfg.save(&path).map_err(|e| e.to_string())?;
    for other in all.iter().skip(1) {
        println!(
            "{} {} disabled (one full theme at a time)",
            ui::paint(HAZE, "○"),
            ui::paint(SNOW, other)
        );
    }
    let verb = if on { "enabled" } else { "disabled" };
    println!(
        "{} {} {}",
        ui::paint(if on { AURORA } else { HAZE }, if on { "●" } else { "○" }),
        ui::paint(SNOW, &qid),
        if changed {
            verb.to_string()
        } else {
            format!("already {verb}")
        }
    );
    if on {
        let sensitive = pkg.manifest.sensitive_permissions();
        let missing: Vec<_> = sensitive
            .iter()
            .filter(|p| !cfg.granted(&qid).contains(p))
            .collect();
        if !missing.is_empty() {
            ui::warn(format!(
                "{qid} stays blocked until you grant: {}",
                missing
                    .iter()
                    .map(|p| p.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            ui::hint(format!(
                "review with `stellar inspect {}` first",
                pkg.manifest.id
            ));
        }
    }
    if daemon::find(paths).await.is_some() {
        ui::hint("the running daemon applies this within a moment");
    } else {
        ui::hint("takes effect when `stellar run` is running");
    }
    Ok(())
}

fn inspect(paths: &Paths, id: &str, json: bool) -> Result {
    let (lib, cfg, status) = offline_state(paths)?;
    let pkg = lib.resolve(id)?;
    let m = &pkg.manifest;
    let qid = pkg.qualified_id();
    let declared = &m.permissions;
    let findings: Vec<_> = pkg
        .files
        .iter()
        .filter(|(f, _)| f.ends_with(".js"))
        .flat_map(|(f, s)| stellar_runtime::scan::scan(f, s, declared))
        .collect();
    let (state, needs) = package_state(m.kind, cfg.is_enabled(&qid), status.get(&qid));
    if json {
        let v = serde_json::json!({ "id": qid, "manifest": m, "state": state, "needs": needs, "granted": cfg.granted(&qid), "findings": findings, "warnings": pkg.warnings, "dir": pkg.dir });
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        return Ok(());
    }
    let (tone, glyph) = state_tone(state);
    ui::heading(&format!(
        "{} {}",
        m.name,
        ui::paint(MIST, format!("v{}", m.version))
    ));
    ui::row("id", ui::paint(ICE, &qid));
    ui::row("state", ui::paint(tone, format!("{glyph} {state}")));
    if !m.description.is_empty() {
        ui::row("about", &m.description);
    }
    if !m.authors.is_empty() {
        ui::row("authors", m.authors.join(", "));
    }
    ui::row("location", ui::paint(MIST, pkg.dir.display()));
    println!("\n{}", ui::label("targets"));
    for (i, b) in m.inject.iter().enumerate() {
        let files: Vec<&str> = b
            .css
            .iter()
            .chain(b.js.iter())
            .map(String::as_str)
            .collect();
        let t: Vec<String> = b.targets.iter().map(ToString::to_string).collect();
        println!(
            "  {} {}  {}",
            ui::paint(HAZE, format!("#{}", i + 1)),
            ui::paint(ICE, t.join(", ")),
            ui::paint(MIST, files.join(" "))
        );
    }
    println!("\n{}", ui::label("permissions"));
    if declared.is_empty() {
        ui::hint("none declared");
    }
    for p in declared {
        let granted = p.risk() != Risk::Sensitive || cfg.granted(&qid).contains(p);
        let mark = if granted {
            ui::paint(AURORA, "✓")
        } else {
            ui::paint(EMBER, "…")
        };
        println!(
            "  {mark} {:<11} {:<10} {}",
            ui::paint(risk_tone(p.risk()), p),
            ui::paint(HAZE, format!("{:?}", p.risk()).to_lowercase()),
            ui::paint(MIST, p.describe())
        );
    }
    if m.kind == Kind::Plugin {
        println!("\n{}", ui::label("code review"));
        if findings.is_empty() {
            ui::hint("no notable API use found");
        }
        for f in &findings {
            let tone = match f.severity {
                stellar_runtime::Severity::Info => MIST,
                stellar_runtime::Severity::Warning => EMBER,
                stellar_runtime::Severity::Sensitive => ROSE,
            };
            println!(
                "  {} {:<16} {}  {}",
                ui::paint(tone, "▸"),
                ui::paint(tone, f.api),
                ui::paint(HAZE, format!("{}:{}", f.file, f.line)),
                ui::paint(MIST, &f.note)
            );
        }
    }
    for w in &pkg.warnings {
        ui::warn(&w.0);
    }
    if !needs.is_empty() {
        ui::hint(format!(
            "blocked until granted: stellar grant {} {}",
            m.id, needs[0]
        ));
    }
    Ok(())
}

async fn grant(paths: &Paths, id: &str, permission: Permission, yes: bool) -> Result {
    let lib = Library::scan(paths, &profile_name());
    let pkg = lib.resolve(id)?;
    let qid = pkg.qualified_id();
    if !pkg.manifest.permissions.contains(&permission) {
        return Err(format!(
            "{qid} does not declare \"{permission}\"; nothing to grant"
        ));
    }
    ui::heading(&format!("Grant \"{permission}\" to {qid}?"));
    println!(
        "  This lets {} {}.",
        ui::paint(SNOW, &pkg.manifest.name),
        ui::paint(ROSE, permission.describe())
    );
    if permission.risk() == Risk::Sensitive {
        println!(
            "  {}",
            ui::paint(
                MIST,
                "Only grant this to code you have read or whose author you trust."
            )
        );
    }
    if !yes {
        if !std::io::stdin().is_terminal() {
            return Err("refusing to grant without confirmation; re-run with --yes".into());
        }
        print!("  Type {} to confirm: ", ui::paint(ICE, &pkg.manifest.id));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if line.trim() != pkg.manifest.id {
            return Err("not confirmed; nothing changed".into());
        }
    }
    let mut cfg = load_config(paths)?;
    cfg.grant(&qid, permission);
    cfg.save(&paths.config_file()).map_err(|e| e.to_string())?;
    println!(
        "{} granted {} to {}",
        ui::paint(AURORA, "✓"),
        ui::paint(ROSE, permission),
        ui::paint(SNOW, &qid)
    );
    Ok(())
}

async fn revoke(paths: &Paths, id: &str, permission: Permission) -> Result {
    let lib = Library::scan(paths, &profile_name());
    let qid = lib.resolve(id)?.qualified_id();
    let mut cfg = load_config(paths)?;
    cfg.revoke(&qid, permission);
    cfg.save(&paths.config_file()).map_err(|e| e.to_string())?;
    println!(
        "{} revoked {} from {}",
        ui::paint(AURORA, "✓"),
        permission,
        ui::paint(SNOW, &qid)
    );
    Ok(())
}

// ── run / inject ───────────────────────────────────────────────────────

struct RunOptions {
    panel: bool,
    panel_port: Option<u16>,
    open: bool,
    watch: bool,
    exit_on_stdin_close: bool,
}

/// Resolves once standard input reaches end-of-file (or fails).
///
/// A plain thread, not tokio's stdin: a pending tokio stdin read would hold
/// the runtime open on a normal Ctrl-C exit.
fn stdin_closed() -> tokio::sync::oneshot::Receiver<()> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let mut sink = [0u8; 256];
        let mut stdin = std::io::stdin().lock();
        while matches!(std::io::Read::read(&mut stdin, &mut sink), Ok(n) if n > 0) {}
        let _ = tx.send(());
    });
    rx
}

async fn run(cli: &Cli, paths: &Paths, opts: RunOptions) -> Result {
    let RunOptions {
        panel,
        panel_port,
        open,
        watch,
        exit_on_stdin_close,
    } = opts;
    if let Some(d) = daemon::find(paths).await {
        return Err(format!(
            "Stellar is already running (pid {}){}",
            d.pid,
            if d.panel {
                format!(" — panel: {}", d.panel_url())
            } else {
                String::new()
            }
        ));
    }
    let steam_profile = profile(cli, paths)?;
    let profile_label = steam_profile.name.clone();
    let mut cfg = stellar_runtime::HostConfig::new(paths.clone());
    cfg.supervisor = SupervisorConfig {
        locator: locator(cli),
        profile: steam_profile,
        ..SupervisorConfig::default()
    };
    cfg.watch = watch;
    let window = std::sync::Arc::new(crate::panel::Window::default());
    let opener = window.clone();
    cfg.open_window = Some(stellar_runtime::OpenWindow(std::sync::Arc::new(
        move |view| opener.open(view),
    )));
    let host = stellar_runtime::Host::start(cfg)?;

    let updater = crate::update::Updater::new(paths);
    let server = crate::panel::serve(
        host.clone(),
        updater.clone(),
        panel,
        panel_port,
        paths.clone(),
        profile_label,
        window,
    )
    .await?;
    // Ask GitHub about a newer Stellar in the background (at most every six
    // hours, and only when `check-updates` is on).
    if panel {
        tokio::spawn(async move { updater.check(false).await });
    }
    let info = daemon::DaemonInfo {
        pid: std::process::id(),
        version: env!("CARGO_PKG_VERSION").into(),
        api: server.addr,
        token: server.token.clone(),
        panel,
        started_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
    };
    daemon::write(paths, &info).map_err(|e| format!("cannot write daemon state: {e}"))?;

    println!("{}", ui::mark());
    ui::heading(&format!("Stellar {} is running", env!("CARGO_PKG_VERSION")));
    ui::row("home", ui::paint(MIST, paths.home.display()));
    if panel {
        ui::row("panel", ui::paint(ICE, info.panel_url()));
        if open {
            open_browser(&info.panel_url());
        }
    }
    ui::row(
        "hot reload",
        if watch {
            ui::paint(AURORA, "on")
        } else {
            ui::paint(HAZE, "off")
        },
    );
    ui::hint("Ctrl-C removes everything Stellar injected and exits");
    println!();

    let mut status = host.supervisor().watch_status();
    let mut state = host.watch_state();
    let mut last_phase = String::new();
    let mut last_pages = (usize::MAX, 0);
    let mut last_gen = 0;
    let mut seen_logs = 0usize;
    let lifeline_rx = exit_on_stdin_close.then(stdin_closed);
    let lifeline = async move {
        match lifeline_rx {
            Some(rx) => drop(rx.await),
            None => std::future::pending::<()>().await,
        }
    };
    tokio::pin!(lifeline);
    let quit = server.quit.clone();
    loop {
        tokio::select! {
            _ = shutdown_signal() => break,
            _ = &mut lifeline => break,
            () = quit.notified() => break,
            Ok(()) = status.changed() => {
                let s = status.borrow_and_update().clone();
                let (phase, tone) = match &s.phase {
                    Phase::Connected => (format!("connected to {}", s.endpoint.as_ref().map(|e| e.browser.clone()).unwrap_or_default()), AURORA),
                    Phase::Waiting { reason, .. } => (format!("waiting — {reason}"), EMBER),
                    other => (format!("{other:?}").to_lowercase(), MIST),
                };
                if phase != last_phase {
                    println!("{} {}", ui::paint(tone, "◆"), ui::paint(tone, &phase));
                    last_phase = phase;
                }
                let applied = s.pages.iter().filter(|p| !p.applied.is_empty()).count();
                if s.is_connected() && (s.pages.len(), applied) != last_pages {
                    println!("  {} {} Steam page(s), {} with Stellar content", ui::paint(ICE, "▸"), s.pages.len(), applied);
                    last_pages = (s.pages.len(), applied);
                }
            }
            Ok(()) = state.changed() => {
                let st = state.borrow_and_update().clone();
                if st.generation != last_gen {
                    last_gen = st.generation;
                    let active: Vec<&str> = st.packages.iter().filter(|p| p.state == "active").map(|p| p.id.as_str()).collect();
                    println!("  {} active: {}", ui::paint(ICE, "▸"), if active.is_empty() { ui::paint(HAZE, "nothing enabled") } else { active.join(", ") });
                    for p in st.packages.iter().filter(|p| p.state == "blocked") {
                        ui::warn(format!("{} is blocked until granted: {}", p.id, p.needs.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", ")));
                    }
                    for e in &st.errors {
                        ui::warn(format!("{}: {}", e.dir.display(), e.message.lines().next().unwrap_or_default()));
                    }
                    if let Some(c) = &st.config_error {
                        ui::warn(format!("{c} — keeping the last good config"));
                    }
                }
                let total = st.logs.len();
                for l in st.logs.iter().skip(seen_logs.min(total)) {
                    let tone = match l.level.as_str() { "error" => ROSE, "warn" => EMBER, _ => MIST };
                    println!("  {} {}", ui::paint(HAZE, &l.source), ui::paint(tone, &l.message));
                }
                seen_logs = total;
            }
        }
    }

    println!("\n{}", ui::paint(MIST, "removing injected content…"));
    host.shutdown().await;
    server.stop();
    daemon::remove(paths);
    println!(
        "{} Steam is back to its original state",
        ui::paint(AURORA, "✓")
    );
    Ok(())
}

async fn inject_css(cli: &Cli, paths: &Paths, css: &str, target: &str) -> Result {
    let css = match css.strip_prefix('@') {
        Some(path) => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
        None => css.to_owned(),
    };
    let matcher = if target == "*" {
        TargetMatcher::Any
    } else {
        TargetMatcher::Kinds(vec![target.parse::<PageKind>()?])
    };
    let sup = Supervisor::spawn(SupervisorConfig {
        locator: locator(cli),
        profile: profile(cli, paths)?,
        ..SupervisorConfig::default()
    });
    sup.set_layer(
        "cli",
        vec![InjectionSet::css("cli:inject-css", matcher, css)],
    );
    println!("{} waiting for Steam…", ui::paint(ICE, "◆"));
    let applied = tokio::select! {
        s = sup.wait_for(Duration::from_secs(60), |s| s.is_applied_anywhere("cli:inject-css")) => s,
        _ = shutdown_signal() => None,
    };
    match applied {
        Some(s) => {
            let pages: Vec<String> = s
                .pages
                .iter()
                .filter(|p| !p.applied.is_empty())
                .map(|p| format!("{} ({})", p.title, p.kind))
                .collect();
            println!("{} applied to {}", ui::paint(AURORA, "✓"), pages.join(", "));
            ui::hint("look at Steam now; Ctrl-C removes the rule again");
            shutdown_signal().await;
        }
        None => {
            let s = sup.status();
            sup.shutdown().await;
            return Err(match s.phase {
                Phase::Waiting { reason, .. } => reason,
                Phase::Connected => {
                    format!("connected, but no open page is a `{target}`; see `stellar targets`")
                }
                other => format!("gave up while {other:?}"),
            });
        }
    }
    sup.shutdown().await;
    println!("{} removed", ui::paint(AURORA, "✓"));
    Ok(())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(_) => return std::future::pending().await,
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

fn open_browser(url: &str) {
    if open_url(url).is_err() {
        ui::hint(format!("open {url} in your browser"));
    }
}

/// Open a URL in the user's browser.
pub(crate) fn open_url(url: &str) -> std::io::Result<()> {
    let (prog, args): (&str, Vec<&str>) = if cfg!(target_os = "windows") {
        // Not `cmd /C start`: cmd would treat `&` in the URL as a command separator.
        ("rundll32", vec!["url.dll,FileProtocolHandler", url])
    } else if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else {
        ("xdg-open", vec![url])
    };
    std::process::Command::new(prog)
        .args(args)
        .spawn()
        .map(drop)
}

// ── launch / doctor / new ──────────────────────────────────────────────

async fn launch(dry_run: bool, restart: bool) -> Result {
    if dry_run {
        println!("{}", crate::steam::launch_plan().await?.display());
        return Ok(());
    }
    if restart
        && crate::steam::state().await? == crate::steam::SteamState::NeedsRestart
        && std::io::stdin().is_terminal()
    {
        println!(
            "  Steam is open without debugging. Stellar will close it and reopen it with debugging on."
        );
        println!(
            "  {}",
            ui::paint(EMBER, "Save and quit any running game first.")
        );
        print!("  Press Enter to restart Steam, or Ctrl+C to cancel: ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let read = std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if read == 0 {
            return Err("cancelled; Steam was left as it is".into());
        }
        ui::hint("closing Steam…");
    }
    match crate::steam::start(restart).await? {
        crate::steam::Outcome::AlreadyDebugging => println!(
            "{} Steam is already running with debugging on",
            ui::paint(AURORA, "✓")
        ),
        crate::steam::Outcome::Started { command }
        | crate::steam::Outcome::Restarted { command } => {
            println!(
                "{} started {}",
                ui::paint(AURORA, "✓"),
                ui::paint(MIST, command)
            );
            ui::hint("then `stellar run`");
        }
    }
    Ok(())
}

async fn doctor(cli: &Cli, paths: &Paths) -> Result {
    let ok = |t: &str, d: String| {
        println!(
            "  {} {:<22} {}",
            ui::paint(AURORA, "✓"),
            t,
            ui::paint(MIST, d)
        )
    };
    let bad = |t: &str, d: String| {
        println!(
            "  {} {:<22} {}",
            ui::paint(ROSE, "✕"),
            t,
            ui::paint(MIST, d)
        )
    };
    let meh = |t: &str, d: String| {
        println!(
            "  {} {:<22} {}",
            ui::paint(EMBER, "!"),
            t,
            ui::paint(MIST, d)
        )
    };

    ui::heading("Stellar doctor");
    println!("{}", ui::label("steam"));
    let loc = locator(cli);
    match stellar_core::locate::snapshot(&loc).await {
        Some(snap) => {
            match &snap.client {
                Some(c) => ok("client process", format!("pid {}", c.pid)),
                None if snap.is_running() => meh(
                    "client process",
                    "not found, but CEF helpers are running".into(),
                ),
                None => bad("client process", "Steam is not running".into()),
            }
            if !snap.helpers.is_empty() {
                ok(
                    "CEF helpers",
                    format!("{} steamwebhelper process(es)", snap.helpers.len()),
                );
            }
            if snap.debugging_requested {
                ok(
                    "debugging requested",
                    "launch flag or --remote-debugging-port present".into(),
                );
            } else if snap.is_running() {
                meh(
                    "debugging requested",
                    "no -cef-enable-debugging seen (it may still be enabled another way)".into(),
                );
            }
            match snap.marker_file_present {
                Some(true) => meh(
                    "marker file",
                    format!(
                        "{} exists in {} (Stellar never creates it)",
                        discovery::STEAM_DEBUG_MARKER_FILE,
                        snap.steam_root
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default()
                    ),
                ),
                Some(false) => ok(
                    "marker file",
                    "absent — Steam's install is untouched".into(),
                ),
                None => {}
            }
            let c: Vec<String> = snap.candidates.iter().map(|c| c.port.to_string()).collect();
            if c.is_empty() {
                meh("port candidates", "none".into())
            } else {
                ok("port candidates", c.join(", "))
            }
        }
        None => ok(
            "discovery",
            format!("skipped (explicit endpoint {:?})", cli.endpoint),
        ),
    }

    println!("\n{}", ui::label("devtools endpoint"));
    match stellar_core::locate(&loc).await {
        Ok(ep) => {
            ok("endpoint", format!("{} via {}", ep.addr, ep.source));
            ok("identity", format!("Steam confirmed ({})", ep.browser));
            ok("loopback only", ep.ws_url.clone());
            match list_pages(&ep, &profile(cli, paths)?).await {
                Ok(p) => ok(
                    "pages",
                    format!(
                        "{} open ({} recognised)",
                        p.len(),
                        p.iter()
                            .filter(|(k, _, _)| *k != PageKind::Other && *k != PageKind::Web)
                            .count()
                    ),
                ),
                Err(e) => bad("pages", e),
            }
        }
        Err(e) => {
            bad(e.code(), e.to_string());
            hint_for(&e);
        }
    }

    println!("\n{}", ui::label("stellar"));
    ok("home", paths.home.display().to_string());
    match Config::load(&paths.config_file()) {
        Ok(c) => ok("config", format!("{} enabled", c.enabled.len())),
        Err(e) => bad("config", e.to_string()),
    }
    let lib = Library::scan(paths, &profile_name());
    ok("packages", format!("{} loaded", lib.packages.len()));
    for e in &lib.errors {
        bad(
            "package",
            format!(
                "{}: {}",
                e.dir.display(),
                e.message.lines().next().unwrap_or_default()
            ),
        );
    }
    match daemon::find(paths).await {
        Some(d) => ok("daemon", format!("pid {} on {}", d.pid, d.api)),
        None => meh("daemon", "not running (`stellar run`)".into()),
    }

    // From the saved catalogue only: the doctor doesn't go online.
    println!("\n{}", ui::label("workshop"));
    match crate::workshop::load_cached(paths) {
        Some(cat) => {
            let age = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs().saturating_sub(cat.fetched_at))
                .unwrap_or(0);
            let when = match age {
                0..=119 => "just now".to_owned(),
                120..=7199 => format!("{} min ago", age / 60),
                _ => format!("{} h ago", age / 3600),
            };
            ok(
                "catalogue",
                format!(
                    "{} themes from {}, fetched {when}",
                    cat.themes.len(),
                    cat.source
                ),
            );
            let here = crate::workshop::installed(paths);
            let updates: Vec<&str> = cat
                .themes
                .iter()
                .filter(|e| {
                    here.get(&e.key().to_lowercase())
                        .is_some_and(|i| crate::workshop::has_update(e, i))
                })
                .map(|e| e.name.as_str())
                .collect();
            if updates.is_empty() {
                ok(
                    "installed",
                    format!("{} from the catalogue, all up to date", here.len()),
                );
            } else {
                meh(
                    "updates",
                    format!(
                        "{} ({})",
                        updates.join(", "),
                        "Workshop → Update, or `stellar workshop --install owner/repo`"
                    ),
                );
            }
        }
        None => meh(
            "catalogue",
            "not fetched yet (open the Workshop, or `stellar workshop`)".into(),
        ),
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum NewKind {
    Theme,
    Plugin,
}

/// `>=0.3, <1` for Stellar 0.3.x; `>=1.2, <2` for 1.2.x.
fn compat_req(version: &str) -> String {
    let mut parts = version.split('.');
    let major: u64 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor: u64 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    format!(">={major}.{minor}, <{}", major + 1)
}

fn new_package(paths: &Paths, kind: NewKind, id: &str) -> Result {
    // New packages declare "this Stellar or newer, within the same major
    // version". The advisory check uses this; `manifest = 1` is the hard one.
    let compat = compat_req(env!("CARGO_PKG_VERSION"));
    let (dir, manifest, files): (_, String, Vec<(&str, String)>) = match kind {
        NewKind::Theme => (
            paths.themes().join(id),
            format!(
                "manifest = 1\nid = \"{id}\"\nkind = \"theme\"\nname = \"{id}\"\nversion = \"0.1.0\"\nauthors = []\ndescription = \"\"\n\n[compat]\nstellar = \"{compat}\"\nsteam-profiles = [\"{}\"]\n\n[[inject]]\ntargets = [\"main-window\"]\ncss = [\"theme.css\"]\n",
                profile_name()
            ),
            vec![(
                "theme.css",
                format!(
                    "/* {id} — Stellar theme.\n * Saved changes apply live while `stellar run` is running.\n * Design tokens are available as var(--stellar-*), e.g. var(--stellar-ice).\n * Scope rules to this theme with html[data-stellar-themes~=\"{id}\"].\n */\nhtml[data-stellar-themes~=\"{id}\"] body {{\n  outline: 1px solid var(--stellar-line-lit);\n  outline-offset: -1px;\n}}\n"
                ),
            )],
        ),
        NewKind::Plugin => (
            paths.plugins().join(id),
            format!(
                "manifest = 1\nid = \"{id}\"\nkind = \"plugin\"\nname = \"{id}\"\nversion = \"0.1.0\"\nauthors = []\ndescription = \"\"\npermissions = [\"dom-write\", \"storage\"]\n\n[compat]\nstellar = \"{compat}\"\n\n[[inject]]\ntargets = [\"main-window\"]\njs = [\"main.js\"]\n"
            ),
            vec![(
                "main.js",
                "// Runs in its own isolated world: Steam's DOM, not Steam's JavaScript.\n// `stellar` is the SDK — see docs/PLUGINS.md.\n\nconst note = document.createElement('div');\nnote.textContent = 'Hello from a Stellar plugin';\nnote.style.cssText = 'position:fixed;right:12px;bottom:12px;padding:6px 10px;font:12px system-ui;color:#cdeeff;background:rgb(11 17 34 / .8);border:1px solid rgb(159 216 255 / .3);border-radius:6px;z-index:2147483643';\ndocument.body.appendChild(note);\nstellar.onUnload(() => note.remove());\n\nstellar.onNavigate(async ({ url }) => {\n  const visits = ((await stellar.storage.get('visits')) || 0) + 1;\n  await stellar.storage.set('visits', visits);\n  stellar.log.info(`visit #${visits}: ${url}`);\n});\n".into(),
            )],
        ),
    };
    stellar_manifest::Manifest::parse(&manifest).map_err(|e| e.to_string())?;
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("stellar.toml"), manifest).map_err(|e| e.to_string())?;
    for (name, body) in files {
        std::fs::write(dir.join(name), body).map_err(|e| e.to_string())?;
    }
    println!(
        "{} created {}",
        ui::paint(AURORA, "✓"),
        ui::paint(SNOW, dir.display())
    );
    ui::hint(format!("enable it: stellar enable {id}"));
    Ok(())
}

fn add_package(paths: &Paths, src: &std::path::Path, force: bool) -> Result {
    // A Millennium theme (skin.json) is installed as it is and read as a
    // full theme; Stellar works out its manifest when it loads it.
    let (text, generated) = if !src.join(stellar_manifest::FILE_NAME).is_file()
        && src.join(stellar_loader::millennium::SKIN).is_file()
    {
        let c = stellar_loader::millennium::manifest_for(src)
            .map_err(|e| format!("{}: {e}", src.display()))?;
        for note in &c.notes {
            ui::hint(note);
        }
        (
            c.manifest,
            c.generated.into_iter().map(|(n, _)| n).collect::<Vec<_>>(),
        )
    } else {
        let text = std::fs::read_to_string(src.join(stellar_manifest::FILE_NAME)).map_err(|e| {
            format!(
                "{}: no readable stellar.toml or skin.json ({e})",
                src.display()
            )
        })?;
        (text, Vec::new())
    };
    let manifest =
        stellar_manifest::Manifest::parse(&text).map_err(|e| format!("{}: {e}", src.display()))?;
    for f in manifest.files() {
        if !generated.iter().any(|g| g == f) && !src.join(f).is_file() {
            return Err(format!(
                "{}: `{f}` is listed in the manifest but missing",
                src.display()
            ));
        }
    }
    let dest = match manifest.kind {
        Kind::Theme => paths.themes(),
        Kind::Plugin => paths.plugins(),
    }
    .join(&manifest.id);
    if dest.exists() {
        if !force {
            return Err(format!(
                "{} is already installed at {} (use --force to replace)",
                manifest.qualified_id(),
                dest.display()
            ));
        }
        if manifest.kind == Kind::Plugin && !crate::plugins::may_replace(paths, &manifest)? {
            println!(
                "{} {} is newer than this copy, so it stays",
                ui::paint(AURORA, "✓"),
                ui::paint(SNOW, manifest.qualified_id())
            );
            return Ok(());
        }
        if same_tree(src, &dest) {
            println!(
                "{} {} is up to date",
                ui::paint(AURORA, "✓"),
                ui::paint(SNOW, manifest.qualified_id())
            );
            return Ok(());
        }
        // Keep the copy being replaced: someone may have edited it.
        let old = stellar_manifest::Manifest::parse(
            &std::fs::read_to_string(dest.join(stellar_manifest::FILE_NAME)).unwrap_or_default(),
        )
        .map(|m| m.version.to_string())
        .unwrap_or_else(|_| "unknown".into());
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let backup = paths
            .home
            .join("backups")
            .join(
                dest.parent()
                    .and_then(|p| p.file_name())
                    .unwrap_or_default(),
            )
            .join(format!("{}-v{old}-{stamp}", manifest.id));
        std::fs::create_dir_all(backup.parent().unwrap_or(&paths.home))
            .map_err(|e| e.to_string())?;
        std::fs::rename(&dest, &backup)
            .or_else(|_| copy_dir(&dest, &backup).and_then(|()| std::fs::remove_dir_all(&dest)))
            .map_err(|e| format!("backing up {}: {e}", dest.display()))?;
        println!(
            "{} the previous copy (v{old}) is kept in {}",
            ui::paint(MIST, "›"),
            ui::paint(MIST, backup.display())
        );
    }
    copy_dir(src, &dest).map_err(|e| format!("copying to {}: {e}", dest.display()))?;
    crate::plugins::forget(paths, &manifest.qualified_id());
    println!(
        "{} installed {} {}",
        ui::paint(AURORA, "✓"),
        ui::paint(SNOW, manifest.qualified_id()),
        ui::paint(MIST, format!("v{}", manifest.version))
    );
    if !manifest.sensitive_permissions().is_empty() {
        ui::warn(format!(
            "it asks for sensitive permissions; review with `stellar inspect {}`",
            manifest.id
        ));
    }
    ui::hint(format!("enable it: stellar enable {}", manifest.id));
    Ok(())
}

/// Whether two package folders hold the same files with the same bytes
/// (ignoring `.git`, which `stellar add` never copies).
fn same_tree(a: &std::path::Path, b: &std::path::Path) -> bool {
    fn list(root: &std::path::Path) -> Option<Vec<(std::path::PathBuf, Vec<u8>)>> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).ok()? {
                let entry = entry.ok()?;
                if entry.file_name() == ".git" {
                    continue;
                }
                let kind = entry.file_type().ok()?;
                if kind.is_dir() {
                    stack.push(entry.path());
                } else if kind.is_file() {
                    let rel = entry.path().strip_prefix(root).ok()?.to_path_buf();
                    out.push((rel, std::fs::read(entry.path()).ok()?));
                }
            }
        }
        out.sort();
        Some(out)
    }
    matches!((list(a), list(b)), (Some(x), Some(y)) if x == y)
}

/// Recursive copy that skips symlinks (a package must be self-contained).
fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        // A package cloned from GitHub carries its whole history; Stellar
        // never needs it.
        if entry.file_name() == ".git" {
            continue;
        }
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod compat_tests {
    #[test]
    fn compat_req_spans_the_major_version() {
        assert_eq!(super::compat_req("0.3.0"), ">=0.3, <1");
        assert_eq!(super::compat_req("1.2.7"), ">=1.2, <2");
        let req = semver::VersionReq::parse(&super::compat_req("0.3.0")).unwrap();
        for (v, ok) in [
            ("0.3.0", true),
            ("0.9.1", true),
            ("0.2.9", false),
            ("1.0.0", false),
        ] {
            assert_eq!(req.matches(&semver::Version::parse(v).unwrap()), ok, "{v}");
        }
    }
}
