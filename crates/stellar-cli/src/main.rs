//! `stellar`: run Stellar and manage themes and plugins for the Steam client.

mod commands;
mod daemon;
mod featured;
mod panel;
mod plugins;
mod startup;
mod steam;
mod ui;
mod update;
mod workshop;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "stellar",
    version,
    about = "Themes and plugins for the Steam client, injected live. Never touches Steam's files.",
    long_about = "Stellar: themes and plugins for the Steam client, injected live.\n\nStellar connects to Steam's built-in Chromium over the DevTools protocol and injects your CSS and JavaScript into its windows. It never changes Steam's files: stop Stellar and Steam is exactly as it was.\n\nGet started: `stellar launch --restart`, then `stellar run --panel --open`.",
    propagate_version = true
)]
pub struct Cli {
    /// Stellar's home directory (themes/, plugins/, config.toml).
    #[arg(long, global = true, env = "STELLAR_HOME", value_name = "DIR")]
    pub home: Option<PathBuf>,

    /// Connect to this DevTools endpoint instead of discovering Steam.
    #[arg(long, global = true, value_name = "HOST:PORT")]
    pub endpoint: Option<SocketAddr>,

    /// Extra debug port to probe during discovery.
    #[arg(long, global = true, value_name = "PORT")]
    pub port: Option<u16>,

    /// Steam page-classification rules (TOML). Default: <home>/steam-profile.toml
    /// if present, else built-in rules.
    #[arg(long, global = true, value_name = "FILE")]
    pub profile: Option<PathBuf>,

    /// Accept any Chromium endpoint, not only Steam (development only).
    #[arg(long, global = true, hide = true)]
    pub any_browser: bool,

    #[arg(long, global = true, value_enum, default_value = "auto")]
    pub color: ui::ColorChoice,

    /// More logging (-v info, -vv debug).
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Connection to Steam, open Steam windows, and installed packages.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// List installed themes and plugins.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Enable themes or plugins (`theme:id`, `plugin:id`, or unambiguous ids).
    Enable {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Disable themes or plugins.
    Disable {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Show a package's manifest, permissions and code findings.
    Inspect {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Grant a plugin a sensitive permission it declares (e.g. `cookies`).
    Grant {
        id: String,
        permission: stellar_manifest::Permission,
        /// Skip the confirmation prompt.
        #[arg(long)]
        yes: bool,
    },
    /// Revoke a previously granted permission.
    Revoke {
        id: String,
        permission: stellar_manifest::Permission,
    },
    /// Run Stellar: inject enabled themes and plugins, hot-reload on changes.
    Run {
        /// Also serve the control panel on 127.0.0.1.
        #[arg(long)]
        panel: bool,
        /// Port for the control panel (default: random free port).
        #[arg(long, value_name = "PORT", requires = "panel")]
        panel_port: Option<u16>,
        /// Open the panel in the default browser.
        #[arg(long, requires = "panel")]
        open: bool,
        /// Do not watch files for changes.
        #[arg(long)]
        no_watch: bool,
        /// Stop (cleanly) when standard input closes. Used by the desktop app,
        /// so Stellar never outlives its window, even if the app crashes.
        #[arg(long, hide = true)]
        exit_on_stdin_close: bool,
    },
    /// Proof of concept: inject one CSS rule until Ctrl-C, then remove it.
    InjectCss {
        /// CSS text, or @path/to/file.css
        css: String,
        /// Page kind to target (main-window, friends-list, big-picture, …, or `*`).
        #[arg(long, default_value = "main-window")]
        target: String,
    },
    /// List Steam's open UI pages and how Stellar classifies them.
    Targets {
        #[arg(long)]
        json: bool,
        /// Also list what Stellar skips (workers, the overlay, …), with each
        /// target's debug-protocol type. For bug reports.
        #[arg(long)]
        all: bool,
    },
    /// Start Steam with CEF remote debugging enabled.
    Launch {
        /// Print the command instead of running it.
        #[arg(long)]
        dry_run: bool,
        /// If Steam is already open without debugging, close it cleanly first.
        #[arg(long)]
        restart: bool,
    },
    /// Diagnose discovery, the debug port, and your packages.
    Doctor,
    /// Install a theme or plugin folder (validates it, then copies it into your home).
    Add {
        /// A folder containing stellar.toml.
        path: PathBuf,
        /// Replace an installed package with the same id. An identical copy
        /// is left alone; a different one is kept in `backups/` first.
        #[arg(long)]
        force: bool,
    },
    /// Download a featured Millennium theme from its author's GitHub and add
    /// it to your themes (leave the name out to see which there are).
    Get { name: Option<String> },
    /// Search Millennium's theme catalogue (the Workshop), or install one
    /// from it: `stellar workshop dark`, `stellar workshop --install owner/repo`.
    Workshop {
        /// Words to search names, authors, tags and descriptions for.
        query: Vec<String>,
        /// Install (or update) this catalogue theme, as `owner/repo`.
        #[arg(long)]
        install: Option<String>,
        /// Fetch the catalogue again instead of using the cached copy.
        #[arg(long)]
        refresh: bool,
    },
    /// Search the plugin Workshop, or install a plugin: `stellar plugins`,
    /// `stellar plugins --install protondb`, or any GitHub repository with
    /// `stellar plugins --install owner/repo`.
    Plugins {
        /// Words to search names, authors, tags and descriptions for.
        query: Vec<String>,
        /// Install (or update) this plugin: its Workshop id, or a GitHub
        /// address (`owner/repo`, `owner/repo/folder` or its page's link).
        #[arg(long, value_name = "ID|OWNER/REPO")]
        install: Option<String>,
        /// Show what a plugin on GitHub is and asks for, without installing it.
        #[arg(long, value_name = "OWNER/REPO", conflicts_with = "install")]
        look: Option<String>,
        /// Install a plugin nobody has reviewed without asking first.
        #[arg(long, requires = "install")]
        yes: bool,
        /// Fetch the Workshop's list again instead of using the cached copy.
        #[arg(long)]
        refresh: bool,
    },
    /// Remove themes or plugins. Nothing is deleted: each folder moves to
    /// `backups/`, and `config.toml` forgets it.
    Remove {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// A Millennium theme's settings: list them, set one
    /// (`stellar options aika "Top bar" Left`), or `--reset` them.
    Options {
        /// The theme (`theme:id` or its id).
        id: String,
        /// The setting's name, as listed.
        name: Option<String>,
        /// The value to set it to.
        value: Option<String>,
        /// Put the named setting (or, without a name, all of them) back to
        /// the theme's default.
        #[arg(long)]
        reset: bool,
    },
    /// Stop a running Stellar: it removes everything it injected, then exits.
    Stop,
    /// Let Steam start with debugging on by itself, without the launch flag
    /// (`on` or `off`; leave it out to see the current setting). Adds or removes
    /// an empty `.cef-enable-remote-debugging` file in Steam's folder.
    SteamReady {
        #[arg(value_enum)]
        switch: Option<commands::Switch>,
    },
    /// Start Stellar in the background when you sign in to Windows
    /// (`on` or `off`; leave it out to see the current setting).
    Startup {
        #[arg(value_enum)]
        switch: Option<commands::Switch>,
    },
    /// Create a new theme or plugin from a template.
    New {
        #[arg(value_enum)]
        kind: commands::NewKind,
        /// Package id: lowercase letters, digits and '-'.
        id: String,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    ui::init(cli.color);
    let filter = match cli.verbose {
        0 => "warn",
        1 => "info,stellar=info",
        _ => "debug",
    };
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("STELLAR_LOG")
                .unwrap_or_else(|_| filter.into()),
        )
        .with_writer(std::io::stderr)
        .with_target(false)
        .try_init();

    // `stellar list | head`: once the reader stops reading, stop quietly, as
    // command-line tools do, rather than with a panic message.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let p = info.payload();
        let msg = p
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| p.downcast_ref::<&str>().copied())
            .unwrap_or("");
        if msg.starts_with("failed printing to stdout") {
            std::process::exit(0);
        }
        default_hook(info);
    }));

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            ui::error(format!("could not start async runtime: {e}"));
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(commands::dispatch(cli)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            ui::error(e);
            ExitCode::FAILURE
        }
    }
}
