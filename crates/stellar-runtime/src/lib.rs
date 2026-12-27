//! # stellar-runtime
//!
//! The plugin runtime and the **host** that runs everything.
//!
//! * [`compile_plugins`] turns enabled plugins into injection sets: one
//!   isolated world per plugin, the JS SDK, permission guards, and a private
//!   host channel. Plugins needing sensitive permissions stay blocked until
//!   the user grants them.
//! * [`scan`] statically checks plugin code against its declared permissions.
//! * [`Host`] wires loader + runtime + supervisor: initial load, hot reload,
//!   lifecycle dispatch, and the permission-checked host RPC (storage, log).
//!
//! The architecture decision behind this crate is recorded in
//! `docs/adr/0003-plugin-runtime.md`.

mod achievements;
mod bridge;
mod compile;
mod games;
mod host;
mod library;
mod menu;
mod net;
mod purchases;
pub mod scan;
mod storage;
mod theme_files;

pub use compile::{
    BindingTokens, PluginPlan, PluginStatus, RouteTable, compile_plugins, plugin_world,
};
pub use host::{
    Host, HostConfig, HostState, LogLine, OpenWindow, PackageView, PermissionView, QuickView,
    Setting,
};
pub use library::open_folder;
pub use menu::VIEWS;
pub use net::{HttpFn, HttpOverride, download, https_get};
pub use scan::{Finding, Severity};
pub use storage::{PluginStorage, StorageError};

/// The SDK source, before configuration.
pub const SDK_JS: &str = include_str!("sdk.js");
