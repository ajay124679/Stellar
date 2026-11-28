use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
        impl From<&str> for $name {
            fn from(s: &str) -> Self { Self(s.to_owned()) }
        }
        impl From<String> for $name {
            fn from(s: String) -> Self { Self(s) }
        }
        impl $name {
            pub fn as_str(&self) -> &str { &self.0 }
        }
    };
}

id_type!(
    /// A DevTools target (page, worker, …).
    TargetId
);
id_type!(
    /// A flattened session attached to a target.
    SessionId
);

/// `/json/version` response, also the source of the browser WebSocket URL.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct VersionInfo {
    #[serde(rename = "Browser", default)]
    pub browser: String,
    #[serde(rename = "Protocol-Version", default)]
    pub protocol_version: String,
    #[serde(rename = "User-Agent", default)]
    pub user_agent: String,
    #[serde(rename = "V8-Version", default)]
    pub v8_version: String,
    #[serde(rename = "WebKit-Version", default)]
    pub webkit_version: String,
    #[serde(rename = "webSocketDebuggerUrl", default)]
    pub web_socket_debugger_url: Option<String>,
}

/// A target as described by both `/json/list` and the `Target` domain.
///
/// The two sources use different field names; serde aliases cover both.
/// `kind` is kept as a string: CEF builds report types we must not choke on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInfo {
    #[serde(alias = "id")]
    pub target_id: TargetId,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub attached: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opener_id: Option<TargetId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_context_id: Option<String>,
    /// Only present in `/json/list` output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_socket_debugger_url: Option<String>,
}

impl TargetInfo {
    /// Pages are the only targets we inject into.
    pub fn is_page(&self) -> bool {
        self.kind == "page"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_info_from_both_shapes() {
        let http: TargetInfo = serde_json::from_str(
            r#"{"id":"A1","type":"page","title":"Steam","url":"https://steamloopback.host/index.html","webSocketDebuggerUrl":"ws://127.0.0.1:8080/devtools/page/A1","devtoolsFrontendUrl":"/x"}"#,
        )
        .unwrap();
        assert_eq!(http.target_id.as_str(), "A1");
        assert!(http.is_page());

        let cdp: TargetInfo = serde_json::from_str(
            r#"{"targetId":"B2","type":"webview","title":"","url":"about:blank","attached":true,"canAccessOpener":false,"browserContextId":"C"}"#,
        )
        .unwrap();
        assert_eq!(cdp.kind, "webview");
        assert!(cdp.attached && !cdp.is_page());
    }

    #[test]
    fn version_info_tolerates_missing_fields() {
        let v: VersionInfo = serde_json::from_str(r#"{"Browser":"Chrome/126.0"}"#).unwrap();
        assert_eq!(v.browser, "Chrome/126.0");
        assert!(v.web_socket_debugger_url.is_none());
    }
}
