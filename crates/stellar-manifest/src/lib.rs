//! # stellar-manifest
//!
//! The `stellar.toml` format shared by themes and plugins.
//!
//! ```toml
//! manifest = 1
//! id = "frost-glass"
//! kind = "theme"
//! name = "Frost Glass"
//! version = "1.0.0"
//! authors = ["Ada Lovelace"]
//! description = "Icy translucent library."
//! permissions = []
//!
//! [compat]
//! stellar = "^0.1"
//! steam-profiles = ["steam-react-2023"]
//!
//! [[inject]]
//! targets = ["main-window", "friends-list"]
//! css = ["styles/library.css"]
//! ```
//!
//! Parsing is strict (`deny_unknown_fields`) so typos surface immediately,
//! and every problem is reported in one pass with a precise message rather
//! than failing on the first.

mod permission;
mod target;

use std::fmt;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

pub use permission::{Permission, Risk};
pub use target::Target;

/// The current manifest schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// File name looked for in each package directory.
pub const FILE_NAME: &str = "stellar.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Theme,
    Plugin,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::Plugin => "plugin",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Manifest {
    /// Schema version (`1`).
    pub manifest: u32,
    /// Stable identifier: lowercase letters, digits and `-`, 2–48 chars.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub version: semver::Version,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// What the package's code touches. Themes normally declare none.
    #[serde(default)]
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub compat: Compat,
    #[serde(default)]
    pub inject: Vec<InjectBlock>,
    /// A full theme: it redesigns Steam's whole interface, so only one
    /// exclusive theme is on at a time, and switching works best with a
    /// Steam restart. Themes only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclusive: bool,
    /// Build on another installed theme (its id): that theme's CSS is
    /// injected first, then this one's, which wins ties. Lets full themes
    /// share one layout instead of copying it. Themes only, one level deep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Compat {
    /// Supported Stellar versions (semver requirement).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stellar: Option<semver::VersionReq>,
    /// Steam classification profiles this package was tested against.
    /// A mismatch is a warning, never a refusal.
    #[serde(default)]
    pub steam_profiles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct InjectBlock {
    pub targets: Vec<Target>,
    #[serde(default)]
    pub css: Vec<String>,
    #[serde(default)]
    pub js: Vec<String>,
}

/// Everything wrong with a manifest.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    #[error("{0}")]
    Syntax(String),
    #[error("invalid manifest:\n  - {}", .0.join("\n  - "))]
    Invalid(Vec<String>),
}

/// A non-fatal observation (shown by `stellar inspect` and the panel).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Warning(pub String);

impl Manifest {
    /// Parse and validate.
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let m: Manifest = toml::from_str(text).map_err(|e| ManifestError::Syntax(e.to_string()))?;
        m.validate()?;
        Ok(m)
    }

    /// Full id including kind, e.g. `theme:frost-glass`. Used everywhere
    /// outside the manifest so a theme and a plugin may share a short id.
    pub fn qualified_id(&self) -> String {
        format!("{}:{}", self.kind, self.id)
    }

    /// Permissions that need explicit user acknowledgement.
    pub fn sensitive_permissions(&self) -> Vec<Permission> {
        self.permissions
            .iter()
            .copied()
            .filter(|p| p.risk() == Risk::Sensitive)
            .collect()
    }

    /// All files referenced by `[[inject]]` blocks, in order.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.inject
            .iter()
            .flat_map(|b| b.css.iter().chain(b.js.iter()))
            .map(String::as_str)
    }

    /// Structural validation. Collects every problem.
    pub fn validate(&self) -> Result<(), ManifestError> {
        let mut e = Vec::new();
        if self.manifest != SCHEMA_VERSION {
            e.push(format!(
                "`manifest = {}` is not supported (this Stellar reads version {SCHEMA_VERSION})",
                self.manifest
            ));
        }
        if !valid_id(&self.id) {
            e.push(format!(
                "`id = \"{}\"` must be 2–48 chars of a-z, 0-9 and '-', starting with a letter",
                self.id
            ));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 64 {
            e.push("`name` must be 1–64 characters".into());
        }
        if self.inject.is_empty() {
            e.push("at least one [[inject]] block is required".into());
        }
        for (i, b) in self.inject.iter().enumerate() {
            let n = i + 1;
            if b.targets.is_empty() {
                e.push(format!("[[inject]] #{n}: `targets` is empty"));
            }
            if b.css.is_empty() && b.js.is_empty() {
                e.push(format!(
                    "[[inject]] #{n}: needs at least one `css` or `js` file"
                ));
            }
            if self.kind == Kind::Theme && !b.js.is_empty() {
                e.push(format!(
                    "[[inject]] #{n}: themes cannot ship JavaScript; make it a plugin"
                ));
            }
            for f in &b.css {
                check_path(f, "css", n, &mut e);
            }
            for f in &b.js {
                check_path(f, "js", n, &mut e);
            }
            if b.targets
                .iter()
                .any(|t| matches!(t, Target::Kind(k) if k == "overlay"))
            {
                e.push(format!(
                    "[[inject]] #{n}: the in-game overlay can never be targeted"
                ));
            }
        }
        let mut seen = Vec::new();
        for p in &self.permissions {
            if seen.contains(p) {
                e.push(format!("permission `{p}` is listed twice"));
            }
            seen.push(*p);
        }
        if e.is_empty() {
            Ok(())
        } else {
            Err(ManifestError::Invalid(e))
        }
    }

    /// Non-fatal compatibility notes.
    /// Whether any block targets Steam's web pages (store, community): the
    /// `web` kind, or a `url:` naming a Valve site or a web address.
    pub fn reaches_web(&self) -> bool {
        self.inject
            .iter()
            .flat_map(|b| &b.targets)
            .any(|t| match t {
                Target::Kind(k) => k == "web",
                Target::UrlContains(u) => {
                    let u = u.to_ascii_lowercase();
                    [
                        "steamcommunity.com",
                        "steampowered.com",
                        "http://",
                        "https://",
                    ]
                    .iter()
                    .any(|w| u.contains(w))
                }
                _ => false,
            })
    }

    pub fn warnings(&self, stellar_version: &semver::Version, steam_profile: &str) -> Vec<Warning> {
        let mut w = Vec::new();
        if let Some(req) = &self.compat.stellar
            && !req.matches(stellar_version)
        {
            w.push(Warning(format!(
                "built for Stellar {req}; this is {stellar_version} — it may not work as intended"
            )));
        }
        if !self.compat.steam_profiles.is_empty()
            && !self
                .compat
                .steam_profiles
                .iter()
                .any(|p| p == steam_profile)
        {
            w.push(Warning(format!(
                "tested on Steam UI profile(s) {}; current is {steam_profile} — selectors may be stale",
                self.compat.steam_profiles.join(", ")
            )));
        }
        if self.extends.is_some() && self.kind != Kind::Theme {
            w.push(Warning(
                "`extends` applies to themes only; it has no effect on a plugin".into(),
            ));
        }
        if self.extends.as_deref() == Some(self.id.as_str()) {
            w.push(Warning("a theme can't extend itself".into()));
        }
        if self.exclusive && self.kind != Kind::Theme {
            w.push(Warning(
                "`exclusive` applies to themes only; it has no effect on a plugin".into(),
            ));
        }
        if self.kind == Kind::Theme && !self.permissions.is_empty() {
            w.push(Warning(
                "themes run no code; declared permissions have no effect".into(),
            ));
        }
        // Plugins run code there; a theme's CSS can't read the page, so the
        // loader warns about a theme only if its CSS fetches from the web.
        if self.kind == Kind::Plugin && self.reaches_web() {
            w.push(Warning(
                "targets remote web pages (store/community); these carry your Steam login session"
                    .into(),
            ));
        }
        w
    }
}

fn valid_id(id: &str) -> bool {
    let len = id.len();
    (2..=48).contains(&len)
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.ends_with('-')
}

fn check_path(f: &str, ext: &str, block: usize, e: &mut Vec<String>) {
    let p = Path::new(f);
    let escapes = p.is_absolute()
        || f.starts_with('/')
        || f.starts_with('\\')
        || f.contains(':')
        || p.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        });
    if escapes {
        e.push(format!(
            "[[inject]] #{block}: `{f}` must be a relative path inside the package"
        ));
    }
    if p.extension().and_then(|x| x.to_str()) != Some(ext) {
        e.push(format!(
            "[[inject]] #{block}: `{f}` listed under `{ext}` must end in .{ext}"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEME: &str = r#"
manifest = 1
id = "frost-glass"
kind = "theme"
name = "Frost Glass"
version = "1.2.0"
authors = ["Ada"]

[compat]
stellar = "^0.1"
steam-profiles = ["steam-react-2023"]

[[inject]]
targets = ["main-window", "title:Friends List", "url:/routes/library"]
css = ["styles/library.css"]
"#;

    #[test]
    fn parses_a_theme() {
        let m = Manifest::parse(THEME).unwrap();
        assert_eq!(m.qualified_id(), "theme:frost-glass");
        assert_eq!(m.version, semver::Version::new(1, 2, 0));
        assert_eq!(
            m.inject[0].targets,
            vec![
                Target::Kind("main-window".into()),
                Target::Title("Friends List".into()),
                Target::UrlContains("/routes/library".into())
            ]
        );
        assert!(
            m.warnings(&semver::Version::new(0, 1, 0), "steam-react-2023")
                .is_empty()
        );
    }

    #[test]
    fn compat_mismatch_warns_not_fails() {
        let m = Manifest::parse(THEME).unwrap();
        let w = m.warnings(&semver::Version::new(2, 0, 0), "steam-2030");
        assert_eq!(w.len(), 2, "{w:?}");
    }

    #[test]
    fn typos_are_rejected() {
        let bad = THEME.replace("authors", "author");
        assert!(matches!(
            Manifest::parse(&bad),
            Err(ManifestError::Syntax(_))
        ));
    }

    #[test]
    fn collects_all_validation_errors() {
        let bad = r#"
manifest = 2
id = "Bad_ID"
kind = "theme"
name = ""
version = "0.1.0"
permissions = ["dom-read", "dom-read"]

[[inject]]
targets = []
css = ["../escape.css", "/abs.css", "C:/win.css", "wrong.js"]
js = ["x.js"]
"#;
        let Err(ManifestError::Invalid(errs)) = Manifest::parse(bad) else {
            panic!()
        };
        let all = errs.join("\n");
        for needle in [
            "manifest = 2",
            "Bad_ID",
            "`name`",
            "`targets` is empty",
            "../escape.css",
            "/abs.css",
            "C:/win.css",
            "must end in .css",
            "cannot ship JavaScript",
            "listed twice",
        ] {
            assert!(all.contains(needle), "missing `{needle}` in:\n{all}");
        }
    }

    #[test]
    fn overlay_target_is_refused() {
        let bad = THEME.replace("\"main-window\",", "\"overlay\",");
        assert!(
            Manifest::parse(&bad)
                .unwrap_err()
                .to_string()
                .contains("overlay")
        );
    }

    #[test]
    fn unknown_target_kind_is_rejected() {
        let bad = THEME.replace("\"main-window\",", "\"main-windw\",");
        let err = Manifest::parse(&bad).unwrap_err().to_string();
        assert!(err.contains("main-windw"), "{err}");
    }

    #[test]
    fn plugin_permissions_and_risk() {
        let m = Manifest::parse(
            r#"
manifest = 1
id = "clock"
kind = "plugin"
name = "Clock"
version = "0.1.0"
permissions = ["dom-write", "storage", "cookies"]
[[inject]]
targets = ["main-window"]
js = ["main.js"]
"#,
        )
        .unwrap();
        assert_eq!(m.sensitive_permissions(), vec![Permission::Cookies]);
        assert_eq!(m.files().collect::<Vec<_>>(), vec!["main.js"]);
    }

    #[test]
    fn round_trips_to_json_for_the_panel() {
        let m = Manifest::parse(THEME).unwrap();
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v["inject"][0]["targets"][1], "title:Friends List");
        assert_eq!(v["version"], "1.2.0");
    }

    #[test]
    fn url_targets_on_steam_websites_warn_like_web() {
        let m = |target: &str| {
            Manifest::parse(&format!(
                "manifest = 1\nid = \"pp\"\nkind = \"plugin\"\nname = \"P\"\nversion = \"0.1.0\"\n\
                 [[inject]]\ntargets = [\"{target}\"]\njs = [\"a.js\"]\n"
            ))
            .unwrap()
        };
        let v = semver::Version::new(0, 4, 0);
        let warns = |t: &str| {
            m(t).warnings(&v, "steam-react-2023")
                .iter()
                .any(|w| w.0.contains("login session"))
        };
        assert!(warns("url:steamcommunity.com/profiles/"));
        assert!(m("web").reaches_web());
        assert!(warns("url:https://store.steampowered.com/app/"));
        assert!(warns("web"));
        assert!(!warns("url:/routes/library"));
        assert!(!warns("main-window"));
    }
}
