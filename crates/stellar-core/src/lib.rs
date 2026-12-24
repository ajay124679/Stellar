//! # stellar-core
//!
//! The connection core: it finds Steam's CEF debugger, keeps a CDP
//! connection alive across Steam restarts, follows Steam's windows as they
//! open, close and navigate, and **reconciles** every page against a
//! declarative desired state of [`InjectionSet`]s.
//!
//! The layering is strict:
//!
//! * `stellar-discovery` — OS process scanning (no network)
//! * `stellar-cdp` — protocol transport (no Steam knowledge)
//! * **`stellar-core`** — policy: identity checks, page classification,
//!   lifecycle, injection bookkeeping
//! * loaders / plugin runtime / CLI / GUI — produce injection sets and read
//!   [`Status`]; they never touch CDP sessions directly.

pub mod assets;
mod backoff;
pub mod classify;
mod error;
pub mod inject;
pub mod locate;
mod page;
mod status;
mod supervisor;

pub use assets::{Asset, AssetSource, Assets};
pub use backoff::Backoff;
pub use classify::{PageKind, Pattern, Rule, SteamProfile};
pub use error::CoreError;
pub use inject::{Injection, InjectionSet, LAST_STYLES, Realm, TargetMatcher, World};
pub use locate::{
    Endpoint, IdentityPolicy, LocateError, LocatorConfig, PageInfo, Source, TargetRow, list_pages,
    list_targets, locate,
};
pub use status::{PageEvent, PageStatus, Phase, Status};
pub use supervisor::{Supervisor, SupervisorConfig, SupervisorHandle};

/// Re-exported so downstream crates need not depend on the transport crates directly.
pub use stellar_cdp as cdp;
pub use stellar_discovery as discovery;
