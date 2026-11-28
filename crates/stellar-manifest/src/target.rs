//! `targets = [...]` entries.

use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Page kinds a manifest may name. Mirrors `stellar_core::PageKind` (kept as
/// strings here so the manifest crate has no dependency on the core).
pub const KINDS: &[&str] = &[
    "shared-context",
    "main-window",
    "friends-list",
    "big-picture",
    "menu",
    "notifications",
    "web",
    "other",
    "overlay", // parsed so validation can explain why it is refused
];

/// Where an `[[inject]]` block applies.
///
/// * `"main-window"` — a page kind
/// * `"title:Friends List"` — exact window title (escape hatch; titles may be localised)
/// * `"url:/routes/library"` — URL substring
/// * `"*"` — every injectable Steam page (never web pages or the overlay)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    Kind(String),
    Title(String),
    UrlContains(String),
    Any,
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kind(k) => f.write_str(k),
            Self::Title(t) => write!(f, "title:{t}"),
            Self::UrlContains(u) => write!(f, "url:{u}"),
            Self::Any => f.write_str("*"),
        }
    }
}

impl std::str::FromStr for Target {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == "*" {
            return Ok(Self::Any);
        }
        if let Some(t) = s.strip_prefix("title:") {
            return if t.is_empty() {
                Err("`title:` needs a value".into())
            } else {
                Ok(Self::Title(t.into()))
            };
        }
        if let Some(u) = s.strip_prefix("url:") {
            return if u.is_empty() {
                Err("`url:` needs a value".into())
            } else {
                Ok(Self::UrlContains(u.into()))
            };
        }
        if KINDS.contains(&s) {
            return Ok(Self::Kind(s.into()));
        }
        Err(format!(
            "unknown target `{s}`; expected one of {}, `title:<window title>`, `url:<substring>` or `*`",
            KINDS[..KINDS.len() - 1].join(", ")
        ))
    }
}

impl Serialize for Target {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Target {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(D::Error::custom)
    }
}
