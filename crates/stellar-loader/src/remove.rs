//! Removing a theme or plugin. Nothing is deleted: the folder moves to
//! `backups/<themes|plugins>/<folder>-removed-<time>/`, where it can be put
//! back by moving it again, and `config.toml` forgets it (enabled, grants,
//! options), so a later install of the same id starts fresh.

use std::path::{Path, PathBuf};

use stellar_manifest::Kind;

use crate::{Config, Package, Paths};

/// Where a removed package went.
#[derive(Debug, Clone)]
pub struct Removed {
    pub id: String,
    pub name: String,
    pub kept: PathBuf,
}

/// Move `pkg` out of the library into `backups/`, and drop it from `cfg`
/// (the caller saves `cfg`). Refuses anything that isn't a folder directly
/// inside Stellar's own `themes/` or `plugins/`.
pub fn remove(paths: &Paths, cfg: &mut Config, pkg: &Package) -> Result<Removed, String> {
    let (home, sub) = match pkg.manifest.kind {
        Kind::Theme => (paths.themes(), "themes"),
        Kind::Plugin => (paths.plugins(), "plugins"),
    };
    let dir = pkg
        .dir
        .canonicalize()
        .map_err(|e| format!("{} isn't there any more: {e}", pkg.dir.display()))?;
    let parent = home.canonicalize().map_err(|e| e.to_string())?;
    // The package, or (unzipped one level down, `themes/Foo/Foo-main/`) the
    // folder that holds it: whichever sits directly in `themes/`.
    let dir = match dir.parent() {
        Some(p) if p == parent => dir.clone(),
        Some(p) if p.parent() == Some(parent.as_path()) => p.to_path_buf(),
        _ => {
            return Err(format!(
                "{} isn't in Stellar's {sub} folder, so Stellar won't move it",
                dir.display()
            ));
        }
    };
    let folder = dir
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backups = paths.home.join("backups").join(sub);
    std::fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
    let kept = free_name(&backups, &format!("{folder}-removed-{stamp}"));
    std::fs::rename(&dir, &kept).map_err(|e| {
        format!(
            "could not move {} to {}: {e}",
            dir.display(),
            kept.display()
        )
    })?;

    let qid = pkg.qualified_id();
    cfg.set_enabled(&qid, false);
    cfg.grants.remove(&qid);
    cfg.theme_options.remove(&qid);
    Ok(Removed {
        id: qid,
        name: pkg.manifest.name.clone(),
        kept,
    })
}

/// `dir/name`, or `dir/name-2`, `-3`… if that's taken.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{name}-{n}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;
    use stellar_manifest::Permission;

    #[test]
    fn moves_the_folder_to_backups_and_forgets_it() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path());
        paths.ensure().unwrap();
        let dir = paths.plugins().join("clock");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("stellar.toml"),
            "manifest = 1\nid = \"clock\"\nkind = \"plugin\"\nname = \"Clock\"\nversion = \"1.0.0\"\npermissions = [\"dom-write\", \"cookies\"]\n[[inject]]\ntargets = [\"main-window\"]\njs = [\"a.js\"]\n",
        )
        .unwrap();
        std::fs::write(dir.join("a.js"), "1").unwrap();
        let mut cfg = Config::default();
        cfg.set_enabled("plugin:clock", true);
        cfg.grant("plugin:clock", Permission::Cookies);

        let lib = Library::scan(&paths, "default");
        let pkg = lib.resolve("clock").unwrap();
        let r = remove(&paths, &mut cfg, pkg).unwrap();
        assert!(!dir.exists());
        assert!(r.kept.join("a.js").is_file());
        assert!(r.kept.starts_with(home.path().join("backups/plugins")));
        assert!(!cfg.is_enabled("plugin:clock") && cfg.granted("plugin:clock").is_empty());
        assert!(
            Library::scan(&paths, "default")
                .get("plugin:clock")
                .is_none()
        );
    }

    #[test]
    fn a_theme_one_folder_down_goes_with_its_folder() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path());
        paths.ensure().unwrap();
        let inner = paths.themes().join("Foo").join("Foo-main");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(
            inner.join("skin.json"),
            r#"{"name": "Foo", "Patches": [{"MatchRegexString": ".*", "TargetCss": "a.css"}]}"#,
        )
        .unwrap();
        std::fs::write(inner.join("a.css"), "html{}").unwrap();
        let lib = Library::scan(&paths, "default");
        let r = remove(&paths, &mut Config::default(), lib.resolve("foo").unwrap()).unwrap();
        assert!(!paths.themes().join("Foo").exists());
        assert!(r.kept.join("Foo-main/a.css").is_file());
    }

    #[test]
    fn refuses_a_package_outside_stellars_folders() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path());
        paths.ensure().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let mut lib_pkg = {
            let dir = paths.themes().join("t");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("skin.json"),
                r#"{"name": "Tee", "Patches": [{"MatchRegexString": ".*", "TargetCss": "a.css"}]}"#,
            )
            .unwrap();
            std::fs::write(dir.join("a.css"), "html{}").unwrap();
            let lib = Library::scan(&paths, "default");
            lib.resolve("tee").unwrap().clone()
        };
        lib_pkg.dir = elsewhere.path().to_path_buf();
        let err = remove(&paths, &mut Config::default(), &lib_pkg).unwrap_err();
        assert!(err.contains("won't move it"), "{err}");
        assert!(elsewhere.path().exists());
    }
}
