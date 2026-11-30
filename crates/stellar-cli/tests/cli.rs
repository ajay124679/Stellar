//! The real `stellar` binary against a temporary home directory.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::Command;

fn stellar(home: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_stellar"))
        .args(["--color", "never"])
        .args(args)
        .env("STELLAR_HOME", home)
        .env_remove("NO_COLOR")
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn examples() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// A small Stellar theme, `glacier`, to install and switch (the bundled
/// themes are Millennium ones now).
fn glacier() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("stellar.toml"),
        "manifest = 1\nid = \"glacier\"\nkind = \"theme\"\nname = \"Glacier\"\nversion = \"1.0.0\"\n[[inject]]\ntargets = [\"*\"]\ncss = [\"glacier.css\"]\n",
    )
    .unwrap();
    std::fs::write(d.path().join("glacier.css"), "html { --glacier: 1; }").unwrap();
    d
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
    }
}

#[test]
fn package_management_round_trip() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let theme = glacier();
    copy_dir(theme.path(), &h.join("themes/glacier"));
    copy_dir(
        &examples().join("plugins/session-clock"),
        &h.join("plugins/session-clock"),
    );

    let (ok, out, err) = stellar(h, &["list", "--json"]);
    assert!(ok, "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let ids: Vec<&str> = v["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["theme:glacier", "plugin:session-clock"]);
    assert!(v["errors"].as_array().unwrap().is_empty());

    assert!(stellar(h, &["enable", "glacier"]).0);
    assert!(stellar(h, &["enable", "plugin:session-clock"]).0);
    let cfg = std::fs::read_to_string(h.join("config.toml")).unwrap();
    assert!(
        cfg.contains("theme:glacier") && cfg.contains("plugin:session-clock"),
        "{cfg}"
    );

    let (ok, out, _) = stellar(h, &["inspect", "session-clock", "--json"]);
    assert!(ok);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["state"], "active");
    assert!(
        v["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["api"] == "stellar.storage")
    );

    assert!(stellar(h, &["disable", "glacier"]).0);
    let (_, out, _) = stellar(h, &["list", "--json"]);
    assert!(out.contains("\"disabled\""));

    let (ok, _, err) = stellar(h, &["enable", "does-not-exist"]);
    assert!(!ok && err.contains("no installed theme or plugin"), "{err}");

    // Several at once; one bad id fails the command but the rest still apply.
    let (ok, _, err) = stellar(h, &["disable", "glacier", "nope", "session-clock"]);
    assert!(!ok && err.contains("1 of 3"), "{err}");
    let cfg = std::fs::read_to_string(h.join("config.toml")).unwrap();
    assert!(
        !cfg.contains("theme:glacier") && !cfg.contains("plugin:session-clock"),
        "{cfg}"
    );
    assert!(stellar(h, &["enable", "glacier", "session-clock"]).0);
}

#[test]
fn new_package_scaffolds_valid_manifests() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    assert!(stellar(h, &["new", "theme", "aurora"]).0);
    assert!(stellar(h, &["new", "plugin", "hello"]).0);
    let (ok, _, err) = stellar(h, &["new", "plugin", "hello"]);
    assert!(!ok && err.contains("already exists"));
    let (ok, _, err) = stellar(h, &["new", "theme", "Bad_Name"]);
    assert!(!ok && err.contains("must be 2–48 chars"), "{err}");
    let (_, out, _) = stellar(h, &["list", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["packages"].as_array().unwrap().len(), 2, "{out}");
}

#[test]
fn sensitive_grant_requires_confirmation() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let dir = h.join("plugins/spy");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("stellar.toml"), "manifest = 1\nid = \"spy\"\nkind = \"plugin\"\nname = \"Spy\"\nversion = \"0.1.0\"\npermissions = [\"cookies\"]\n[[inject]]\ntargets = [\"main-window\"]\njs = [\"a.js\"]\n").unwrap();
    std::fs::write(dir.join("a.js"), "void document.cookie;").unwrap();

    let (ok, _, err) = stellar(h, &["enable", "spy"]);
    assert!(ok);
    assert!(err.contains("stays blocked"), "{err}");
    let (_, out, _) = stellar(h, &["list", "--json"]);
    assert!(out.contains("\"blocked\""));

    // Non-interactive without --yes is refused.
    let (ok, _, err) = stellar(h, &["grant", "spy", "cookies"]);
    assert!(!ok && err.contains("--yes"), "{err}");
    // Undeclared permissions cannot be granted.
    let (ok, _, err) = stellar(h, &["grant", "spy", "main-world", "--yes"]);
    assert!(!ok && err.contains("does not declare"), "{err}");

    assert!(stellar(h, &["grant", "spy", "cookies", "--yes"]).0);
    let (_, out, _) = stellar(h, &["list", "--json"]);
    assert!(out.contains("\"active\""), "{out}");
    assert!(stellar(h, &["revoke", "spy", "cookies"]).0);
    let (_, out, _) = stellar(h, &["list", "--json"]);
    assert!(out.contains("\"blocked\""));
}

#[test]
fn status_without_steam_explains_what_to_do() {
    let home = tempfile::tempdir().unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (ok, out, _) = stellar(
        home.path(),
        &["--endpoint", &format!("127.0.0.1:{port}"), "status"],
    );
    assert!(ok);
    assert!(
        out.contains("not running") && out.contains("stellar doctor"),
        "{out}"
    );
}

#[test]
fn add_installs_validated_packages() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let theme = glacier();
    let glacier = theme.path();
    let (ok, out, err) = stellar(h, &["add", glacier.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert!(out.contains("theme:glacier"));
    assert!(h.join("themes/glacier/glacier.css").is_file());
    let (ok, _, err) = stellar(h, &["add", glacier.to_str().unwrap()]);
    assert!(!ok && err.contains("--force"), "{err}");
    assert!(stellar(h, &["add", glacier.to_str().unwrap(), "--force"]).0);

    let bad = tempfile::tempdir().unwrap();
    std::fs::write(bad.path().join("stellar.toml"), "manifest = 1\nid = \"x1\"\nkind = \"theme\"\nname = \"x\"\nversion = \"1.0.0\"\n[[inject]]\ntargets = [\"*\"]\ncss = [\"gone.css\"]\n").unwrap();
    let (ok, _, err) = stellar(h, &["add", bad.path().to_str().unwrap()]);
    assert!(!ok && err.contains("gone.css"), "{err}");

    // A package cloned from GitHub: everything but the .git history is copied.
    let cloned = tempfile::tempdir().unwrap();
    let c = cloned.path();
    std::fs::write(c.join("stellar.toml"), "manifest = 1\nid = \"cloned\"\nkind = \"theme\"\nname = \"Cloned\"\nversion = \"1.0.0\"\n[[inject]]\ntargets = [\"*\"]\ncss = [\"theme.css\"]\n").unwrap();
    std::fs::write(c.join("theme.css"), "body{}").unwrap();
    std::fs::write(c.join("README.md"), "# Cloned").unwrap();
    std::fs::create_dir_all(c.join(".git/objects")).unwrap();
    std::fs::write(c.join(".git/HEAD"), "ref: refs/heads/main").unwrap();
    let (ok, _, err) = stellar(h, &["add", c.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert!(h.join("themes/cloned/theme.css").is_file());
    assert!(h.join("themes/cloned/README.md").is_file());
    assert!(!h.join("themes/cloned/.git").exists());
}
