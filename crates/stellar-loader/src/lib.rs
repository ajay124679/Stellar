//! # stellar-loader
//!
//! Turns directories on disk into injection sets:
//!
//! ```text
//!  <home>/themes/<pkg>/stellar.toml ─┐
//!  <home>/plugins/<pkg>/stellar.toml ┼─ scan ─▶ Library ─ compile_themes ─▶ Vec<InjectionSet> ─▶ supervisor
//!  <home>/config.toml (enabled, grants) ┘                     (plugins: stellar-runtime)
//!                     ▲
//!          notify watcher (debounced) ── "something changed" ── rescan
//! ```
//!
//! Hot reload is deliberately simple: any change triggers a full rescan
//! (packages are small), and the supervisor's reconciliation turns the new
//! desired state into the minimal set of page updates. Unchanged packages
//! hash to the same revision and are not touched.

mod bundle;
pub mod classes;
mod compile;
mod config;
mod library;
pub mod millennium;
mod paths;
mod quick;
pub mod remove;
mod watch;

pub use compile::{
    Delivery, THEME_EVENT, TOKENS_SET_ID, compile_themes, compile_themes_with, theme_matcher,
};
pub use config::{Config, ConfigError};
pub use library::{Library, LoadError, MillenniumTheme, Package};
pub use paths::Paths;
pub use quick::{MAX_QUICK_CSS, QuickArea, QuickCss};
pub use watch::{Changed, Watcher, watch};

/// The design tokens every theme may reference as `var(--stellar-*)`.
pub const DESIGN_TOKENS_CSS: &str = include_str!("../../../design/tokens.css");
