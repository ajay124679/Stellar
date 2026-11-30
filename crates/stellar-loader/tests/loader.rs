#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::time::Duration;

use stellar_core::{Injection, PageKind, TargetMatcher};
use stellar_loader::{Config, Library, Paths, TOKENS_SET_ID, compile_themes};

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn theme(paths: &Paths, id: &str, targets: &str, css: &str) {
    let dir = paths.themes().join(id);
    write(
        &dir.join("stellar.toml"),
        &format!(
            "manifest = 1\nid = \"{id}\"\nkind = \"theme\"\nname = \"{id}\"\nversion = \"1.0.0\"\n\n[[inject]]\ntargets = {targets}\ncss = [\"main.css\"]\n"
        ),
    );
    write(&dir.join("main.css"), css);
}

fn home() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    paths.ensure().unwrap();
    (dir, paths)
}

#[test]
fn scans_valid_and_reports_broken_packages_without_failing() {
    let (_d, paths) = home();
    theme(&paths, "frost", r#"["main-window"]"#, "body{}");
    write(
        &paths.themes().join("broken/stellar.toml"),
        "manifest = 1\nid = \"broken\"",
    );
    write(&paths.themes().join("not-a-package/readme.md"), "hi");
    theme(&paths, "missing-file", r#"["*"]"#, "x");
    std::fs::remove_file(paths.themes().join("missing-file/main.css")).unwrap();
    // A plugin manifest in themes/ is rejected with a helpful message.
    write(
        &paths.themes().join("wrong-kind/stellar.toml"),
        "manifest = 1\nid = \"wrong-kind\"\nkind = \"plugin\"\nname = \"w\"\nversion = \"1.0.0\"\n[[inject]]\ntargets = [\"*\"]\njs = [\"a.js\"]\n",
    );

    let lib = Library::scan(&paths, "steam-react-2023");
    assert_eq!(
        lib.packages
            .iter()
            .map(|p| p.qualified_id())
            .collect::<Vec<_>>(),
        vec!["theme:frost"]
    );
    let errs: Vec<String> = lib.errors.iter().map(|e| e.message.clone()).collect();
    assert_eq!(errs.len(), 3, "{errs:#?}");
    assert!(errs.iter().any(|e| e.contains("main.css")));
    assert!(errs.iter().any(|e| e.contains("lives in themes/")));
    assert_eq!(lib.resolve("frost").unwrap().qualified_id(), "theme:frost");
    assert!(lib.resolve("nope").is_err());
}

#[test]
fn finds_a_package_one_folder_down_after_extract_all() {
    // Windows "Extract All" on frost-main.zip gives frost-main/frost-main/.
    let (_d, paths) = home();
    let nested = paths.themes().join("frost-main").join("frost-main");
    write(
        &nested.join("stellar.toml"),
        "manifest = 1\nid = \"frost\"\nkind = \"theme\"\nname = \"Frost\"\nversion = \"1.0.0\"\n[[inject]]\ntargets = [\"*\"]\ncss = [\"main.css\"]\n",
    );
    write(&nested.join("main.css"), "body{}");
    // Zip metadata next to it doesn't count as a second folder.
    write(&paths.themes().join("frost-main/__MACOSX/x"), "");
    // Two candidate folders is ambiguous: neither is picked.
    write(&paths.themes().join("pair/a/stellar.toml"), "manifest = 1");
    write(&paths.themes().join("pair/b/stellar.toml"), "manifest = 1");
    // Deeper than one level is never searched.
    write(
        &paths.themes().join("deep/x/y/stellar.toml"),
        "manifest = 1",
    );

    let lib = Library::scan(&paths, "steam-react-2023");
    let ids: Vec<_> = lib.packages.iter().map(|p| p.qualified_id()).collect();
    assert_eq!(ids, ["theme:frost"]);
    assert!(lib.errors.is_empty(), "{:?}", lib.errors);
    assert!(lib.packages[0].dir.ends_with("frost-main/frost-main"));
}

#[cfg(unix)]
#[test]
fn symlink_escape_is_refused() {
    let (d, paths) = home();
    write(&d.path().join("secret.css"), "secret");
    theme(&paths, "sneaky", r#"["*"]"#, "");
    let css = paths.themes().join("sneaky/main.css");
    std::fs::remove_file(&css).unwrap();
    std::os::unix::fs::symlink(d.path().join("secret.css"), &css).unwrap();
    let lib = Library::scan(&paths, "x");
    assert!(lib.packages.is_empty());
    assert!(
        lib.errors[0].message.contains("outside the package"),
        "{:?}",
        lib.errors
    );
}

#[test]
fn compiles_only_enabled_themes_in_order_with_tokens_and_markers() {
    let (_d, paths) = home();
    theme(
        &paths,
        "frost",
        r#"["main-window", "friends-list"]"#,
        "body{color:red}",
    );
    theme(&paths, "aurora", r#"["big-picture"]"#, "body{color:blue}");
    theme(&paths, "unused", r#"["*"]"#, "x");
    let lib = Library::scan(&paths, "x");

    let mut cfg = Config {
        design_tokens: true,
        ..Config::default()
    };
    assert!(
        compile_themes(&lib, &cfg).is_empty(),
        "nothing enabled, nothing injected — not even tokens"
    );

    cfg.set_enabled("theme:aurora", true);
    cfg.set_enabled("theme:frost", true);
    cfg.set_enabled("theme:ghost", true); // enabled but not installed: ignored
    let sets = compile_themes(&lib, &cfg);
    let ids: Vec<&str> = sets.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            TOKENS_SET_ID,
            "theme:aurora",
            "theme:frost",
            "stellar:menu-fit"
        ]
    );

    let frost = &sets[2];
    assert!(frost.matcher.matches(PageKind::FriendsList, "", ""));
    assert!(!frost.matcher.matches(PageKind::BigPicture, "", ""));
    assert!(frost.teardown.is_some(), "themes announce their removal");
    let Injection::Style { key, css, .. } = &frost.items[0] else {
        panic!()
    };
    assert!(key.starts_with("01-"), "load order is encoded: {key}");
    assert!(css.contains("stellar theme frost v1.0.0") && css.contains("body{color:red}"));
    assert!(matches!(&frost.items[1], Injection::Script { key, .. } if key == "marker"));

    let tokens = &sets[0];
    assert!(matches!(&tokens.matcher, TargetMatcher::AnyOf(_)));
    assert!(
        tokens.matcher.matches(PageKind::BigPicture, "", "")
            && !tokens.matcher.matches(PageKind::Menu, "", "")
    );
}

#[test]
fn multi_block_theme_scopes_each_block() {
    let (_d, paths) = home();
    let dir = paths.themes().join("split");
    write(
        &dir.join("stellar.toml"),
        "manifest = 1\nid = \"split\"\nkind = \"theme\"\nname = \"s\"\nversion = \"1.0.0\"\n[[inject]]\ntargets = [\"main-window\"]\ncss = [\"lib.css\"]\n[[inject]]\ntargets = [\"friends-list\"]\ncss = [\"friends.css\"]\n",
    );
    write(&dir.join("lib.css"), "a{}");
    write(&dir.join("friends.css"), "b{}");
    let lib = Library::scan(&paths, "x");
    let mut cfg = Config {
        design_tokens: false,
        ..Config::default()
    };
    cfg.set_enabled("theme:split", true);
    let set = &compile_themes(&lib, &cfg)[0];
    let lib_css = &set.items[0];
    assert!(
        lib_css.applies_to(PageKind::MainWindow, "", "")
            && !lib_css.applies_to(PageKind::FriendsList, "", "")
    );
    let friends_css = &set.items[1];
    assert!(
        friends_css.applies_to(PageKind::FriendsList, "", "")
            && !friends_css.applies_to(PageKind::MainWindow, "", "")
    );
}

#[test]
fn recompiling_unchanged_input_is_identical() {
    let (_d, paths) = home();
    theme(&paths, "frost", r#"["*"]"#, "body{}");
    let mut cfg = Config::default();
    cfg.set_enabled("theme:frost", true);
    let a = compile_themes(&Library::scan(&paths, "x"), &cfg);
    let b = compile_themes(&Library::scan(&paths, "x"), &cfg);
    assert_eq!(
        a, b,
        "no-op reloads must produce identical sets so the supervisor does nothing"
    );
}

#[tokio::test]
async fn watcher_fires_once_per_burst_and_ignores_state() {
    let (_d, paths) = home();
    theme(&paths, "frost", r#"["*"]"#, "body{}");
    let mut w = stellar_loader::watch(&paths, Duration::from_millis(150)).unwrap();
    // macOS's FSEvents can deliver the setup writes above after the watcher
    // starts. Let it settle: take any such reload, until 400 ms pass quietly.
    while tokio::time::timeout(Duration::from_millis(400), w.changed())
        .await
        .is_ok()
    {}

    // Writes to state/ never trigger a reload (Stellar writes there itself).
    std::fs::write(paths.state().join("status.json"), "{}").unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(500), w.changed())
            .await
            .is_err()
    );

    // A burst of edits collapses into one notification.
    for i in 0..5 {
        std::fs::write(
            paths.themes().join("frost/main.css"),
            format!("body{{order:{i}}}"),
        )
        .unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::timeout(Duration::from_secs(5), w.changed())
        .await
        .unwrap()
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(400), w.changed())
            .await
            .is_err(),
        "burst produced a second event"
    );

    // New packages and config edits are noticed too.
    theme(&paths, "aurora", r#"["*"]"#, "x");
    tokio::time::timeout(Duration::from_secs(5), w.changed())
        .await
        .unwrap()
        .unwrap();
    Config::default().save(&paths.config_file()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), w.changed())
        .await
        .unwrap()
        .unwrap();
}

#[test]
fn one_full_theme_at_a_time() {
    let (_d, paths) = home();
    for id in ["space", "aero"] {
        let dir = paths.themes().join(id);
        write(
            &dir.join("stellar.toml"),
            &format!(
                "manifest = 1\nid = \"{id}\"\nkind = \"theme\"\nname = \"{id}\"\nversion = \"1.0.0\"\nexclusive = true\n\n[[inject]]\ntargets = [\"main-window\"]\ncss = [\"main.css\"]\n"
            ),
        );
        write(&dir.join("main.css"), &format!(".{id} {{}}"));
    }
    theme(&paths, "frost", r#"["main-window"]"#, ".frost{}");
    let lib = Library::scan(&paths, "x");
    let mut cfg = Config::default();
    for id in ["theme:frost", "theme:space"] {
        lib.set_enabled(&mut cfg, id, true);
    }
    // Turning on another full theme turns the first one off, and only it.
    let changed = lib.set_enabled(&mut cfg, "theme:aero", true);
    assert_eq!(changed, vec!["theme:aero", "theme:space"]);
    assert_eq!(cfg.enabled, vec!["theme:frost", "theme:aero"]);

    // A hand-edited config with two full themes: the last one wins.
    cfg.enabled = vec![
        "theme:aero".into(),
        "theme:frost".into(),
        "theme:space".into(),
    ];
    let ids: Vec<String> = compile_themes(&lib, &cfg)
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert!(ids.iter().any(|i| i.contains("frost")) && ids.iter().any(|i| i.contains("space")));
    assert!(!ids.iter().any(|i| i.contains("aero")), "{ids:?}");
}

#[test]
fn theme_css_is_bundled_with_its_imports_and_assets() {
    let (_d, paths) = home();
    theme(
        &paths,
        "split",
        r#"["main-window"]"#,
        "@import './parts/nav.css';\n.b{}",
    );
    write(
        &paths.themes().join("split/parts/nav.css"),
        ".nav{mask:url(../icons/x.svg)}",
    );
    write(&paths.themes().join("split/icons/x.svg"), "<svg/>");
    let lib = Library::scan(&paths, "x");
    let css = &lib.get("theme:split").unwrap().files["main.css"];
    assert!(
        css.contains(".nav{mask:url(\"data:image/svg+xml;base64,PHN2Zy8+\")}")
            && css.ends_with(".b{}"),
        "{css}"
    );
}

#[test]
fn a_theme_can_build_on_another() {
    let (_d, paths) = home();
    theme(&paths, "layout", r#"["main-window"]"#, ".layout{}");
    let skin = |id: &str, base: &str| {
        let dir = paths.themes().join(id);
        write(
            &dir.join("stellar.toml"),
            &format!(
                "manifest = 1\nid = \"{id}\"\nkind = \"theme\"\nname = \"{id}\"\nversion = \"1.0.0\"\nexclusive = true\nextends = \"{base}\"\n\n[[inject]]\ntargets = [\"*\"]\ncss = [\"skin.css\"]\n"
            ),
        );
        write(&dir.join("skin.css"), &format!(".{id}{{}}"));
    };
    skin("ice", "layout");
    skin("orphan", "nothing-here");
    let lib = Library::scan(&paths, "x");

    let cfg = Config {
        enabled: vec!["theme:ice".into()],
        ..Config::default()
    };
    let sets = compile_themes(&lib, &cfg);
    let ice = sets.iter().find(|s| s.id == "theme:ice").unwrap();
    let css: Vec<&str> = ice
        .items
        .iter()
        .filter_map(|i| match i {
            Injection::Style { css, .. } => css.lines().last(),
            _ => None,
        })
        .collect();
    assert_eq!(
        css,
        vec![".layout{}", ".ice{}"],
        "the base first, the theme's own last"
    );
    assert!(ice.items[0].applies_to(PageKind::MainWindow, "", ""));
    assert!(
        !ice.items[0].applies_to(PageKind::FriendsList, "", ""),
        "base keeps its targets"
    );

    let orphan = lib.get("theme:orphan").unwrap();
    assert!(
        orphan
            .warnings
            .iter()
            .any(|w| w.0.contains("isn't installed"))
    );
}

#[test]
fn a_millennium_theme_folder_loads_as_a_full_theme() {
    let (_d, paths) = home();
    let dir = paths.themes().join("Moon-Dust-main");
    write(&dir.join("main.css"), "@import './parts/a.css';\n.b{}");
    write(&dir.join("parts/a.css"), ".a{}");
    write(
        &dir.join("skin.json"),
        r#"{"name": "Moon Dust", "author": "someone",
            "Conditions": {"Radius": {"default": 6, "slider": {"cssVariable": "--md-r", "unit": "px"}}},
            "Patches": [{"MatchRegexString": "^Steam$", "TargetCss": "main.css", "TargetJs": "x.js"}]}"#,
    );
    let lib = Library::scan(&paths, "x");
    assert!(lib.errors.is_empty(), "{:?}", lib.errors);
    let p = lib.get("theme:moon-dust").unwrap();
    assert!(p.manifest.exclusive);
    // Steam's windows load it by URL, as under Millennium: nothing is read
    // or bundled up front, and its patches are kept as written.
    let m = p.millennium.as_ref().unwrap();
    assert_eq!(m.folder, "Moon-Dust-main");
    assert_eq!(m.name, "Moon Dust");
    assert!(!p.files.contains_key("main.css"));
    assert!(m.generated["millennium-options.css"].contains("--md-r: 6px;"));
    let patterns: Vec<(&str, &[String])> = m
        .patches
        .iter()
        .map(|p| (p.pattern.as_str(), p.css.as_slice()))
        .collect();
    assert_eq!(
        patterns,
        vec![
            (".*", &["millennium-options.css".to_owned()][..]),
            ("^Steam$", &["main.css".to_owned()][..]),
        ]
    );
    // The loader links each file from the theme's own address.
    let sets = compile_themes(
        &lib,
        &Config {
            enabled: vec!["theme:moon-dust".into()],
            ..Config::default()
        },
    );
    let set = sets.iter().find(|s| s.id == "theme:moon-dust").unwrap();
    let loader = set
        .items
        .iter()
        .find_map(|i| match i {
            Injection::Script { key, source, .. } if key.ends_with("millennium-css") => {
                Some(source)
            }
            _ => None,
        })
        .unwrap();
    assert!(loader.contains(&format!(
        "https://millennium.host/v1/themes/Moon-Dust-main/~r{}/",
        m.rev
    )));
    assert!(loader.contains(r#""p":"^Steam$""#) && loader.contains(r#""f":["main.css"]"#));
    // A file changing gives a new revision, so browsers see the edit.
    let before = m.rev.clone();
    std::thread::sleep(std::time::Duration::from_millis(20));
    write(&dir.join("parts/a.css"), ".a{color:red}");
    let lib = Library::scan(&paths, "x");
    assert_ne!(
        lib.get("theme:moon-dust")
            .unwrap()
            .millennium
            .as_ref()
            .unwrap()
            .rev,
        before
    );
    assert!(
        p.warnings
            .iter()
            .any(|w| w.0.contains("1 of its scripts can't run")),
        "{:?}",
        p.warnings
    );
    // Nothing was written into the theme's folder.
    assert!(!dir.join("stellar.toml").exists() && !dir.join("millennium-options.css").exists());
}
