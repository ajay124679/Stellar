use std::path::{Path, PathBuf};

/// Stellar's on-disk layout. Everything lives under one home directory so
/// users can find, back up or delete it in one place.
///
/// ```text
/// <home>/config.toml   enabled packages, grants
/// <home>/themes/       one directory per theme
/// <home>/plugins/      one directory per plugin
/// <home>/quick.css     the user's own CSS (and quick-web.css), over any theme
/// <home>/state/        runtime state (status snapshot, plugin storage) — not watched
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub home: PathBuf,
}

impl Paths {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    /// `$STELLAR_HOME`, else the platform config directory.
    pub fn from_env() -> Self {
        if let Some(h) = std::env::var_os("STELLAR_HOME").filter(|h| !h.is_empty()) {
            return Self::new(h);
        }
        let base = if cfg!(target_os = "windows") {
            std::env::var_os("APPDATA").map(PathBuf::from)
        } else if cfg!(target_os = "macos") {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        };
        let dir = if cfg!(any(target_os = "windows", target_os = "macos")) {
            "Stellar"
        } else {
            "stellar"
        };
        Self::new(base.unwrap_or_else(|| PathBuf::from(".")).join(dir))
    }

    pub fn config_file(&self) -> PathBuf {
        self.home.join("config.toml")
    }
    pub fn themes(&self) -> PathBuf {
        self.home.join("themes")
    }
    pub fn plugins(&self) -> PathBuf {
        self.home.join("plugins")
    }
    pub fn state(&self) -> PathBuf {
        self.home.join("state")
    }

    /// Create the directory skeleton if missing.
    pub fn ensure(&self) -> std::io::Result<()> {
        for d in [self.themes(), self.plugins(), self.state()] {
            std::fs::create_dir_all(d)?;
        }
        Ok(())
    }

    pub fn is_state_path(&self, p: &Path) -> bool {
        p.starts_with(self.state())
    }
}
