//! # stellar-cdp
//!
//! A deliberately small Chrome DevTools Protocol client, written for one job:
//! talking to the Steam client's embedded Chromium (CEF) over its local
//! remote-debugging endpoint.
//!
//! Design (see `docs/adr/0001-cdp-client.md` for the full rationale):
//!
//! * **One WebSocket, many sessions.** We connect to the *browser* endpoint
//!   and attach to pages with `Target.attachToTarget { flatten: true }`. Every
//!   page is then a [`Session`] multiplexed over the same socket, and target
//!   lifecycle events (`Target.targetCreated`, `…Destroyed`, `…InfoChanged`)
//!   arrive on that socket for free — no polling of `/json/list`.
//! * **Typed where it matters, raw where it doesn't.** Commands implement
//!   [`Command`] with a typed response; [`Connection::call_raw`] is the escape
//!   hatch for anything not modelled yet. Unknown events are never an error.
//! * **No policy.** This crate does not know about Steam, plugins or themes.
//!   It just moves CDP messages reliably and reports failures precisely.

pub mod commands;
mod connection;
mod error;
pub mod events;
pub mod http;
mod types;

pub use commands::Command;
pub use connection::{Connection, ConnectionOptions, EventStream, Recv, Session};
pub use error::{CdpError, HttpError};
pub use events::{Event, RawEvent};
pub use types::{SessionId, TargetId, TargetInfo, VersionInfo};
