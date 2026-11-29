//! Typed CDP commands.
//!
//! Only the methods Stellar actually uses are modelled. Each is a plain
//! params struct implementing [`Command`]; adding one is a few lines and
//! needs no code generation.

use serde::Serialize;
use serde::de::DeserializeOwned;

pub mod browser;
pub mod fetch;
pub mod page;
pub mod runtime;
pub mod target;

/// A CDP method with typed parameters and response.
pub trait Command: Serialize {
    /// Fully-qualified method name, e.g. `"Runtime.evaluate"`.
    const METHOD: &'static str;
    type Response: DeserializeOwned;
}

/// Response for commands that return `{}`.
#[derive(Debug, Clone, Copy, Default, serde::Deserialize)]
pub struct Empty {}

macro_rules! command {
    ($ty:ty, $method:literal, $resp:ty) => {
        impl $crate::commands::Command for $ty {
            const METHOD: &'static str = $method;
            type Response = $resp;
        }
    };
}
pub(crate) use command;
