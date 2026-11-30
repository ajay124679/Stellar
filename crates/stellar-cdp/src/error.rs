use std::time::Duration;

/// Errors from the DevTools HTTP endpoints (`/json/version`, `/json/list`).
#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("could not connect to {addr}: {source}")]
    Connect {
        addr: String,
        source: std::io::Error,
    },
    #[error("i/o error talking to {addr}: {source}")]
    Io {
        addr: String,
        source: std::io::Error,
    },
    #[error("request to {addr} timed out after {after:?}")]
    Timeout { addr: String, after: Duration },
    #[error("malformed HTTP response from {addr}: {reason}")]
    Malformed { addr: String, reason: String },
    #[error("HTTP {status} from {addr}{path}")]
    Status {
        addr: String,
        path: String,
        status: u16,
    },
    #[error("response body from {addr} is not the expected JSON: {source}")]
    Json {
        addr: String,
        source: serde_json::Error,
    },
}

/// Errors from the CDP WebSocket connection.
#[derive(Debug, thiserror::Error)]
pub enum CdpError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error("websocket error: {0}")]
    WebSocket(#[from] Box<tokio_tungstenite::tungstenite::Error>),
    /// The remote end returned a CDP error object for a command.
    #[error("{method} failed: {message} (code {code})")]
    Protocol {
        method: String,
        code: i64,
        message: String,
        data: Option<String>,
    },
    #[error("{method} timed out after {after:?}")]
    Timeout { method: String, after: Duration },
    #[error("connection closed")]
    ConnectionClosed,
    #[error("could not decode response to {method}: {source}")]
    Decode {
        method: String,
        source: serde_json::Error,
    },
}

impl CdpError {
    /// True for failures that mean the socket is gone (reconnect), as opposed
    /// to a single command failing (report, carry on).
    pub fn is_disconnect(&self) -> bool {
        matches!(
            self,
            Self::ConnectionClosed | Self::WebSocket(_) | Self::Http(_)
        )
    }

    /// True when the document a command ran in went away (the page
    /// navigated or reloaded) while the window itself lives on. A page's
    /// worker carries on: the next document gets its own injections.
    pub fn is_context_gone(&self) -> bool {
        match self {
            Self::Protocol { message, .. } => {
                let m = message.to_ascii_lowercase();
                m.contains("cannot find context with specified id")
                    || m.contains("execution context was destroyed")
                    || m.contains("inspected target navigated or closed")
                    || m.contains("no frame for given id")
            }
            _ => false,
        }
    }

    /// True when a session/target vanished under us — normal when a Steam
    /// window closes or a page reloads mid-command.
    pub fn is_target_gone(&self) -> bool {
        match self {
            Self::Protocol { message, .. } => {
                let m = message.to_ascii_lowercase();
                m.contains("session with given id not found")
                    || m.contains("no target with given id")
                    || m.contains("target closed")
                    || m.contains("cannot find context with specified id")
                    || m.contains("inspected target navigated or closed")
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn protocol(message: &str) -> CdpError {
        CdpError::Protocol {
            method: "Runtime.evaluate".into(),
            code: -32000,
            message: message.into(),
            data: None,
        }
    }

    #[test]
    fn a_document_going_away_is_not_the_window_going_away() {
        let nav = protocol("Cannot find context with specified id");
        assert!(nav.is_context_gone());
        assert!(protocol("Execution context was destroyed.").is_context_gone());
        let closed = protocol("No target with given id found");
        assert!(closed.is_target_gone() && !closed.is_context_gone());
        assert!(!CdpError::ConnectionClosed.is_context_gone());
    }
}
