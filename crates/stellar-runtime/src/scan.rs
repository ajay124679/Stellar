//! Static scan of plugin JavaScript against declared permissions.
//!
//! Deliberately simple (substring search per line, comments and strings
//! included): it is an *advisory* disclosure tool for `stellar inspect`, not a
//! security boundary. False positives are cheap; the guards in the SDK are
//! what act at runtime.

use serde::Serialize;
use stellar_manifest::Permission;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// Uses something it declared — just disclosure.
    Info,
    /// Uses something it did not declare (will throw at runtime), or a risky pattern.
    Warning,
    /// Touches credentials or Steam internals.
    Sensitive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub api: &'static str,
    /// Permission needed for this API, if any.
    pub needs: Option<Permission>,
    pub severity: Severity,
    pub note: String,
}

struct Rule {
    needle: &'static str,
    api: &'static str,
    needs: Option<Permission>,
    note: &'static str,
}

const RULES: &[Rule] = &[
    Rule {
        needle: "document.cookie",
        api: "document.cookie",
        needs: Some(Permission::Cookies),
        note: "reads Steam cookies, which can include session credentials",
    },
    Rule {
        needle: "fetch(",
        api: "fetch",
        needs: Some(Permission::Network),
        note: "network request",
    },
    Rule {
        needle: "XMLHttpRequest",
        api: "XMLHttpRequest",
        needs: Some(Permission::Network),
        note: "network request",
    },
    Rule {
        needle: "WebSocket(",
        api: "WebSocket",
        needs: Some(Permission::Network),
        note: "network connection",
    },
    Rule {
        needle: "EventSource(",
        api: "EventSource",
        needs: Some(Permission::Network),
        note: "network connection",
    },
    Rule {
        needle: "sendBeacon",
        api: "sendBeacon",
        needs: Some(Permission::Network),
        note: "network request",
    },
    Rule {
        needle: "localStorage",
        api: "localStorage",
        needs: None,
        note: "Steam's origin storage is blocked for plugins; use stellar.storage",
    },
    Rule {
        needle: "sessionStorage",
        api: "sessionStorage",
        needs: None,
        note: "Steam's origin storage is blocked for plugins; use stellar.storage",
    },
    Rule {
        needle: "indexedDB",
        api: "indexedDB",
        needs: None,
        note: "Steam's origin storage is blocked for plugins; use stellar.storage",
    },
    Rule {
        needle: "SteamClient",
        api: "SteamClient",
        needs: Some(Permission::MainWorld),
        note: "Steam's internal client API; only reachable from the main world",
    },
    Rule {
        needle: "eval(",
        api: "eval",
        needs: None,
        note: "dynamic code execution hides behaviour from review",
    },
    Rule {
        needle: "new Function",
        api: "Function constructor",
        needs: None,
        note: "dynamic code execution hides behaviour from review",
    },
    Rule {
        needle: "stellar.storage",
        api: "stellar.storage",
        needs: Some(Permission::Storage),
        note: "host-backed storage",
    },
    Rule {
        needle: "stellar.net",
        api: "stellar.net",
        needs: Some(Permission::Network),
        note: "HTTPS requests made by Stellar for the plugin",
    },
    Rule {
        needle: "stellar.steam",
        api: "stellar.steam",
        needs: Some(Permission::Library),
        note: "read-only: your games, their sizes, playtime, achievements and purchase dates",
    },
    Rule {
        needle: "stellar.ui",
        api: "stellar.ui",
        needs: Some(Permission::DomWrite),
        note: "adds a pill to Steam's page, or opens a link in your browser",
    },
    Rule {
        needle: ".innerHTML",
        api: "innerHTML",
        needs: Some(Permission::DomWrite),
        note: "writes HTML into Steam's page",
    },
    Rule {
        needle: "appendChild",
        api: "appendChild",
        needs: Some(Permission::DomWrite),
        note: "modifies Steam's page",
    },
    Rule {
        needle: ".append(",
        api: "append",
        needs: Some(Permission::DomWrite),
        note: "modifies Steam's page",
    },
    Rule {
        needle: "insertAdjacent",
        api: "insertAdjacent*",
        needs: Some(Permission::DomWrite),
        note: "modifies Steam's page",
    },
];

/// Scan one file. Each API is reported once per file (first occurrence).
pub fn scan(file: &str, source: &str, declared: &[Permission]) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    for (i, line) in source.lines().enumerate() {
        for r in RULES {
            if !line.contains(r.needle) || out.iter().any(|f| f.api == r.api) {
                continue;
            }
            let severity = match r.needs {
                Some(p) if p.risk() == stellar_manifest::Risk::Sensitive => Severity::Sensitive,
                Some(p) if declared.contains(&p) => Severity::Info,
                Some(_) | None => Severity::Warning,
            };
            let note = match r.needs {
                Some(p) if !declared.contains(&p) => format!(
                    "{}; not declared — needs \"{p}\" (will throw at runtime)",
                    r.note
                ),
                _ => r.note.to_owned(),
            };
            out.push(Finding {
                file: file.to_owned(),
                line: i + 1,
                api: r.api,
                needs: r.needs,
                severity,
                note,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_undeclared_and_sensitive_usage() {
        let src =
            "const c = document.cookie;\nfetch('https://x');\nfetch('again');\nel.appendChild(x);";
        let f = scan("main.js", src, &[Permission::DomWrite]);
        let by_api = |a: &str| f.iter().find(|x| x.api == a).unwrap();
        assert_eq!(by_api("document.cookie").severity, Severity::Sensitive);
        assert_eq!(by_api("fetch").severity, Severity::Warning);
        assert!(by_api("fetch").note.contains("not declared"));
        assert_eq!(by_api("fetch").line, 2, "reported once, at first use");
        assert_eq!(by_api("appendChild").severity, Severity::Info);
        assert_eq!(f.len(), 3);
    }

    #[test]
    fn clean_code_has_no_findings() {
        assert!(
            scan(
                "a.js",
                "stellar.onNavigate(({url}) => stellar.log.info(url));",
                &[]
            )
            .is_empty()
        );
    }
}
