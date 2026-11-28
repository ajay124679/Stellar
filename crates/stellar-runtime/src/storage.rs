//! Host-backed per-plugin storage (`stellar.storage`).
//!
//! One JSON file per plugin under `<home>/state/storage/`, written
//! atomically. Small by design: settings and state, not data sets.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Per-plugin byte budget (serialized JSON).
pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_KEY: usize = 256;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StorageError {
    #[error("key must be 1–{MAX_KEY} bytes")]
    BadKey,
    #[error("storage for this plugin would exceed {MAX_BYTES} bytes")]
    Full,
    #[error("could not persist storage: {0}")]
    Io(String),
}

#[derive(Debug)]
pub struct PluginStorage {
    dir: PathBuf,
    cache: HashMap<String, BTreeMap<String, Value>>,
}

impl PluginStorage {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            cache: HashMap::new(),
        }
    }

    fn file(&self, plugin: &str) -> PathBuf {
        // Plugin ids are validated `[a-z0-9-]`, so this is a plain file name.
        self.dir.join(format!("{plugin}.json"))
    }

    fn map(&mut self, plugin: &str) -> &mut BTreeMap<String, Value> {
        if !self.cache.contains_key(plugin) {
            let loaded = std::fs::read_to_string(self.file(plugin))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
            self.cache.insert(plugin.to_owned(), loaded);
        }
        self.cache.entry(plugin.to_owned()).or_default()
    }

    pub fn get(&mut self, plugin: &str, key: &str) -> Value {
        self.map(plugin).get(key).cloned().unwrap_or(Value::Null)
    }

    pub fn keys(&mut self, plugin: &str) -> Vec<String> {
        self.map(plugin).keys().cloned().collect()
    }

    pub fn set(&mut self, plugin: &str, key: &str, value: Value) -> Result<(), StorageError> {
        if key.is_empty() || key.len() > MAX_KEY {
            return Err(StorageError::BadKey);
        }
        let mut next = self.map(plugin).clone();
        next.insert(key.to_owned(), value);
        self.commit(plugin, next)
    }

    pub fn remove(&mut self, plugin: &str, key: &str) -> Result<(), StorageError> {
        let mut next = self.map(plugin).clone();
        if next.remove(key).is_none() {
            return Ok(());
        }
        self.commit(plugin, next)
    }

    fn commit(&mut self, plugin: &str, next: BTreeMap<String, Value>) -> Result<(), StorageError> {
        let text = serde_json::to_string(&next).map_err(|e| StorageError::Io(e.to_string()))?;
        if text.len() > MAX_BYTES {
            return Err(StorageError::Full);
        }
        write_atomic(&self.file(plugin), &text).map_err(|e| StorageError::Io(e.to_string()))?;
        self.cache.insert(plugin.to_owned(), next);
        Ok(())
    }
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn persists_per_plugin_with_limits() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = PluginStorage::new(dir.path());
        s.set("clock", "format", json!("24h")).unwrap();
        s.set("other", "format", json!("12h")).unwrap();
        assert_eq!(
            PluginStorage::new(dir.path()).get("clock", "format"),
            json!("24h"),
            "persisted to disk"
        );
        assert_eq!(
            s.get("other", "format"),
            json!("12h"),
            "isolated per plugin"
        );
        assert_eq!(s.keys("clock"), vec!["format"]);
        s.remove("clock", "format").unwrap();
        assert_eq!(s.get("clock", "format"), Value::Null);
        assert_eq!(s.set("clock", "", json!(1)), Err(StorageError::BadKey));
        let big = "x".repeat(MAX_BYTES);
        assert_eq!(s.set("clock", "big", json!(big)), Err(StorageError::Full));
        assert_eq!(
            s.get("clock", "big"),
            Value::Null,
            "rejected writes leave state untouched"
        );
    }
}
