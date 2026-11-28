use serde::{Deserialize, Serialize};

use super::{Empty, command};

#[derive(Debug, Clone, Default, Serialize)]
pub struct Enable {}
command!(Enable, "Page.enable", Empty);

/// Register a script that runs in every new document of this target before
/// any page script. The returned identifier removes it again.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddScriptToEvaluateOnNewDocument {
    pub source: String,
    /// Run inside a named isolated world instead of the page's main world.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_name: Option<String>,
    /// Also run in the *current* document (Chromium ≥ 120). Callers must not
    /// rely on it: older CEF builds silently ignore unknown params.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_immediately: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddScriptResponse {
    pub identifier: String,
}
command!(
    AddScriptToEvaluateOnNewDocument,
    "Page.addScriptToEvaluateOnNewDocument",
    AddScriptResponse
);

#[derive(Debug, Clone, Serialize)]
pub struct RemoveScriptToEvaluateOnNewDocument {
    pub identifier: String,
}
command!(
    RemoveScriptToEvaluateOnNewDocument,
    "Page.removeScriptToEvaluateOnNewDocument",
    Empty
);

#[derive(Debug, Clone, Default, Serialize)]
pub struct GetFrameTree {}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetFrameTreeResponse {
    pub frame_tree: FrameTree,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameTree {
    pub frame: Frame,
    #[serde(default)]
    pub child_frames: Vec<FrameTree>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub url_fragment: Option<String>,
}
command!(GetFrameTree, "Page.getFrameTree", GetFrameTreeResponse);

/// Create an isolated JavaScript world in a frame: same DOM, separate globals.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateIsolatedWorld {
    pub frame_id: String,
    pub world_name: String,
    /// Always `false` in Stellar: universal access would let plugin code make
    /// cross-origin requests with Steam's privileges.
    pub grant_univeral_access: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateIsolatedWorldResponse {
    pub execution_context_id: i64,
}
command!(
    CreateIsolatedWorld,
    "Page.createIsolatedWorld",
    CreateIsolatedWorldResponse
);

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignore_cache: Option<bool>,
}
command!(Reload, "Page.reload", Empty);

#[derive(Debug, Clone, Serialize)]
pub struct Navigate {
    pub url: String,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavigateResponse {
    pub frame_id: String,
    #[serde(default)]
    pub error_text: Option<String>,
}
command!(Navigate, "Page.navigate", NavigateResponse);

/// Used for visual verification in tests and `stellar doctor --screenshot`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureScreenshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CaptureScreenshotResponse {
    /// Base64-encoded image.
    pub data: String,
}
command!(
    CaptureScreenshot,
    "Page.captureScreenshot",
    CaptureScreenshotResponse
);
