use serde::{Deserialize, Serialize};

use super::{Empty, command};
use crate::types::{SessionId, TargetId, TargetInfo};

/// Ask the browser to emit `Target.targetCreated/Destroyed/InfoChanged`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetDiscoverTargets {
    pub discover: bool,
}
command!(SetDiscoverTargets, "Target.setDiscoverTargets", Empty);

#[derive(Debug, Clone, Default, Serialize)]
pub struct GetTargets {}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetTargetsResponse {
    pub target_infos: Vec<TargetInfo>,
}
command!(GetTargets, "Target.getTargets", GetTargetsResponse);

/// Attach to a target. Stellar always uses `flatten: true`, so the returned
/// session is addressed by `sessionId` on the browser socket.
/// Fresh info for one target. Stellar calls this after loads and navigations
/// because not every Chromium/CEF build emits `targetInfoChanged` when only
/// `document.title` changes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetTargetInfo {
    pub target_id: TargetId,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetTargetInfoResponse {
    pub target_info: TargetInfo,
}
command!(GetTargetInfo, "Target.getTargetInfo", GetTargetInfoResponse);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachToTarget {
    pub target_id: TargetId,
    pub flatten: bool,
}

impl AttachToTarget {
    pub fn flat(target_id: TargetId) -> Self {
        Self {
            target_id,
            flatten: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachToTargetResponse {
    pub session_id: SessionId,
}
command!(
    AttachToTarget,
    "Target.attachToTarget",
    AttachToTargetResponse
);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetachFromTarget {
    pub session_id: SessionId,
}
command!(DetachFromTarget, "Target.detachFromTarget", Empty);

/// Used only by tests (opening fixture pages in a stand-in browser).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTarget {
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTargetResponse {
    pub target_id: TargetId,
}
command!(CreateTarget, "Target.createTarget", CreateTargetResponse);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseTarget {
    pub target_id: TargetId,
}
#[derive(Debug, Clone, Deserialize)]
pub struct CloseTargetResponse {
    #[serde(default)]
    pub success: bool,
}
command!(CloseTarget, "Target.closeTarget", CloseTargetResponse);
