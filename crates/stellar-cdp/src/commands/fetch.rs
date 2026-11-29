//! Request interception (`Fetch` domain), used to serve Millennium themes'
//! files at the address Millennium itself serves them from.

use serde::Serialize;

use super::{Empty, command};

/// Which requests to pause. Only requests matching a pattern are paused;
/// everything else goes to the network untouched.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestPattern {
    /// Wildcard URL pattern (`*` any characters, `?` one).
    pub url_pattern: String,
    /// `"Request"`: pause before the request is sent anywhere.
    pub request_stage: &'static str,
}

impl RequestPattern {
    pub fn before_sending(url_pattern: impl Into<String>) -> Self {
        Self {
            url_pattern: url_pattern.into(),
            request_stage: "Request",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Enable {
    pub patterns: Vec<RequestPattern>,
}
command!(Enable, "Fetch.enable", Empty);

#[derive(Debug, Clone, Default, Serialize)]
pub struct Disable {}
command!(Disable, "Fetch.disable", Empty);

#[derive(Debug, Clone, Serialize)]
pub struct HeaderEntry {
    pub name: String,
    pub value: String,
}

/// Answer a paused request without it reaching the network.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FulfillRequest {
    pub request_id: String,
    pub response_code: u16,
    pub response_headers: Vec<HeaderEntry>,
    /// The body, base64-encoded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}
command!(FulfillRequest, "Fetch.fulfillRequest", Empty);

/// Let a paused request carry on to the network unchanged.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContinueRequest {
    pub request_id: String,
}
command!(ContinueRequest, "Fetch.continueRequest", Empty);
