//! Millennium themes, read as Stellar full themes.
//!
//! A Millennium theme is a folder with a `skin.json` that says which Steam
//! window gets which stylesheet ("patches"), plus options with defaults.
//! When Stellar finds such a folder in `themes/` without a `stellar.toml`,
//! it reads `skin.json` and builds the manifest in memory:
//!
//! * each patch's window pattern becomes Stellar targets (the in-game
//!   overlay is left out: Stellar never touches it);
//! * every option is at its default; slider options become CSS variables;
//! * `RootColors` and `Steam-WebKit` (store and community pages) are kept;
//! * scripts aren't run (Stellar themes are CSS only), and the Library says
//!   how many were left out.
//!
//! Nothing is written into the theme's folder, and nothing of it is
//! redistributed: this only reads a theme the user downloaded themselves.

use std::path::Path;

use serde_json::Value;

/// Millennium's theme description file.
pub const SKIN: &str = "skin.json";

/// Steam's own web pages, as Stellar targets.
const WEB: [&str; 4] = [
    "url:store.steampowered.com",
    "url:steamcommunity.com",
    "url:help.steampowered.com",
    "url:checkout.steampowered.com",
];

/// The name of the generated stylesheet holding slider options.
pub const OPTIONS_CSS: &str = "millennium-options.css";

/// A Millennium theme, as Stellar reads it.
#[derive(Debug)]
pub struct Converted {
    /// A `stellar.toml`, generated.
    pub manifest: String,
    /// What wasn't carried over, for the Library.
    pub notes: Vec<String>,
    /// Stylesheets made here rather than read from the folder.
    pub generated: Vec<(String, String)>,
    /// The theme's scripts: (targets, entry modules), in patch order. They
    /// run only once the user grants the theme `main-world`.
    pub scripts: Vec<(Vec<String>, Vec<String>)>,
}

/// Read the Millennium theme in `dir`.
pub fn manifest_for(dir: &Path) -> Result<Converted, String> {
    let text =
        std::fs::read_to_string(dir.join(SKIN)).map_err(|e| format!("cannot read {SKIN}: {e}"))?;
    let skin: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{SKIN} isn't valid JSON: {e}"))?;
    let exists = |p: &str| p == OPTIONS_CSS || dir.join(p).is_file();

    let mut blocks: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut add = |targets: Vec<String>, css: &str| {
        let css = css.trim_start_matches("./").to_owned();
        if !exists(&css) {
            return;
        }
        match blocks.iter_mut().find(|(t, _)| *t == targets) {
            Some((_, files)) if !files.contains(&css) => files.push(css),
            Some(_) => {}
            None => blocks.push((targets, vec![css])),
        }
    };
    let web = || WEB.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let mut script_blocks: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut add_js = |targets: Vec<String>, js: &str| {
        let js = js.trim_start_matches("./").to_owned();
        if !js.ends_with(".js") || !dir.join(&js).is_file() {
            return;
        }
        match script_blocks.iter_mut().find(|(t, _)| *t == targets) {
            Some((_, files)) if !files.contains(&js) => files.push(js),
            Some(_) => {}
            None => script_blocks.push((targets, vec![js])),
        }
    };
    let mut scripts = 0usize;
    let mut overlay = 0usize;

    let webkit = skin["Steam-WebKit"]
        .as_str()
        .filter(|p| exists(p.trim_start_matches("./")));
    // Slider options: CSS variables at their defaults.
    let mut vars = String::new();
    if let Some(conds) = skin["Conditions"].as_object() {
        for cond in conds.values() {
            if let Some(var) = cond["slider"]["cssVariable"].as_str() {
                let unit = cond["slider"]["unit"].as_str().unwrap_or("");
                let value = match &cond["default"] {
                    Value::Number(n) => n.to_string(),
                    Value::String(s) => s.clone(),
                    _ => continue,
                };
                if var.starts_with("--") && !value.contains([';', '}']) {
                    vars.push_str(&format!("  {var}: {value}{unit};\n"));
                }
            }
        }
    }

    let mut firsts = Vec::new();
    if let Some(root) = skin["RootColors"].as_str() {
        firsts.push(root.to_owned());
    }
    if !vars.is_empty() {
        firsts.push(OPTIONS_CSS.to_owned());
    }
    for css in &firsts {
        add(vec!["*".into()], css);
        if webkit.is_some() {
            add(web(), css);
        }
    }
    for patch in skin["Patches"].as_array().into_iter().flatten() {
        let pattern = patch["MatchRegexString"].as_str().unwrap_or(".*");
        let targets = targets_for(pattern);
        if let Some(js) = patch["TargetJs"].as_str() {
            scripts += 1;
            if let Some(t) = &targets {
                add_js(t.clone(), js);
            }
        }
        let Some(css) = patch["TargetCss"].as_str() else {
            continue;
        };
        match targets {
            Some(t) => add(t, css),
            None => overlay += 1,
        }
    }
    // Options at their defaults.
    if let Some(conds) = skin["Conditions"].as_object() {
        for cond in conds.values() {
            let Some(default) = cond["default"].as_str() else {
                continue;
            };
            let chosen = &cond["values"][default];
            for (key, target) in [
                ("TargetCss", &chosen["TargetCss"]),
                ("TargetJs", &chosen["TargetJs"]),
            ] {
                let (affects, src) = match target {
                    Value::String(s) => (vec![".*".to_owned()], s.clone()),
                    Value::Object(o) => (
                        o.get("affects")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect()
                            })
                            .unwrap_or_else(|| vec![".*".to_owned()]),
                        o.get("src")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                    ),
                    _ => continue,
                };
                if key == "TargetJs" {
                    scripts += 1;
                }
                for pattern in &affects {
                    match targets_for(pattern) {
                        Some(t) if key == "TargetJs" => add_js(t, &src),
                        Some(t) => add(t, &src),
                        None => overlay += 1,
                    }
                }
            }
        }
    }
    if let Some(css) = webkit {
        add(web(), css);
    }
    if blocks.is_empty() {
        return Err(format!("{SKIN} names no stylesheets Stellar can use"));
    }

    let name = skin["name"].as_str().unwrap_or("Imported theme");
    let id = slug(name)
        .or_else(|| dir.file_name().and_then(|n| slug(&n.to_string_lossy())))
        .unwrap_or_else(|| "imported-theme".into());
    let version = skin["version"]
        .as_str()
        .and_then(|v| semver::Version::parse(v.trim_start_matches(['v', 'V'])).ok())
        .map_or_else(|| "1.0.0".to_owned(), |v| v.to_string());
    let author = skin["author"].as_str().unwrap_or("unknown");
    let about = skin["description"].as_str().unwrap_or("");
    let q = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into());

    let mut toml = format!(
        "manifest = 1\nid = {}\nkind = \"theme\"\nname = {}\nversion = {}\nauthors = [{}]\ndescription = {}\nexclusive = true\n{}",
        q(&id),
        q(name),
        q(&version),
        q(author),
        q(&format!(
            "{about}{}A Millennium theme on this computer: its CSS runs in Stellar{}.",
            if about.is_empty() { "" } else { " " },
            if script_blocks.is_empty() {
                ""
            } else {
                ", and its scripts once you allow them"
            }
        )),
        // Its scripts run in Steam's own JavaScript: a sensitive permission
        // the user grants per theme.
        if script_blocks.is_empty() {
            ""
        } else {
            "permissions = [\"main-world\"]\n"
        },
    );
    if let (Some(owner), Some(repo)) = (
        skin["github"]["owner"].as_str(),
        skin["github"]["repo_name"].as_str(),
    ) {
        toml.push_str(&format!(
            "homepage = {}\n",
            q(&format!("https://github.com/{owner}/{repo}"))
        ));
    }
    for (targets, files) in &blocks {
        let t: Vec<String> = targets.iter().map(|s| q(s)).collect();
        let f: Vec<String> = files.iter().map(|s| q(s)).collect();
        toml.push_str(&format!(
            "\n[[inject]]\ntargets = [{}]\ncss = [{}]\n",
            t.join(", "),
            f.join(", ")
        ));
    }

    let mut notes = Vec::new();
    let runnable: usize = script_blocks.iter().map(|(_, f)| f.len()).sum();
    if runnable > 0 {
        notes.push(format!(
            "a Millennium theme with {runnable} script{}: {} inside Steam's own JavaScript once you allow it (Allow scripts); until then its CSS works on its own",
            if runnable == 1 { "" } else { "s" },
            if runnable == 1 { "it runs" } else { "they run" }
        ));
    }
    if scripts > runnable {
        notes.push(format!(
            "{} of its scripts can't run in Stellar (missing, or for the overlay)",
            scripts - runnable
        ));
    }
    if overlay > 0 {
        notes.push(
            "its in-game overlay styles are left out: Stellar never touches the overlay".into(),
        );
    }
    let generated = if vars.is_empty() {
        Vec::new()
    } else {
        vec![(OPTIONS_CSS.to_owned(), format!(":root {{\n{vars}}}\n"))]
    };
    Ok(Converted {
        manifest: toml,
        notes,
        generated,
        scripts: script_blocks,
    })
}

/// Stellar targets for a Millennium window pattern: a window title regex,
/// a CSS selector the window's page must contain, or a URL regex. `None`
/// for the in-game overlay.
pub fn targets_for(pattern: &str) -> Option<Vec<String>> {
    let p = pattern.to_ascii_lowercase();
    let t = |v: &[&str]| Some(v.iter().map(|s| (*s).to_owned()).collect());
    if p.contains("overlay") {
        return None;
    }
    if pattern == ".*" || pattern.is_empty() {
        return t(&["*"]);
    }
    if p.contains("steampowered") || p.contains("steamcommunity") || p.starts_with("^https") {
        let mut out = Vec::new();
        if p.contains("steamcommunity") {
            out.push("url:steamcommunity.com");
        }
        if p.contains("store") {
            out.push("url:store.steampowered.com");
        }
        if p.contains("help") {
            out.push("url:help.steampowered.com");
        }
        if p.contains("checkout") {
            out.push("url:checkout.steampowered.com");
        }
        if out.is_empty() {
            out.extend(WEB);
        }
        return t(&out);
    }
    // A selector the page must contain: the window type it belongs to.
    if pattern.starts_with(['.', '[', '#']) {
        return if p.contains("friend") {
            t(&["friends-list", "other"])
        } else if p.contains("menu") {
            t(&["menu", "other"])
        } else if p.contains("toast") || p.contains("notification") {
            t(&["notifications", "other"])
        } else {
            t(&["other"])
        };
    }
    // A window title.
    if p.contains("notificationtoasts") {
        t(&["notifications"])
    } else if p.contains("menu") || p.contains("supernav") {
        t(&["menu"])
    } else if p.contains("friends") {
        t(&["friends-list"])
    } else if p.contains("big picture") {
        t(&["big-picture"])
    } else if p.contains("sign in") || p.contains("login") {
        t(&["other"])
    } else if p.contains("steam") {
        t(&["main-window"])
    } else {
        t(&["*"])
    }
}

/// `"Space Theme!"` → `space-theme`, when that makes a valid Stellar id.
fn slug(name: &str) -> Option<String> {
    let mut s = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-').chars().take(48).collect::<String>();
    let s = s.trim_end_matches('-').to_owned();
    (s.len() >= 2 && s.starts_with(|c: char| c.is_ascii_lowercase())).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_patterns_become_targets() {
        let t = |p: &str| targets_for(p).map(|v| v.join(","));
        assert_eq!(t(".*").as_deref(), Some("*"));
        assert_eq!(t("^Steam$").as_deref(), Some("main-window"));
        assert_eq!(
            t("^(Steam|Steam Games List)$").as_deref(),
            Some("main-window")
        );
        assert_eq!(
            t(".friendsui-container").as_deref(),
            Some("friends-list,other")
        );
        assert_eq!(t(".ContextMenuPopup").as_deref(), Some("menu,other"));
        assert_eq!(
            t(".DesktopToastContainer").as_deref(),
            Some("notifications,other")
        );
        assert_eq!(t(".ModalDialogPopup").as_deref(), Some("other"));
        assert_eq!(t("^notificationtoasts_").as_deref(), Some("notifications"));
        assert_eq!(t("Supernav$").as_deref(), Some("menu"));
        assert_eq!(
            t("^(Sign in to Steam|Войти в Steam)$").as_deref(),
            Some("other")
        );
        assert_eq!(
            t("^https://store\\.steampowered\\.com/app/.*").as_deref(),
            Some("url:store.steampowered.com")
        );
        assert_eq!(t("^SP Overlay:.*"), None);
    }

    #[test]
    fn slugs() {
        assert_eq!(
            slug("SpaceTheme for Steam").as_deref(),
            Some("spacetheme-for-steam")
        );
        assert_eq!(slug("Aika").as_deref(), Some("aika"));
        assert_eq!(slug("!!"), None);
        assert_eq!(slug("9lives"), None);
    }

    #[test]
    fn a_skin_json_becomes_a_full_theme() {
        let d = tempfile::tempdir().unwrap();
        let w = |p: &str, s: &str| {
            let p = d.path().join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        };
        w("main.css", ".a{}");
        w("root.css", ":root{}");
        w("webkit.css", ".w{}");
        w("opt/compact.css", ".c{}");
        w("overlay.css", ".o{}");
        w(
            SKIN,
            r#"{
            "name": "Moon Dust", "author": "someone", "version": "v2.1.0", "description": "Grey.",
            "RootColors": "root.css", "Steam-WebKit": "webkit.css",
            "github": {"owner": "o", "repo_name": "r"},
            "Conditions": {
                "Layout": {"default": "Compact", "values": {"Compact": {"TargetCss": {"affects": ["^Steam$"], "src": "opt/compact.css"}, "TargetJs": {"affects": [".*"], "src": "x.js"}}, "Wide": {}}},
                "Radius": {"default": 6, "slider": {"cssVariable": "--md-radius", "unit": "px"}}
            },
            "Patches": [
                {"MatchRegexString": "^Steam$", "TargetCss": "main.css", "TargetJs": "a.js"},
                {"MatchRegexString": "^SP Overlay:.*", "TargetCss": "overlay.css"},
                {"MatchRegexString": "^https://store\\.steampowered\\.com/.*", "TargetJs": "b.js"},
                {"MatchRegexString": ".missing", "TargetCss": "gone.css"}
            ]
        }"#,
        );
        let c = manifest_for(d.path()).unwrap();
        let notes = &c.notes;
        let m = stellar_manifest::Manifest::parse(&c.manifest).unwrap();
        assert_eq!(
            (m.id.as_str(), m.version.to_string().as_str()),
            ("moon-dust", "2.1.0")
        );
        assert!(
            m.exclusive && m.description.ends_with("its CSS runs in Stellar."),
            "{}",
            m.description
        );
        assert_eq!(m.homepage.as_deref(), Some("https://github.com/o/r"));
        let blocks: Vec<(String, Vec<String>)> = m
            .inject
            .iter()
            .map(|b| {
                (
                    b.targets
                        .iter()
                        .map(|t| t.to_string())
                        .collect::<Vec<_>>()
                        .join(","),
                    b.css.clone(),
                )
            })
            .collect();
        assert_eq!(
            blocks,
            vec![
                ("*".into(), vec!["root.css".into(), OPTIONS_CSS.into()]),
                (
                    WEB.join(","),
                    vec!["root.css".into(), OPTIONS_CSS.into(), "webkit.css".into()]
                ),
                (
                    "main-window".into(),
                    vec!["main.css".into(), "opt/compact.css".into()]
                ),
            ]
        );
        // The scripts named here don't exist, so none can run.
        assert!(
            notes
                .iter()
                .any(|n| n.contains("3 of its scripts can't run")),
            "{notes:?}"
        );
        assert!(c.scripts.is_empty() && m.permissions.is_empty());
        assert!(notes.iter().any(|n| n.contains("overlay")));
        assert_eq!(
            c.generated,
            vec![(
                OPTIONS_CSS.to_owned(),
                ":root {\n  --md-radius: 6px;\n}\n".to_owned()
            )]
        );
    }
}
