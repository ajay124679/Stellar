use serde::{Deserialize, Serialize};

use super::command;

#[derive(Debug, Clone, Default, Serialize)]
pub struct GetVersion {}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetVersionResponse {
    pub protocol_version: String,
    pub product: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub user_agent: String,
    #[serde(default)]
    pub js_version: String,
}

command!(GetVersion, "Browser.getVersion", GetVersionResponse);
