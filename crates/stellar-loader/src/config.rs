//! `config.toml`: which packages are enabled and which sensitive
//! permissions the user has explicitly granted.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use stellar_manifest::Permission;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Config {
    /// Qualified ids (`theme:frost-glass`, `plugin:clock`), in load order.
    /// Later themes win cascade ties.
    #[serde(default)]
    pub enabled: Vec<String>,
    /// Sensitive permissions the user explicitly approved, per package.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub grants: BTreeMap<String, Vec<Permission>>,
    /// Inject `design/tokens.css` (`--stellar-*` variables) for themes.
    #[serde(default = "yes")]
    pub design_tokens: bool,
    /// Check GitHub for a newer Stellar when the panel starts (at most every
    /// six hours). Nothing is sent but the request itself.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub check_updates: bool,
    /// Put the user's Quick CSS (`quick.css`, `quick-web.css`) into Steam.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub quick_css: bool,
    /// Show Stellar's button and panel in Steam's title bar.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub steam_button: bool,
    /// Millennium themes' options, as chosen in the settings panel:
    /// `theme:<id>` → option → value. Unset options use the theme's default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub theme_options: BTreeMap<String, BTreeMap<String, String>>,
}

fn is_true(b: &bool) -> bool {
    *b
}

impl Default for Config {
    /// Programmatic default: nothing enabled, no design tokens. Settings
    /// that are on by default stay on, so saving a config built from this
    /// never turns them off.
    fn default() -> Self {
        Self {
            enabled: Vec::new(),
            grants: BTreeMap::new(),
            design_tokens: false,
            check_updates: true,
            quick_css: true,
            steam_button: true,
            theme_options: BTreeMap::new(),
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("could not read {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("{path} is not valid: {message}")]
    Parse { path: String, message: String },
    #[error("could not write {path}: {source}")]
    Write {
        path: String,
        source: std::io::Error,
    },
}

impl Config {
    /// Load, treating a missing file as the default config.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|e| ConfigError::Parse {
                path: path.display().to_string(),
                message: e.to_string(),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self {
                design_tokens: true,
                ..Self::default()
            }),
            Err(source) => Err(ConfigError::Read {
                path: path.display().to_string(),
                source,
            }),
        }
    }

    /// Write atomically (temp file + rename) so a crash never leaves a
    /// half-written config, and the watcher sees one complete change.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let w = |source| ConfigError::Write {
            path: path.display().to_string(),
            source,
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(w)?;
        }
        let text = toml::to_string_pretty(self).unwrap_or_default();
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(
            &tmp,
            format!("# Managed by `stellar`; safe to edit by hand.\n{text}"),
        )
        .map_err(w)?;
        std::fs::rename(&tmp, path).map_err(w)
    }

    pub fn is_enabled(&self, qualified_id: &str) -> bool {
        self.enabled.iter().any(|e| e == qualified_id)
    }

    /// Returns true if something changed.
    pub fn set_enabled(&mut self, qualified_id: &str, on: bool) -> bool {
        let present = self.is_enabled(qualified_id);
        match (on, present) {
            (true, false) => self.enabled.push(qualified_id.to_owned()),
            (false, true) => self.enabled.retain(|e| e != qualified_id),
            _ => return false,
        }
        true
    }

    pub fn granted(&self, qualified_id: &str) -> &[Permission] {
        self.grants
            .get(qualified_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn grant(&mut self, qualified_id: &str, p: Permission) {
        let g = self.grants.entry(qualified_id.to_owned()).or_default();
        if !g.contains(&p) {
            g.push(p);
            g.sort();
        }
    }

    pub fn revoke(&mut self, qualified_id: &str, p: Permission) {
        if let Some(g) = self.grants.get_mut(qualified_id) {
            g.retain(|x| *x != p);
            if g.is_empty() {
                self.grants.remove(qualified_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_default_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut c = Config::load(&path).unwrap();
        assert!(c.enabled.is_empty() && c.design_tokens);
        assert!(c.set_enabled("theme:a", true));
        assert!(!c.set_enabled("theme:a", true));
        c.grant("plugin:x", Permission::Cookies);
        c.save(&path).unwrap();
        let back = Config::load(&path).unwrap();
        assert_eq!(back, c);
        assert_eq!(back.granted("plugin:x"), &[Permission::Cookies]);
        c.revoke("plugin:x", Permission::Cookies);
        assert!(c.grants.is_empty());
    }

    #[test]
    fn bad_config_is_a_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "enabled = 3").unwrap();
        assert!(matches!(
            Config::load(&path),
            Err(ConfigError::Parse { .. })
        ));
    }
}
